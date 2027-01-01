// --cpus: the guest's threads held to the quota of the page the monitor shares (--resources), as Linux's bandwidth
// control holds a cgroup's. What is counted is the engine's whole CPU time; what waits once a period's quota is
// spent are the guest's threads alone, each where it would go back in (cpu_gate): the engine's own go on, so that
// connections are carried and calls that wait are answered meanwhile. A call under way runs to its end, charged to
// the periods after like anything over the quota.
//
// One thread, the governor, looks at the time used: next when what is left could be spent at the earliest, by every
// vCPU there is, or when there are more of them. While no guest thread runs it sleeps, until one goes in (QUIET).
#include "vm.h"
#include <libproc.h>
#include <limits.h>
#include <mach/mach_time.h>

int cpu_gate_state;  // (__atomic) GATE_*
int cpu_gate_vcpus = INT_MAX;  // (__atomic) as many vCPUs as the governor's nap was reckoned with; more wake it
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t opened = PTHREAD_COND_INITIALIZER, wake = PTHREAD_COND_INITIALIZER;
static int started, changed;  // (lock) the governor there; limits new to it
enum { SHORTEST = 500000, AGAIN = 1000000 };  // ns: between two looks; to those still in guest code after a kick

static uint64_t cpu_ns(void) {
  struct rusage_info_v4 u = {0};
  proc_pid_rusage(getpid(), RUSAGE_INFO_V4, (rusage_info_t *)&u);
  static mach_timebase_info_data_t tb;
  if (!tb.denom) mach_timebase_info(&tb);
  return (uint64_t)((__uint128_t)(u.ri_user_time + u.ri_system_time) * tb.numer / tb.denom);
}
static uint64_t now_ns(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW); }
static uint64_t load(const uint64_t *p) { return __atomic_load_n(p, __ATOMIC_ACQUIRE); }
static void count(uint64_t *p, uint64_t n) { __atomic_add_fetch(p, n, __ATOMIC_RELAXED); }
static void gate(int s) { __atomic_store_n(&cpu_gate_state, s, __ATOMIC_SEQ_CST); }
// (lock held) until woken (ns 0) or at most ns
static void nap(uint64_t ns) {
  if (!ns) { pthread_cond_wait(&wake, &lock); return; }
  struct timespec ts = {(time_t)(ns / 1000000000), (long)(ns % 1000000000)};
  pthread_cond_timedwait_relative_np(&wake, &lock, &ts);
}

static void *governor(void *arg) {
  (void)arg;
  pthread_setname_np("dockless-cpu");
  // (above the guest's threads: with more of them spinning than there are CPUs, it would come late to stop them)
  struct sched_param top = {.sched_priority = sched_get_priority_max(SCHED_RR)};
  pthread_setschedparam(pthread_self(), SCHED_RR, &top);
  dkl_resources *page = engine_resources;
  uint64_t quota = 0, period = 0, start = 0, last = 0, seen = 0, spent = 0;
  pthread_mutex_lock(&lock);
  for (;;) {
    uint64_t now = now_ns(), cpu = cpu_ns();
    int shut = __atomic_load_n(&cpu_gate_state, __ATOMIC_RELAXED) == GATE_SHUT;
    if (changed) {
      changed = 0;
      uint64_t q = load(&page->quota) * 1000, p = load(&page->period) * 1000;
      if (q != quota || p != period) { quota = q; period = p; start = now; spent = 0; seen = cpu; }
    }
    if (shut) count(&page->nanos, now - last);
    last = now;
    if (!quota || !period) {
      gate(GATE_OPEN);
      if (shut) pthread_cond_broadcast(&opened);
      while (!changed) nap(0);
      continue;
    }
    if (cpu > seen) { spent += cpu - seen; seen = cpu; }
    uint64_t past = (now - start) / period;
    if (past) {
      count(&page->periods, past);
      if (shut) count(&page->throttled, past);
      spent = past > spent / quota ? 0 : spent - past * quota;  // (what was left is not kept, what was over is owed)
      start += past * period;
    }
    if (spent >= quota) {
      uint64_t left = start + period - now;
      if (!shut) gate(GATE_SHUT);
      // (and again while one is in there: a kick it took for something else, or an unfinished flush let it back in)
      int inside = __atomic_load_n(&vcpus_in_guest, __ATOMIC_SEQ_CST);
      if (inside) vcpu_kick_all();
      nap(inside && left > AGAIN ? AGAIN : left);
      continue;
    }
    if (shut) {
      gate(GATE_OPEN);
      pthread_cond_broadcast(&opened);
    } else {
      // a thread counts itself in and then reads the state, here the other way round: one of the two sees the other
      gate(GATE_QUIET);
      if (!__atomic_load_n(&vcpus_in_guest, __ATOMIC_SEQ_CST)) {
        while (__atomic_load_n(&cpu_gate_state, __ATOMIC_SEQ_CST) == GATE_QUIET && !changed) nap(0);
        gate(GATE_OPEN);
        continue;  // (the periods gone by meanwhile first, then what is left of this one)
      }
      gate(GATE_OPEN);
    }
    static long ncpu;
    if (!ncpu) ncpu = sysconf(_SC_NPROCESSORS_ONLN);
    // (told first, then counted: one made in between is seen here, one made after sees it was not reckoned with)
    int n = vcpus_held(), most;
    do {
      most = n;
      __atomic_store_n(&cpu_gate_vcpus, most < ncpu ? most : INT_MAX, __ATOMIC_SEQ_CST);
      n = vcpus_held();
    } while (n > most);
    if (most > ncpu) most = (int)ncpu;
    uint64_t wait = (quota - spent) / (uint64_t)(most > 0 ? most : 1);
    uint64_t end = start + period - now;  // (the periods counted as they end, short ones a few at a time)
    if (end < 10000000) end = 10000000;
    if (wait > end) wait = end;
    nap(wait > SHORTEST ? wait : SHORTEST);
    __atomic_store_n(&cpu_gate_vcpus, INT_MAX, __ATOMIC_SEQ_CST);
  }
  return NULL;
}

void cpu_gate_wait(vtask_t *t, int signals) {
  pthread_mutex_lock(&lock);
  while (!t->dead && !(signals && deliverable(t)) && __atomic_load_n(&cpu_gate_state, __ATOMIC_SEQ_CST) == GATE_SHUT) pthread_cond_wait(&opened, &lock);
  pthread_mutex_unlock(&lock);
}
void cpu_gate_entered(void) {
  pthread_mutex_lock(&lock);
  int s = __atomic_load_n(&cpu_gate_state, __ATOMIC_SEQ_CST);
  if (s == GATE_QUIET) gate(GATE_OPEN);
  if (s != GATE_OPEN) pthread_cond_signal(&wake);
  pthread_mutex_unlock(&lock);
}
void cpu_gate_more(void) {
  pthread_mutex_lock(&lock);
  pthread_cond_signal(&wake);
  pthread_mutex_unlock(&lock);
}
void cpu_gate_look(void) {
  if (__atomic_load_n(&cpu_gate_state, __ATOMIC_SEQ_CST) != GATE_SHUT) return;
  pthread_mutex_lock(&lock);
  pthread_cond_broadcast(&opened);
  pthread_mutex_unlock(&lock);
}
void cpu_quota_changed(void) {
  if (!engine_resources) return;
  pthread_mutex_lock(&lock);
  changed = 1;
  pthread_t th;
  if (started) pthread_cond_signal(&wake);
  else if (load(&engine_resources->quota)) {
    if (!pthread_create(&th, NULL, governor, NULL)) { started = 1; pthread_detach(th); }
    else dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 100000000), dispatch_get_global_queue(QOS_CLASS_DEFAULT, 0), ^{ cpu_quota_changed(); });  // (no thread to be had now)
  }
  pthread_mutex_unlock(&lock);
}
