export interface ChangelogRelease {
  version: string;
  date: string;
  notes: string[];
}

/* Newest first. Add an entry with every version bump. */
export const CHANGELOG: ChangelogRelease[] = [
  {
    version: "0.1.0",
    date: "November 29, 2026",
    notes: [
      "First version. Plug in an Android phone over USB, set its USB mode to Transferring files, and Conduit shows its storage.",
      "Browse folders with breadcrumbs, select files like in Finder (⌘-click, Shift-click, ⌘A) and download them with Download, a double-click or Return. Downloads show progress and can be cancelled.",
      "Large files work, including videos over 4 GB.",
      "If another app is holding the phone, such as Android File Transfer, Photos or Image Capture, Conduit says which to quit.",
      "A title bar like Lockshot, Recon and Shipyard: the version opens this change log, and the cog, or Settings… (⌘,) in the Conduit menu, opens Settings. Click either again, or press Escape, to go back to your files.",
      "Settings: choose the download folder, show hidden files, and pick a light, dark or system theme. Edit them as JSON, or import and export them as a file.",
    ],
  },
];
