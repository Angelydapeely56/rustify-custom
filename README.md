<div align="center">

<img src="assets/logo-256.png" width="96" alt="Mystify logo">

# Mystify

**A fast, native Windows player for your Spotify library and local music, built in Rust.**

[![Latest release](https://img.shields.io/github/v/release/Angelydapeely56/Mystify?style=flat-square&color=b69aff&label=release)](https://github.com/Angelydapeely56/Mystify/releases/latest)
[![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20%2F%2011-3787e5?style=flat-square)](#install)
[![Built with Rust](https://img.shields.io/badge/built%20with-Rust-dea584?style=flat-square)](#build-from-source)
[![MIT license](https://img.shields.io/badge/license-MIT-48c6a9?style=flat-square)](LICENSE)
[![Support on Ko-fi](https://img.shields.io/badge/Ko--fi-Support%20Mystify-ff5e5b?style=flat-square&logo=ko-fi&logoColor=white)](https://ko-fi.com/livasky)

[**Download for Windows**](https://github.com/Angelydapeely56/Mystify/releases/latest) · [**Donate on Ko-fi**](https://ko-fi.com/livasky) · [What's new](RELEASE_NOTES.md) · [Features](#features) · [Extensions](#extensions) · [Make a theme](docs/themes.md) · [Build from source](#build-from-source)

</div>

<p align="center">
  <img src="docs/images/home.webp" alt="Mystify Home page in Liquid Glass look">
</p>

Mystify puts your music, synced lyrics, queue, Friend Activity, and listening stats in one native window. Pin your library beside an album, unpin it to auto-hide on hover, resize the right panel to fit your workflow, or switch to the mini-player while you work. The interface renders directly on the GPU in Rust — with no Electron, no Chromium, and fast startup.

## Support Mystify

> Mystify is free and open-source. If you enjoy using it and want to support ongoing development, you can leave a voluntary tip on Ko-fi — all features stay free for everyone.
>
> [![Support Mystify on Ko-fi](https://img.shields.io/badge/Support%20Mystify%20on-Ko--fi-ff5e5b?style=for-the-badge&logo=ko-fi&logoColor=white)](https://ko-fi.com/livasky)

## What's new in 0.6.11

| Highlight | How it works |
| --- | --- |
| **Resizable Fullscreen Cover & Lyrics** | Drag the divider between the cover and lyrics in fullscreen / expanded player mode to enlarge the cover and shrink lyrics (double-click to reset). When a track has no lyrics, the cover automatically centers and grows larger. |
| **Detailed in-app What's New changelog** | The "Mystify updated" dialog now shows the full, structured release notes right inside the app. |
| **Lower CPU, GPU, RAM & disk usage** | Linear-time audio limiter, paused background animations & lower idle repaint rates, tray VRAM eviction, bounded caches, and automatic cleanup of stale update files. |
| **Reliable Windows startup (DX12 fix)** | Defaults DX12 shader compilation to FXC so an incompatible `dxcompiler.dll` from another app on `PATH` won't crash Mystify on launch. |
| **Native Friend Activity with clickable links** | Open **Listening activity** from the bottom bar's `...` menu (or drag it onto any of the 3 player bar button slots!) to see what friends are playing in real time — click a friend's avatar/name, track title, artist, or playlist/album context independently. |
| **Touchscreen support & clean Loud limiter** | Native touch scrolling, slider dragging, and long-press menus paired with a peak-aware Loud normalizer and smooth zero-latency limiter. |

See [RELEASE_NOTES.md](RELEASE_NOTES.md) for the full changelog.

## Install

1. Open [the latest release](https://github.com/Angelydapeely56/Mystify/releases/latest). Download **Mystify-\*-Setup.exe** to install or **Mystify-\*-Portable.exe** to run without installing.
2. Windows builds are unsigned. In PowerShell, verify the download by comparing its hash with the matching line in **SHA256SUMS.txt** on the release page (discard the file if they differ):
   ```powershell
   Get-FileHash -Algorithm SHA256 -LiteralPath '.\Mystify-0.6.11-Setup.exe'
   ```
3. Run the verified file, sign in with Spotify, and select **This computer** in Devices for local playback. Some features require Spotify Premium.

**Upgrading from an earlier Stopify build?** Mystify automatically hands off to/from previous `Stopify.exe` instances and migrates your existing profile to `%LOCALAPPDATA%\mystify` on first launch if that folder is free. Installed and portable builds share that profile.

**On Linux or macOS?** Official builds are Windows-only for now — see [Platform support & running on Linux](#linux-build-from-source) or [building on macOS](#macos-build-from-source).

## Make it yours

| Appearance | Listening | Discovery |
| --- | --- | --- |
| Choose **Liquid Glass** or the flat **Mystify** layout. Customize glass quality, zoom, custom wallpapers/backgrounds, and colors. | Tune the 6- or 12-band equalizer with a live frequency spectrum, set smart crossfade up to 12 seconds, and save volume & EQ per audio output. | Customize Home sections, try **Quick discover** clip previews, follow new releases from your artists, and revisit forgotten favorites. |
| [Create and share a theme](docs/themes.md) | [Pick a shuffle style](#choose-a-shuffle-style) | [Explore history & recaps](#listening-history-and-privacy) |

Open **Settings → Appearance → New theme** to customize colors, fonts, spacing, and corners with a live preview, or drop a shared theme file directly onto the window. Both layouts support custom backgrounds, and **Automatic themes** lets you schedule day/night presets or follow Windows.

<p align="center">
  <img src="docs/images/spotify.webp" alt="Album view in the flat Mystify layout">
</p>

<p align="center">
  <img src="docs/images/themes.webp" alt="Themes and appearance settings">
</p>

## Features

### Everyday listening

These controls work when playing on this computer and are supported in both layouts.

| What you want to do | How to do it |
| --- | --- |
| **Add songs to a playlist or queue fast** | Drag any song (or multi-selection) from anywhere in the app onto a sidebar playlist, **Liked Songs**, the Queue panel, or the bottom-bar Queue icon. |
| **Check Friend Activity** | Open **Listening activity** from the bottom bar's `...` menu (or drag it onto a player bar button slot) to see what friends are playing and jump to their playlist, album, or artist. |
| **Rearrange library & playlists** | Drag playlists/folders in the sidebar (**Custom order**) or drag tracks up/down inside your own playlists. |
| **Find the playing song** | Press **Ctrl+J** or open the queue and select **Find song** to scroll straight to it and highlight its row. |
| **Filter a long playlist** | Click the **Search in playlist** button or press **Ctrl+F** to filter the view. Starting a match preserves the full playlist in its current sort order. |
| **Scroll with middle mouse button or touch** | Click or hold the middle mouse button for smooth autoscroll, or swipe on a touchscreen for 1:1 scrolling with inertial coasting (long-press for context menus). |
| **Queue songs, albums, or playlists** | Drag songs to the queue or choose **Add to queue** on any track, album, or playlist. Press **Q** to see queued count & duration, remove items, clear sections, or **Undo**. |
| **Play one request** | Right-click a song and choose **Play once**. When it finishes, your previous song resumes where you left off. |
| **Snooze a song** | Right-click it and choose **Snooze song** for 1, 7, or 30 days. Automatic playback skips it until you choose **Stop snoozing**. |
| **Undo a mistake** | Press **Ctrl+Z** within 30 seconds of removing a song from a playlist or Liked Songs. |
| **Resume an earlier session** | Press **Q** and choose **Resume a session** to restore any of up to five saved sessions (including position and queue). |
| **Search & copy lyrics** | Press **L** to view synced lyrics, use **Find in lyrics**, click any synced line to seek, copy full lyrics with one click, or right-click a line to copy it. |

Hover over **Next** to preview the upcoming track or over the progress bar to scrub with a timestamp preview. Click the track duration on the right to toggle remaining time, scroll over the player bar to adjust volume, and click song titles or album art in **Details** to jump straight to the album or single.

**Window & layout controls.** Mystify remembers your window size and position across restarts, supports **Auto-hide sidebar** (pin/unpin in the header or **Settings**), lets you drag-resize the right side panel, supports touchscreens natively, and adapts cleanly across multi-monitor DPI setups.

**Playlist shortcuts.** Filter **Playlists** in the library by **By you** or **By Spotify**, view the **Date added** column in both layouts, and see unavailable tracks dimmed with **Unlike** still accessible for cleanup. Playlist headers summarize total duration, artist counts, and duplicates. **Add to playlist** remembers your three most recent destinations and warns you about duplicates. Right-click any artist to pin them to **Favorite artists** on Home.

**Playback preferences.** Open **Settings → Audio → Everyday listening**. Mystify remembers shuffle per playlist, starts albums in order, avoids overlapping consecutive album tracks with smart crossfade, supports a final-minute sleep fade and auto-pause on device disconnect, and remembers volume, normalization, and EQ settings per output device.

### Choose a shuffle style

**Right-click Shuffle in the player bar** to pick between three shuffle styles (left-click or press **Ctrl+S** to toggle shuffle):

| Style | How Mystify chooses the next songs |
| --- | --- |
| **Random** | Shuffles the remaining songs in no particular order. |
| **Balanced** | Spaces out songs by the same artist whenever the playlist allows it. |
| **Fresh** | Favors tracks you haven't played recently on this computer using local listening history. |

You can switch styles mid-playlist without interrupting the current track or manually queued songs. The same setting is available under **Settings → Audio → Everyday listening**. Other Spotify Connect devices control their own playback order.

### Listening history and privacy

Press **Ctrl+H** to browse your **Timeline** or open **Listening stats** — view listening time, top songs, artists, playlists, and skips for today, this week, this month, or the year, click any date on the calendar to inspect that day's plays, or export a shareable listening recap image. Use **Quick discover** to sample short clips of similar songs and save favorites on the fly.

- **Settings → General → Listening history** controls local recording (up to 100,000 plays per account; playback on other Connect devices is excluded).
- Turn off **Remember local listening** to stop recording new entries and sessions without deleting existing data, or choose **Clear history and sessions** to wipe local records.
- Local data is stored in `%LOCALAPPDATA%\mystify\listening\<account-key>.jsonl` and `%LOCALAPPDATA%\mystify\sessions-<account-key>.json`. These controls only affect local files; Spotify playback, likes, and playlist edits still sync with your Spotify account.

### Playback, lyrics, and updates

- Play gapless albums, local music files, and offline downloads with loudness normalization and Lossless support (requires a compatible Spotify Premium account).
- Follow word-by-word synced lyrics where available, with romanization support for Japanese, Korean, and Chinese lyrics, plus one-click full or single-line copy.
- Select **This computer** in **Spotify Connect** to control Mystify from your phone or other devices.
- When a new version is published, a dismissible update button appears in the sidebar — Mystify never forces an automatic update. Open **Settings → System → About** anytime for full release notes and manual update checks.

<p align="center">
  <img src="docs/images/equalizer.webp" alt="Mystify equalizer with live frequency spectrum">
</p>

<p align="center">
  <img src="docs/images/lyrics.webp" alt="Word-by-word synced lyrics">
</p>

<p align="center">
  <img src="docs/images/sections.webp" alt="Customizing Home page sections">
</p>

## Extensions

Open the **Extensions** tab to browse installed extensions in **Grid** or **List** view, inspect their full descriptions and permissions, reload them, or drop a `.js` file straight onto the Mystify window. Always review an extension's requested permissions before enabling it.

Mystify runs extensions inside a sandboxed **QuickJS** runtime. Use the native `Mystify.*` APIs for settings, playlists, library access, and custom dialogs (legacy API names and a subset of the Spicetify API are also supported).

[Write your first extension](docs/extensions.md) · [API reference](crates/mystify/src/extensions/README.md) · [Example extensions](crates/mystify/src/extensions/examples)

## Build from source

### Windows

Requires [Rust](https://rustup.rs) (1.90+) and the **Visual Studio C++ Build Tools**.

```bash
git clone https://github.com/Angelydapeely56/Mystify.git
cd Mystify
cargo build --locked --release -p mystify
```

Cargo outputs the executable to `target/release/Mystify.exe`.

### Linux (build from source)

> [!NOTE]
> **Platform support (Linux & macOS):** Official prebuilt releases are **Windows-only**, and we will not be adding official releases for new operating systems anytime soon. Mystify is still in early development and we are focusing on polishing performance and features on Windows first. I'm a high school student and don't have the hardware or specs to test on platforms like macOS, and shipping official Linux builds comes with extra maintenance around GPU drivers (especially NVIDIA / Vulkan setups). Once Mystify is more polished, we may revisit official Linux builds. In the meantime, you're welcome to clone the repo, run it locally on Linux, tweak or fix anything for your setup, and open an issue or PR with suggestions!

Linux builds are **experimental and untested** — expect rough edges depending on your distro and GPU driver. You'll need [Rust](https://rustup.rs) (1.90+), a C compiler, a working **Vulkan** driver (Mesa or NVIDIA Vulkan ICD), and the ALSA / OpenSSL development headers:

- **Ubuntu / Debian:**
  ```bash
  sudo apt install build-essential pkg-config libasound2-dev libssl-dev
  ```
- **Fedora:**
  ```bash
  sudo dnf install gcc pkgconf-pkg-config alsa-lib-devel openssl-devel
  ```
- **Arch Linux:**
  ```bash
  sudo pacman -S base-devel pkgconf alsa-lib openssl
  ```

Then clone, build, and run:

```bash
git clone https://github.com/Angelydapeely56/Mystify.git
cd Mystify
cargo build --locked --release -p mystify
./target/release/Mystify
```

Or run directly with `cargo run --locked --release -p mystify`. If you run into rendering issues on Wayland/X11 or NVIDIA, check that Vulkan is working (`vulkaninfo`) or try launching with `WINIT_UNIX_BACKEND=x11`.

### macOS (build from source)

macOS builds are **experimental**. Version 0.6.11 was [tested on one Apple Silicon Mac](https://github.com/Angelydapeely56/Mystify/issues/41), where sign-in and local playback worked. Intel Macs are untested. You'll need [Rust](https://rustup.rs) (1.90+) and the Xcode command line tools:

```bash
xcode-select --install
```

Then clone, build, and run:

```bash
git clone https://github.com/Angelydapeely56/Mystify.git
cd Mystify
cargo build --locked --release -p mystify
./target/release/Mystify
```

Releases don't include a macOS download, so the in-app updater can't update these builds. To update, run `git pull` and build again.

### Run tests

Run the test suite from the repository root:

```bash
cargo test --locked -p rust-glass -p mystify -p mystify-player -p mystify-audio
```

---

## Feedback and contributions

[Suggest a feature](https://github.com/Angelydapeely56/Mystify/issues/new?title=Suggestion%3A%20) · [Report a problem](https://github.com/Angelydapeely56/Mystify/issues) · [Contributor guides](docs/README.md)

Please search existing issues first. For bug reports, include what you did, what you expected, and what happened. **Settings → System → About → Copy debug info** collects build and playback details — review it for any personal information before posting.

## Independent project

Mystify is an unofficial client and is not affiliated with, endorsed by, or sponsored by Spotify AB. Spotify and its logo are trademarks of their respective owners. Spotify’s terms apply when you use its service. All artists, songs, and album covers shown in screenshots are fictional placeholders.

## License

Mystify is licensed under the [MIT License](LICENSE). Bundled resources with separate terms:
- [PlayPlay resources](crates/mystify-core/src/playplay/data/NOTICE.md) (CC BY-NC-SA 4.0, non-commercial)
- [Lyrics reading dictionaries](crates/mystify-core/src/readings/data/NOTICE.md)
