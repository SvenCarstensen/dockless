// getpeername of a unix stream socket once its peer is closed: the name it had, as on Linux; a client's and an
// accepted end's, by a path (removed since) and an abstract name, a socketpair's; through a dup, in a child, by
// SCM_RIGHTS; after both ends' shutdown; ENOTCONN for a socket never connected
#define _GNU_SOURCE
#include <errno.h>
#include <stddef.h>
#include <stdio.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <unistd.h>

static int fails;
static struct sockaddr_un addr(const char *p, socklen_t *l) {  // ("@x": abstract)
  struct sockaddr_un u = {.sun_family = AF_UNIX};
  strcpy(u.sun_path, p);
  *l = (socklen_t)(offsetof(struct sockaddr_un, sun_path) + strlen(p) + (p[0] != '@'));
  if (p[0] == '@') u.sun_path[0] = 0;
  return u;
}
// p: the name wanted ("" none)
static void is(const char *what, int s, const char *p) {
  struct sockaddr_un g, w = {.sun_family = AF_UNIX};
  socklen_t gl = sizeof g, wl = 2;
  if (p[0]) w = addr(p, &wl);
  memset(&g, 0, sizeof g);
  if (getpeername(s, (void *)&g, &gl)) { printf("%s: %s\n", what, strerror(errno)); fails++; }
  else if (gl != wl || memcmp(&g, &w, wl)) { printf("%s: %u bytes, \"%s\"\n", what, gl, g.sun_path[0] ? g.sun_path : g.sun_path + 1); fails++; }
}
static void two(const char *type_name, int type, const char *lp, const char *cp) {
  char what[64];
  socklen_t ll, cl;
  struct sockaddr_un lu = addr(lp, &ll), cu;
  int l = socket(AF_UNIX, type, 0), c[2], a[2];
  if (lp[0] != '@') unlink(lp);
  if (bind(l, (void *)&lu, ll) || listen(l, 4)) { perror(lp); fails++; }
  for (int k = 0; k < 2; k++) {
    c[k] = socket(AF_UNIX, type, 0);
    if (!k && cp[0]) { cu = addr(cp, &cl); if (cp[0] != '@') unlink(cp); if (bind(c[k], (void *)&cu, cl)) { perror(cp); fails++; } }
    if (connect(c[k], (void *)&lu, ll)) { perror("connect"); fails++; }
    if (k && type == SOCK_STREAM) { close(c[k]); c[k] = -1; }  // (the second gone before its accept)
    a[k] = accept(l, NULL, NULL);
  }
  snprintf(what, sizeof what, "%s %s accepted, the second client closed", type_name, lp);
  close(c[1]);
  is(what, a[1], "");
  int d = dup(c[0]), e = socket(AF_UNIX, type, 0);
  if (connect(e, (void *)&lu, ll)) { perror("connect"); fails++; }
  int b = accept(l, NULL, NULL);
  close(a[0]); close(l);
  if (lp[0] != '@') unlink(lp);
  snprintf(what, sizeof what, "%s %s client", type_name, lp);
  is(what, c[0], lp);
  close(c[0]);
  is("its dup", d, lp);
  pid_t p = fork();
  if (!p) { is("in a child", d, lp); _exit(fails != 0); }
  int st;
  waitpid(p, &st, 0);
  fails += st != 0;
  socklen_t shortl = 4;
  char s4[8] = "zzzzzzz";
  if (getpeername(d, (void *)s4, &shortl) || shortl != ll || s4[4] != 'z') { printf("a short buffer: %u\n", shortl); fails++; }
  shutdown(e, SHUT_RDWR); shutdown(b, SHUT_RDWR);
  is("shut down", e, lp);
  close(d); close(e); close(b); close(a[1]);
  // the accepted end, its client closed after
  l = socket(AF_UNIX, type, 0);
  bind(l, (void *)&lu, ll); listen(l, 1);
  int f = socket(AF_UNIX, type, 0);
  if (cp[0]) { if (cp[0] != '@') unlink(cp); bind(f, (void *)&cu, cl); }
  if (connect(f, (void *)&lu, ll)) { perror("connect"); fails++; }
  b = accept(l, NULL, NULL);
  close(f);
  snprintf(what, sizeof what, "%s accepted, client %s", type_name, cp[0] ? cp : "unnamed");
  is(what, b, cp);
  close(b); close(l);
  if (lp[0] != '@') unlink(lp);
  if (cp[0] && cp[0] != '@') unlink(cp);
}
int main(void) {
  setvbuf(stdout, NULL, _IONBF, 0);
  two("stream", SOCK_STREAM, "/tmp/peername.l", "/tmp/peername.c");
  two("stream", SOCK_STREAM, "@peername.l", "");
  two("seqpacket", SOCK_SEQPACKET, "/tmp/peername.q", "@peername.c");
  int sv[2], via[2];
  socketpair(AF_UNIX, SOCK_STREAM, 0, sv);
  is("a pair's", sv[0], "");
  socketpair(AF_UNIX, SOCK_STREAM, 0, via);
  close(sv[1]);
  is("a pair's, closed", sv[0], "");
  char cb[CMSG_SPACE(sizeof(int))] = {0}, x = 'x';
  struct iovec io = {&x, 1};
  struct msghdr m = {.msg_iov = &io, .msg_iovlen = 1, .msg_control = cb, .msg_controllen = sizeof cb};
  struct cmsghdr *h = CMSG_FIRSTHDR(&m);
  h->cmsg_level = SOL_SOCKET; h->cmsg_type = SCM_RIGHTS; h->cmsg_len = CMSG_LEN(sizeof(int));
  memcpy(CMSG_DATA(h), sv, sizeof(int));
  sendmsg(via[0], &m, 0);
  close(sv[0]);
  int got = -1;
  if (recvmsg(via[1], &m, 0) == 1 && CMSG_FIRSTHDR(&m)) memcpy(&got, CMSG_DATA(CMSG_FIRSTHDR(&m)), sizeof got);
  is("received", got, "");
  int n = socket(AF_UNIX, SOCK_STREAM, 0);
  struct sockaddr_un g;
  socklen_t gl = sizeof g;
  if (!getpeername(n, (void *)&g, &gl) || errno != ENOTCONN) { printf("not connected: %s\n", strerror(errno)); fails++; }
  int un = socket(AF_UNIX, SOCK_STREAM, 0);
  gl = sizeof g;
  if (getsockname(un, (void *)&g, &gl) || gl != 2) { printf("unbound: %u bytes\n", gl); fails++; }
  printf(fails ? "peer names: %d failed\n" : "peer names ok\n", fails);
  return fails != 0;
}
