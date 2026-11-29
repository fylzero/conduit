<p align="center">
  <img src="app-icon.png" alt="Conduit" width="240" height="240">
</p>

<h1 align="center">Conduit</h1>

<p align="center">
  Move files between your Mac and your Android phone over USB.
</p>

macOS has no built-in support for MTP, the protocol Android phones use for file
transfer. Conduit fills that gap: plug in your phone, browse its storage, and
drag files in and out.

> **Status:** early development. Browsing and downloading work; uploads are next.

## Platform

macOS only. Windows and most Linux desktops already support MTP in their file
managers.

## Layout

```
mtp-core/    Rust library: USB + MTP protocol, no UI dependencies
src-tauri/   Tauri app shell (Rust), depends on mtp-core
src/         Vue frontend
```

## Development

Requirements: Rust (stable), [Bun](https://bun.sh), Xcode Command Line Tools.

```bash
bun install
bun run tauri dev
```

## License

[MIT](LICENSE)
