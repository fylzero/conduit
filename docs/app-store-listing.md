# App Store listing: Conduit: Android File Transfer

Copy each block into App Store Connect. Character limits are Apple's.

## Name (30)

```
Conduit: Android File Transfer
```

## Subtitle (30)

```
Move phone files to your Mac
```

## Promotional text (170, can change any time without review)

```
Plug in your Android phone and your files are right there. Browse like Finder, download whole folders, and offload your camera roll in one click.
```

## Description (4000)

```
macOS has no built-in way to talk to Android phones, and Google's Android File Transfer app is going away. Conduit fills the gap: plug in your phone, and its files open on your Mac.

PLUG IN AND GO
Conduit notices when you connect or disconnect a phone. If the phone is locked or set to charging only, it shows exactly how to allow file access, then opens your files as soon as you do.

BROWSE LIKE FINDER
Breadcrumbs, Finder-style selection (⌘-click, Shift-click, ⌘A), keyboard shortcuts, and a sidebar showing each storage's free space, including SD cards.

DOWNLOAD ANYTHING
Download single files, many files, or entire folders with everything inside. Large files work too, including videos over 4 GB.

OFFLOAD IN ONE CLICK
Pick folders like your camera roll, and Conduit moves every file to your Mac in the same folder structure, then clears them off the phone. It checks there's room first, and each file is only removed from the phone after its copy on your Mac is verified.

PROGRESS YOU CAN READ
See the current file, how much is done, the speed and the time left. Cancel any time.

OPEN WHEN YOU PLUG IN
Optionally have Conduit start at login and open whenever you connect a phone.

CONNECT OVER WIFI
Optionally open a paired phone without a cable, using Android's Wireless debugging (Android 11 and later).

PRIVATE BY DESIGN
No accounts, no tracking, no cloud. Your files go straight from your phone to your Mac.

Works with Android phones that support file transfer (MTP) over USB, including Samsung Galaxy, Google Pixel, OnePlus, Motorola and more. On the phone, choose "File transfer" when you plug in.
```

## Keywords (100, comma separated, no spaces needed)

The name's words (conduit, android, file, transfer) already count, so they're not repeated.

```
mtp,phone,usb,photos,videos,backup,offload,copy,import,sd card,wireless,mobile,files,camera roll
```

## Category

Primary: **Utilities**. Secondary: **Productivity**.

## Price

**$9.99** (one-time). Availability: all countries except **China mainland**, which now requires a separate security assessment filing.

## Support URL

```
https://github.com/fylzero/conduit/issues
```

## Privacy Policy URL

Publish `docs/privacy.md` (push it to GitHub, or put the same text on philiptheobald.com), then use that link, e.g.:

```
https://github.com/fylzero/conduit/blob/main/docs/privacy.md
```

## App Privacy (the questionnaire)

Answer **"No, we do not collect data from this app."** Conduit has no analytics, accounts or servers.

## Age rating

Answer **None/No** to everything. Result: 4+.

## Copyright

```
2026 RazorKode LLC
```

## Version

Set the App Store version to **1.1.0** so it matches the build.

## App Review notes

```
Conduit transfers files between a Mac and an Android phone over USB using MTP, which macOS does not support natively. No account or login is needed.

To test: connect an Android phone with a USB cable, unlock it, and choose "File transfer" in the USB notification. Conduit opens the phone's storage, where you can browse, download files and folders, delete files, and use Offload.

If you don't have an Android phone available, this video shows the full flow: <VIDEO LINK>

Optional features:
- "Open automatically when phone is connected" registers a login item with SMAppService.
- "Connect over WiFi" uses Android's Wireless debugging (Developer options), found over Bonjour on the local network.

Entitlements: USB device access (MTP), outgoing network connections (WiFi connection to the phone, and Bonjour discovery through the system), Downloads folder and user-selected folders (where files are saved), app-scoped bookmarks (to remember the chosen download folder).
```

## Screenshots

Mac screenshots must be 16:10, one of: 1280×800, 1440×900, 2560×1600, 2880×1800. Up to 10. Suggested:

1. File browser with a phone's DCIM folder open
2. Download progress panel
3. Offload plan dialog
4. Settings (General)
5. Connect over WiFi pairing QR code
