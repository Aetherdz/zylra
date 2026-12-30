# Security policy

## Reporting a vulnerability

Please report security problems privately through
[GitHub Security Advisories](https://github.com/Aetherdz/zylra/security/advisories/new)
rather than in a public issue. Include the version, platform, steps to
reproduce and the impact you observed. You can expect an initial reply
within a few days; this is a volunteer project, so there is no bug bounty.

## Scope

In scope: the desktop app, `zylra-cli`, the browser extension and native
messaging host, the installer scripts (`install.sh`, `install.ps1`), the CLI
installers, and the website under `website/`.

The extension is designed to make no HTTP requests, and the native bridge
uses a per-user socket or named pipe with a token. Anything that breaks
those boundaries, writes outside the intended directories, or lets a page
influence another origin's download is in scope.

## Release integrity

Releases publish `SHA256SUMS`, signed updater artifacts when release signing
secrets are configured, and the source tag they were built from. Details are
in [`docs/release-signing.md`](docs/release-signing.md); installation
channels are listed in [`docs/packages.md`](docs/packages.md).
