// The monitor's own look at an engine's CPU time, against an engine that does not hold its guest to the quota
// (CDockless's vm/cpu_quota.c does that, period by period). CPU time is the sum over all engine threads. Unused
// time expires at a boundary, but an overshoot is charged to subsequent periods.
struct CPUBudget {
    private let quota: UInt64
    private let period: UInt64
    private var start: UInt64
    private var lastTime: UInt64
    private var lastCPU: UInt64
    private var spent: UInt64 = 0
    private var stopped = false
    private var cores: UInt64 = 1  // how many CPUs' worth the engine used since the last sample (at least 1)

    // in microseconds, as Docker's; the two clocks in nanoseconds
    init(quota: UInt64, period: UInt64, now: UInt64, cpu: UInt64) {
        self.quota = quota * 1000
        self.period = period * 1000
        start = now
        lastTime = now
        lastCPU = cpu
    }

    // Half more than the limits give, over a second, and a fifth of a CPU for the engine's start and its own threads,
    // which do not wait: nothing an engine at work comes to
    init(backstop limits: ResourceLimits, now: UInt64, cpu: UInt64) {
        let quota = Double(limits.quota) / Double(limits.period) * 1_500_000 + 200_000
        self.init(quota: UInt64(min(quota, 1e12)), period: 1_000_000, now: now, cpu: cpu)
    }

    mutating func sample(now: UInt64, cpu: UInt64) -> Bool {
        guard quota > 0 else { return false }
        if now > lastTime { cores = max(1, ((cpu > lastCPU ? cpu - lastCPU : 0) + now - lastTime - 1) / (now - lastTime)) }
        lastTime = now
        if cpu > lastCPU { spent += cpu - lastCPU }
        lastCPU = max(cpu, lastCPU)
        let crossed = (now - start) / period
        if crossed > 0 {
            // Only multiply when the result fits in the outstanding CPU time.
            spent = crossed > spent / quota ? 0 : spent - crossed * quota
            start += crossed * period
        }
        stopped = spent >= quota
        return stopped
    }

    // When to sample next (ns from now): when what is left of the quota would be spent at the rate of the
    // last interval, or at the period's end when stopped; between 10 ms and 1 s.
    func nextSample(now: UInt64) -> UInt64 {
        let wait = stopped ? (start + period > now ? start + period - now : 0) : (quota > spent ? quota - spent : 0) / cores
        return min(max(wait, 10_000_000), 1_000_000_000)
    }
}
