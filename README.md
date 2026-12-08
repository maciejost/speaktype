# BM Speak

Offline voice dictation for macOS. Hold a key, speak, let go, and the text lands where your cursor is. Speech is transcribed on your Mac, and nothing is sent anywhere.

It works **without Accessibility access**, which managed Macs often block:

| | With Accessibility | Without Accessibility |
| --- | --- | --- |
| Hotkey | fn (or any single modifier key) | ⌃⇧Space, or any custom shortcut |
| Result | Pasted into the focused app | Copied to the clipboard; press ⌘V |

BM Speak checks this automatically. If Accessibility is granted later, it switches back to fn and auto-paste without a restart.

## Models and languages

BM Speak transcribes **Norwegian and English**. Under Settings you choose Norwegian, English, or detection, which picks one of the two for each dictation.

| Model | Best for | Download |
| --- | --- | --- |
| NB-Whisper Large (compressed) | Norwegian, from the National Library of Norway | 1.0 GB |
| Whisper Large v3 Turbo (compressed) | Norwegian and English, fast | 547 MB |
| Parakeet v2 | English, fastest | 631 MB |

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

It doesn't go online either, except to download a speech model when you ask it to.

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
npm run app:build  # build src-tauri/target/release/bundle/macos/BM Speak.app
npm run app:zip    # the same, plus BM Speak.zip next to it for sharing
```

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
- `desktop/src-tauri/src/`: the app core (Rust): audio, transcription engines, dictation, paste, history, models.
- `desktop/src-tauri/src/platform/`: macOS specifics: hotkey event tap, permissions, paste shortcut.

## License

MIT, see [LICENSE](LICENSE).
