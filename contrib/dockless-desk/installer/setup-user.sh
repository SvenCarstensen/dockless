#!/bin/sh
# Runs unprivileged from postinstall or on the next GUI login.
set -eu
umask 077
uid=$(id -u)
[ "$uid" -ge 500 ] && [ -n "${HOME:-}" ] && [ "$HOME" != / ] || exit 1
prefix="/Library/Application Support/Dockless"
app="/Applications/Dockless Desk.app"
version="@VERSION@"
support="$HOME/Library/Application Support/Dockless Desk"
stamp="$support/setup-version"
if [ "${1:-}" = --login ] && [ -f "$stamp" ] && [ "$(cat "$stamp")" = "$version" ]; then
    exit 0
fi
export PATH="$prefix/bin:/usr/bin:/bin:/usr/sbin:/sbin"
export DOCKER_CONFIG="$HOME/.docker"
unset DOCKER_CONTEXT DOCKER_HOST DOCKER_API_VERSION DOCKER_TLS DOCKER_TLS_VERIFY DOCKER_CERT_PATH
engine="$prefix/bin/dockless"
docker="$prefix/bin/docker"
label=dev.tnayuki.dockless
plist="$HOME/Library/LaunchAgents/$label.plist"
[ ! -L "$plist" ] || exit 1
read_key() { /usr/bin/plutil -extract "$1" raw -o - "$plist"; }

if [ ! -e "$plist" ]; then
    "$engine" service install
fi
[ "$(read_key Label)" = "$label" ] || exit 1
old=$(read_key ProgramArguments.0)
[ "${old##*/}" = dockless ] && [ "$(read_key ProgramArguments.1)" = serve ] &&
    [ "$(read_key ProgramArguments.2)" = --launchd ] || exit 1
socket=$(read_key Sockets.Listeners.SockPathName)
case "$socket" in /*) ;; *) exit 1 ;; esac
if [ "$old" != "$engine" ]; then
    # Retain the store, custom socket, environment and active containers.
    # An already loaded third-party job keeps its old executable until logout.
    # plutil -replace on an array element can insert before the old value.
    /usr/libexec/PlistBuddy -c "Set :ProgramArguments:0 $engine" "$plist"
    [ "$(read_key ProgramArguments.0)" = "$engine" ] &&
        [ "$(read_key ProgramArguments.1)" = serve ] &&
        [ "$(read_key ProgramArguments.2)" = --launchd ] || exit 1
fi
if ! /bin/launchctl print "gui/$uid/$label" >/dev/null 2>&1; then
    /bin/launchctl bootstrap "gui/$uid" "$plist"
fi
i=0
while [ ! -S "$socket" ] && [ "$i" -lt 100 ]; do
    sleep 0.1
    i=$((i + 1))
done
[ -S "$socket" ] || { echo "Dockless socket not ready" >&2; exit 1; }
endpoint="unix://$socket"
[ "$("$docker" --host "$endpoint" info --format '{{.Driver}}')" = dockless ] || exit 1

plugins="$DOCKER_CONFIG/cli-plugins"
mkdir -p "$plugins"
for name in docker-compose docker-buildx; do
    if [ ! -e "$plugins/$name" ]; then
        # A previous installation may have left a dangling symlink.
        if [ -L "$plugins/$name" ]; then
            ln -sfh "$prefix/cli-plugins/$name" "$plugins/$name"
        else
            ln -s "$prefix/cli-plugins/$name" "$plugins/$name"
        fi
    fi
done
if saved=$("$docker" context inspect dockless --format '{{.Endpoints.docker.Host}}' 2>/dev/null); then
    [ "$saved" = "$endpoint" ] || {
        echo "The existing dockless context has a different endpoint. It was left unchanged." >&2
        exit 1
    }
else
    "$docker" context create dockless --docker "host=$endpoint" >/dev/null
fi
case "$("$docker" context show)" in
    default|desktop-linux) "$docker" context use dockless >/dev/null ;;
esac
"$docker" --context dockless version >/dev/null
"$docker" compose version >/dev/null
"$docker" buildx version >/dev/null
mkdir -p "$support"
printf '%s\n' "$version" > "$stamp"

# Reopen only this user's managed copy after package installation.
if [ "${1:-}" = --install ]; then
    for pid in $(pgrep -u "$uid" -x dockless-desk || true); do
        if [ "$(ps -p "$pid" -o comm=)" = "$app/Contents/MacOS/dockless-desk" ]; then
            kill -TERM "$pid"
            sleep 1
        fi
    done
    /usr/bin/open -g -j "$app" --args --background
fi
