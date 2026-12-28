// opens of one path while others make, remove and replace it: with O_CREAT each opens the file there or makes
// one, with O_EXCL too one alone makes it, without O_CREAT it is there or ENOENT, and a file replaced by a
// rename is always there. "creatrace DIR" with threads; "creatrace DIR ME OTHER"
// in each of two containers with DIR in common
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>
#define N 4
static pthread_barrier_t bar;
static volatile int stop;
static int fails, won, excl;
static void bad(const char *what, int e) { if (__atomic_add_fetch(&fails, 1, __ATOMIC_RELAXED) <= 10) fprintf(stderr, "%s: %s\n", what, strerror(e)); }

// all at once: the same new file, or with O_EXCL one winner
static void *together(void *a) {
  for (int k = 0; k < 300; k++) {
    pthread_barrier_wait(&bar);
    int f = open("f", O_RDWR | O_CREAT | O_APPEND | (excl ? O_EXCL : 0), 0644);
    if (f >= 0) { __atomic_add_fetch(&won, 1, __ATOMIC_RELAXED); if (write(f, "x", 1) != 1) bad("write", errno); }
    else if (!excl || errno != EEXIST) bad(excl ? "O_EXCL" : "O_CREAT", errno);
    pthread_barrier_wait(&bar);
    if (!a) {
      struct stat st;
      if (stat("f", &st) || st.st_size != (excl ? 1 : N) || won != (excl ? 1 : N)) bad(excl ? "not one winner" : "not one file", 0);
      won = 0;
      if (unlink("f")) bad("unlink", errno);
    }
    pthread_barrier_wait(&bar);
    if (f >= 0) close(f);
  }
  return 0;
}
static void run(void *(*a)(void *), void *(*b)(void *), void *(*c)(void *), int secs) {
  pthread_t t[3];
  stop = 0;
  pthread_create(t, 0, a, 0); pthread_create(t + 1, 0, b, 0); pthread_create(t + 2, 0, c, 0);
  sleep(secs);
  stop = 1;
  for (int k = 0; k < 3; k++) pthread_join(t[k], 0);
}
static void *make(void *a) { while (!stop) { int f = open("f", O_RDWR | O_CREAT, 0644); if (f < 0) bad("O_CREAT, removed", errno); else close(f); } return 0; }
static void *look(void *a) { while (!stop) { int f = open("f", O_RDWR); if (f < 0 && errno != ENOENT) bad("no O_CREAT", errno); if (f >= 0) close(f); } return 0; }
static void *rm(void *a) { while (!stop) if (unlink("f") && errno != ENOENT) bad("unlink", errno); return 0; }
static void *there(void *a) { while (!stop) { int f = open("r", O_RDONLY); if (f < 0) bad("replaced", errno); else close(f); } return 0; }
static void *replace(void *a) {
  while (!stop) { int f = open("r.new", O_WRONLY | O_CREAT | O_EXCL, 0644); if (f < 0) bad("r.new", errno); else close(f); if (rename("r.new", "r")) bad("rename", errno); }
  return 0;
}
// each file made alone with O_EXCL, and removed by another as soon as it has its name: made once, whatever the open
// was doing still, and good to use
static int removed;
static void *rm_each(void *a) { while (!stop) if (!unlink("e")) __atomic_add_fetch(&removed, 1, __ATOMIC_SEQ_CST); return 0; }
static void once(void) {
  pthread_t t;
  stop = 0;
  pthread_create(&t, 0, rm_each, 0);
  for (int k = 1; k <= 2000; k++) {
    char b = 0;
    int f = open("e", O_RDWR | O_CREAT | O_EXCL, 0644);
    if (f < 0) { bad("O_EXCL, removed", errno); break; }
    if (write(f, "x", 1) != 1 || pread(f, &b, 1, 0) != 1 || b != 'x') bad("its contents", errno);
    close(f);
    while (__atomic_load_n(&removed, __ATOMIC_SEQ_CST) < k) usleep(10);
  }
  usleep(1000);
  stop = 1;
  pthread_join(t, 0);
  if (removed != 2000 || !access("e", F_OK)) bad("made more than once", 0);
}
static int meet(const char *me, const char *other) {
  close(open(me, O_WRONLY | O_CREAT, 0644));
  for (int k = 0; k < 60000 && access(other, F_OK); k++) usleep(1000);
  return access(other, F_OK);
}
int main(int c, char **v) {
  if (c < 2 || chdir(v[1])) return 2;
  if (c == 4) {
    if (meet(v[2], v[3])) return 3;
    for (int k = 0; k < 5000; k++) {
      int f = open("f", O_RDWR | O_CREAT, 0644);
      if (f < 0) bad("O_CREAT, two containers", errno); else close(f);
      if (k % 2 && unlink("f") && errno != ENOENT) bad("unlink", errno);
    }
  } else {
    pthread_barrier_init(&bar, 0, N);
    for (excl = 0; excl < 2; excl++) {
      pthread_t t[N];
      for (long k = 0; k < N; k++) pthread_create(t + k, 0, together, (void *)k);
      for (int k = 0; k < N; k++) pthread_join(t[k], 0);
    }
    once();
    run(make, make, rm, 1);
    run(make, look, rm, 1);
    close(open("r", O_WRONLY | O_CREAT, 0644));
    run(there, there, replace, 1);
    unlink("r");
  }
  unlink("f");
  printf(fails ? "%d failed\n" : "creat race ok\n", fails);
  return fails != 0;
}
