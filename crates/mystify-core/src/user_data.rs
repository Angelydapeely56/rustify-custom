//! Local user data that lives outside Spotify's own directories:
//! an offline/UI cache of Liked Songs and UI/player preferences under
//! `%LOCALAPPDATA%\mystify` on Windows, `~/Library/Application Support/mystify`
//! on macOS and `~/.local/share/mystify` on Linux.
//! The authoritative server-side Liked Songs
//! collection is fetched through `catalog::load_liked_songs_for` and
//! modified through `actions`.

use crate::catalog::Track;
use crate::error::SpotifyError;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

static HOME: OnceLock<PathBuf> = OnceLock::new();

/// Keeps all data below `base`, for systems that tell an app its folder only while it runs.
/// Call it before anything reads [`data_dir`]; later calls change nothing.
pub fn set_data_home(base: PathBuf) {
    let _ = HOME.set(base);
}

/// The folder of the app where the system keeps such folders.
fn system_dir(name: &str) -> PathBuf {
    if let Some(base) = HOME.get() {
        return base.join(name);
    }
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME").filter(|h| !h.is_empty()).map(|h| Path::new(&h).join("Library/Application Support"));
    #[cfg(not(any(windows, target_os = "macos")))]
    let base = {
        let var = |name| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
        var("XDG_DATA_HOME").or_else(|| Some(var("HOME")?.join(".local/share")))
    };
    base.map_or_else(|| PathBuf::from(format!(".{name}")), |b| b.join(name))
}
const OLD: &str = "rustify";
const PREVIOUS: &str = "stopify";
const NAMES: [&str; 3] = ["mystify", PREVIOUS, OLD];
static ACTIVE: AtomicUsize = AtomicUsize::new(0);

pub fn data_dir() -> PathBuf {
    system_dir(NAMES[ACTIVE.load(Ordering::Relaxed)])
}

/// Prefer the newest profile. Never combine profiles or overwrite an existing one.
pub fn adopt_old_folder() {
    let new = system_dir(NAMES[0]);
    for (index, name) in NAMES.iter().enumerate().skip(1) {
        if new.exists() {
            break;
        }
        if !adopt(&system_dir(name), &new) {
            ACTIVE.store(index, Ordering::Relaxed);
            return;
        }
    }
    ACTIVE.store(0, Ordering::Relaxed);
}
/// Logs that earlier versions wrote and nobody reads.
pub fn remove_old_logs() {
    for name in ["connect.log", "last-playback-error.txt", "startup-error.log"] {
        let _ = fs::remove_file(data_dir().join(name));
    }
}
/// Returns whether `new` is the folder to use. The old one stays in use while a program has it open.
fn adopt(old: &Path, new: &Path) -> bool {
    if new.exists() || !["session.json", "interface.json", "prefs.json"].iter().any(|f| old.join(f).is_file()) {
        return true;
    }
    if fs::rename(old, new).is_err() {
        return false;
    }
    // Covers of local files are remembered by their full path.
    let written = |p: &Path| serde_json::to_string(&p.to_string_lossy()).unwrap_or_default().trim_matches('"').to_owned();
    let (from, to) = (written(old), written(new));
    for file in ["local_files.json", "interface.json", "downloads.json"] {
        let path = new.join(file);
        let Ok(text) = fs::read_to_string(&path) else { continue };
        let fixed = text
            .replace(&format!("{OLD}-cover:"), "mystify-cover:")
            .replace(&format!("{PREVIOUS}-cover:"), "mystify-cover:")
            .replace(&format!("{PREVIOUS}:section:"), "mystify:section:")
            .replace(&format!("{PREVIOUS}:files"), "mystify:files")
            .replace(&from, &to);
        if fixed != text {
            crate::util::replace_file(&path, fixed);
        }
    }
    true
}

/// Persistent 40-char hex device id shared by client-token and Connect.
pub fn stable_device_id() -> String {
    static ID: OnceLock<String> = OnceLock::new();
    ID.get_or_init(|| {
        let path = data_dir().join("device_id");
        if let Ok(raw) = fs::read_to_string(&path) {
            let id = raw.trim().to_ascii_lowercase();
            if id.len() == 40 && id.bytes().all(|b| b.is_ascii_hexdigit()) {
                return id;
            }
        }
        use ring::rand::{SecureRandom, SystemRandom};
        let mut bytes = [0u8; 20];
        let _ = SystemRandom::new().fill(&mut bytes);
        let id: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let _ = fs::create_dir_all(data_dir());
        let _ = fs::write(&path, &id);
        id
    })
    .clone()
}

pub fn load_liked_from(path: &Path) -> Vec<Track> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

pub fn save_liked_to(path: &Path, tracks: &[Track]) -> Result<(), SpotifyError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec_pretty(tracks)?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    /// 0.0..=1.0 output volume.
    pub volume: f32,
    pub shuffle: bool,
    /// "off" | "context" | "track"
    pub repeat: String,
    pub auto_advance: bool,
    /// Maximum size of the decrypted audio cache in MiB.
    pub audio_cache_limit_mb: u64,
    pub last_context_uri: String,
    pub last_context_label: String,
    pub last_track_uri: String,
    pub last_position_ms: u64,
    /// Account that owns the saved playback snapshot; empty for older prefs.
    pub last_account: String,
    /// Folders scanned for local audio files.
    #[serde(default)]
    pub local_folders: Vec<String>,
    /// Single audio files outside of these folders.
    #[serde(default)]
    pub local_files: Vec<String>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            volume: 0.8,
            shuffle: false,
            repeat: "off".into(),
            auto_advance: true,
            audio_cache_limit_mb: 512,
            last_context_uri: String::new(),
            last_context_label: String::new(),
            last_track_uri: String::new(),
            last_position_ms: 0,
            last_account: String::new(),
            local_folders: Vec::new(),
            local_files: Vec::new(),
        }
    }
}

impl Preferences {
    fn same_folder(a: &str, b: &str) -> bool {
        if cfg!(any(windows, target_os = "macos")) { a.eq_ignore_ascii_case(b) } else { a == b }
    }

    /// Notes one audio file. `false` when it is known, or a folder has it anyway.
    pub fn add_local_file(&mut self, path: &Path) -> bool {
        let known = self.local_folders.iter().any(|f| path.starts_with(f)) || self.local_files.iter().any(|f| Path::new(f) == path);
        if !known {
            self.local_files.push(path.to_string_lossy().into_owned())
        }
        !known
    }

    /// Notes a folder, which takes over the single files in it.
    pub fn add_local_folder(&mut self, path: String) -> bool {
        self.local_files.retain(|f| !Path::new(f).starts_with(&path));
        let known = self.local_folders.iter().any(|x| Self::same_folder(x, &path));
        if !known {
            self.local_folders.push(path)
        }
        !known
    }
}

pub fn preferences_path() -> PathBuf {
    data_dir().join("prefs.json")
}

pub fn load_preferences_from(path: &Path) -> Preferences {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
        Err(_) => Preferences::default(),
    }
}

pub fn load_preferences() -> Preferences {
    load_preferences_from(&preferences_path())
}

pub fn save_preferences_to(path: &Path, prefs: &Preferences) -> Result<(), SpotifyError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec_pretty(prefs)?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

pub fn save_preferences(prefs: &Preferences) {
    let _ = save_preferences_to(&preferences_path(), prefs);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_old_folder_moves_once_with_all_it_has() {
        for name in [PREVIOUS, OLD] {
            verify_move(name);
        }
    }

    fn verify_move(name: &str) {
        let base = std::env::temp_dir().join(format!("mystify-adopt-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (old, new) = (base.join(name), base.join("mystify"));
        assert!(adopt(&old, &new) && !new.exists(), "nothing to take over");
        fs::create_dir_all(old.join("cache/audio")).unwrap();
        assert!(adopt(&old, &new) && !new.exists(), "a folder of somebody else stays");
        fs::write(old.join("session.json"), "login").unwrap();
        fs::write(old.join("cache/audio/a.ogg"), "song").unwrap();
        let cover = serde_json::json!({ "cover": format!("{name}-cover:{}", old.join("covers").join("a.jpg").display()) });
        fs::write(old.join("local_files.json"), cover.to_string()).unwrap();
        assert!(adopt(&old, &new) && !old.exists());
        assert_eq!(fs::read_to_string(new.join("session.json")).unwrap(), "login");
        assert_eq!(fs::read_to_string(new.join("cache/audio/a.ogg")).unwrap(), "song");
        let cover: serde_json::Value = serde_json::from_slice(&fs::read(new.join("local_files.json")).unwrap()).unwrap();
        assert_eq!(cover["cover"], format!("mystify-cover:{}", new.join("covers").join("a.jpg").display()));
        // A later one is not touched, and does not replace anything.
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("session.json"), "other").unwrap();
        assert!(adopt(&old, &new) && old.exists());
        assert_eq!(fs::read_to_string(new.join("session.json")).unwrap(), "login");
        fs::remove_dir_all(base).unwrap();
    }
    use crate::catalog::Track;

    #[test]
    fn a_folder_takes_over_its_single_files() {
        let mut prefs = Preferences::default();
        assert!(prefs.add_local_folder("/music".into()));
        assert!(!prefs.add_local_file(Path::new("/music/a.mp3")));
        assert!(prefs.add_local_file(Path::new("/other/b.mp3")));
        assert!(!prefs.add_local_file(Path::new("/other/b.mp3")));
        assert!(prefs.add_local_file(Path::new("/others/c.mp3")));
        assert!(prefs.add_local_folder("/other".into()));
        assert_eq!(prefs.local_files, ["/others/c.mp3"]);
        assert!(!prefs.add_local_folder("/other".into()));
        assert_eq!(prefs.local_folders, ["/music", "/other"]);
    }

    #[test]
    fn liked_roundtrip_and_missing_file() {
        let dir = std::env::temp_dir().join(format!("mystify-liked-test-{}", std::process::id()));
        let path = dir.join("liked.json");
        let _ = fs::remove_dir_all(&dir);
        assert!(load_liked_from(&path).is_empty());
        let tracks = vec![Track {
            uri: "spotify:track:a".into(),
            title: "A".into(),
            playable: true,
            ..Default::default()
        }];
        save_liked_to(&path, &tracks).unwrap();
        let loaded = load_liked_from(&path);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].uri, "spotify:track:a");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn preferences_roundtrip() {
        let dir = std::env::temp_dir().join(format!("mystify-prefs-test-{}", std::process::id()));
        let path = dir.join("prefs.json");
        let _ = fs::remove_dir_all(&dir);
        let mut p = Preferences::default();
        p.volume = 0.42;
        p.shuffle = true;
        p.repeat = "track".into();
        save_preferences_to(&path, &p).unwrap();
        let loaded = load_preferences_from(&path);
        assert!((loaded.volume - 0.42).abs() < 1e-6);
        assert!(loaded.shuffle);
        assert_eq!(loaded.repeat, "track");
        p.last_account = "listener".into();
        p.last_track_uri = "spotify:track:test".into();
        save_preferences_to(&path, &p).unwrap();
        let loaded = load_preferences_from(&path);
        assert_eq!(loaded.last_account, "listener");
        assert_eq!(loaded.last_track_uri, "spotify:track:test");
        let _ = fs::remove_dir_all(&dir);
    }
}
