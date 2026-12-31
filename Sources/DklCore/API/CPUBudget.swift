// CPU time is the sum over all engine threads. Unused time expires at a boundary,
// but an overshoot (many threads between samples) is charged to subsequent periods.
struct CPUBudget {
    private let quota: UInt64
    private let period: UInt64
    private var start: UInt64
    private var lastTime: UInt64
    private var lastCPU: UInt64
    private var spent: UInt64 = 0
    private var stopped = false
    private(set) var periods: UInt64 = 0
    private(set) var throttledPeriods: UInt64 = 0
    private(set) var throttledNanos: UInt64 = 0

    // Docker specifies microseconds. The monitor samples both clocks in nanoseconds.
    init(quota: UInt64, period: UInt64, now: UInt64, cpu: UInt64) {
        self.quota = quota * 1000
        self.period = period * 1000
        start = now
        lastTime = now
        lastCPU = cpu
    }

    mutating func sample(now: UInt64, cpu: UInt64) -> Bool {
        guard quota > 0 else { return false }
        if stopped { throttledNanos += now - lastTime }
        lastTime = now
        if cpu > lastCPU { spent += cpu - lastCPU }
        lastCPU = max(cpu, lastCPU)
        let crossed = (now - start) / period
        if crossed > 0 {
            periods += crossed
            if stopped { throttledPeriods += crossed }
            // Only multiply when the result fits in the outstanding CPU time.
            spent = crossed > spent / quota ? 0 : spent - crossed * quota
            start += crossed * period
        }
        stopped = spent >= quota
        return stopped
    }
}
