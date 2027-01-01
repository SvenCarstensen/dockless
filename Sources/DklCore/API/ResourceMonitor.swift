import CDockless
import Darwin
import Foundation

// Wait on the same thread that will reap the engine. A limit change wakes an unlimited
// container's monitor, which otherwise blocks until the engine exits.
private final class ResourceWatch {
    let queue: Int32
    private(set) var exited = false  // told of its exit, which comes once, and may come before it can be reaped
    private var first = true

    init?(_ pid: pid_t) {
        queue = kqueue()
        guard queue >= 0 else { return nil }
        var user = kevent64_s()
        var child = kevent64_s()
        user.ident = 1
        user.filter = Int16(EVFILT_USER)
        user.flags = UInt16(EV_ADD | EV_CLEAR)
        child.ident = UInt64(pid)
        child.filter = Int16(EVFILT_PROC)
        child.flags = UInt16(EV_ADD | EV_CLEAR)
        child.fflags = UInt32(NOTE_EXIT)
        guard kevent64(queue, &user, 1, nil, 0, 0, nil) == 0, kevent64(queue, &child, 1, nil, 0, 0, nil) == 0 else { return nil }
    }

    deinit { if queue >= 0 { close(queue) } }

    func wake() {
        var user = kevent64_s()
        user.ident = 1
        user.filter = Int16(EVFILT_USER)
        user.fflags = UInt32(NOTE_TRIGGER)
        _ = kevent64(queue, &user, 1, nil, 0, 0, nil)
    }

    func wait(_ limit: Int?) {
        // (the first for a second at most: an exit under way as the child was added might not be told)
        let delay = exited ? 1_000_000 : first ? min(limit ?? .max, 1_000_000_000) : limit
        first = false
        var event = kevent64_s()
        let n: Int32
        if let delay {
            var timeout = timespec(tv_sec: delay / 1_000_000_000, tv_nsec: delay % 1_000_000_000)
            n = kevent64(queue, nil, 0, &event, 1, 0, &timeout)
        } else {
            n = kevent64(queue, nil, 0, &event, 1, 0, nil)
        }
        if n < 0 && errno != EINTR { usleep(1000) }
        if n > 0 && event.filter == Int16(EVFILT_PROC) { exited = true }
    }
}

// One per engine generation. Only the monitor's main thread samples and signals the engine.
// Updates and manual pauses are serialized with sampling by Monitor.cond. The limits are the
// monitor's own: the page only shows them to the engine, which can write to it.
final class ResourceMonitor {
    // What the engine's footprint may hold beyond the memory limit before the container is killed: the
    // limit is the guest's RAM, which the engine holds itself to (vm/memory.c); this catches the rest
    static let footprintHeadroom: UInt64 = 256 << 20

    let page: UnsafeMutablePointer<dkl_resources>
    private var limits = ResourceLimits()
    private var watch: ResourceWatch?
    private var budget: CPUBudget?
    private(set) var throttled = false
    private(set) var oomKilled = false
    private var failedSamples = 0

    init(path: String, limits: ResourceLimits) throws {
        guard let p = dkl_resources_create(path) else { throw APIError(500, "Cannot create container resource counters: \(String(cString: strerror(errno)))") }
        page = p
        configure(limits)
    }

    deinit { dkl_resources_close(page) }

    func start(_ pid: pid_t) {
        page.pointee.pid = UInt64(pid)
        watch = ResourceWatch(pid)
        if limits.quota > 0 { budget = CPUBudget(backstop: limits, now: DispatchTime.now().uptimeNanoseconds, cpu: 0) }
    }

    func configure(_ new: ResourceLimits) {
        if new.quota != limits.quota || new.period != limits.period { budget = nil }
        limits = new
        page.pointee.memory = new.memory
        page.pointee.period = new.period
        page.pointee.quota = new.quota
        watch?.wake()
    }

    // The next sample's delay in nanoseconds (nil: none until the engine ends or the limits change).
    // Only the unreaped child is ever signalled, with its whole group (the GPU renderer and the sound
    // helper with it, as a stop has it). A manual pause and a quota stop are independent.
    func sample(_ pid: pid_t, paused: Bool) -> Int? {
        let q = limits.quota
        let memory = limits.memory
        guard q > 0 || memory > 0 else {
            if throttled {
                if !paused && kill(-pid, SIGCONT) != 0 { return 1_000_000 }
                throttled = false
            }
            return nil
        }
        guard let u = API.usage(pid) else {
            // A process on its way out may already have lost its counters. Never let a
            // persistent accounting failure silently disable enforcement.
            failedSamples += 1
            if failedSamples == 10 { kill(-pid, SIGKILL) }
            return 1_000_000
        }
        failedSamples = 0
        if memory > 0 && u.memory > memory &+ Self.footprintHeadroom {
            if kill(-pid, SIGKILL) == 0 { oomKilled = true }
            return 1_000_000
        }
        var stop = false
        var delay: UInt64 = memory > 0 ? 100_000_000 : .max  // the footprint's check alone
        if q > 0 {  // (the engine holds its guest to the quota itself: this stops one that does not)
            let now = DispatchTime.now().uptimeNanoseconds
            var b = budget ?? CPUBudget(backstop: limits, now: now, cpu: u.cpu)
            stop = b.sample(now: now, cpu: u.cpu)
            budget = b
            delay = min(delay, b.nextSample(now: now))
        }
        if stop != throttled {
            if !paused && kill(-pid, stop ? SIGSTOP : SIGCONT) != 0 { return 1_000_000 }
            throttled = stop
        }
        return Int(delay)
    }

    func wait(_ delay: Int?) {
        if let watch { watch.wait(delay) } else { usleep(delay == nil ? 10_000 : 1000) }
    }
}

extension Monitor {
    // The parent owns the PID until waitpid succeeds. Reap and mark it gone under the
    // same lock as stop, pause and live updates, so no late timer can signal another run.
    func waitForEngine(_ pid: pid_t, _ controller: ResourceMonitor) throws -> Int32 {
        try Run.waitChild(pid) { childPID, status, _ in
            while true {
                cond.lock()
                let result = waitpid(childPID, status, WNOHANG)
                if result != 0 {
                    let e = errno
                    if result > 0 || e != EINTR { reaped = true }
                    cond.unlock()
                    errno = e
                    return result
                }
                let delay = controller.sample(childPID, paused: st.paused)
                cond.unlock()
                controller.wait(delay)
            }
        }.code
    }

    // the engine told to read its page again (cond held); false: not told, as one paused whose pipe is full
    @discardableResult
    func tellLimits() -> Bool {
        guard !reaped, let ch = child, ch.control >= 0 else { return true }
        return "limits\n".withCString { write(ch.control, $0, strlen($0)) } == 7
    }

    func changeLimits(_ words: [String]) -> Bool {
        guard !spec.exec, words.count == 5, let memory = Int64(words[1]), let quota = Int64(words[2]), let period = Int64(words[3]),
            let revision = UInt64(words[4]),
            let value = try? ResourceLimits.parse(["Memory": memory, "CpuQuota": quota, "CpuPeriod": period])
        else { return false }
        cond.lock()
        defer { cond.unlock() }
        guard !stopping && !finished && (st.state == "running" || st.state == "restarting"), revision > limitsRevision else { return false }
        limitsRevision = revision
        limits = value
        controller?.configure(value)
        return tellLimits()
    }
}
