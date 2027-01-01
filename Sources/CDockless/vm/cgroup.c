// Values for the live files in sys/cgroup.c. The monitor supplies the limits, vm/cpu_quota.c the throttling counters.
// Usage covers the entire engine, including execs and health checks, as in DklCore/API/Stats.swift.
#include "vm.h"
#include <libproc.h>
#include <mach/mach_time.h>

#include <sys/mman.h>
#include <sys/stat.h>

dkl_resources *engine_resources;

// Replace the file at each start. Never truncate a file a previous engine could still have mapped.
static dkl_resources *resources_map(const char *path, int create) {
  if (create && unlink(path) && errno != ENOENT) return NULL;
  int fd = open(path, O_RDWR | O_CLOEXEC | O_NOFOLLOW | (create ? O_CREAT | O_EXCL : 0), 0600);
  if (fd < 0) return NULL;
  struct stat st;
  void *p = MAP_FAILED;
  if ((!create || !ftruncate(fd, sizeof(dkl_resources))) && !fstat(fd, &st)) {
    if (!S_ISREG(st.st_mode) || st.st_size != sizeof(dkl_resources)) errno = EINVAL;
    else p = mmap(NULL, sizeof(dkl_resources), PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
  }
  int e = errno;
  close(fd);
  errno = e;
  return p == MAP_FAILED ? NULL : p;
}
dkl_resources *dkl_resources_create(const char *path) { return resources_map(path, 1); }
void dkl_resources_close(dkl_resources *p) { if (p) munmap(p, sizeof *p); }
int resources_open(const char *path) {
  if (engine_resources) { errno = EINVAL; return -1; }
  engine_resources = resources_map(path, 0);
  return engine_resources ? 0 : -1;
}

#define RESOURCE(field) (engine_resources ? __atomic_load_n(&engine_resources->field, __ATOMIC_ACQUIRE) : 0)

static uint64_t usec(uint64_t ticks) {
  mach_timebase_info_data_t tb;
  mach_timebase_info(&tb);
  return ticks * tb.numer / tb.denom / 1000;
}

char *cgroup_text(enum cgroup_live file, size_t *len) {
  char *text = NULL;
  FILE *f = open_memstream(&text, len);
  if (!f) return NULL;
  struct rusage_info_v4 u = {0};
  if (file == CG_CPU_STAT || file == CG_MEM_CURRENT || file == CG_MEM_PEAK || file == CG_MEM_STAT)
    proc_pid_rusage(getpid(), RUSAGE_INFO_V4, (rusage_info_t *)&u);
  uint64_t tasks = 0;
  switch (file) {
    case CG_PROCS: case CG_THREADS: case CG_PIDS:
      for (int i = 0; i < MAXPROC; i++) {
        proc_t *p = procs[i];
        if (!p || p->reaped) continue;
        int n = p->ntasks + p->leader_gone;
        tasks += n ? (uint64_t)n : 1;  // (a zombie counts until it is waited for, and is in neither list)
        if (p->zombie) continue;
        if (file == CG_PROCS) fprintf(f, "%d\n", p->pid);
        for (vtask_t *t = p->tasks; t && file == CG_THREADS; t = t->next) if (!t->dead) fprintf(f, "%d\n", t->tid);
      }
      if (file == CG_PIDS) fprintf(f, "%llu\n", tasks);
      break;
    case CG_MEM_MAX: {
      uint64_t limit = RESOURCE(memory);
      if (limit) fprintf(f, "%llu\n", limit); else fputs("max\n", f);
      break;
    }
    case CG_CPU_MAX: {
      uint64_t quota = RESOURCE(quota), period = RESOURCE(period);
      if (quota) fprintf(f, "%llu ", quota); else fputs("max ", f);
      fprintf(f, "%llu\n", period ? period : 100000);
      break;
    }
    case CG_CPU_STAT: {
      uint64_t user = usec(u.ri_user_time), system = usec(u.ri_system_time);
      fprintf(f, "usage_usec %llu\nuser_usec %llu\nsystem_usec %llu\nnr_periods %llu\nnr_throttled %llu\nthrottled_usec %llu\nnr_bursts 0\nburst_usec 0\n",
              user + system, user, system, RESOURCE(periods), RESOURCE(throttled), RESOURCE(nanos) / 1000);
      break;
    }
    case CG_MEM_CURRENT: fprintf(f, "%llu\n", u.ri_phys_footprint); break;
    case CG_MEM_PEAK: fprintf(f, "%llu\n", u.ri_lifetime_max_phys_footprint); break;
    case CG_MEM_STAT: {
      // anon: guest memory in use, a file's mapped pages too, which are copies there. The files themselves are
      // in the Mac's cache and not in memory.current, so none of it is a cache that could be given back
      uint64_t used = ram_used();
      fprintf(f, "anon %llu\nfile 0\ninactive_file 0\nactive_file 0\n", used < u.ri_phys_footprint ? used : u.ri_phys_footprint);
      break;
    }
    case CG_FIXED: break;
  }
  if (fclose(f)) { free(text); return NULL; }
  return text;
}
