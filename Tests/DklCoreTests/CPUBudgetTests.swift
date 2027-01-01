import Testing

@testable import DklCore

@Test func unlimitedQuotaNeverThrottles() {
    var budget = CPUBudget(quota: 0, period: 1_000, now: 0, cpu: 0)
    let stop1 = budget.sample(now: 1_000_000, cpu: 5_000_000)
    #expect(!stop1)
    let stop2 = budget.sample(now: 3_000_000, cpu: 9_000_000)
    #expect(!stop2)
}

@Test func exactBudgetExhaustsThenResumesAfterOnePeriod() {
    var budget = CPUBudget(quota: 1_000, period: 2_000, now: 0, cpu: 0)  // 50% of a core
    let stop1 = budget.sample(now: 500_000, cpu: 500_000)
    #expect(!stop1)
    let stop2 = budget.sample(now: 1_000_000, cpu: 1_000_000)
    #expect(stop2)
    let stop3 = budget.sample(now: 2_000_000, cpu: 1_000_000)
    #expect(!stop3)
}

@Test func multicoreOvershootCarriesOverMultiplePeriods() {
    var budget = CPUBudget(quota: 1_000, period: 1_000, now: 0, cpu: 0)
    let stop1 = budget.sample(now: 250_000, cpu: 500_000)
    #expect(!stop1)
    let stop2 = budget.sample(now: 500_000, cpu: 2_500_000)
    #expect(stop2)
    let stop3 = budget.sample(now: 1_000_000, cpu: 2_500_000)
    #expect(stop3)
    let stop4 = budget.sample(now: 2_000_000, cpu: 2_500_000)
    #expect(!stop4)
}

@Test func idlePeriodsDoNotAccumulateCredit() {
    var budget = CPUBudget(quota: 25_000, period: 100_000, now: 0, cpu: 0)
    let stop1 = budget.sample(now: 900_000_000, cpu: 0)
    #expect(!stop1)
    let stop2 = budget.sample(now: 925_000_000, cpu: 25_000_000)
    #expect(stop2)
    let stop3 = budget.sample(now: 1_000_000_000, cpu: 25_000_000)
    #expect(!stop3)
}

// The next sample comes when what is left would be spent at the last rate (10 ms to 1 s), or at the
// period's end when stopped.
@Test func nextSampleFollowsTheRateAndThePeriod() {
    var budget = CPUBudget(quota: 500_000, period: 1_000_000, now: 0, cpu: 0)
    _ = budget.sample(now: 100_000_000, cpu: 0)
    #expect(budget.nextSample(now: 100_000_000) == 500_000_000)  // idle: a CPU's worth at most
    _ = budget.sample(now: 200_000_000, cpu: 200_000_000)  // two CPUs' worth: 300 ms left
    #expect(budget.nextSample(now: 200_000_000) == 150_000_000)
    _ = budget.sample(now: 300_000_000, cpu: 499_000_000)  // 1 ms left: the shortest wait
    #expect(budget.nextSample(now: 300_000_000) == 10_000_000)
    let stop = budget.sample(now: 310_000_000, cpu: 510_000_000)  // spent: stopped until the period ends
    #expect(stop && budget.nextSample(now: 310_000_000) == 690_000_000)
}

// An engine that holds its guest to the limits is never stopped by the monitor; one that does not, is.
@Test func theBackstopLeavesRoomAboveTheLimits() {
    let limits = ResourceLimits(memory: 0, quota: 25_000, period: 100_000)
    var budget = CPUBudget(backstop: limits, now: 0, cpu: 0)
    for k in 1...50 as ClosedRange<UInt64> {
        let stop = budget.sample(now: k * 100_000_000, cpu: k * 35_000_000)  // a third of a CPU, for a quarter
        #expect(!stop)
    }
    let stop = budget.sample(now: 5_900_000_000, cpu: 2_500_000_000)
    #expect(stop)
}
