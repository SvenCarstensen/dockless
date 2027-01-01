import CoreFoundation
import Foundation

// Docker HostConfig uses bytes and either billionths of a CPU or a quota and period in microseconds.
// The engine and the monitor use a zero quota for unlimited CPU.
struct ResourceLimits: Codable, Equatable, Sendable {
    var memory: UInt64 = 0
    var quota: UInt64 = 0
    var period: UInt64 = 100_000

    // JSON booleans also bridge to NSNumber. Avoid wrapping a large unsigned value into -1.
    static func integer(_ key: String, in host: [String: Any]) throws -> Int64 {
        guard let value = host[key] else { return 0 }
        guard let n = value as? NSNumber, CFGetTypeID(n) != CFBooleanGetTypeID(), let result = Int64(n.stringValue) else {
            throw APIError(400, "\(key) must be a signed 64-bit integer")
        }
        return result
    }

    static func parse(_ host: [String: Any]) throws -> ResourceLimits {
        let memory = try integer("Memory", in: host)
        guard memory >= 0 else { throw APIError(400, "Memory cannot be negative") }
        guard memory == 0 || memory >= 6_291_456 else { throw APIError(400, "Minimum memory limit allowed is 6 MiB") }
        let nano = try integer("NanoCpus", in: host)
        guard nano >= 0 else { throw APIError(400, "NanoCpus cannot be negative") }
        guard nano == 0 || nano >= 10_000_000 else { throw APIError(400, "Minimum NanoCpus allowed is 0.01 of a core") }
        let cores = ProcessInfo.processInfo.activeProcessorCount
        guard nano <= Int64(cores) * 1_000_000_000 else { throw APIError(400, "NanoCpus cannot exceed the \(cores) cores of this Mac") }
        let quota = try integer("CpuQuota", in: host)
        guard quota == 0 || quota == -1 || quota >= 1000 else { throw APIError(400, "Minimum cpu quota allowed is 1000") }
        let period = try integer("CpuPeriod", in: host)
        guard period == 0 || (1000...1_000_000).contains(period) else { throw APIError(400, "Cpu period must be between 1000 and 1000000") }
        guard nano == 0 || (quota == 0 && period == 0) else { throw APIError(400, "NanoCpus and CpuQuota or CpuPeriod cannot both be set") }
        guard quota <= Int64.max / 1000 else { throw APIError(400, "CPU quota is too large") }
        return ResourceLimits(memory: UInt64(memory), quota: nano > 0 ? UInt64(nano / 10_000) : UInt64(max(0, quota)), period: period > 0 ? UInt64(period) : 100_000)
    }

    // Docker sends zero placeholders for unchanged fields on update. Changing CPU modes
    // replaces the old settings. A period on its own must not erase a NanoCpus quota.
    static func merging(_ update: [String: Any], into host: [String: Any]) throws -> [String: Any] {
        _ = try parse(update)
        var out = host
        for key in ["Memory", "NanoCpus", "CpuQuota", "CpuPeriod"] {
            let value = try integer(key, in: update)
            if value == 0 { continue }
            if key == "NanoCpus" {
                out["CpuQuota"] = 0
                out["CpuPeriod"] = 0
            } else if key == "CpuQuota" {
                out["NanoCpus"] = 0
            }
            out[key] = value
        }
        _ = try parse(out)
        return out
    }
}

extension API {
    static func updateLimits(_ ref: String, _ changes: [String: Any]) throws -> [String] {
        lock.lock()
        defer { lock.unlock() }
        let c = try mustContainer(ref)
        guard !c.starting && !c.removing else { throw APIError(409, "Container \(c.id) is starting or being removed") }
        let old = c.hostConfig
        let merged = try ResourceLimits.merging(changes, into: old)
        let limits = try ResourceLimits.parse(merged)
        let previous = try? ResourceLimits.parse(old)  // (nil: stored before limits were checked, or the Mac has fewer CPUs now)
        let warnings = limitWarnings(changes)
        let path = "\(dir)/containers/\(c.id).json"
        // Serialize the existence check and write with the monitor's AutoRemove.
        func persist() throws {
            try eventLog.append {
                guard access(path, F_OK) == 0 else { throw APIError(404, "No such container: \(c.id)") }
                try saveOrThrow(c.record, path)
                return nil
            }
        }
        c.hostConfig = merged
        do { try persist() } catch {
            c.hostConfig = old
            throw error
        }
        let state = c.state
        // (told again when the record has them already: a server that ended between the two left the monitor untold)
        let asked = try ["Memory", "NanoCpus", "CpuQuota", "CpuPeriod"].contains { try ResourceLimits.integer($0, in: changes) != 0 }
        if limits != previous || asked, state == "running" || state == "restarting" {
            // Each command carries a revision (the Mac's uptime, which a server's restart keeps rising), and the
            // monitor refuses one older than the last it took: a command that timed out cannot undo its rollback.
            func apply(_ value: ResourceLimits) -> Bool {
                let revision = DispatchTime.now().uptimeNanoseconds
                return ask(c.socket, "limits \(value.memory) \(value.quota) \(value.period) \(revision)", timeout: 2) == "ok"
            }
            if !apply(limits) {
                c.hostConfig = old
                try persist()
                if let previous { _ = apply(previous) }
                throw APIError(409, "Container \(c.id) did not acknowledge the new limits")
            }
        }
        event("container", "update", id: c.id, attrs: c.attrs)
        return warnings
    }
}
