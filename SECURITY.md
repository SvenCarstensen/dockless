# Security policy

dockless is experimental and unaudited. Run only images and builds you trust:
[Security](docs/architecture.md#security) describes what the engine isolates and what it does not.

## Supported versions

Only the latest release gets security fixes.

## Reporting a vulnerability

Please do not open a public issue. Use
[Report a vulnerability](https://github.com/tnayuki/dockless/security/advisories/new)
to report it privately, with the dockless and macOS versions and the steps to reproduce it.

Examples of what to report:

- a container reading or writing host files it was not given
- a container running code on the Mac outside the engine's sandbox
- a way around a container's network restrictions

dockless is maintained by one person in their spare time, so a reply may take a while.
