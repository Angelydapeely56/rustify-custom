# Android App Implementation Plan

**Goal:** An installable APK with the Mystify interface that controls Spotify in the background.

**Architecture:** Compose app in `android/`, Rust `cdylib` in `crates/mystify-mobile`, JSON over JNI.

**Spec:** `docs/superpowers/specs/2026-12-26-android-app-design.md`

## Global Constraints
- minSdk 26. Application id `app.mystify.android`. ABIs `arm64-v8a`, `armeabi-v7a`, `x86_64`.
- No symbol, resource or endpoint of `playplay` in the native library.
- Desktop tests stay green: `cargo test --locked -p rust-glass -p mystify -p mystify-player -p mystify-audio`.
- Tokens never reach logs or error text.

## Review Focus
- No Spotify installed, or not signed in there: a clear message, never a silent tap.
- Two phones on the account: never start music on the wrong one.
- Session expires or is revoked: back to sign-in, not an endless error.
- Connection drops while playing: position keeps counting, commands say they failed.
- Empty library, missing cover, no lyrics, song unavailable: a plain state, no crash.

## Tasks
- [ ] **1. Core without playback.** `mystify-core` feature `playback` (default); data folder override
  `user_data::set_data_home(PathBuf)`; `login::set_storage_key([u8; 32])` with AES-256-GCM.
  Tests: sealed file round trip, wrong key fails, no plain token on disk. `cargo check -p mystify-core
  --no-default-features` passes.
- [ ] **2. Mobile crate.** `connect.rs` (views, commands, reconnect), `api.rs` (operations), `lib.rs`
  (JNI). Tests: cluster to JSON, play command shape, optimistic updates, error redaction.
- [ ] **3. Android project.** Gradle, Rust build task, `Core.kt` bridge, models. Tests: decoding of
  JSON written by the Rust crate; choosing "this phone".
- [ ] **4. Playback.** `SpotifyWaker`, `PlaybackController`, `LocalPlayerService`. Tests: wake order
  and its fallbacks with fakes.
- [ ] **5. Interface.** Theme, glass, all screens. Screenshot tests with invented data.
- [ ] **6. Finish.** APK, check of the native library, docs, run on an emulator if it boots.
