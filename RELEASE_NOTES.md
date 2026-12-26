# Mystify 0.6.7

## What's new

- **Touchscreen support (#20):**
  - Fixed touch tap handling so tapping buttons, rows, and tabs registers reliably and clears hover state cleanly on lift.
  - Added 1:1 touch drag-to-scroll with smooth inertial coasting (while keeping direct finger dragging on sliders, seek bar, volume, and equalizer faders).
  - Added 0.5 s touch long-press to open context menus and isolated primary-finger tracking against stray touches.
- **Clean Loud normalization & smooth look-ahead limiter (#19):**
  - Applied the `-0.3 dBFS` peak guard across all normalization targets (including **Loud**) so dynamic or older masters no longer clip or distort bass at 100% volume.
  - Aligned Spotify Ogg header ReplayGain reference to `-18 LUFS` to match BS.1770 / EBU R128 loudness measurements.
  - Upgraded the output stage to a channel-linked, zero-latency soft-knee limiter with smooth attack/release, soft saturation ceiling, and 5 ms intra-buffer look-ahead.
- **Library, playlist, and queue upgrades (#18):**
  - **Library re-arrange:** added **Custom order** sort and drag-and-drop reordering of playlists and folders in the sidebar (plus dropping playlists into folders).
  - **Playlist song re-arrange:** drag and drop tracks up or down inside your own custom-ordered playlists.
  - **Library playlist filters:** selecting **Playlists** now exposes **By you** and **By Spotify** sub-filters.
  - **Playlist & album Add to queue:** available both in collection headers and right-click menus (including lazy-loading playlists/albums from the sidebar or cards).
  - **Date added column:** now shown on playlists in both Liquid Glass and flat Mystify layouts.
  - **Search in playlist:** added a visible search button beside the playlist sort control alongside `Ctrl+F`.
  - **Drag & drop songs to queue:** drop dragged songs onto the open Queue panel or directly onto the Queue icon in the bottom player bar.

## Downloads

| File | Use it to |
| --- | --- |
| `Mystify-0.6.7-Setup.exe` | Install Mystify on Windows 10 or 11 |
| `Mystify-0.6.7-Portable.exe` | Run Mystify without installing |
| `SHA256SUMS.txt` | Check the SHA-256 hash of each download |

The Windows builds are unsigned. Compare the SHA-256 hash of your download with its entry in `SHA256SUMS.txt` before running it.
