#!/bin/sh
set -eu
d=$(mktemp -d /tmp/desk-locale.XXXXXX)
root="$d"
pid=
cleanup() {
  if [ -n "$pid" ]; then kill "$pid" || true; wait "$pid" 2>/dev/null || true; fi
  rm -rf "$root"
}
trap cleanup EXIT
check() {
    home="$root/$1"
    mkdir -p "$home"
    langfile="$home/Library/Application Support/Dockless Desk/language"
    HOME="$home" DOCKLESS_HOME="$home/store" "dist/Dockless Desk.app/Contents/MacOS/dockless-desk" --background -AppleLanguages "$2" >"$home/run.log" 2>&1 &
    pid=$!
    i=0
    while [ ! -s "$langfile" ] && [ "$i" -lt 50 ]; do sleep 0.1; i=$((i + 1)); done
    sleep 0.25
    kill -0 "$pid"
    result=$(cat "$langfile")
    printf '%s -> %s (expected %s)\n' "$2" "$result" "$3"
    kill "$pid"
    wait "$pid" 2>/dev/null || true
    pid=
    test "$result" = "$3"
}
check french '("fr-CA")' fr
check french '("de-AT")' fr
check german '("de-AT")' de
check spanish '("pt-BR","es-MX")' es
check fallback '("it-IT","nl-NL")' en
check english '("en-GB")' en
