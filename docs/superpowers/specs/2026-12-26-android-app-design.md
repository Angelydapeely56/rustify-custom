# Mystify for Android: design

**Why.** The owner wants the Mystify interface on a phone and never wants to look at another player.
The official Spotify app makes the sound in the background.

**Goals**
- Mystify is the only interface: sign-in, Home, Search, Library, albums, playlists, artists, player,
  queue, synced lyrics, devices.
- Playing a song starts Spotify on the same phone without showing it. Any other Connect device can be
  chosen instead.
- Music files on the phone play in Mystify itself, offline too, with lock screen controls.
- The Liquid Glass look of the desktop app, laid out for a phone.

**Non-goals (first version):** extensions, custom themes, equalizer, crossfade, DJ, listening stats,
podcast pages, Play Store release.

**Anti-goals**
- The part of `mystify-core` that decrypts Spotify's streams (`playplay`) must not be in the APK. So
  no Spotify playback by Mystify itself, and no Spotify downloads.
- The desktop app must not change its behavior.

**Constraints.** Android 8 (API 26) and up. Spotify installed; Premium for full control. Spotify shows
its own playback notification, which Android requires of an app that plays in the background; it is
also what gives Spotify songs their lock screen controls.

## Approaches
1. **Kotlin and Compose over the Rust core (picked).** Native typing, accessibility, gestures and
   media controls. Screens are written anew.
2. Port `rust-glass` to Android. Same look for free, but its widgets are for mouse and wide windows,
   and soft keyboard support in `winit` is thin.
3. Rewrite everything in Kotlin. Would duplicate thousands of tested lines of Spotify parsing.

## How it works
- `crates/mystify-mobile` is a `cdylib` over `mystify-core` with three JNI functions: `init`, `call`
  (operation and JSON in, JSON out) and `awaitState` (blocks until Connect state changes).
- `mystify-core` gets a `playback` feature, on by default, that covers `playplay` and everything that
  needs audio. The mobile crate turns default features off.
- The mobile Connect client only controls. It registers as a hidden device that cannot play. It shares
  `wire.proto` with the desktop app but not its receiver, which is tied to the desktop player.
- **Waking Spotify:** if this phone is not among the Connect devices, Mystify binds to Spotify's media
  browser service, which starts its process without a window, and waits for the device to appear. If
  that fails, it sends Spotify a media button "play". If that fails too, it says so and offers a button
  that opens Spotify once.
- "This phone" is the Connect phone whose name or model matches the phone, or the one the listener
  chose. A lone phone that does not match is never assumed: it could be someone else's.
- The login is encrypted with a key that the Android Keystore wraps.
- Fonts: Inter (OFL). The Spotify fonts of the desktop app are not bundled.
- Glass: `io.github.kyant0:backdrop`; plain translucent panels below Android 12.
