// More threads than the VM has vCPUs, waiting each its own way (a futex, epoll, poll, select, a read of a pipe and
// of an eventfd, an accept, sleeps) and keeping their vCPUs as they do. Each wait must go on over another thread
// taking its vCPU: no EINTR to be seen, no timeout early or late, no wake lost; and a signal still ends one.
#define _GNU_SOURCE
#include <errno.h>
#include <poll.h>
#include <pthread.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/epoll.h>
#include <sys/eventfd.h>
#include <sys/select.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <time.h>
#include <unistd.h>

enum { KINDS = 8, EACH = 12, WAITERS = KINDS * EACH, ROUNDS = 40, SPINNERS = 70 };
static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec * 1e-9; }
static int bad;
static void fail(const char *what, int kind, long r) {
  if (__atomic_add_fetch(&bad, 1, __ATOMIC_SEQ_CST) < 10) printf("%s: kind %d, %ld (%s)\n", what, kind, r, strerror(errno));
}
static struct waiter { pthread_t th; int kind, in, out, ep; pthread_mutex_t m; pthread_cond_t c; int turn; struct sockaddr_un at; } w[WAITERS];
static int done_fd;

// one wait, until the main thread wakes it: 0, or what the call said
static long wait_once(struct waiter *x) {
  char b;
  uint64_t v;
  struct epoll_event e;
  struct pollfd p = {x->in, POLLIN, 0};
  fd_set s;
  int c;
  switch (x->kind) {
    case 0:
      pthread_mutex_lock(&x->m);
      while (!x->turn) pthread_cond_wait(&x->c, &x->m);
      x->turn = 0;
      pthread_mutex_unlock(&x->m);
      return 0;
    case 1: if ((c = epoll_wait(x->ep, &e, 1, -1)) != 1) return c - 10; break;
    case 2: if ((c = epoll_wait(x->ep, &e, 1, 30000)) != 1) return c - 10; break;
    case 3: if ((c = poll(&p, 1, -1)) != 1) return c - 10; break;
    case 4: FD_ZERO(&s); FD_SET(x->in, &s); if ((c = select(x->in + 1, &s, 0, 0, &(struct timeval){30, 0})) != 1) return c - 10; break;
    case 5: return read(x->in, &v, 8) == 8 && v == 1 ? 0 : -1;
    case 6: if ((c = accept(x->in, 0, 0)) < 0) return -1; close(c); return 0;
  }
  return read(x->in, &b, 1) == 1 ? 0 : -1;
}
static void *waiter(void *a) {
  struct waiter *x = a;
  for (int k = 0; k < ROUNDS; k++) {
    long r = wait_once(x);
    if (r) fail("wait", x->kind, r);
    uint64_t one = 1;
    if (write(done_fd, &one, 8) != 8) fail("done", x->kind, 0);
  }
  return 0;
}
static void wake(struct waiter *x) {
  uint64_t one = 1;
  if (x->kind == 0) {
    pthread_mutex_lock(&x->m); x->turn = 1; pthread_cond_signal(&x->c); pthread_mutex_unlock(&x->m);
  } else if (x->kind == 6) {
    int c = socket(AF_UNIX, SOCK_STREAM, 0);
    if (connect(c, (void *)&x->at, sizeof x->at)) fail("connect", 6, 0);
    close(c);
  } else if (write(x->out, x->kind == 5 ? (void *)&one : "x", x->kind == 5 ? 8 : 1) < 1) fail("wake", x->kind, 0);
}
static int arrived, over;
static void *spinner(void *a) {  // (more than there are vCPUs, each running: every waiter's is asked for)
  __atomic_add_fetch(&arrived, 1, __ATOMIC_SEQ_CST);
  while (!__atomic_load_n(&over, __ATOMIC_SEQ_CST)) { for (volatile int i = 0; i < 20000; i++) {} usleep(200); }
  return a;
}
// timeouts, over threads coming and going
static void *timed(void *a) {
  long kind = (long)a;
  int ep = epoll_create1(0), so[2];
  if (socketpair(AF_UNIX, kind == 5 ? SOCK_SEQPACKET : SOCK_STREAM, 0, so) || setsockopt(so[0], SOL_SOCKET, SO_RCVTIMEO, &(struct timeval){0, 20000}, sizeof(struct timeval)))
    fail("socketpair", (int)kind, 0);
  for (int k = 0; k < 15; k++) {
    char b;
    double t = now();
    struct epoll_event e;
    long r = kind == 0 ? epoll_wait(ep, &e, 1, 20) : kind == 1 ? poll(0, 0, 20) : kind == 2 ? select(0, 0, 0, 0, &(struct timeval){0, 20000})
             : kind == 3 ? nanosleep(&(struct timespec){0, 20000000}, 0) : recv(so[0], &b, 1, 0) == -1 && errno == EAGAIN ? 0 : -1;
    double took = now() - t;
    if (r) fail("timed", (int)kind, r);
    if (took < 0.0199 || took > 1) fail("time (us)", (int)kind, (long)(took * 1e6));
  }
  close(ep);
  close(so[0]); close(so[1]);
  return 0;
}
// a select of no descriptor and no timeout, more of them than there are vCPUs: only a signal ends it
enum { FOREVER = 64 };
static int forever_left = FOREVER;
static void *forever(void *a) {
  long r = select(0, 0, 0, 0, 0);
  if (r != -1 || errno != EINTR) fail("forever", 0, r);
  __atomic_sub_fetch(&forever_left, 1, __ATOMIC_SEQ_CST);
  return a;
}
// writers of an eventfd that has room for one of them at a time, all looking for it at once
enum { WRITERS = 66, WRITES = 20 };
static int full_fd;
static void *writer(void *a) {
  uint64_t half = 1ull << 63;
  for (int k = 0; k < WRITES; k++) if (write(full_fd, &half, 8) != 8) fail("full", 0, 0);
  return a;
}
static int ended;
static void on_usr1(int s) { (void)s; }
static void *interrupted(void *a) {
  struct epoll_event e;
  int ep = epoll_create1(0);
  long r = epoll_wait(ep, &e, 1, 30000);
  if (r != -1 || errno != EINTR) fail("signal", 0, r);
  close(ep);
  __atomic_store_n(&ended, 1, __ATOMIC_SEQ_CST);
  return a;
}

int main(void) {
  done_fd = eventfd(0, 0);
  full_fd = eventfd(0, 0);
  struct sigaction sa = {.sa_handler = on_usr1};
  sigaction(SIGUSR1, &sa, 0);
  pthread_attr_t at;
  pthread_attr_init(&at);
  pthread_attr_setstacksize(&at, 256 << 10);
  for (int i = 0; i < WAITERS; i++) {
    struct waiter *x = &w[i];
    x->kind = i % KINDS;
    pthread_mutex_init(&x->m, 0);
    pthread_cond_init(&x->c, 0);
    int p[2];
    if (x->kind == 5) x->in = x->out = eventfd(0, 0);
    else if (x->kind == 6) {
      x->in = socket(AF_UNIX, SOCK_STREAM, 0);
      x->at.sun_family = AF_UNIX;
      snprintf(x->at.sun_path, sizeof x->at.sun_path, "/tmp/keepvcpu.%d", i);
      unlink(x->at.sun_path);
      if (bind(x->in, (void *)&x->at, sizeof x->at) || listen(x->in, 8)) fail("listen", 6, 0);
    } else if (pipe(p)) fail("pipe", x->kind, 0);
    else {
      x->in = p[0]; x->out = p[1];
      x->ep = epoll_create1(0);
      struct epoll_event e = {.events = EPOLLIN};
      epoll_ctl(x->ep, EPOLL_CTL_ADD, x->in, &e);
    }
    pthread_create(&x->th, &at, waiter, x);
  }
  pthread_t sp[SPINNERS], ti[12], in, fo[FOREVER], wr[WRITERS];
  for (int i = 0; i < FOREVER; i++) pthread_create(&fo[i], &at, forever, 0);
  for (int i = 0; i < SPINNERS; i++) pthread_create(&sp[i], &at, spinner, 0);
  for (long i = 0; i < 12; i++) pthread_create(&ti[i], &at, timed, (void *)(i % 6));
  // every waiter woken at once, waited for, again
  for (int k = 0; k < ROUNDS; k++) {
    for (int i = 0; i < WAITERS; i++) wake(&w[i]);
    for (uint64_t n = 0, v; n < WAITERS; n += v) if (read(done_fd, &v, 8) != 8) { fail("count", 0, 0); v = 0; }
    if (k % 4 == 0) usleep(3000);
  }
  for (int i = 0; i < WAITERS; i++) pthread_join(w[i].th, 0);
  printf("waits done\n");
  for (int i = 0; i < WRITERS; i++) pthread_create(&wr[i], &at, writer, 0);
  for (int k = 0; k < WRITERS * WRITES; k++) {
    uint64_t v;
    if (read(full_fd, &v, 8) != 8 || v != 1ull << 63) fail("full read", 0, (long)v);
  }
  for (int i = 0; i < WRITERS; i++) pthread_join(wr[i], 0);
  printf("writes done\n");
  for (int k = 0; k < 20; k++) {
    ended = 0;
    pthread_create(&in, &at, interrupted, 0);
    do {  // (one that came before the wait began ends nothing)
      usleep(3000);
      pthread_kill(in, SIGUSR1);
    } while (!__atomic_load_n(&ended, __ATOMIC_SEQ_CST));
    pthread_join(in, 0);
  }
  while (__atomic_load_n(&forever_left, __ATOMIC_SEQ_CST)) {
    for (int i = 0; i < FOREVER; i++) pthread_kill(fo[i], SIGUSR1);
    usleep(3000);
  }
  for (int i = 0; i < FOREVER; i++) pthread_join(fo[i], 0);
  printf("signals done\n");
  for (int i = 0; i < 12; i++) pthread_join(ti[i], 0);
  __atomic_store_n(&over, 1, __ATOMIC_SEQ_CST);
  for (int i = 0; i < SPINNERS; i++) pthread_join(sp[i], 0);
  for (int i = 0; i < WAITERS; i++) if (w[i].kind == 6) unlink(w[i].at.sun_path);
  printf("%s\n", bad ? "failed" : "ok");
  return bad != 0;
}
