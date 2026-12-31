# macOS installer for Dockless and Dockless Desk

This builds a native Installer package for Apple Silicon Macs on macOS 26 or
later. The target needs an APFS home directory for the default Dockless store.
The package includes the engine, docker-init, Docker CLI, Compose, Buildx and
a prebuilt Dockless Desk app. All payloads come from the build machine.
Installation requires administrator authorization. The target needs neither
Homebrew nor a compiler.

## Build and check

Build Dockless and docker-init in a Dockless checkout first. Supply a signed
Dockless Desk application bundle with the identifier `de.dockless.desk`,
a numeric bundle version and `LSUIElement` enabled. The app can come from
a separate checkout. On the build Mac install the `docker`, `docker-compose`
and `docker-buildx` Homebrew formulae. The build looks under
`$HOMEBREW_PREFIX` or `/opt/homebrew` and uses the Xcode command line tools.

From this directory, run

```sh
./build.sh "/path/to/Dockless Desk.app" /path/to/dockless ./dist
./test.sh ./dist/Dockless-0.2.0-arm64.pkg
```

The version comes from the app. Each release, including a runtime-only update,
should increment that version. The build checks identifiers, architectures,
signatures and dynamic library paths. It includes the source checkout's
license files and those provided by the Docker formulae. The resulting local
package is unsigned. Public distribution requires appropriate code signing,
license review and notarization.

`test.sh` expands the actual package, checks the app signature, metadata,
localized resources, appearance variants and Installer choices, and exercises
the upgrade guards. It runs the extracted engine and Docker tools against a
temporary store, socket, home and Docker configuration. It substitutes the
launchd and app launch steps so the test cannot install a service in the
current account. Use a disposable Mac or VM for full privileged installation
and logout/login testing before distributing a release.

## What the package installs

- `/Applications/Dockless Desk.app` is upgraded at a fixed location.
- `/Library/Application Support/Dockless` holds the CLI tools, plugins,
  licenses and user setup script. `/etc/paths.d/20-dockless` exposes the
  binaries to new login shells. A pre-existing command earlier in PATH
  still takes precedence.
- `/Library/LaunchAgents/de.dockless.desk.setup.plist` runs setup in Aqua
  sessions. A per-user version marker avoids repeating successful setup on
  later logins. Postinstall also runs setup for the console user immediately,
  dropping privileges before accessing user files.
- Fresh setup calls `dockless service install` and reads the registered socket.
  It creates a Docker context called `dockless`, switches to it from the
  default or Docker Desktop context and supplies missing plugin links in
  `~/.docker/cli-plugins`. Existing unrelated contexts remain selected. A
  conflicting context named `dockless` is reported and left untouched.
- Updates keep user data, custom sockets, environment variables, preferences
  and the optional Desk login item. A recognized older service is pointed to
  the new executable. If launchd still has a different executable loaded,
  that change takes effect on the next login. Setup does not stop running
  containers. Downgrades and foreign application bundles are rejected.

After installation, open a new Terminal and run `docker version`,
`docker compose version` and `docker buildx version`. When another context
was preserved, run `docker context use dockless` to select the local service.
Desk opens in the background for the installing console user. Its own
**Start in background at login** setting is independent of the setup job.

Installer chooses the system's light or dark appearance. The two package
marks are generated with AppKit. Introductory and completion text is
available in English, German, Spanish and French.
