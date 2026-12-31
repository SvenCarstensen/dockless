#!/bin/sh
# Verify a Dockless Desk distribution .pkg offline; no install, no sudo.
set -eu
fail() { echo "FAIL: $*" >&2; exit 1; }
[ $# -eq 1 ] && [ -f "$1" ] || fail "usage: $0 <distribution.pkg>"
TMP=$(/usr/bin/mktemp -d /tmp/dockless-check.XXXXXX)
pid=
cleanup() {
    if [ -n "$pid" ]; then
        kill "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
    fi
    rm -rf "$TMP"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM
/usr/sbin/pkgutil --expand-full "$1" "$TMP/pkg" || fail "pkgutil --expand-full"
CORE="$TMP/pkg/core.pkg"; DIST="$TMP/pkg/Distribution"
[ -f "$DIST" ] || fail "missing Distribution"
[ -f "$CORE/PackageInfo" ] || fail "missing core.pkg/PackageInfo"
if [ -x /usr/bin/xmllint ]; then
  V=$(/usr/bin/xmllint --xpath 'string(/pkg-info/@identifier)' "$CORE/PackageInfo" 2>/dev/null) || fail "unreadable PackageInfo"
  [ "$V" = "de.dockless.desk.pkg" ] || fail "wrong identifier: $V"
  V=$(/usr/bin/xmllint --xpath 'string(/pkg-info/@install-location)' "$CORE/PackageInfo" 2>/dev/null) || fail "unreadable PackageInfo"
  [ "$V" = "/" ] || fail "wrong install-location: $V"
  V=$(/usr/bin/xmllint --xpath 'count(//background[@file])' "$DIST" 2>/dev/null) || fail "unreadable Distribution"
  [ "$V" -ge 1 ] || fail "missing background in Distribution"
  V=$(/usr/bin/xmllint --xpath 'count(//background-darkAqua[@file])' "$DIST" 2>/dev/null) || fail "unreadable Distribution"
  [ "$V" -ge 1 ] || fail "missing background-darkAqua in Distribution"
else
  grep -q 'identifier="de.dockless.desk.pkg"' "$CORE/PackageInfo" || fail "wrong identifier"
  grep -q 'install-location="/"' "$CORE/PackageInfo" || fail "wrong install-location"
  grep -q '<background[ >]' "$DIST" || fail "missing background in Distribution"
  grep -q '<background-darkAqua' "$DIST" || fail "missing background-darkAqua in Distribution"
fi
# Component install scripts are expected in a distribution pkg and are allowed.
P="$CORE/Payload"; APP="$P/Applications/Dockless Desk.app"
[ -d "$APP" ] || fail "missing Applications/Dockless Desk.app"
for F in \
  "Library/Application Support/Dockless/bin/docker" \
  "Library/Application Support/Dockless/bin/docker-init" \
  "Library/Application Support/Dockless/bin/dockless" \
  "Library/Application Support/Dockless/cli-plugins/docker-buildx" \
  "Library/Application Support/Dockless/cli-plugins/docker-compose" \
  "Library/Application Support/Dockless/setup-user.sh"; do
  [ -e "$P/$F" ] || fail "missing payload entry: $F"
done
PLIST="$APP/Contents/Info.plist"; [ -f "$PLIST" ] || fail "missing Info.plist"
/usr/bin/plutil -lint "$PLIST" >/dev/null || fail "plutil lint"
V=$(/usr/bin/plutil -extract LSUIElement raw -o - -- "$PLIST" 2>/dev/null) || fail "read LSUIElement"
[ "$V" = "true" ] || [ "$V" = "1" ] || fail "LSUIElement is not true"
V=$(/usr/bin/plutil -extract CFBundleIdentifier raw -o - -- "$PLIST" 2>/dev/null) || fail "read CFBundleIdentifier"
[ "$V" = "de.dockless.desk" ] || fail "wrong CFBundleIdentifier: $V"
/usr/bin/codesign --verify --strict "$APP" || fail "codesign verification"
[ -x "$APP/Contents/MacOS/dockless-desk" ] || fail "missing Contents/MacOS/dockless-desk"
[ -f "$APP/Contents/Resources/AppIcon.icns" ] || fail "missing AppIcon.icns"
resources="$TMP/pkg/Resources"
for lang in de en es fr; do
    for name in welcome conclusion; do
        [ -s "$resources/$lang.lproj/$name.txt" ] || fail "missing $lang $name"
    done
done
for name in Light Dark; do
    sips -g format "$resources/$name.png" | grep -q 'format: png' || fail "invalid $name.png"
done
! cmp -s "$resources/Light.png" "$resources/Dark.png" || fail "identical backgrounds"
runtime="$P/Library/Application Support/Dockless"
for script in "$CORE/Scripts/preinstall" "$CORE/Scripts/postinstall" "$runtime/setup-user.sh"; do
    sh -n "$script"
done
plutil -lint "$P/Library/LaunchAgents/de.dockless.desk.setup.plist"
[ "$(cat "$P/private/etc/paths.d/20-dockless")" = "/Library/Application Support/Dockless/bin" ]
/usr/sbin/installer -showChoicesXML -pkg "$1" -target / > "$TMP/choices.xml"
plutil -lint "$TMP/choices.xml"

# Point the downgrade/identity checks at a disposable application bundle.
sed -e 's|^app=.*|app="$TMP/old.app"|' -e 's|^prefix=.*|prefix="$TMP/prefix"|' \
    "$CORE/Scripts/preinstall" > "$TMP/guard"
export TMP
sh "$TMP/guard"
mkdir -p "$TMP/old.app/Contents"
old="$TMP/old.app/Contents/Info.plist"
cp "$PLIST" "$old"
sh "$TMP/guard"
plutil -replace CFBundleVersion -string 0.1.0 "$old"
sh "$TMP/guard"
plutil -replace CFBundleVersion -string 9999.0.0 "$old"
if sh "$TMP/guard" 2>/dev/null; then fail "downgrade allowed"; fi
plutil -replace CFBundleVersion -string 0.1.0 "$old"
plutil -replace CFBundleIdentifier -string other.app "$old"
if sh "$TMP/guard" 2>/dev/null; then fail "foreign application replaced"; fi

# Launch only the extracted engine and connect it to a disposable local store.
export HOME="$TMP/home" DOCKLESS_HOME="$TMP/store"
export DOCKER_CONFIG="$HOME/.docker" TEST_RUNTIME="$runtime"
unset DOCKER_CONTEXT DOCKER_HOST DOCKER_TLS DOCKER_TLS_VERIFY DOCKER_API_VERSION DOCKER_CERT_PATH
mkdir -p "$HOME/Library/LaunchAgents" "$DOCKLESS_HOME" "$DOCKER_CONFIG/cli-plugins"
ln -s "$TMP/removed/docker-compose" "$DOCKER_CONFIG/cli-plugins/docker-compose"
printf '%s\n' '{"detachKeys":"ctrl-x,x"}' > "$DOCKER_CONFIG/config.json"
printf '%s\n' preserve > "$DOCKLESS_HOME/probe"
sock="$TMP/isolated.sock"
"$runtime/bin/dockless" serve --socket "$sock" > "$TMP/engine.log" 2>&1 &
pid=$!
docker="$runtime/bin/docker"
i=0
while [ ! -S "$sock" ] && [ "$i" -lt 100 ]; do
    i=$((i + 1))
    sleep 0.1
done
[ -S "$sock" ] || { cat "$TMP/engine.log"; fail "missing test socket"; }
actual=$("$docker" --host "unix://$sock" info --format '{{.DockerRootDir}}')
[ "$actual" = "$DOCKLESS_HOME" ] || [ "$actual" = "/private$DOCKLESS_HOME" ] || fail "unexpected DockerRootDir $actual"

# Stub only launchd and GUI integration. NSHomeDirectory can ignore HOME.
cat > "$TMP/mock-service" <<'SH'
#!/bin/sh
set -eu
[ "$*" = "service install" ]
cat > "$HOME/Library/LaunchAgents/dev.tnayuki.dockless.plist" <<EOF
<plist version="1.0"><dict>
<key>Label</key><string>dev.tnayuki.dockless</string>
<key>ProgramArguments</key><array><string>$TEST_RUNTIME/bin/dockless</string><string>serve</string><string>--launchd</string></array>
<key>Sockets</key><dict><key>Listeners</key><dict><key>SockPathName</key><string>$TMP/isolated.sock</string></dict></dict>
<key>EnvironmentVariables</key><dict><key>DOCKLESS_HOME</key><string>$DOCKLESS_HOME</string></dict>
</dict></plist>
EOF
SH
chmod +x "$TMP/mock-service"
sed -e 's|^prefix=.*|prefix="$TEST_RUNTIME"|' \
    -e 's|"$engine" service install|"$TMP/mock-service" service install|' \
    -e 's|/bin/launchctl print|/usr/bin/true print|' \
    -e 's|/bin/launchctl bootstrap|/usr/bin/false bootstrap|' \
    -e '/^# Reopen only/,$d' "$runtime/setup-user.sh" > "$TMP/setup"
if grep -E '/bin/launchctl|"/?\$engine" service|/usr/bin/open|kill -TERM' "$TMP/setup"; then
    fail "setup isolation failed"
fi
grep -q 'mock-service' "$TMP/setup"
sh "$TMP/setup" --install
[ "$("$docker" context show)" = dockless ]
[ "$("$docker" context inspect dockless --format '{{.Endpoints.docker.Host}}')" = "unix://$sock" ]
"$docker" version --format '{{.Server.Version}}'
"$docker" compose version
"$docker" buildx version
[ -z "$("$docker" ps -aq)" ]
for plugin in docker-compose docker-buildx; do
    [ "$(readlink "$DOCKER_CONFIG/cli-plugins/$plugin")" = "$runtime/cli-plugins/$plugin" ]
done
# Upgrade an existing service with a custom socket and store, preserving the user's context.
agent="$HOME/Library/LaunchAgents/dev.tnayuki.dockless.plist"
/usr/libexec/PlistBuddy -c 'Set :ProgramArguments:0 /old/bin/dockless' "$agent"
"$docker" context create other --docker "host=unix://$TMP/unused.sock" >/dev/null
"$docker" context use other >/dev/null
sh "$TMP/setup" --install
sh "$TMP/setup" --login
[ "$(plutil -extract ProgramArguments.0 raw -o - "$agent")" = "$runtime/bin/dockless" ]
[ "$(plutil -extract ProgramArguments.1 raw -o - "$agent")" = serve ]
[ "$(plutil -extract ProgramArguments.2 raw -o - "$agent")" = --launchd ]
[ "$(plutil -extract ProgramArguments raw -o - "$agent")" = 3 ]
[ "$(plutil -extract EnvironmentVariables.DOCKLESS_HOME raw -o - "$agent")" = "$DOCKLESS_HOME" ]
[ "$(cat "$DOCKLESS_HOME/probe")" = preserve ]
[ "$("$docker" context show)" = other ]
grep -q 'ctrl-x,x' "$DOCKER_CONFIG/config.json"
plutil -replace Label -string other.agent "$agent"
if sh "$TMP/setup" --install; then fail "foreign agent accepted"; fi
echo 'Package, fresh setup and upgrade checks passed.'
