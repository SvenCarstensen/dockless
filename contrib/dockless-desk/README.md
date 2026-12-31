# Dockless Desk

Dockless Desk is a Rust menu bar app for a local Dockless service on macOS.
It uses egui, wgpu and a native macOS status item. Closing the window or pressing
⌘W leaves the menu available. Quitting Desk leaves the service and containers running.

## Build and run

Use an Apple Silicon Mac with macOS 26 or later, the Xcode command line tools,
a current stable Rust toolchain, Dockless and the Docker CLI. Start the service
with `dockless service install` if you have not already configured it.

From this directory, run

```sh
./scripts/bundle.sh
open 'dist/Dockless Desk.app'
```

The build produces a locally signed, unnotarized bundle. To use the optional login
item, install the bundle at `/Applications/Dockless Desk.app` and enable **Start in
background at login** in Settings. The app writes a per-user launch agent at
`~/Library/LaunchAgents/de.dockless.desk.login.plist`. At login, it uses
`open -g -j` and the app's `--background` flag. Only the menu bar icon is shown.
Disabling the setting removes the file only if it still matches the built-in template.

## Interface

The menu opens Containers, Images, Volumes, Networks and Settings. Use ⌘R to
refresh. The app supports container lifecycle actions, pulling images, creating
containers, inspecting logs, working with volumes and bridge networks, and
changing resource limits. A mapping such as `8080:80` publishes on loopback.
Removal requires confirmation. The resource graphs keep 40 samples. Logs
include up to 300 lines, capped at 256 KiB.

CPU and memory enforcement requires an engine with the resource limit support
described in [PR #15](https://github.com/tnayuki/dockless/pull/15).
One CPU core represents 100% in the container view. Empty fields leave an
existing limit unchanged. A CPU value of zero removes the CPU quota. Memory
accepts 6 to 16384 MiB. Lowering it below current use may stop the container.

On first launch the app selects the first supported language from macOS in
preference order, matching the primary language of regional tags. It defaults
to English when no match exists. Settings can switch immediately between
English, German, Spanish and French. The language and the refresh interval
are stored under `~/Library/Application Support/Dockless Desk/`. This works
even when the service is offline. Docker output, log messages and user data
keep their original text.

For translations, edit `assets/i18n.json`. German source strings index the
English, Spanish and French translations in that order. Keep placeholders in
the same order and update the localized bundle strings when necessary.

## Local connection

Desk looks for the Docker CLI under `/Library/Application Support/Dockless/bin`,
`/opt/homebrew/bin` and `/usr/local/bin`. It selects the first available local
socket from `~/.docker/run/dockless.sock`, `$DOCKLESS_HOME/docker.sock`,
the path in the Dockless service launch agent, and `~/.dockless/docker.sock`.
It pins this endpoint for the process lifetime, invokes the CLI with explicit
arguments and checks the reported driver. Docker context and host overrides
are cleared for the child process. The user's CLI configuration stays intact.

## Tests

Run from the app directory. The menu and language tests need a macOS GUI session.

```sh
cargo fmt --all -- --check
cargo clippy --release --locked --all-targets -- -D warnings
cargo test --release --locked --bin dockless-desk
cargo test --release --locked --test menu
./scripts/bundle.sh
./scripts/test-languages.sh
```

The optional integration checks below use the local Dockless service and
create temporary resources. The first requires a local `alpine:3.22` image
and an engine with CPU and RAM limits. The smoke script pulls the image if
needed and removes its own container, volume and network.

```sh
cargo test --release --locked --bin dockless-desk live_limits -- --ignored
./scripts/smoke.sh
```

Regenerate the two embedded icons from the SVG sources with
`cargo run --release --locked --example icon`.
