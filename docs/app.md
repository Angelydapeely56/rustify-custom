# Change the app

Mystify is written in Rust. [Build from source](../README.md#build-from-source) has the commands to
get it running.

For anything bigger than a small fix, [suggest it](../README.md#suggest-a-feature) first, so you
don't put work into something that doesn't fit.

## Where things are

| Folder | What is in it |
| --- | --- |
| `crates/mystify` | The app: pages, menus, settings, themes, extensions |
| `crates/mystify-core` | Everything that talks to Spotify, and lyrics |
| `crates/mystify-player` | The queue and playback |
| `crates/mystify-audio` | Sound: decoding, equalizer, crossfade |
| `crates/mystify-proto` | Spotify's message formats |
| `crates/mystify-mobile` | What the Android app uses from `mystify-core`, and the remote control for Spotify |
| `android` | The Android app: its pages, and how it wakes Spotify |
| `vendor/rust-glass` | The library that draws the interface |

## Build the Android app

You need Rust, a JDK (17 or later) and the Android SDK with its NDK 27.2.12479018. `ANDROID_HOME` has
to point to the SDK.

```bash
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
cargo install cargo-ndk
cd android
./gradlew :app:assembleRelease
```

The APK is in `android/app/build/outputs/apk/release`. Android only installs an update that was signed
with the same key as before. To use your own key, set `MYSTIFY_KEYSTORE`, `MYSTIFY_KEYSTORE_PASSWORD`,
`MYSTIFY_KEY_ALIAS` and `MYSTIFY_KEY_PASSWORD`. Without them the build uses the debug key of your computer.

The tests also take a picture of every page and put them in `android/app/build/screens`:

```bash
cargo test --locked -p mystify-mobile
cd android && ./gradlew :app:testDebugUnitTest -Pmystify.abis=x86_64
```

The app does not contain the part that decodes songs from Spotify. Spotify's own app plays them.

## Fix or improve a translation

1. Open the file of your language in [`crates/mystify/src/i18n`](../crates/mystify/src/i18n), such as
   `de.json`.
2. Each line has the English text on the left and the translation on the right. Change only the right
   side.
3. Keep words in braces, such as `{path}`, exactly as they are. Mystify fills them in.

You can do this on GitHub with the pencil button, without building anything.

New text in the app needs a line in all 12 files. A test fails when one is missing.

## Open a pull request

1. Fork the repository and make a branch named after the change, such as `feat/sleep-timer` or
   `fix/queue-order`.
2. Keep it to one change.
3. Run the tests:

   ```bash
   cargo test --locked -p rust-glass -p mystify -p mystify-player -p mystify-audio
   ```

4. Say what changes for listeners. Add a screenshot if it can be seen.

Leave the lines in `LICENSE` and the `NOTICE.md` files as they are. They name whose work Mystify
builds on.
