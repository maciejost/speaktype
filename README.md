# SpeakType

Offline voice dictation for macOS. Hold a key, speak, let go, and the text lands where your cursor is. Speech is transcribed on your Mac, and nothing is sent anywhere.

This is a private, macOS-only fork. It works **without Accessibility access**, which managed Macs often block:

| | With Accessibility | Without Accessibility |
| --- | --- | --- |
| Hotkey | fn (or any single modifier key) | ⌃⇧Space, or any custom shortcut |
| Result | Pasted into the focused app | Copied to the clipboard; press ⌘V |

SpeakType checks this automatically. If Accessibility is granted later, it switches back to fn and auto-paste without a restart. Microphone access is always required.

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
npm run app:build  # build SpeakType.app and a .dmg into src-tauri/target/release/bundle
```

To design screens without the native app, run `npm run dev` and open http://localhost:1420. The UI uses sample data (add `?theme=dark` or `?onboarding=1`).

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

## Staying in sync with upstream

```sh
git fetch upstream && git merge upstream/main
```

## License

MIT, see [LICENSE](LICENSE).
