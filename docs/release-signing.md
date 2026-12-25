# Release signing and required secrets

Zylra releases are built by `.github/workflows/release.yml`. Updater artifacts
are already signed with the Tauri minisign key. OS code signing for Windows and
macOS is wired into the same workflow and is **optional**: when the secrets
below are missing, the job prints a notice and still publishes unsigned bundles
exactly as before.

Repository secrets to configure under
**Settings → Secrets and variables → Actions**:

| Secret | Platform | What to store |
| --- | --- | --- |
| `TAURI_SIGNING_PRIVATE_KEY` | all | Tauri updater private key (already required for `latest.json` and `.sig` files) |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | all | Password for the updater key, empty string if the key has none |
| `WINDOWS_CERTIFICATE` | Windows | Base64 of the code-signing `.pfx` file (single line, no PEM headers) |
| `WINDOWS_CERTIFICATE_PASSWORD` | Windows | Export password of that `.pfx` |
| `APPLE_CERTIFICATE` | macOS | Base64 of the `Developer ID Application` `.p12` file (single line) |
| `APPLE_CERTIFICATE_PASSWORD` | macOS | Export password of that `.p12` |
| `APPLE_SIGNING_IDENTITY` | macOS | Optional: e.g. `Developer ID Application: Your Name (TEAMID)`; Tauri infers it from the certificate when omitted |
| `APPLE_ID` | macOS | Apple ID email used for notarization |
| `APPLE_PASSWORD` | macOS | App-specific password for that Apple ID (not the account password) |
| `APPLE_TEAM_ID` | macOS | Apple Developer Team ID |

## What the workflow does

- **Windows** (`Configure Windows code signing` step): decodes the `.pfx` to a
  temporary folder, reads its thumbprint, imports it into
  `Cert:\CurrentUser\My`, deletes the temporary folder, writes a temporary
  `windows-signing.conf.json` with:

  ```json
  {
    "bundle": {
      "windows": {
        "certificateThumbprint": "<thumbprint>",
        "digestAlgorithm": "sha256",
        "timestampUrl": "http://timestamp.digicert.com"
      }
    }
  }
  ```

  and passes `--config windows-signing.conf.json` to `tauri build`. The NSIS
  installer and the application executable are signed. If your certificate
  authority requires a different RFC 3161 timestamp server, change
  `timestampUrl` in that step (the file is ignored by git).
- **macOS** (`Configure macOS code signing` step): exports the non-empty Apple
  variables into the job environment. Tauri's bundler signs the `.app` with the
  imported `APPLE_CERTIFICATE`/`APPLE_SIGNING_IDENTITY`, enables the hardened
  runtime, and notarizes + staples the DMG when `APPLE_ID`,
  `APPLE_PASSWORD` and `APPLE_TEAM_ID` are present. A certificate without those
  notarization values produces a signed but not notarized build and logs a
  workflow warning.
- **Linux**: `.deb` and `.AppImage` remain unsigned package formats; the
  updater signature and `SHA256SUMS` cover them.

## What the owner must buy or set up

1. **Windows code-signing certificate** (paid, annual). Buy an OV (or EV)
   code-signing certificate for your legal name or company from a public CA
   (DigiCert, Sectigo, SSL.com, Certum and others; compare current prices).
   Export it as a password-protected `.pfx` and base64-encode it:

   ```powershell
   [Convert]::ToBase64String([IO.File]::ReadAllBytes("C:\path\certificate.pfx"))
   ```

   Put that single-line string into `WINDOWS_CERTIFICATE` and the export
   password into `WINDOWS_CERTIFICATE_PASSWORD`.
   - Standard OV certificates that allow `.pfx` export fit the current
     `certificateThumbprint` setup.
   - Many EV certificates ship on a hardware token/cloud HSM and cannot be
     imported as a `.pfx`. If you buy one of those, use the provider's cloud
     signing tool with Tauri's `bundle.windows.signCommand` instead (for
     example Azure Trusted Signing / `artifact-signing-cli`); the workflow
     change is documented in Tauri's Windows signing guide.
   - SmartScreen reputation builds over time even with a valid signature.

2. **Apple Developer Program membership** (paid, annual; Apple currently lists
   US$99/year for the standard individual/company program — confirm on Apple's
   site). Then:
   - Create a **Developer ID Application** certificate in the Apple Developer
     account (Certificates, Identifiers & Profiles → Certificates → Developer
     ID Application), download it and export it from Keychain Access as a
     password-protected `.p12`.
   - Base64-encode it on macOS:

     ```bash
     openssl base64 -A -in DeveloperID.p12 -out DeveloperID.b64
     ```

   - Put the contents of `DeveloperID.b64` into `APPLE_CERTIFICATE` and the
     export password into `APPLE_CERTIFICATE_PASSWORD`. Optionally set
     `APPLE_SIGNING_IDENTITY` (format: `Developer ID Application: Name
     (TEAMID)`).
   - Find the Team ID on the Apple Developer account membership page and set
     `APPLE_TEAM_ID`. Create an app-specific password at
     <https://account.apple.com> (Sign-In and Security → App-Specific
     Passwords) and set `APPLE_ID` and `APPLE_PASSWORD`.
   - Notarization uploads the signed app to Apple's notary service; the first
     run can take a while. Tauri staples the ticket into the DMG automatically
     when the credentials are present.

3. **Verify the first signed release** (run the `Release` workflow on tag
   `v0.7.0` or later after adding the secrets):
   - Windows: `signtool verify /pa /v Zylra_<version>_x64-setup.exe` and
     `Get-AuthenticodeSignature` on the installer and app `.exe`.
   - macOS: `codesign --verify --deep --strict --verbose=2 Zylra.app`,
     `spctl -a -vv Zylra.app`, and
     `xcrun stapler validate Zylra_<version>_<arch>.dmg`.
   - Linux: verify `latest.json`, `.sig` files and `SHA256SUMS` as before.

## Not covered here

- Browser extension store signing/upload (`extension/keys/zylra.pem` is not in
  the repository; Chrome Web Store and Firefox Add-ons credentials are managed
  by the owner). See `docs/extension/store-submission.md`.
- Apple App Store distribution or Windows Store packaging; this workflow ships
  direct DMG/NSIS/deb/AppImage downloads.
