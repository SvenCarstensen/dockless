// A thread pool's round trips, as libuv makes them: the main thread hands a piece of work to one of four
// threads over a condition variable, the thread does it and writes an eventfd the main thread waits for in
// epoll. One piece at a time (what a program awaiting each file does), then four in flight.
// poolbench [other threads] [directory]: the others mostly wait, on condition variables of their own; every
// eighth wakes each millisecond and runs for some 20 us, as an editor's or a runtime's do.
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/epoll.h>
#include <sys/eventfd.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

enum { NOTHING, STAT, READ, CREATE, UNLINK, NFILES = 300 };
static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec * 1e-9; }
static pthread_mutex_t mu = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t cv = PTHREAD_COND_INITIALIZER;
static int queue[64], head, tail, op, efd, ep, done_n;
static char dir[256];

static void work(int k) {
  char p[320], buf[4096];
  struct stat st;
  snprintf(p, sizeof p, "%s/d%d/file-%d.json", dir, k % 10, k % NFILES);
  int fd;
  switch (op) {
    case STAT: if (stat(p, &st)) perror(p); break;
    case READ:
      if ((fd = open(p, O_RDONLY | O_CLOEXEC)) < 0) { perror(p); break; }
      if (fstat(fd, &st) || read(fd, buf, sizeof buf) < 0) perror(p);
      close(fd);
      break;
    case CREATE:
      if ((fd = open(p, O_CREAT | O_EXCL | O_WRONLY | O_CLOEXEC, 0644)) < 0) { perror(p); break; }
      memset(buf, 'x', 1000);
      if (write(fd, buf, 1000) != 1000) perror(p);
      close(fd);
      break;
    case UNLINK: if (unlink(p)) perror(p); break;
  }
}
static void *worker(void *x) {
  for (;;) {
    pthread_mutex_lock(&mu);
    while (head == tail) pthread_cond_wait(&cv, &mu);
    int k = queue[head++ % 64];
    pthread_mutex_unlock(&mu);
    work(k);
    __atomic_add_fetch(&done_n, 1, __ATOMIC_SEQ_CST);
    uint64_t one = 1;
    if (write(efd, &one, 8) != 8) perror("eventfd");
  }
  return x;
}
static void *other(void *x) {
  long k = (long)x;
  pthread_mutex_t m = PTHREAD_MUTEX_INITIALIZER;
  pthread_cond_t c = PTHREAD_COND_INITIALIZER;
  pthread_mutex_lock(&m);
  for (;;) {
    struct timespec t;
    clock_gettime(CLOCK_REALTIME, &t);
    if (k % 8) t.tv_sec += 1000;
    else if ((t.tv_nsec += 1000000) >= 1000000000) { t.tv_sec++; t.tv_nsec -= 1000000000; }
    pthread_cond_timedwait(&c, &m, &t);
    for (double end = now() + 20e-6; now() < end;) {}
  }
  return 0;
}
static void run(const char *name, int what, int n, int flight) {
  op = what;
  __atomic_store_n(&done_n, 0, __ATOMIC_SEQ_CST);
  int sent = 0, done = 0;
  double t = now();
  while (done < n) {
    while (sent < n && sent - done < flight) {
      pthread_mutex_lock(&mu);
      queue[tail++ % 64] = sent++;
      pthread_cond_signal(&cv);
      pthread_mutex_unlock(&mu);
    }
    struct epoll_event e;
    uint64_t v;
    if (epoll_wait(ep, &e, 1, -1) < 0 && errno != EINTR) perror("epoll_wait");
    if (read(efd, &v, 8) < 0 && errno != EAGAIN) perror("eventfd");
    done = __atomic_load_n(&done_n, __ATOMIC_SEQ_CST);
  }
  printf("%-8s in flight %d  %7.1f us each\n", name, flight, (now() - t) / n * 1e6);
  fflush(stdout);
}
int main(int argc, char **argv) {
  int others = argc > 1 ? atoi(argv[1]) : 0;
  snprintf(dir, sizeof dir, "%s/poolbench", argc > 2 ? argv[2] : "/tmp");
  mkdir(dir, 0755);
  for (int k = 0; k < 10; k++) { char p[300]; snprintf(p, sizeof p, "%s/d%d", dir, k); mkdir(p, 0755); }
  efd = eventfd(0, EFD_CLOEXEC | EFD_NONBLOCK);
  ep = epoll_create1(EPOLL_CLOEXEC);
  struct epoll_event e = {.events = EPOLLIN};
  epoll_ctl(ep, EPOLL_CTL_ADD, efd, &e);
  pthread_attr_t a;
  pthread_attr_init(&a);
  pthread_attr_setstacksize(&a, 128 << 10);
  pthread_t th;
  for (long k = 0; k < others; k++) if (pthread_create(&th, &a, other, (void *)k)) { perror("thread"); return 1; }
  for (int k = 0; k < 4; k++) pthread_create(&th, &a, worker, 0);
  usleep(300000);
  for (int f = 1; f <= 4; f += 3) {
    run("handoff", NOTHING, 8000, f);
    run("create", CREATE, NFILES, f);
    run("stat", STAT, 3000, f);
    run("read", READ, 3000, f);
    run("unlink", UNLINK, NFILES, f);
  }
  return 0;
}
