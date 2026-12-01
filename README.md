<p align="center">
  <img src="app-icon.png" alt="Conduit" width="240" height="240">
</p>

<p align="center">
  Move files between your Mac and your Android phone over USB.
</p>

<p align="center">
  <!-- APP_STORE_URL: replace with the apps.apple.com link once Conduit is approved. -->
  <a href="APP_STORE_URL"><b>Get Conduit on the Mac App Store</b></a>
</p>

## What is Conduit?

Conduit is a replacement for Android File Transfer on the Mac, built with Tauri, Vue, and Rust. macOS has no built-in support for MTP, the protocol Android phones use for file transfer; Conduit talks MTP to the phone directly over USB, with its own pure-Rust implementation.

## Features

- **Plug in and go**: Conduit notices when you plug a phone in or unplug it. If the phone is locked or set to charging only, it shows how to allow file access and opens the files as soon as you do. If another app is holding the phone, it says which and keeps trying until it's free.
- **Open automatically when phone is connected**: Optionally start at login and open whenever you plug in a phone, like Android File Transfer did.
- **Connect over WiFi**: Optionally open a paired phone with no cable, through Android's Wireless debugging (Android 11 and later). Pair once by scanning a QR code; after that the phone opens whenever Wireless debugging is on and it's on the same network. Browsing, downloads, delete and Offload all work the same as over USB.
- **Browse like Finder**: Breadcrumbs, Finder-style selection (⌘-click, Shift-click, ⌘A), keyboard shortcuts, and a resizable sidebar showing each storage's usage, including SD cards.
- **Download files and folders**: Folders come down with everything in them, in the same structure. Large files work, including videos over 4 GB.
- **Offload**: Mark folders like DCIM/Camera, then one click moves every file in them to your Mac, in the same folders as on the phone, and clears them off the phone. It shows what will move and checks there's room first, and each file is only removed from the phone after its copy is checked.
- **Progress you can read**: Downloads and offloads show the current file, how much is done, the speed and the time left, and can be cancelled.
- **Right-click menu**: Download, copy names, add to Offload, reload, and delete files and folders on the phone.
- **Updates**: The App Store keeps Conduit up to date.
- **Settings as JSON**: Choose the download folder, show hidden files, and pick a light, dark or system theme. Edit settings as JSON, or import and export them.

## Getting Conduit

**[Get Conduit on the Mac App Store](APP_STORE_URL)**. It runs on Apple Silicon and Intel Macs with macOS 13 or later, and buying it is what pays for Conduit's development.

The source code is MIT licensed, so you're also free to build it yourself; see [Development](#development). Self-built copies don't get updates or support.

On the phone, unlock it and set its USB mode to **Transferring files** (swipe down from the top and tap the USB notification). If Android File Transfer is installed, quit it, or turn off its helper in *System Settings › General › Login Items*, so it doesn't grab the phone first.

### Connecting over WiFi

Connect over WiFi is off by default and needs Developer options on the phone:

1. On the phone, open *Settings › About phone* (under *Software information* on Samsung) and tap **Build number** seven times to turn on Developer options.
2. In *Settings › Developer options*, turn on **Wireless debugging**. The phone and the Mac need to be on the same WiFi network.
3. In Conduit, open *Settings › General*, turn on **Connect over WiFi** and click **Pair…**. On the phone, tap **Pair device with QR code** and scan the code Conduit shows, or use **Pair device with pairing code** and type the six digits.

That's needed once per phone. After that Conduit opens the phone whenever Wireless debugging is on, and switches to USB when you plug in a cable. Android turns Wireless debugging off when the phone changes networks, and often after a restart, so turn it back on when that happens; a Quick Settings tile for it helps. It can also get stuck: the switch shows on, but the phone doesn't appear and the Pair buttons are greyed out. Turning Wireless debugging off and back on fixes it, and Conduit suggests this when it's been waiting a while. The first time, macOS asks to let Conduit find devices on your local network.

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

### Building your own copy

```bash
bun run tauri build
```

The app and DMG land in `target/release/bundle/`. Local builds are ad-hoc signed. Release builds also make the archive for the GitHub updater, which needs an updater key; set `"createUpdaterArtifacts": false` in `src-tauri/tauri.conf.json` to build without one.

### Running checks

```bash
bun run build
```

```bash
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
```

### Icons

`app-icon.png` is the macOS squircle, made from the artwork in `scripts/icons/icon-source.png` with `scripts/icons/make-squircle.py` (needs Pillow). Regenerate the app icons from it with `sh scripts/icons.sh`.

## Publishing to the Mac App Store

`scripts/build-appstore.sh` builds the sandboxed App Store edition (`--features app-store`) as a signed `.pkg` for upload. `scripts/build-appstore.sh --local` makes a sandboxed test copy for this Mac. See [Mac App Store setup](docs/app-store.md).

The older Developer ID release workflow ([docs/macos-releases.md](docs/macos-releases.md)) no longer runs on tags; it can still be started by hand from the Actions tab.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for code style, required checks, and how to submit issues and pull requests.

## Support

The best way to support Conduit is to [buy it on the Mac App Store](APP_STORE_URL). You can also [sponsor on GitHub](https://github.com/sponsors/fylzero).

## License

MIT License - see [LICENSE](LICENSE) for details.

Copyright (c) 2026 RazorKode LLC
