# Mystify 0.6.10

## What's new

- **Lower CPU, GPU, memory, and disk usage (#35):**
  - Replaced the audio soft limiter's nested look-ahead peak scan with a zero-allocation linear-time monotonic deque (~100x fewer operations per block on loud tracks and crossfades).
  - Paused the animated equalizer icon when the window is unfocused, lowered background/minimized repaint cadence, and tuned the Tokio worker thread pool to reduce idle wakeups and memory overhead.
  - Trimmed in-memory cover texture budgets, released offscreen cover VRAM when minimized to the system tray, tightened UI widget state retention with map shrinking, and capped Friend Activity caches.
  - Extended automatic update cleanup to remove stale `.part` downloads, orphaned `.update` files, and legacy `Stopify.exe.*.previous` backups.
- **Fix Windows startup crash with conflicting `dxcompiler.dll` (#34):**
  - Defaulted the DX12 shader compiler to FXC so another app's incompatible `dxcompiler.dll` on `PATH` no longer crashes Mystify on launch before GPU fallback can run (`WGPU_DX12_COMPILER` still overrides it).
- **Linux source-build documentation (#35):**
  - Added Linux build-from-source instructions and a clear platform support note in `README.md`.

## Downloads

| File | Use it to |
| --- | --- |
| `Mystify-0.6.10-Setup.exe` | Install Mystify on Windows 10 or 11 |
| `Mystify-0.6.10-Portable.exe` | Run Mystify without installing |
| `SHA256SUMS.txt` | Check the SHA-256 hash of each download |

The Windows builds are unsigned. Compare the SHA-256 hash of your download with its entry in `SHA256SUMS.txt` before running it.
