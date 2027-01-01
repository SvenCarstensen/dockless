import Testing

@testable import DklCore

@Test func unlimitedQuotaNeverThrottles() {
    var budget = CPUBudget(quota: 0, period: 1_000, now: 0, cpu: 0)
    let stop1 = budget.sample(now: 1_000_000, cpu: 5_000_000)
    #expect(!stop1)
    let stop2 = budget.sample(now: 3_000_000, cpu: 9_000_000)
    #expect(!stop2)
    #expect(budget.throttledPeriods == 0 && budget.throttledNanos == 0)
}

@Test func exactBudgetExhaustsThenResumesAfterOnePeriod() {
    var budget = CPUBudget(quota: 1_000, period: 2_000, now: 0, cpu: 0)  // 50% of a core
    let stop1 = budget.sample(now: 500_000, cpu: 500_000)
    #expect(!stop1)
    let stop2 = budget.sample(now: 1_000_000, cpu: 1_000_000)
    #expect(stop2)
    let stop3 = budget.sample(now: 2_000_000, cpu: 1_000_000)
    #expect(!stop3)
    #expect(budget.throttledPeriods == 1)
    #expect(budget.throttledNanos == 1_000_000)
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
    #expect(budget.throttledPeriods == 2)
    #expect(budget.throttledNanos == 1_500_000)
}

@Test func idlePeriodsDoNotAccumulateCredit() {
    var budget = CPUBudget(quota: 25_000, period: 100_000, now: 0, cpu: 0)
    let stop1 = budget.sample(now: 900_000_000, cpu: 0)
    #expect(!stop1)
    let stop2 = budget.sample(now: 925_000_000, cpu: 25_000_000)
    #expect(stop2)
    let stop3 = budget.sample(now: 1_000_000_000, cpu: 25_000_000)
    #expect(!stop3)
    #expect(budget.periods == 10 && budget.throttledPeriods == 1)
}

// The next sample comes when what is left would be spent at the last rate (1 to 10 ms), or at the
// period's end when stopped: an idle engine is looked at every 10 ms, a busy one more often.
@Test func nextSampleFollowsTheRateAndThePeriod() {
    var budget = CPUBudget(quota: 25_000, period: 100_000, now: 0, cpu: 0)  // a quarter of a core
    _ = budget.sample(now: 10_000_000, cpu: 0)
    #expect(budget.nextSample(now: 10_000_000) == 10_000_000)  // idle: the longest wait
    _ = budget.sample(now: 20_000_000, cpu: 20_000_000)  // two CPUs' worth: 5 ms left, spent in 2.5 ms
    #expect(budget.nextSample(now: 20_000_000) == 2_500_000)
    _ = budget.sample(now: 21_000_000, cpu: 24_900_000)  // 0.1 ms left: the shortest wait
    #expect(budget.nextSample(now: 21_000_000) == 1_000_000)
    _ = budget.sample(now: 22_000_000, cpu: 26_000_000)  // spent: stopped until the period ends
    #expect(budget.nextSample(now: 22_000_000) == 78_000_000)
}
