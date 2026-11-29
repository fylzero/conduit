# Signed macOS releases

The Release workflow requires Apple signing and notarization credentials. It fails
before building if any required secret is missing; there is no ad-hoc release
fallback. Complete this setup before tagging a release. Local builds still use
ad-hoc signing unless an Apple identity is supplied.

A Developer ID signature and Apple's notarization let people open Conduit from a
download without a Gatekeeper warning.

## One-time Apple setup

If you already sign Lockshot, Shipyard, Recon or Dispatch, reuse the same
Developer ID Application certificate, `.p12` file, app-specific password and Team
ID, and skip to [GitHub repository secrets](#github-repository-secrets).

1. Enroll in the [Apple Developer Program](https://developer.apple.com/programs/enroll/)
   and wait for the membership to become active.
2. In Keychain Access on your Mac, use Certificate Assistant → Request a Certificate
   From a Certificate Authority to save a certificate signing request (CSR).
3. In [Certificates, Identifiers & Profiles](https://developer.apple.com/account/resources/certificates/list),
   create a **Developer ID Application** certificate using that CSR. Download and
   open the certificate on the same Mac, where its private key was generated.
4. In Keychain Access → login → My Certificates, export the certificate and its
   private key as a password-protected `.p12` file.
5. Find the complete identity with `security find-identity -v -p codesigning`.
   It looks like `Developer ID Application: Your Name (TEAMID)`.
6. At [account.apple.com](https://account.apple.com/), generate an **app-specific
   password** for notarization. Find your Team ID in your Apple Developer membership
   details.

See [Tauri's macOS signing guide](https://v2.tauri.app/distribute/sign/macos/)
for the certificate export and notarization details.

## GitHub repository secrets

In the repository's Settings → Secrets and variables → Actions, add:

| Secret | Value |
| --- | --- |
| `APPLE_CERTIFICATE` | Base64-encoded `.p12` containing certificate and private key |
| `APPLE_CERTIFICATE_PASSWORD` | Password chosen when exporting the `.p12` |
| `APPLE_SIGNING_IDENTITY` | Complete `Developer ID Application: … (TEAMID)` identity |
| `APPLE_ID` | Apple account email used for notarization |
| `APPLE_PASSWORD` | App-specific password, not your account login password |
| `APPLE_TEAM_ID` | Developer Program Team ID |

Or set them from a terminal with the GitHub CLI, which prompts for each value so
nothing lands in your shell history:

```bash
openssl base64 -A -in /path/to/certificate.p12 | gh secret set APPLE_CERTIFICATE -R fylzero/conduit
```

```bash
for name in APPLE_CERTIFICATE_PASSWORD APPLE_SIGNING_IDENTITY APPLE_ID APPLE_PASSWORD APPLE_TEAM_ID; do gh secret set "$name" -R fylzero/conduit; done
```

Keep certificate files and passwords out of the repository, issue comments, and
build logs.

### Updater signing key

The in-app updater only installs updates signed with Conduit's own updater key, a
separate thing from Apple's certificate. The private key is
`~/.tauri/conduit.key` (made with `bun run tauri signer generate --ci -w
~/.tauri/conduit.key`, no password); its public half is the `pubkey` in
`src-tauri/tauri.conf.json`. Add the private key as a secret:

```bash
gh secret set TAURI_SIGNING_PRIVATE_KEY -R fylzero/conduit < ~/.tauri/conduit.key
```

The key has no password, so `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` can stay unset.
Back the key up somewhere safe: if it's lost, installed copies can't verify new
releases and have to be updated by hand once. The Release workflow stops early if
the secret is missing.

Releases then carry `Conduit.app.tar.gz`, its `.sig` and `latest.json`, which the
updater reads from the latest release.

## Release and verification

Bump the version in `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` (through
the workspace `Cargo.toml`) and `package.json`, add a matching entry to
`src/changelog.ts`, then push a matching new `v*` tag. The manual Release trigger
also publishes, so use it only when ready to distribute that version; do not use an
existing public version for a test.

Tauri imports the certificate and overrides the local ad-hoc signing identity using
`APPLE_SIGNING_IDENTITY`. Hardened Runtime is explicitly enabled. Tauri submits the
app to Apple's notarization service using `notarytool` and staples the accepted
ticket before packaging it.

The action runs `scripts/build-macos-release.sh` as its build command. Before
returning control to the upload step, the script verifies the built app and the app
mounted from the DMG. Each must have:

- A valid deep, strict code signature from the configured Developer ID and team.
- Hardened Runtime enabled.
- A valid stapled notarization ticket.
- A successful Gatekeeper assessment with `spctl`.

The ticket is stapled to the **app inside the DMG**. The outer DMG does not receive
a separate notarization submission in this workflow. A failed verification stops
the action before it creates or uploads release assets. The script's artifact paths
match the workflow's Apple Silicon target; update both if another architecture or
build profile is added.

After the first signed release, download the DMG through a browser on another Mac
(or a clean user account), install Conduit, and confirm it opens without a
Gatekeeper warning, with quarantine intact, and opens a connected phone.
