# Clipb

English | [简体中文](README.zh-CN.md)

A small clipboard history for macOS and Windows. It stays out of the way in the menu bar (or system tray) until you need it. Everything is kept on your computer: no account, no cloud, no telemetry.

Built with Tauri 2, React, TypeScript, Rust and SQLite.

> **Status:** developed and tested on macOS. The Windows version shares the same code but has not been tested on a real machine yet.

## Install

Download the latest version from the [Releases page](https://github.com/AI4Alpha/clipb/releases).

- **macOS 11 or later (Apple silicon and Intel):** open the `.dmg` and drag Clipb to Applications. Clipb is not notarized by Apple, so macOS blocks it the first time. Try to open it once, then go to **System Settings → Privacy & Security** and click **Open Anyway**. Alternatively, run `xattr -dr com.apple.quarantine /Applications/Clipb.app`.
- **Windows (experimental):** run the `.exe` installer. If SmartScreen appears, choose **More info → Run anyway**.

There are no automatic updates. To update, quit Clipb and install the new version over the old one.

## Features

- **Saves what you copy:** text, rich text, images and files.
- **Quick list:** click the menu bar icon for a compact list with search. Pick an item and it is pasted into the app you were using.
- **Main window:** browse, search, copy and delete the whole history, and change settings.
- **Keyboard:** `⌘⇧V` (macOS) or `Ctrl+Shift+V` (Windows) opens the main window. Use `↑` `↓` to select, `Enter` to copy, and `Esc` to clear the search and then close.
- **Unobtrusive:** can launch at login without showing a window. On macOS, the Dock icon appears only while the main window is open.
- **Your choice of history size:** 500 to 10,000 items, a custom number, or never delete. Settings show how much disk space is used, and deleting items frees it immediately.
- **English and Simplified Chinese:** follows the system language, or choose one in Settings.

## Using Clipb

1. Start Clipb and copy something. It appears in the history within a second.
2. Click the menu bar icon, then click an item to paste it, or use the main window to copy it.
3. Closing the window only hides it. To quit, choose **Quit Clipb** at the bottom of the quick list.

Before copying something sensitive, choose **Pause recording** in the quick list, or turn off **Record clipboard** in Settings. Anything copied while paused is not saved later.

### Auto-paste on macOS

Picking an item in the quick list pastes it by pressing `⌘V` for you, which needs permission from macOS. Without it, the item is still copied and you can paste it yourself.

1. Click **Allow** in the quick list or in Settings. System Settings opens.
2. Turn on Clipb in the list. If it isn’t listed, click **+** and add it from Applications.

On macOS 27.3 and later the page is called **System & App Protection Override** instead of **Accessibility**. Clipb always has to be added by hand there, with access to all apps.

Clipb is not signed with a developer certificate, so macOS ties the permission to one exact build. **After each update you have to allow it again**, even if the old entry still looks enabled. Clicking **Allow** removes that outdated entry first.

Clipb pastes only when the app you were using is in front again. If that fails, the item stays on the clipboard and the reason is shown at the top of the quick list. On Windows, the focused control must also identify itself as an editable text field. Clipb never presses Enter, but some apps, such as terminals, may run pasted lines on their own.

### Launch at login

Turn it on in Settings; no administrator rights are needed. The switch reflects the system’s own setting, so removing Clipb from the login items also turns it off here.

The login item stores the full path of the app. If you move Clipb, turn the setting off and on again. Don’t enable it while running a development build.

## What gets saved

| Copied     | Saved                                                  | Limit                        |
| ---------- | ------------------------------------------------------ | ---------------------------- |
| Text       | The full text, including spaces and line breaks        | 1 MB; longer text is skipped |
| Formatting | HTML and RTF (HTML only on Windows), unless turned off | 5 MB each; then text only    |
| Images     | The full image and a small thumbnail                   | 50 MB as PNG; then skipped   |
| Files      | Their location only, never their contents              | —                            |

- When one copy contains several kinds, only one is saved: files first, then text, then images. Table cells are therefore saved as text.
- Files that were moved or deleted can no longer be copied from the history.
- Copying the same thing again moves it to the top instead of adding a duplicate.
- Clipb checks the clipboard twice a second. If you copy several things within half a second, only the last one may be saved.
- On macOS, content that apps mark as concealed, transient or auto-generated is skipped. Most password managers do this, but not every app does.

## Privacy and data

The history is stored **unencrypted**, in a folder that only your user account can read on macOS:

- macOS: `~/Library/Application Support/dev.ai4a.clipb/`
- Windows: `%APPDATA%\dev.ai4a.clipb\`

To back it up, quit Clipb and copy the whole folder. Early versions used `com.clipb.desktop`; that folder is moved automatically the first time a newer version starts.

Outside this folder, Clipb writes only the following, none of which contains clipboard content:

- The login item, if enabled: `~/Library/LaunchAgents/Clipb.plist` on macOS, or the `Clipb` value under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` on Windows.
- The chosen language, in the web view’s own storage.

Deleting items does not clear the system clipboard, and does not remove copies from your backups.

## Development

You need Node.js 22, npm and Rust. The Rust version is pinned in `rust-toolchain.toml`.

- **macOS:** install the Xcode Command Line Tools with `xcode-select --install`.
- **Windows:** install Visual Studio Build Tools with the “Desktop development with C++” workload, and the WebView2 Runtime. See the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```sh
npm ci
npm run desktop
```

`npm run dev` shows only the interface in a browser, without access to the clipboard.

### Checks

```sh
npm run build
npm test
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --locked -- -D warnings
npx playwright install chromium
npm run test:ui
```

`npm test` covers storage, migration, images, formatting and change detection. `npm run test:ui` tests the interface in a browser with a simulated backend. The global shortcut, clicking the menu bar icon, auto-paste and launch at login have to be tried by hand.

### Adding a language

All interface text is in `src/i18n.ts`. Translate the `zh` object into a new one and add it to `languages`; TypeScript reports anything missing. Then add the language to `CFBundleLocalizations` in `src-tauri/Info.plist`. The backend sends only message codes, so it needs no changes.

### Code overview

| Path                         | Purpose                                                     |
| ---------------------------- | ----------------------------------------------------------- |
| `src/App.tsx`                | Main window and settings                                    |
| `src/TrayPanel.tsx`          | Quick list                                                  |
| `src/useHistory.ts`          | Loading and refreshing, shared by both windows              |
| `src/ItemContent.tsx`        | How text, images and files look in a list                   |
| `src/richText.ts`            | Reads styles from copied HTML without running or loading it |
| `src/i18n.ts`                | Translations                                                |
| `src/api.ts`                 | The commands the interface can call                         |
| `src-tauri/src/lib.rs`       | Startup, commands and the clipboard monitor                 |
| `src-tauri/src/clipboard.rs` | Reading and writing each kind of content                    |
| `src-tauri/src/store.rs`     | SQLite storage                                              |
| `src-tauri/src/tray.rs`      | Menu bar icon and placement of the quick list               |
| `src-tauri/src/paste/`       | Permission and auto-paste for each system                   |

## Building

Run these on the system you are building for. The results are in `src-tauri/target/release/bundle/`.

```sh
npm run desktop:build -- --bundles app    # macOS app
npm run desktop:dmg                       # macOS disk image
npm run desktop:build -- --bundles nsis   # Windows installer
```

Use `desktop:dmg` rather than Tauri’s own `dmg` bundle. Tauri’s version lays out the image by controlling Finder, which opens a window and can leave a mounted volume behind that breaks later builds. `scripts/make-dmg.sh` writes the layout directly instead; adjust it in `appdmg.json`. It needs `SetFile`, `Rez`, `DeRez` and `sips` from the Xcode Command Line Tools.

`desktop:dmg` builds one app for both Apple silicon and Intel. macOS builds are signed ad hoc, not with a Developer ID, and are not notarized. The ad-hoc signature is still needed so that macOS can match the login item to the app.

### Releasing

Set the new version in `package.json`, merge it into `main`, then push a matching tag. GitHub Actions runs all checks, builds the macOS disk image and the Windows installer, and publishes them on the Releases page with the text in `.github/release-notes.md`. Tags with a suffix, such as `v0.2.0-beta.1`, become pre-releases. To test the builds without publishing, run the workflow by hand from the Actions tab.

```sh
git switch main
git pull --ff-only origin main
git tag -a v0.1.0 -m "Release v0.1.0"
git push origin v0.1.0
```

## License

[MIT](LICENSE)
