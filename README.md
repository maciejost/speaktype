# BM Speak

Offline voice dictation for macOS. Hold a key, speak, let go, and the text lands where your cursor is. Speech is transcribed on your Mac, and nothing is sent anywhere.

It works **without Accessibility access**, which managed Macs often block:

| | With Accessibility | Without Accessibility |
| --- | --- | --- |
| Hotkey | fn (or any single modifier key) | ⌃⇧Space, or any custom shortcut |
| Result | Pasted into the focused app | Copied to the clipboard; press ⌘V |

BM Speak checks this automatically. If Accessibility is granted later, it switches back to fn and auto-paste without a restart.

## Model and languages

BM Speak transcribes **Norwegian and English** with one model, **Whisper Large v3 Turbo** (compressed, 547 MB), the best balance of speed and accuracy for both. It ships inside the app together with its Neural Engine encoder, so nothing is downloaded and BM Speak works fully offline. The first launch takes a minute or two while macOS prepares the model for the Neural Engine; after that it starts quickly. Under Settings you choose Norwegian, English, or detection, which picks one of the two for each dictation.

Developer vocabulary lives in [`desktop/src-tauri/glossary.txt`](desktop/src-tauri/glossary.txt): about 650 frontend, Java backend and DevOps terms. Whisper is primed with your Dictionary words and the terms at the top of the file. Terms with a distinctive spelling are also corrected after transcription, so "type script", "nodejs" and "at get mapping" become "TypeScript", "Node.js" and "@GetMapping". Edit the file and rebuild to change it. Filler words ("um", "øh") are always removed, and a lone trailing period is dropped when you dictate just a word, link or email.

## Permissions

BM Speak doesn't need any privacy settings changed, admin rights or MDM exceptions:

| Permission | Needed? |
| --- | --- |
| Microphone | Yes. macOS asks the first time you dictate; just click **Allow**. |
| Accessibility | No. Optional, for fn and auto-paste. |
| Input Monitoring | No |
| Screen Recording, Full Disk Access, Automation | No |
| Admin password | No. Drag the app to Applications, or run it from anywhere. |

It doesn't go online at all.

## Build

Requires macOS 13+, Xcode Command Line Tools, Node 22+, Rust and CMake:

```sh
xcode-select --install
brew install cmake node
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Then:

```sh
cd desktop
npm install
npm run app        # run with live reload
npm run app:build  # build src-tauri/target/release/bundle/macos/BM Speak.app (~1.8 GB)
npm run app:zip    # the same, plus BM Speak.zip next to it for sharing
```

The first build downloads the speech model (547 MB) and its Neural Engine encoder (1.1 GB) into `src-tauri/resources/models/` and checks their SHA-256. They aren't in git, since they're too large.

## Install

There's no `.dmg`. Put `BM Speak.app` in `~/Applications` (your own Applications folder, no admin rights needed) and open it:

```sh
mkdir -p ~/Applications
cp -R "src-tauri/target/release/bundle/macos/BM Speak.app" ~/Applications/
open ~/Applications/"BM Speak.app"
```

From the zip: double-click it, then move `BM Speak.app` to `~/Applications`. The app isn't signed by Apple, so a downloaded copy is blocked the first time. Allow it under **System Settings → Privacy & Security → Open Anyway**, or clear the download flag:

```sh
xattr -dr com.apple.quarantine ~/Applications/"BM Speak.app"
```

## Check

```sh
cd desktop
npm run typecheck && npm test
cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

## Layout

- `desktop/src/`: the UI (React). Design tokens live in `src/styles/globals.css`.
- `desktop/src-tauri/src/`: the app core (Rust): audio, transcription, dictation, paste, history.
- `desktop/src-tauri/src/platform/`: macOS specifics: hotkey event tap, permissions, paste shortcut.

## License

MIT, see [LICENSE](LICENSE).
