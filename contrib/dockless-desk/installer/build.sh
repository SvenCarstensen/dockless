#!/bin/sh
# Assemble a self-contained macOS package from local, prebuilt binaries.
set -eu
[ "$#" -ge 2 ] && [ "$#" -le 3 ] || {
    echo 'Usage: build.sh "/path/to/Dockless Desk.app" /path/to/dockless-checkout [output-directory]' >&2
    exit 2
}
here=$(CDPATH= cd "$(dirname "$0")" && pwd)
app=$1
engine=$2
out=${3:-"$here/../dist"}
brew=${HOMEBREW_PREFIX:-/opt/homebrew}
mkdir -p "$out"
out=$(CDPATH= cd "$out" && pwd)
tmp=$(mktemp -d "$out/.package.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
root="$tmp/root"
runtime="$root/Library/Application Support/Dockless"
info="$app/Contents/Info.plist"
[ "$(plutil -extract CFBundleIdentifier raw -o - "$info")" = de.dockless.desk ]
[ "$(plutil -extract LSUIElement raw -o - "$info")" = true ]
codesign --verify --strict "$app"
version=$(plutil -extract CFBundleVersion raw -o - "$info")
printf '%s\n' "$version" | grep -Eq '^[0-9]+([.][0-9]+){0,2}$'
file="Dockless-$version-arm64.pkg"

mkdir -p "$tmp/scripts" "$root/Applications" "$root/Library/LaunchAgents" \
    "$runtime/bin" "$runtime/cli-plugins" "$runtime/licenses/dockless" "$root/private/etc/paths.d"
ditto --noextattr --noqtn "$app" "$root/Applications/Dockless Desk.app"
install -m 755 "$engine/bin/dockless" "$engine/bin/docker-init" "$runtime/bin/"
install -m 755 "$brew/opt/docker/bin/docker" "$runtime/bin/docker"
cp -R "$engine/LICENSE" "$engine/NOTICE" "$engine/LICENSES" "$runtime/licenses/dockless/"
for component in docker docker-compose docker-buildx; do
    source="$brew/opt/$component"
    mkdir -p "$runtime/licenses/$component"
    for doc in LICENSE NOTICE AUTHORS; do
        if [ -f "$source/$doc" ]; then
            cp "$source/$doc" "$runtime/licenses/$component/"
        fi
    done
    [ -s "$runtime/licenses/$component/LICENSE" ]
    if [ "$component" != docker ]; then
        install -m 755 "$source/lib/docker/cli-plugins/$component" "$runtime/cli-plugins/$component"
    fi
done
for binary in "$runtime/bin/docker" "$runtime/bin/dockless" "$runtime/cli-plugins/"* "$app/Contents/MacOS/dockless-desk"; do
    lipo "$binary" -verify_arch arm64
    codesign --verify --strict "$binary"
    if otool -L "$binary" | tail -n +2 | grep -Ev '^[[:space:]]+(/System/Library/|/usr/lib/)' ; then
        echo "Non-system dependency in $binary" >&2
        exit 1
    fi
done
# docker-init is a Linux ELF executable, used only inside containers.
file "$runtime/bin/docker-init" | grep -q 'ELF.*aarch64'
printf '%s\n' '/Library/Application Support/Dockless/bin' > "$root/private/etc/paths.d/20-dockless"
install -m 644 "$here/de.dockless.desk.setup.plist" "$root/Library/LaunchAgents/"
plutil -lint "$here/component.plist" "$here/de.dockless.desk.setup.plist"
for script in preinstall postinstall; do
    sed "s/@VERSION@/$version/g" "$here/scripts/$script" > "$tmp/scripts/$script"
    chmod 755 "$tmp/scripts/$script"
    sh -n "$tmp/scripts/$script"
done
sed "s/@VERSION@/$version/g" "$here/setup-user.sh" > "$runtime/setup-user.sh"
chmod 755 "$runtime/setup-user.sh"
sh -n "$runtime/setup-user.sh"
sed "s/@VERSION@/$version/g" "$here/Distribution.xml" > "$tmp/Distribution.xml"
cp -R "$here/resources" "$tmp/resources"
swift "$here/background.swift" "$tmp/resources"

pkgbuild --root "$root" --install-location / --scripts "$tmp/scripts" \
    --component-plist "$here/component.plist" --ownership recommended \
    --identifier de.dockless.desk.pkg --version "$version" "$tmp/core.pkg"
productbuild --distribution "$tmp/Distribution.xml" --resources "$tmp/resources" \
    --package-path "$tmp" "$tmp/$file"
mv "$tmp/$file" "$out/$file"
printf '%s\n' "$out/$file"
