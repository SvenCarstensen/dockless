#!/bin/sh
# scripts/bundle.sh - builds Dockless Desk and packages dist/"Dockless Desk.app"
# The old bundle stays in place until the new one is built, signed and verified.
set -eu

here=$(CDPATH= cd "$(dirname "$0")" && pwd)
if [ -f "$here/Cargo.toml" ]; then root=$here; else root=$(CDPATH= cd "$here/.." && pwd); fi
dist=$root/dist
final="$dist/Dockless Desk.app"
stamp=.dockless-bundle-stamp

die() { printf 'bundle.sh: %s\n' "$*" >&2; exit 1; }
for tool in cargo sips iconutil codesign plutil mktemp; do
	command -v "$tool" >/dev/null 2>&1 || die "$tool nicht gefunden"
done
[ -f "$root/Cargo.toml" ] || die "Repo-Root nicht gefunden: $root"
[ -f "$root/assets/AppIcon.png" ] || die "Fehlt: assets/AppIcon.png"
mkdir -p "$dist"

# Unique staging directory under dist, removed entirely on abort
tmp=$(mktemp -d "$dist/.bundle.XXXXXX") || die "mktemp fehlgeschlagen"
trap 'rm -rf "$tmp"' EXIT HUP INT TERM

printf '==> Kompiliere: cargo build --release --locked\n'
(cd "$root" && cargo build --release --locked --bin dockless-desk)
bin=$root/target/release/dockless-desk
[ -x "$bin" ] || die "Binary fehlt: $bin"

# AppIcon.png (1024x1024) -> iconset -> icns
iset=$tmp/AppIcon.iconset
mkdir "$iset"
for s in 16 32 128 256 512; do
	sips -z "$s" "$s" "$root/assets/AppIcon.png" --out "$iset/icon_${s}x${s}.png" >/dev/null
	sips -z $((s * 2)) $((s * 2)) "$root/assets/AppIcon.png" --out "$iset/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$iset" -o "$tmp/AppIcon.icns"

# Assemble the app bundle in staging
app="$tmp/Dockless Desk.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$bin" "$app/Contents/MacOS/dockless-desk"
cp "$tmp/AppIcon.icns" "$app/Contents/Resources/AppIcon.icns"
: > "$app/Contents/Resources/$stamp"
version=$(sed -n 's/^version = "\([0-9.]*\)"$/\1/p' "$root/Cargo.toml")
[ -n "$version" ] || die "Missing package version"
cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleExecutable</key><string>dockless-desk</string>
	<key>CFBundleName</key><string>Dockless Desk</string>
	<key>CFBundleDisplayName</key><string>Dockless Desk</string>
	<key>CFBundleIdentifier</key><string>de.dockless.desk</string>
	<key>CFBundlePackageType</key><string>APPL</string>
	<key>CFBundleDevelopmentRegion</key><string>en</string>
    <key>CFBundleLocalizations</key><array><string>en</string><string>de</string><string>es</string><string>fr</string></array>
	<key>CFBundleShortVersionString</key><string>$version</string>
	<key>CFBundleVersion</key><string>$version</string>
	<key>CFBundleIconFile</key><string>AppIcon</string>
	<key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
    <key>LSUIElement</key><true/>
	<key>LSMinimumSystemVersion</key><string>14.0</string>
	<key>NSHighResolutionCapable</key><true/>
	<key>NSPrincipalClass</key><string>NSApplication</string>
	<key>NSRemovableVolumesUsageDescription</key><string>Dockless Desk accesses Dockless data stored on removable drives.</string>
</dict>
</plist>
EOF
for language in en de es fr; do
    mkdir -p "$app/Contents/Resources/$language.lproj"
    cp "$root/assets/$language.lproj/InfoPlist.strings" "$app/Contents/Resources/$language.lproj/"
done
plutil -lint "$app/Contents/Info.plist" >/dev/null

printf '==> Signiere ad hoc und prüfe\n'
codesign --force --sign - "$app"
codesign --verify --strict "$app"

# Swap: replace only our own (stamped) bundle, roll back on failure
if [ -e "$final" ]; then
	[ -d "$final" ] && { [ -f "$final/Contents/Resources/$stamp" ] || [ -f "$final/Contents/$stamp" ]; } ||
		die "Existiert bereits, stammt nicht von diesem Skript: $final"
	mv "$final" "$tmp/prev.app"
	if ! mv "$app" "$final"; then
		if mv "$tmp/prev.app" "$final"; then
			die "Ersetzen fehlgeschlagen, altes Bundle wiederhergestellt"
		fi
		trap - EXIT HUP INT TERM
		die "Rollback fehlgeschlagen, Sicherung liegt unter: $tmp/prev.app"
	fi
else
	mv "$app" "$final" || die "Installation fehlgeschlagen"
fi
printf 'Fertig: %s\n' "$final"
