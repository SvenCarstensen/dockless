// eventfd as Linux has it: the counter's limit (EAGAIN), short and all-ones writes (EINVAL), writable while
// the counter has room, its flags through F_GETFL and F_SETFL, an edge for each write to an EPOLLET waiter whether or
// not the counter was read, and a blocking write past the limit waiting for a read
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <sys/epoll.h>
#include <sys/eventfd.h>
#include <sys/select.h>
#include <unistd.h>

static const char *e(long r) {
  if (r >= 0) return "ok";
  return errno == EAGAIN ? "EAGAIN" : errno == EINVAL ? "EINVAL" : "?";
}
static int writable(int fd) {
  fd_set w;
  FD_ZERO(&w);
  FD_SET(fd, &w);
  struct timeval tv = {0, 0};
  select(fd + 1, NULL, &w, NULL, &tv);
  struct pollfd p = {fd, POLLOUT, 0};
  return FD_ISSET(fd, &w) * 10 + (poll(&p, 1, 0) == 1 && (p.revents & POLLOUT));
}

static int full_fd, was_read;
static void *late_reader(void *x) {
  uint64_t v;
  usleep(50000);
  __atomic_store_n(&was_read, 1, __ATOMIC_SEQ_CST);
  read(full_fd, &v, 8);
  return x;
}

int main(void) {
  int fd = eventfd(0, EFD_NONBLOCK);
  uint64_t v = 10, max = UINT64_MAX - 1, all = UINT64_MAX;
  uint32_t small = 1;
  write(fd, &v, 8);
  int w1 = writable(fd);
  read(fd, &v, 8);
  write(fd, &max, 8);
  printf("writable %d full %d over %s short %s ones %s\n", w1, writable(fd), e(write(fd, &v, 8)), e(write(fd, &small, 4)), e(write(fd, &all, 8)));
  int b = eventfd(1, 0);
  int f0 = fcntl(b, F_GETFL) & (O_NONBLOCK | O_ACCMODE);
  fcntl(b, F_SETFL, O_NONBLOCK);
  read(b, &v, 8);
  printf("flags %o %o %o read %s\n", f0, fcntl(fd, F_GETFL) & (O_NONBLOCK | O_ACCMODE), fcntl(b, F_GETFL) & (O_NONBLOCK | O_ACCMODE),
         e(read(b, &v, 8)));
  int t = eventfd(0, EFD_NONBLOCK), ep = epoll_create1(0), edges = 0;
  struct epoll_event ev = {.events = EPOLLIN | EPOLLET};
  epoll_ctl(ep, EPOLL_CTL_ADD, t, &ev);
  for (int k = 0; k < 3; k++) { v = 1; write(t, &v, 8); edges += epoll_wait(ep, &ev, 1, 1000); }
  int none = epoll_wait(ep, &ev, 1, 20);
  full_fd = eventfd(0, 0);
  v = max;
  write(full_fd, &v, 8);
  pthread_t th;
  pthread_create(&th, 0, late_reader, 0);
  long n = write(full_fd, &max, 8);
  int after = __atomic_load_n(&was_read, __ATOMIC_SEQ_CST);
  pthread_join(th, 0);
  read(full_fd, &v, 8);
  printf("edges %d none %d blocked write %ld after %d left %llu\n", edges, none, n, after, (unsigned long long)v);
  return 0;
}
