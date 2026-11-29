<p align="center">
  <img src="app-icon.png" alt="Conduit" width="240" height="240">
</p>

<p align="center">
  Move files between your Mac and your Android phone over USB.
</p>

<p align="center">
  <a href="https://github.com/fylzero/conduit/releases/latest/download/Conduit-macos-arm64.dmg"><img src="docs/download-macos.svg" alt="Download Conduit for macOS" height="48"></a>
</p>

<p align="center">
  <a href="https://buymeacoffee.com/fylzero"><img src="docs/buy-me-a-coffee.svg" alt="Buy me a coffee" height="40"></a>
</p>

## What is Conduit?

Conduit is an open source replacement for Android File Transfer on the Mac, built with Tauri, Vue, and Rust. macOS has no built-in support for MTP, the protocol Android phones use for file transfer; Conduit talks MTP to the phone directly over USB, with its own pure-Rust implementation.

It's a sibling of [Lockshot](https://github.com/fylzero/lockshot), [Shipyard](https://github.com/fylzero/shipyard) and [Recon](https://github.com/fylzero/recon), and shares their look and stack.

## Features

- **Plug in and go**: Conduit notices when you plug a phone in or unplug it. If the phone is locked or set to charging only, it shows how to allow file access and opens the files as soon as you do. If another app is holding the phone, it says which and keeps trying until it's free.
- **Open automatically when phone is connected**: Optionally start at login and open whenever you plug in a phone, like Android File Transfer did.
- **Connect over WiFi**: Optionally open a paired phone with no cable, through Android's Wireless debugging (Android 11 and later). Pair once by scanning a QR code; after that the phone opens whenever Wireless debugging is on and it's on the same network. Browsing, downloads, delete and Offload all work the same as over USB.
- **Browse like Finder**: Breadcrumbs, Finder-style selection (⌘-click, Shift-click, ⌘A), keyboard shortcuts, and a resizable sidebar showing each storage's usage, including SD cards.
- **Download files and folders**: Folders come down with everything in them, in the same structure. Large files work, including videos over 4 GB.
- **Offload**: Mark folders like DCIM/Camera, then one click moves every file in them to your Mac, in the same folders as on the phone, and clears them off the phone. It shows what will move and checks there's room first, and each file is only removed from the phone after its copy is checked.
- **Progress you can read**: Downloads and offloads show the current file, how much is done, the speed and the time left, and can be cancelled.
- **Right-click menu**: Download, copy names, add to Offload, reload, and delete files and folders on the phone.
- **Updates**: Conduit checks for a new version when it starts and every few hours, and asks before installing it. Check for Updates is also in the Change Log and the Conduit menu.
- **Settings as JSON**: Choose the download folder, show hidden files, and pick a light, dark or system theme. Edit settings as JSON, or import and export them.

## Download & Installation

### macOS (Apple Silicon)

**[⬇️ Download Conduit for macOS (Apple Silicon)](https://github.com/fylzero/conduit/releases/latest/download/Conduit-macos-arm64.dmg)**

Open the DMG and drag Conduit to Applications. Or install it with [Homebrew](https://brew.sh):

```sh
brew install fylzero/tap/conduit
```

Versions after 1.0.0 update themselves (1.0.0 needs updating by hand once), and `brew upgrade` keeps a Homebrew install current too. Current builds are **Apple Silicon only**. Releases are signed with a Developer ID certificate and notarized by Apple.

On the phone, unlock it and set its USB mode to **Transferring files** (swipe down from the top and tap the USB notification). If Android File Transfer is installed, quit it, or turn off its helper in *System Settings › General › Login Items*, so it doesn't grab the phone first.

### Connecting over WiFi

Connect over WiFi is off by default and needs Developer options on the phone:

1. On the phone, open *Settings › About phone* (under *Software information* on Samsung) and tap **Build number** seven times to turn on Developer options.
2. In *Settings › Developer options*, turn on **Wireless debugging**. The phone and the Mac need to be on the same WiFi network.
3. In Conduit, open *Settings › General*, turn on **Connect over WiFi** and click **Pair…**. On the phone, tap **Pair device with QR code** and scan the code Conduit shows, or use **Pair device with pairing code** and type the six digits.

That's needed once per phone. After that Conduit opens the phone whenever Wireless debugging is on, and switches to USB when you plug in a cable. Android turns Wireless debugging off when the phone changes networks, and often after a restart, so turn it back on when that happens; a Quick Settings tile for it helps. The first time, macOS asks to let Conduit find devices on your local network.

Conduit talks ADB to the phone directly, with its own key, so nothing else needs installing.

## Development

Conduit is built with [Tauri](https://v2.tauri.app/): a Vue.js frontend with a Rust native backend. To build and run from source, you'll need **Bun**, **Rust**, and the **Xcode Command Line Tools**.

```
mtp-core/    Rust library: USB + MTP protocol, no UI dependencies
src-tauri/   Tauri app shell (Rust), depends on mtp-core; WiFi (ADB) in adb.rs and wifi.rs
src/         Vue frontend
```

### Prerequisites

#### 1. Clone the repository

```bash
git clone https://github.com/fylzero/conduit.git
cd conduit
```

#### 2. Xcode Command Line Tools

```bash
xcode-select --install
```

#### 3. Bun

```bash
curl -fsSL https://bun.sh/install | bash
```

#### 4. Rust

Install the official toolchain with [rustup](https://www.rust-lang.org/tools/install), then open a new terminal:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

### Running in development

```bash
bun install
```

```bash
bun run tauri dev
```

This starts Vite on `http://localhost:1460`, compiles the Rust backend, and opens Conduit with hot reload. Quit Android File Transfer first if it's running, since only one app can hold the phone at a time.

`mtp-core` also has two small command line examples for working on the protocol without the app:

```bash
cargo run -p mtp-core --example probe
```

```bash
cargo run -p mtp-core --example browse -- DCIM/Camera
```

### Building a release

```bash
bun run tauri build
```

The app and DMG land in `target/release/bundle/`. Local builds are ad-hoc signed.

Release builds also make the signed archive the in-app updater downloads, so they need Conduit's updater key; without it, Tauri stops after bundling with an error about the missing private key:

```bash
TAURI_SIGNING_PRIVATE_KEY="$(cat ~/.tauri/conduit.key)" TAURI_SIGNING_PRIVATE_KEY_PASSWORD="" bun run tauri build
```

### Running checks

```bash
bun run build
```

```bash
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
```

### Icons

`app-icon.png` is the macOS squircle, made from the artwork in `scripts/icons/icon-source.webp` with `scripts/icons/make-squircle.py` (needs Pillow). Regenerate the app icons from it with `sh scripts/icons.sh`.

## Publishing signed releases

Pushing a `v*` tag runs the Release workflow. It builds the macOS app, signs it with the Developer ID certificate, notarizes it with Apple, checks the result, and publishes `Conduit-macos-arm64.dmg` to a GitHub release, with notes from the in-app change log.

See [macOS release setup](docs/macos-releases.md) for Apple Developer enrollment, repository secrets, and the code signing and notarization process.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for code style, required checks, and how to submit issues and pull requests.

## Support

If Conduit saves you time, you can [buy me a coffee](https://buymeacoffee.com/fylzero) or [sponsor on GitHub](https://github.com/sponsors/fylzero).

## License

MIT License - see [LICENSE](LICENSE) for details.

Copyright (c) 2026 RazorKode LLC
