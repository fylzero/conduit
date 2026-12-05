export interface ChangelogRelease {
  version: string;
  date: string;
  notes: string[];
}

/* Newest first. Add an entry with every version bump. */
export const CHANGELOG: ChangelogRelease[] = [
  {
    version: "1.2.0",
    date: "December 4, 2026",
    notes: [
      "Settings has a new Toast position setting, under Appearance. Pick any of nine spots in the window, from the corners to the center, for messages like “Copied” to pop up; choosing one shows a sample there. Toasts still start at the bottom left.",
    ],
  },
  {
    version: "1.1.1",
    date: "December 1, 2026",
    notes: [
      "A new app icon.",
      "Connect over WiFi finds phones through macOS's own Bonjour service, so Conduit no longer listens on the network itself.",
      "If a phone doesn't show up over WiFi after a while, the waiting screen explains that Wireless debugging can get stuck and how to fix it: turn it off and back on. The pairing window says the same when the phone's Pair buttons are greyed out.",
    ],
  },
  {
    version: "1.1.0",
    date: "November 29, 2026",
    notes: [
      "Updates: Conduit looks for a new version when it starts and every few hours, sends a notification when one is ready, and asks before installing it. An arrow in the tab bar shows an update is waiting. Check for Updates is in the Change Log and the Conduit menu, and Check for updates automatically (Settings → General) turns the automatic checks off.",
    ],
  },
  {
    version: "1.0.0",
    date: "November 29, 2026",
    notes: [
      "Connect over WiFi (Settings → General): open your phone without a cable, through Android's Wireless debugging (Android 11 and later, with Developer options on). Click Pair… and scan the QR code with the phone's Pair device with QR code, or type its six-digit pairing code. After that, the phone opens whenever Wireless debugging is on and it's on the same network, with a WiFi badge beside its name. Browsing, downloads, delete and Offload work the same as over USB, and plugging in a cable switches to USB.",
      "The waiting screen has a Connect over WiFi instead… button to set it up.",
    ],
  },
  {
    version: "0.1.0",
    date: "November 29, 2026",
    notes: [
      "First version. Plug in an Android phone over USB, set its USB mode to Transferring files, and Conduit shows its storage.",
      "Conduit notices on its own when you plug a phone in or unplug it, so there's nothing to click. If the phone is locked or still set to charging only, Conduit shows how to allow file access, and the storage appears as soon as you do, and if another app is holding the phone, Conduit keeps trying until it's free.",
      "Browse folders with breadcrumbs, select files like in Finder (⌘-click, Shift-click, ⌘A) and download them with Download, a double-click or Return. Downloads show progress and can be cancelled.",
      "Large files work, including videos over 4 GB.",
      "Offload: select folders like DCIM/Camera and click Add to Offload beside Download, or right-click them. Then one click on Offload in the sidebar moves every file in them to your download folder, in the same folders as on the phone, and clears them off the phone. It shows what will move and checks there's room on your Mac first; each file is only removed from the phone after its copy is checked, and the folders stay. Hidden files and folders like .thumbnails are left alone, and a file the phone won't hand over stays put without stopping the rest. Your Offload folders are saved in settings.json, and listed in Settings.",
      "Open automatically when phone is connected (Settings → General): Conduit starts at login and opens when you plug in a phone, like Android File Transfer used to. If Android File Transfer's helper is still installed, Settings points you to Login Items to turn it off.",
      "Downloads and offloads show a progress panel with the current file, how much is done, the speed and the time left.",
      "Select folders as well as files and click Download: folders come down with everything in them, subfolders and all, in the same structure.",
      "Right-click a file or folder, or a selection, to Download it, copy its name, Reload the list, or Delete it; right-click empty space below the list to Reload. Deleting asks first, takes a folder with everything in it, and can't be undone. ⌘⌫ deletes the selection too.",
      "Each storage shows how full it is. Drag the sidebar's right edge to make it wider or narrower; double-click the edge to reset it.",
      "If another app is holding the phone, such as Android File Transfer, Photos or Image Capture, Conduit says which to quit.",
      "A tab bar like Lockshot, Recon and Shipyard: the version opens this change log, and the cog, or Settings… (⌘,) in the Conduit menu, opens Settings, each in a tab. Close a tab with its ×, ⌘W or Escape; your files show again once no tabs are open.",
      "Settings: choose the download folder, show hidden files, and pick a light, dark or system theme. Edit them as JSON, or import and export them as a file.",
    ],
  },
];
