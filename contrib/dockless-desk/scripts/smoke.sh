#!/bin/sh
# Dockless smoke tests: create own uniquely named resources and clean up only those.
set -eu
DOCKER=$(command -v docker)
unset DOCKER_HOST DOCKER_CONTEXT DOCKER_TLS_VERIFY DOCKER_CERT_PATH DOCKER_CONFIG
socket="$HOME/.docker/run/dockless.sock"
if [ ! -S "$socket" ]; then
    socket="${DOCKLESS_HOME:-$HOME/.dockless}/docker.sock"
fi
[ -S "$socket" ] || { echo "Dockless socket missing" >&2; exit 1; }
HOST="unix://$socket"
D() { "$DOCKER" --host "$HOST" "$@"; }
fail() { echo "FEHLER: $*" >&2; exit 1; }
U=$(uuidgen); C="dl-smoke-$U"; NET="dl-smoke-$U"; VOL="dl-smoke-$U"
C_OK=0; N_OK=0; V_OK=0
cleanup() {
  T=$?
  [ "$C_OK" = 1 ] && D rm -f "$C" >/dev/null 2>&1 || true
  [ "$N_OK" = 1 ] && D network rm "$NET" >/dev/null 2>&1 || true
  [ "$V_OK" = 1 ] && D volume rm "$VOL" >/dev/null 2>&1 || true
  exit "$T"
}
trap cleanup EXIT
[ "$(D info --format '{{.Driver}}')" = dockless ] || fail "Erwartet Driver 'dockless'"
D image inspect alpine:3.22 >/dev/null 2>&1 || D pull alpine:3.22 >/dev/null
D network create "$NET" >/dev/null; N_OK=1
D volume create "$VOL" >/dev/null; V_OK=1
D create --name "$C" --cpus=0.5 --memory=128m --network "$NET" -v "$VOL:/data" alpine:3.22 sleep 120 >/dev/null
C_OK=1
D start "$C" >/dev/null
[ "$(D inspect -f '{{.HostConfig.NanoCpus}}' "$C")" = 500000000 ] || fail "CPU-Limit falsch"
[ "$(D inspect -f '{{.HostConfig.Memory}}' "$C")" = 134217728 ] || fail "Speicherlimit falsch"
D stats --no-stream "$C" >/dev/null
D update --cpus=1 --memory=192m "$C" >/dev/null
[ "$(D inspect -f '{{.HostConfig.NanoCpus}}' "$C")" = 1000000000 ] || fail "CPU-Update falsch"
[ "$(D inspect -f '{{.HostConfig.Memory}}' "$C")" = 201326592 ] || fail "Speicher-Update falsch"
[ "$(D exec "$C" cat /sys/fs/cgroup/memory.max)" = 201326592 ] || fail "cgroup memory.max falsch"
[ "$(D exec "$C" cat /sys/fs/cgroup/cpu.max)" = "100000 100000" ] || fail "cgroup cpu.max falsch"
D exec "$C" sh -c 'echo dockless-smoke' >/dev/null
D logs "$C" >/dev/null
D pause "$C" >/dev/null
[ "$(D inspect -f '{{.State.Paused}}' "$C")" = true ] || fail "Pause fehlgeschlagen"
D unpause "$C" >/dev/null
[ "$(D inspect -f '{{.State.Paused}}' "$C")" = false ] || fail "Unpause fehlgeschlagen"
if D inspect "$C-fehlt" >/dev/null 2>&1; then fail "Fehler-Assert fehlgeschlagen"; fi
D stop -t 1 "$C" >/dev/null
[ "$(D inspect -f '{{.State.Running}}' "$C")" = false ] || fail "Stop fehlgeschlagen"
D start "$C" >/dev/null
[ "$(D inspect -f '{{.State.Running}}' "$C")" = true ] || fail "Start fehlgeschlagen"
D stop -t 1 "$C" >/dev/null
D rm "$C" >/dev/null
C_OK=0
echo "Smoke-Tests erfolgreich."
