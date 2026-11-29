# Selling Conduit on the Mac App Store

The App Store edition is the same app built with `--features app-store` and
`src-tauri/tauri.appstore.conf.json`. Compared to the Developer ID build it:

- runs in the App Sandbox (`src-tauri/Conduit.appstore.entitlements`): USB,
  network for Connect over WiFi, the Downloads folder, and folders picked in a
  panel, kept across restarts with a security-scoped bookmark (`sandbox.rs`)
- has no GitHub updater: no Check for Updates in the menu, the Change Log
  or Settings (`VITE_APP_STORE=1`, `src/edition.ts`)
- registers its login item with `SMAppService` instead of a Launch Agent
- uses the bundle ID `com.razorkode.conduit`, separate from the free build's
  `com.conduit.app`, so both can be installed side by side

Steps 1–5 are done once. After that, each release is steps 6–8.

## 1. Paid Apps Agreement (do this first, it takes days)

In [App Store Connect](https://appstoreconnect.apple.com) → **Business**, accept
the **Paid Apps Agreement** and fill in bank account and tax forms. Apple won't
sell a paid app until this shows as **Active**.

## 2. Certificates

In [Certificates, Identifiers & Profiles](https://developer.apple.com/account/resources/certificates/list),
click **+** and create both of these with a certificate signing request from
Keychain Access (Certificate Assistant → Request a Certificate From a
Certificate Authority). Download each one and double-click it to install:

- **Apple Distribution**: signs the app
- **Mac Installer Distribution**: signs the `.pkg`. Keychain shows it as
  *3rd Party Mac Developer Installer: RazorKode LLC*

Check: `security find-identity -v` should list both.

## 3. App ID

**Identifiers → + → App IDs → App**, platform **macOS**, explicit bundle ID
`com.razorkode.conduit`, description "Conduit". No extra capabilities are needed.

## 4. Provisioning profile

**Profiles → + → Mac App Store Connect** (under Distribution), choose the App ID
above and the Apple Distribution certificate. Download it and save it as:

```
appstore/Conduit.provisionprofile
```

`appstore/` is in `.gitignore`.

## 5. The App Store listing

App Store Connect → **Apps → + → New App**:

- Platform **macOS**, bundle ID `com.razorkode.conduit`, SKU `conduit-mac`
- Name: "Conduit" may be taken. Something like *Conduit: File Transfer* works too.
  Keep "Android" out of the **name** (trademark review). Put it in the **subtitle**,
  e.g. *Move files from your Android phone*, and in keywords:
  `android,file transfer,mtp,phone,photos,usb,samsung,pixel,transfer,backup`
- Category **Utilities**. Price: **$9.99** is a good start (Pricing and Availability)
- **App Privacy**: *Data Not Collected*. Conduit has no analytics or accounts
- Privacy policy URL (required): a short page saying Conduit collects no data
- Screenshots at 2880×1800 or 1440×900: the file browser, Offload, Settings

**App Review notes** matter here, because reviewers often don't have an Android phone.
Say so up front and link a short screen recording of you plugging in a phone,
browsing, and downloading:

> Conduit transfers files from Android phones over USB (MTP), which macOS
> doesn't support natively. Testing it needs an Android phone set to "File
> transfer" mode. A demo video is here: <link>. Connect over WiFi is optional
> and uses Android's Wireless debugging (Developer options).

## 6. Build

Bump the version in `src-tauri/tauri.conf.json`, `package.json` and `Cargo.toml`
first if this version number was already uploaded. Then:

```bash
scripts/build-appstore.sh
```

This builds a universal (Apple Silicon + Intel) app, signs it with the
profile's identifiers, checks the signature, and writes
`target/appstore/Conduit-<version>.pkg`.

To check the sandbox on this Mac first, without certificates:

```bash
scripts/build-appstore.sh --local
```

## 7. Upload

Install [Transporter](https://apps.apple.com/app/transporter/id1450874784),
sign in, drag in the `.pkg` and click **Deliver**. The build shows up in App
Store Connect under the app's build list after processing (about 15–60 minutes).

## 8. Submit

Pick the build on the version page and click **Add for Review**. First reviews
usually take 1–3 days.

## After approval

- Replace every `APP_STORE_URL` in `README.md` with the app's apps.apple.com link
- Swap the Conduit download button on philiptheobald.com/projects for the App Store link
- Remove the Conduit cask from the `fylzero/homebrew-tap` repository
- Decide whether to leave the old free DMGs on GitHub releases (existing
  installs keep working either way, and they stop getting updates)
