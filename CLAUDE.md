# Mystify

A native Spotify client in Rust, with its own interface and no web page inside. `LICENSE` and the
`NOTICE.md` files name whose work it builds on; those lines have to stay.

## Releases

Only make a release when the owner asks for one. Merging, finishing a feature or raising a version
is not a reason. When they ask:

1. Raise `version` in `Cargo.toml` and let cargo update `Cargo.lock`. New features raise the middle
   number, fixes the last one.
2. Rewrite `RELEASE_NOTES.md` for this version, in plain words for listeners. The first line is
   `# Mystify <version>`. Under `## What’s new` goes a list; the first three points of the file also
   show up in the app after an update, so keep those short. Then, under `## Downloads`, the
   downloads: `Mystify-<version>-Setup.exe` is the installer, `Mystify-<version>-Portable.exe` runs
   without installing. For Linux, `Mystify-<version>-x86_64.AppImage` and
   `Mystify-<version>-linux-x86_64`, the plain program.
3. Get that into `main`.
4. Run the `Release` workflow on `main`. It tests, builds the Windows installer and the Linux downloads, and publishes the
   release with its tag, checksums and list of changes.
5. Look at the finished release, then give the owner its link.
