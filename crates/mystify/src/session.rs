use super::*;
pub use mystify_core::util::now_ms;

mod covers;
mod events;

fn extras_path() -> PathBuf {
    user_data::data_dir().join("interface.json")
}

fn restore_for_account(saved: &str, current: &str) -> bool {
    saved.is_empty() || current.is_empty() || saved.eq_ignore_ascii_case(current)
}

fn history_label(item: &RecentItem) -> Option<(String, String)> {
    (item.kind == EntityKind::Track).then(|| {
        (
            item.title.trim().to_lowercase(),
            item.subtitle.trim().to_lowercase(),
        )
    })
}

fn merge_search_history(
    local: &[RecentItem],
    server: &[RecentItem],
    hidden: &[String],
) -> Vec<RecentItem> {
    let hidden: HashSet<&str> = hidden.iter().map(String::as_str).collect();
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut seen_labels = HashSet::new();
    for item in local.iter().chain(server) {
        if item.uri.is_empty()
            || hidden.contains(item.uri.as_str())
            || !seen.insert(item.uri.clone())
        {
            continue;
        }
        if let Some(label) = history_label(item) {
            if !seen_labels.insert(label) {
                continue;
            }
        }
        out.push(item.clone());
    }
    out.truncate(80);
    out
}

/// `ms` since 1970 the way Spotify writes a time.
pub fn iso(ms: u64) -> String {
    let (day, s) = (ms / 86_400_000 + 719_468, ms / 1000 % 86_400);
    // Years that begin in March have their leap day at the end, so months count evenly.
    let (era, day) = (day / 146_097, day % 146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let (d, m) = (day - (153 * month + 2) / 5 + 1, if month < 10 { month + 3 } else { month - 9 });
    let y = era * 400 + year + (m < 3) as u64;
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", s / 3600, s / 60 % 60, s % 60)
}

fn remote_image_url(raw: &str) -> Option<String> {
    if let Some(id) = raw.strip_prefix("spotify:image:") {
        return Some(format!("https://i.scdn.co/image/{id}"));
    }
    if raw.starts_with("https://") || raw.starts_with("http://") {
        return Some(raw.into());
    }
    if raw.len() >= 32 && raw.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Some(format!("https://i.scdn.co/image/{raw}"));
    }
    None
}

fn remote_track_fallback(rt: &connect::RemoteTrackView, duration_ms: u64) -> Track {
    let meta = &rt.metadata;
    let pick = |keys: &[&str]| {
        keys.iter()
            .find_map(|k| meta.get(*k).filter(|v| !v.is_empty()).cloned())
    };
    let title =
        pick(&["title", "name", "track_name"]).unwrap_or_else(|| tr("Loading track…").into());
    let artist_names = pick(&["artist_name", "artist_names", "artist"]).unwrap_or_default();
    let album_title = pick(&["album_title", "album_name"]).unwrap_or_default();
    let album_uri = if rt.album_uri.is_empty() {
        pick(&["album_uri"]).unwrap_or_default()
    } else {
        rt.album_uri.clone()
    };
    let artist_uri = if rt.artist_uri.is_empty() {
        pick(&["artist_uri"]).unwrap_or_default()
    } else {
        rt.artist_uri.clone()
    };
    let album = (!album_uri.is_empty()).then(|| AlbumRef {
        uri: album_uri,
        name: album_title,
    });
    let artists = if !artist_uri.is_empty() && !artist_names.is_empty() {
        vec![ArtistRef {
            uri: artist_uri,
            name: artist_names.clone(),
        }]
    } else {
        Vec::new()
    };
    let mut art = ImageSet::default();
    if let Some(url) = pick(&["image_url", "image_uri", "image"]).and_then(|u| remote_image_url(&u))
    {
        art.sources.push(ImageSource {
            url,
            width: Some(640),
            height: Some(640),
        });
    }
    let duration = pick(&["duration"])
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(duration_ms);
    Track {
        uri: rt.uri.clone(),
        title,
        artists,
        artist_names,
        album,
        duration_ms: duration,
        art,
        playable: true,
        ..Default::default()
    }
}

/// Presses that seek, one soon after the other.
#[derive(Clone, Default)]
struct SeekRun {
    song: String,
    to: u64,
    /// Time of the last press, and of the last request.
    at: f64,
    sent: f64,
    /// The target still has to be sent.
    waits: bool,
}
/// Stops a second before the end, so a key that is held down does not run into the next song.
fn seek_target(from: u64, by: i64, duration: u64) -> u64 {
    from.saturating_add_signed(by).min(duration.saturating_sub(1000))
}
fn connect_toast(message: &str) -> String {
    match message {
        "Connect access denied" => tr("Spotify Connect access denied. Check your account.").into(),
        "Rate limited" => tr("Spotify Connect is rate limited. Try again in a minute.").into(),
        "Refreshing session" => tr("Refreshing Spotify session…").into(),
        "Connect request timed out" | "Connect unavailable" => {
            tr("Couldn't reach Spotify Connect. Check your connection.").into()
        }
        _ => tr("Spotify Connect request failed.").into(),
    }
}

impl Desk {
    pub fn playlist_sort_for(&self, uri: &str, liked: bool) -> PlaylistSortSetting {
        if css::spotify() && self.mixes(uri) {
            return PlaylistSortSetting::new(PlaylistSort::Custom);
        }
        self.extra
            .playlist_sort
            .get(uri)
            .copied()
            .unwrap_or_else(|| {
                if liked {
                    PlaylistSortSetting::new(PlaylistSort::Added)
                } else {
                    PlaylistSortSetting::default()
                }
            })
    }
    pub fn episode_sort_for(&self, uri: &str) -> EpisodeSort {
        self.extra.show_sort.get(uri).copied().unwrap_or_default()
    }
    /// Stores a podcast's episode order and fetches its pages again in that order.
    pub fn set_episode_sort(&mut self, uri: &str, sort: EpisodeSort) {
        self.extra.show_sort.insert(uri.to_string(), sort);
        if let Ok(mut sorts) = self.jobs.show_sort.lock() {
            sorts.insert(uri.to_string(), sort);
        }
        self.save();
        let mine = |r: &Route| matches!(r, Route::Item(u, _) if u == uri);
        self.pages.retain(|r, _| !mine(r));
        self.loading.retain(|r, _| !mine(r));
        self.errors.retain(|r, _| !mine(r));
        let target = Route::Item(uri.to_string(), 0);
        if matches!(&self.route, Route::Item(u, _) if u == uri) {
            self.switch(target)
        } else {
            self.go(target)
        }
    }
    pub fn playlist_order(&self, l: &PlaylistPage) -> Vec<usize> {
        let liked = l.uri == LIKED;
        playlist_sort_order(&l.tracks, self.playlist_sort_for(&l.uri, liked))
    }
    pub fn playlist_tracks_ordered(&self, l: &PlaylistPage) -> Vec<Track> {
        let order = self.playlist_order(l);
        if order.iter().enumerate().all(|(i, &j)| i == j) {
            l.tracks.clone()
        } else {
            order
                .into_iter()
                .filter_map(|i| l.tracks.get(i).cloned())
                .collect()
        }
    }
}

/// Thread-safe startup bundle built concurrently with window and GPU initialization.
pub(crate) struct PreloadedDesk {
    prefs: Preferences,
    extra: Extras,
    cached_access: Option<bool>,
    skin: Skin,
    jobs: Jobs,
    rx: mpsc::Receiver<Event>,
    player: Player,
    audio: Arc<PlayerState>,
    downloads: OfflineManifest,
    history_log: connect::History,
    connect: connect::Receiver,
    loading: HashMap<Route, u64>,
    serial: u64,
    restore: Option<Route>,
    needs_save: bool,
}

impl PreloadedDesk {
    pub(crate) fn build(s: AuthSession, preloaded: Option<Extras>) -> Self {
        let prefs = user_data::load_preferences();
        let mut extra: Extras = match preloaded {
            Some(extra) => extra,
            None => match std::fs::read(extras_path()) {
                Ok(bytes) => match serde_json::from_slice(&bytes) {
                    Ok(extra) => extra,
                    Err(_) => {
                        let _ = std::fs::write(extras_path().with_extension("json.bak"), &bytes);
                        Extras {
                            lyric_size: 1,
                            ..Default::default()
                        }
                    }
                },
                Err(_) => Extras {
                    zoom_percent: Some(DEFAULT_ZOOM),
                    lyric_size: 1,
                    ..Default::default()
                },
            },
        };
        let language_first = extra.language.is_none();
        if language_first {
            extra.language = Some(crate::i18n::Language::detect());
        }
        crate::i18n::set(extra.language.unwrap_or_default());
        if std::mem::take(&mut extra.no_sweep) {
            extra.lyric_mode = LyricMode::Line;
        }
        let search_history_migrated = !extra.search_history_v2;
        if search_history_migrated {
            extra.local_recent.clear();
            extra.search_history_v2 = true;
        }
        if !extra.quality_split {
            // Before the streaming and download tiers were split, High meant 320 kbps.
            if extra.audio_quality == AudioQuality::High {
                extra.audio_quality = AudioQuality::VeryHigh;
            }
            extra.quality_split = true;
        }
        let close_migrated = !extra.close_behavior_v2;
        if close_migrated {
            extra.close_behavior = CloseBehavior::Quit;
            extra.close_behavior_v2 = true;
        }
        extra.validate_eq();
        mystify_core::spclient::set_audio_quality(extra.audio_quality);
        let cached_access = extra.dj_access;
        let skin = extra.skin.unwrap_or_default();
        let account = s.username().unwrap_or_default();
        let (tx, rx) = mpsc::channel();
        let jobs = Jobs {
            api: ApiClient::from_session(&s),
            user: account.clone(),
            tx,
            woken: Default::default(),
            limit: Arc::new(tokio::sync::Semaphore::new(12)),
            tracks: Default::default(),
            show_sort: Arc::new(std::sync::Mutex::new(extra.show_sort.clone())),
        };
        let cache = AudioCache::new(
            AudioCache::default_dir().dir(),
            prefs.audio_cache_limit_mb.clamp(64, 16384) * 1024 * 1024,
        );
        let manifest = OfflineManifest::default_path();
        let downloads = match OfflineManifest::try_load(&manifest) {
            Ok(mut downloads) => {
                if !downloads.playlists.is_empty() && downloads.prune_missing(&cache) {
                    let _ = downloads.save_default();
                }
                if !cfg!(test) {
                    let bg_downloads = downloads.clone();
                    let bg_cache = cache.clone();
                    tokio::task::spawn_blocking(move || {
                        let _ = bg_downloads.cleanup_orphans(&bg_cache);
                    });
                }
                downloads
            }
            // Keep the audio, it is reused if the playlist is downloaded again.
            Err(_) => {
                let _ = std::fs::copy(&manifest, manifest.with_extension("json.bak"));
                OfflineManifest::default()
            }
        };
        let player = Player::spawn_with(s.clone(), cache);
        extra.everyday.configure_player(&player, &account, extra.no_local_history);
        let audio = player.snapshot();
        player.set_volume(prefs.volume);
        player.send(PlayerCommand::SkipDjSpeech(extra.skip_dj_speech));
        player.equalizer().configure(extra.eq_config());
        extra.apply_sound(&player);
        player.send(PlayerCommand::SetOutput(extra.output.clone()));
        player.set_auto_advance(prefs.auto_advance);
        player.set_blocked_artists(extra.blocked_artists.clone());
        player.set_shuffle(prefs.shuffle);
        player.set_repeat(match prefs.repeat.as_str() {
            "track" => RepeatMode::Track,
            "context" => RepeatMode::Context,
            _ => RepeatMode::Off,
        });
        let device_id = mystify_core::user_data::stable_device_id();
        let new_id = extra.connect_id != device_id;
        if new_id {
            extra.connect_id = device_id;
        }
        let history_log = connect::History::spawn(
            s.clone(),
            player.clone(),
            extra.connect_id.clone(),
            !extra.no_history && !cfg!(test),
        );
        let connect = connect::Receiver::spawn(
            s,
            jobs.clone(),
            player.clone(),
            extra.connect_id.clone(),
            !extra.no_connect && !cfg!(test),
        );
        // Pre-decode custom wallpaper while the window and GPU initialize so frame 1 paints without flash.
        if let Some(bg) = extra.custom_background.as_deref() {
            jobs.image(format!("mystify-cover:{bg}"), false, true);
        }
        let mut serial = 0u64;
        let mut loading = HashMap::new();
        for r in [
            Route::home(),
            Route::Profile,
            Route::library(),
            Route::item(LIKED),
        ] {
            serial += 1;
            loading.insert(r.clone(), serial);
            jobs.load(r, serial, true);
        }
        let mut restore = None;
        if restore_for_account(&prefs.last_account, &account) && !prefs.last_track_uri.is_empty() {
            let r = if local_files::is_local_uri(&prefs.last_track_uri) {
                Some(Route::Files)
            } else {
                Route::link(&prefs.last_context_uri)
                    .or_else(|| Route::link(&prefs.last_track_uri))
            };
            if let Some(r) = r {
                if !loading.contains_key(&r) {
                    serial += 1;
                    loading.insert(r.clone(), serial);
                    jobs.load(r.clone(), serial, true);
                }
                restore = Some(r);
            }
        }
        Self {
            prefs,
            extra,
            cached_access,
            skin,
            jobs,
            rx,
            player,
            audio,
            downloads,
            history_log,
            connect,
            loading,
            serial,
            restore,
            needs_save: language_first || new_id || search_history_migrated || close_migrated,
        }
    }
}

impl Desk {
    pub fn new(s: AuthSession) -> Self {
        Self::from_preloaded(PreloadedDesk::build(s, None))
    }

    pub(crate) fn from_preloaded(p: PreloadedDesk) -> Self {
        let mut d = Self {
            #[cfg(windows)]
            startup: None,
            #[cfg(windows)]
            setup_child: None,
            dj: Default::default(),
            dj_access: if cfg!(test) { Some(true) } else { p.cached_access },
            friends: Vec::new(),
            friends_loading: false,
            friends_error: None,
            friends_loaded_at: None,
            history_log: p.history_log,
            connect: p.connect,
            media: None,
            extensions: Default::default(),
            themes: themes::Library::read(),
            hotkeys: None,
            jobs: p.jobs,
            rx: p.rx,
            player: p.player,
            audio: p.audio.clone(),
            local: p.audio,
            prefs: p.prefs,
            extra: p.extra,
            downloads: p.downloads,
            download: None,
            route: Route::home(),
            pages: Pages::new(),
            loading: p.loading,
            errors: HashMap::new(),
            serial: p.serial,
            likes: HashSet::new(),
            pending: None,
            art: Art::default(),
            movie: Default::default(),
            mixer: Default::default(),
            updater: Default::default(),
            news: updater::News::startup(),
            v: View::default(),
            #[cfg(not(feature = "lab"))]
            look: Look::of(p.skin),
            #[cfg(feature = "lab")]
            look: if p.skin == Skin::Glass { lab::look() } else { Look::of(p.skin) },
            #[cfg(feature = "lab")]
            lab: Default::default(),
        };
        d.v.connect = d.connect.snapshot();
        d.v.restore = p.restore;
        d.restore_interface();
        if p.needs_save {
            d.save();
        }
        d.v.transition = Transition::Reveal;
        d.v.transition_at = -1.;
        d.v.entered = -1.;
        d
    }
    pub fn history_items(&self) -> Vec<RecentItem> {
        merge_search_history(
            &self.extra.local_recent,
            &self.v.history_searches,
            &self.extra.hidden_recent,
        )
    }
    pub fn refresh_history(&mut self, now: f64, force: bool) {
        if self.v.history_loading || (!force && now - self.v.history_at < 30.) {
            return;
        }
        self.v.history_loading = true;
        self.v.history_at = now;
        self.jobs.history();
    }
    pub fn remember_history(&mut self, item: RecentItem) {
        if item.uri.is_empty() || local_files::is_local_uri(&item.uri) {
            return;
        }
        self.extra.hidden_recent.retain(|u| u != &item.uri);
        let label = history_label(&item);
        self.extra
            .local_recent
            .retain(|x| x.uri != item.uri && label.as_ref().is_none_or(|l| history_label(x).as_ref() != Some(l)));
        self.extra.local_recent.insert(0, item.clone());
        self.extra.local_recent.truncate(80);
        self.jobs.save_recent_search(item.uri);
        self.save();
    }
    pub fn remove_history_item(&mut self, uri: &str) {
        let label = self
            .v
            .history_searches
            .iter()
            .chain(&self.extra.local_recent)
            .find(|x| x.uri == uri)
            .and_then(history_label);
        let matches = |x: &RecentItem| {
            x.uri == uri
                || label
                    .as_ref()
                    .is_some_and(|l| history_label(x).as_ref() == Some(l))
        };
        let mut removed = Vec::new();
        for x in self
            .v
            .history_searches
            .iter()
            .chain(&self.extra.local_recent)
        {
            if matches(x) && !removed.contains(&x.uri) {
                removed.push(x.uri.clone());
            }
        }
        let before = self.v.history_searches.len() + self.extra.local_recent.len();
        self.v.history_searches.retain(|x| !matches(x));
        self.extra.local_recent.retain(|x| !matches(x));
        let was_search = before != self.v.history_searches.len() + self.extra.local_recent.len();
        for u in &removed {
            if !self.extra.hidden_recent.iter().any(|h| h == u) {
                self.extra.hidden_recent.push(u.clone());
            }
        }
        if removed.is_empty() && !self.extra.hidden_recent.iter().any(|u| u == uri) {
            self.extra.hidden_recent.push(uri.to_string());
        }
        self.save();
        if was_search {
            self.jobs.remove_recent_searches(if removed.is_empty() {
                vec![uri.to_string()]
            } else {
                removed
            });
        }
    }
    pub fn clear_history(&mut self) {
        let mut search_uris: Vec<String> = self
            .v
            .history_searches
            .iter()
            .chain(&self.extra.local_recent)
            .map(|it| it.uri.clone())
            .collect();
        search_uris.sort();
        search_uris.dedup();
        for it in self.history_items() {
            if !self.extra.hidden_recent.iter().any(|u| u == &it.uri) {
                self.extra.hidden_recent.push(it.uri);
            }
        }
        self.extra.hidden_recent.truncate(500);
        self.extra.local_recent.clear();
        self.extra.history.clear();
        self.v.history_searches.clear();
        self.save();
        if !search_uris.is_empty() {
            self.jobs.remove_recent_searches(search_uris);
        }
    }
    pub(crate) fn restore_interface(&mut self) {
        if self.extra.open_pane != Pane::None {
            self.flip(self.extra.open_pane);
        }
        for key in ["keyboard", "equalizer", "home", "legal"] {
            if self.extra.open_settings.contains(key) {
                self.v.unfolded.insert(key);
            }
        }
    }

    pub fn save(&mut self) {
        // Headless playback tests use a muted player and a temporary queue.
        if cfg!(test) {
            #[cfg(all(test, feature = "lab"))]
            if let Some(path) = &self.v.test_interface {
                self.write_interface(path);
            }
            return;
        }
        self.remember_playback(&self.player.snapshot());
        user_data::save_preferences(&self.prefs);
        self.write_interface(&extras_path());
    }

    /// Saves only the current playback position on a background thread so periodic ticks never
    /// stall the UI thread or rewrite `interface.json` unnecessarily.
    fn save_position_async(&mut self) {
        if cfg!(test) || self.local.now_playing.as_ref().is_none_or(|t| t.narration.is_some()) {
            return;
        }
        self.remember_playback(&self.local.clone());
        let snapshot = self.prefs.clone();
        tokio::task::spawn_blocking(move || user_data::save_preferences(&snapshot));
    }

    /// Puts what `a` plays, and how, into the preferences.
    fn remember_playback(&mut self, a: &PlayerState) {
        let p = &mut self.prefs;
        let dj = a.context_uri == mystify_core::dj::URI;
        if self.v.snapshot_ready {
            p.volume = a.volume;
            if !dj {
                p.shuffle = a.shuffle;
                p.auto_advance = a.auto_advance;
                p.repeat = format!("{:?}", a.repeat).to_lowercase();
            }
        }
        let Some(t) = a.now_playing.as_ref().filter(|t| t.narration.is_none()) else { return };
        if !self.jobs.user.is_empty() {
            p.last_account = self.jobs.user.clone();
        }
        p.last_track_uri = t.uri.clone();
        p.last_context_uri = if dj { t.uri.clone() } else { a.context_uri.clone() };
        p.last_context_label = a.context_label.clone();
        p.last_position_ms = if a.position_ms >= a.duration_ms { 0 } else { a.position_ms };
    }

    fn write_interface(&self, path: &std::path::Path) {
        if let Ok(bytes) = serde_json::to_vec(&self.extra) {
            mystify_core::util::replace_file(&path, bytes);
        }
    }
    pub fn shutdown(&mut self, ctx: &mut Context) {
        // Signing out stops playback but keeps the listening position for the
        // same account, just like closing and reopening the app.
        self.save();
        self.extensions.close();
        self.history_log.close();
        self.connect.close();
        self.player.stop();
        // It would go on with the old login and the old proxy, and nobody would save its result.
        if let Some(download) = self.download.take() {
            download.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            ctx.toast(Some(Icon::Info), tr("Download canceled"))
        }
        self.movie.clear(ctx);
        self.art.clear(ctx);
        self.extra.played.clear();
        self.extra.history.clear();
        if let Ok(b) = serde_json::to_vec(&self.extra) {
            let path = extras_path();
            mystify_core::util::replace_file(&path, b);
        }
    }
    pub fn reload(&mut self, r: Route) {
        if r == Route::Settings {
            self.jobs.cache(false);
            if self.extra.output.is_some() && self.v.outputs.is_none() {
                self.jobs.outputs();
            }
            self.reload(Route::Profile);
            return;
        }
        if matches!(r, Route::Listening | Route::Discover) { return; }
        if matches!(r, Route::Extensions(_)) {
            self.extensions.scanned = None;
            return;
        }
        self.serial += 1;
        self.errors.remove(&r);
        self.loading.insert(r.clone(), self.serial);
        let known = !self.pages.contains_key(&r);
        self.jobs.load(r, self.serial, known)
    }
    pub fn ensure(&mut self, r: &Route) {
        if r.loads()
            && !self.pages.contains_key(r)
            && !self.loading.contains_key(r)
            && !self.errors.contains_key(r)
        {
            self.reload(r.clone())
        }
    }
    /// Loads a page while the pointer still rests on what opens it.
    pub fn foresee(&mut self, ctx: &mut Context, r: Option<Route>) {
        let Some(r) = r.filter(|r| r.uri() != mystify_core::dj::URI && !self.pages.contains_key(r)) else { return };
        match &self.v.foresee {
            Some((old, since)) if *old == r => {
                // Two at a time, so that crossing a shelf does not ask for all of it.
                if ctx.time - since > 0.1 && self.v.foreseen.len() < 2 && !self.loading.contains_key(&r) && !self.errors.contains_key(&r) {
                    self.v.foreseen.insert(r.clone());
                    self.ensure(&r)
                }
            }
            _ => self.v.foresee = Some((r, ctx.time)),
        }
        ctx.request_repaint_after(Duration::from_millis(110))
    }
    pub fn go(&mut self, r: Route) {
        if r.uri() == mystify_core::dj::URI {
            self.open_dj();
            return;
        }
        if r != self.route {
            self.v.past.push(self.route.clone());
            self.v.forward.clear();
            self.switch(r)
        } else {
            self.v.expanded = false;
            self.uncover()
        }
    }
    /// Closes the lyrics where they lie over the page.
    fn uncover(&mut self) {
        if css::spotify() && self.v.pane == Pane::Lyrics {
            self.v.pane = Pane::None
        }
    }
    pub fn switch(&mut self, r: Route) {
        self.v.menu = None;
        self.v.strip_drag = None;
        self.v.strip_inertia = None;
        self.v.selecting = false;
        self.v.selected_tracks.clear();
        self.v.selection_uri.clear();
        self.v.selection_anchor = None;
        self.v.search_history_open = false;
        self.v.settings_find = Default::default();
        self.v.playlist_find_open = false;
        self.v.playlist_find_focus = false;
        self.v.playlist_find_typing = false;
        self.v.playlist_find_scroll_top = false;
        self.v.playlist_find_query.clear();
        self.v.playlist_find_matches = None;
        self.v.editing = false;
        self.v.expanded = false;
        self.uncover();
        // The field may be gone from the next page, and only it could clear this.
        self.v.searching = false;
        self.v.search_at = None;
        self.v.query = if let Route::Search(q) = &r {
            q.clone()
        } else {
            String::new()
        };
        let old_route = self.route.clone();
        let old_page = self.pages.get(&old_route).cloned();
        if self.v.edit_when_ready.as_deref() != Some(r.uri()) {
            self.v.edit_when_ready = None;
        }
        let leave_home = matches!(old_route, Route::Home(_)) && !matches!(r, Route::Home(_));
        let transition = self
            .v
            .next_transition
            .take()
            .unwrap_or(Transition::Reveal);
        if !(matches!(transition, Transition::None)
            && matches!((&old_route, &r), (Route::Home(_), Route::Home(_))))
        {
            self.v.home_prev = None;
        }
        self.v.transition = transition;
        self.v.transition_at = -1.;
        self.v.loading_since = None;
        self.v.loading_out_from = 0.;
        self.v.page_in_at = 0.;
        self.v.hero_current = None;
        self.v.rendering_old = false;
        if matches!(
            transition,
            Transition::Slide(_) | Transition::SlideX(_) | Transition::Morph
        ) {
            self.v.prev_route = Some(old_route.clone());
            self.v.prev_page = old_page;
        } else {
            self.v.prev_route = None;
            self.v.prev_page = None;
        }
        if !matches!(transition, Transition::Morph) {
            self.v.cover_morph = None;
            self.v.morph_back = None;
        }
        if matches!(transition, Transition::Reveal) {
            self.v.entered = -1.;
        }
        if let Some(index) = sidebar_index(&r) {
            self.v.side_index = index;
        }
        if r == Route::Settings {
            self.jobs.cache(false)
        }
        self.ensure(&r);
        self.route = r;
        if matches!(self.route, Route::Recents(_))
            && self.pages.contains_key(&self.route)
            && !self.loading.contains_key(&self.route)
            && !self.errors.contains_key(&self.route)
        {
            let recents = self.route.clone();
            self.reload(recents);
        }
        // Refresh Home in the background while the user is on another page,
        // so returning to it never swaps the visible feed in place.
        if leave_home
            && self.pages.contains_key(&old_route)
            && !self.loading.contains_key(&old_route)
            && !self.errors.contains_key(&old_route)
        {
            self.reload(old_route);
        }
    }
    /// Switching from the sidebar moves the page vertically in the direction
    /// of the sidebar item (`1.0` from below, `-1.0` from above).
    pub fn navigate_side(&mut self, r: Route, index: usize) {
        if r == self.route {
            self.v.next_transition = None;
            self.go(r);
            return;
        }
        let old = self.v.side_index;
        let dir = if index > old {
            1.
        } else if index < old {
            -1.
        } else {
            1.
        };
        self.v.side_index = index;
        self.v.next_transition = Some(Transition::Slide(dir));
        self.go(r);
    }
    fn reverse_morph_for(&self, target: &Route, old: &Route) -> Option<CoverMorph> {
        let b = self
            .v
            .morph_back
            .as_ref()
            .filter(|b| b.dest == *old && b.origin == *target)?
            .clone();
        let from = self
            .v
            .hero_current
            .as_ref()
            .filter(|(r, _)| *r == *old)
            .map(|(_, r)| *r)
            .or(b.hero)?;
        Some(CoverMorph {
            art: b.art,
            round: [b.round[1], b.round[0]],
            fallback: b.fallback,
            from,
            to: b.card,
            dest_route: target.clone(),
            at: -1.,
            reverse: true,
        })
    }
    fn forward_morph_for(&self, target: &Route, old: &Route) -> Option<CoverMorph> {
        let b = self
            .v
            .morph_back
            .as_ref()
            .filter(|b| b.origin == *old && b.dest == *target)?
            .clone();
        Some(CoverMorph {
            art: b.art,
            round: b.round,
            fallback: b.fallback,
            from: b.card,
            to: Rect::default(),
            dest_route: target.clone(),
            at: -1.,
            reverse: false,
        })
    }
    pub fn history_back(&mut self) {
        let Some(r) = self.v.past.pop() else {
            return;
        };
        self.v.forward.push(self.route.clone());
        let old = self.v.side_index;
        let target = sidebar_index(&r);
        if let Some(index) = target {
            self.v.side_index = index;
        }
        let dir = match target {
            Some(index) if index < old => -1.,
            Some(index) if index > old => 1.,
            _ => -1.,
        };
        let same_home = matches!((&self.route, &r), (Route::Home(_), Route::Home(_)));
        let reverse = self
            .reverse_morph_for(&r, &self.route)
            .filter(|_| !same_home);
        self.v.next_transition = Some(if let Some(m) = reverse {
            self.v.cover_morph = Some(m);
            Transition::Morph
        } else if same_home {
            Transition::SlideX(-1.)
        } else {
            Transition::Slide(dir)
        });
        self.switch(r);
    }
    pub fn history_forward(&mut self) {
        let Some(r) = self.v.forward.pop() else {
            return;
        };
        self.v.past.push(self.route.clone());
        let old = self.v.side_index;
        let target = sidebar_index(&r);
        if let Some(index) = target {
            self.v.side_index = index;
        }
        let dir = match target {
            Some(index) if index < old => -1.,
            Some(index) if index > old => 1.,
            _ => 1.,
        };
        let same_home = matches!((&self.route, &r), (Route::Home(_), Route::Home(_)));
        let forward = self
            .forward_morph_for(&r, &self.route)
            .filter(|_| !same_home);
        self.v.next_transition = Some(if let Some(m) = forward {
            self.v.cover_morph = Some(m);
            Transition::Morph
        } else if same_home {
            Transition::SlideX(1.)
        } else {
            Transition::Slide(dir)
        });
        self.switch(r);
    }
    pub fn open(&mut self, ctx: &mut Context, u: &str) {
        if mystify_core::dj::is_uri(u) {
            self.open_dj_checked(ctx);
        } else if let Some(r) = Route::link(u) {
            self.go(r)
        } else if u == LOCAL {
            self.go(Route::Files)
        } else {
            ctx.toast(
                Some(Icon::Info),
                tr("This link isn’t available in the catalog"),
            )
        }
    }

    /// Opens the album of `t` directly (used when clicking the cover in Song Details).
    pub fn open_song_album(&mut self, t: &Track) -> bool {
        if t.narration.is_some() || local_files::is_local_uri(&t.uri) {
            return false;
        }
        let Some(album) = t.album.as_ref().filter(|a| a.uri.starts_with("spotify:album:")) else {
            return false;
        };
        self.v.expanded = false;
        self.v.fullscreen = false;
        self.v.open_song_release = None;
        self.go(Route::item(&album.uri));
        true
    }

    /// Opens the album of `t` when it has multiple tracks, or the solo song page when it is a
    /// single-track release (or has no album).
    pub fn open_song_release(&mut self, t: &Track) -> bool {
        if t.narration.is_some() || local_files::is_local_uri(&t.uri) {
            return false;
        }
        self.v.expanded = false;
        self.v.fullscreen = false;
        let track_route = Route::link(&t.uri);
        if let Some(album) = t.album.as_ref().filter(|a| a.uri.starts_with("spotify:album:")) {
            let album_route = Route::item(&album.uri);
            if let Some(Page::Album(a)) = self.pages.get(&album_route).map(AsRef::as_ref) {
                self.v.open_song_release = None;
                if a.tracks.len() <= 1 {
                    if let Some(tr) = track_route {
                        self.go(tr);
                        return true;
                    }
                }
                self.go(album_route);
                return true;
            }
            self.v.open_song_release = track_route.map(|tr| (album_route.clone(), tr));
            self.go(album_route);
            return true;
        }
        if let Some(tr) = track_route {
            self.v.open_song_release = None;
            self.go(tr);
            return true;
        }
        false
    }

    /// When an album opened from a song title finishes loading with only 1 track, redirect to the
    /// solo track page without adding an extra history entry.
    fn check_song_release_redirect(&mut self, route: &Route, page: &Page) -> Option<Route> {
        let matches = self
            .v
            .open_song_release
            .as_ref()
            .is_some_and(|(album_route, _)| album_route == route && self.route == *route);
        if !matches {
            return None;
        }
        let (_, track_route) = self.v.open_song_release.take()?;
        match page {
            Page::Album(album) if album.tracks.len() <= 1 => Some(track_route),
            _ => None,
        }
    }
    /// Moves a list that starts to play to the front of Recents.
    fn touch_library(&mut self) {
        if self.audio.is_playing() && self.audio.context_uri != self.v.library_last {
            self.v.library_last = self.audio.context_uri.clone();
            self.v.library_played.insert(self.v.library_last.clone(), iso(now_ms()));
            self.mark_played()
        }
    }
    /// Spotify may not know yet what has just played, so every load of the library is told again.
    fn mark_played(&mut self) {
        let Some(page) = self.pages.get_mut(&Route::library()).filter(|_| !self.v.library_played.is_empty()) else { return };
        if let Page::Library(l) = Arc::make_mut(page) {
            for i in &mut l.items {
                let at = library::item_route(i).and_then(|r| self.v.library_played.get(r.uri()));
                if let Some(at) = at.filter(|at| **at > i.played_at) {
                    i.played_at = at.clone()
                }
            }
        }
    }
    pub fn library(&self) -> &[LibraryItem] {
        match self.pages.get(&Route::library()).map(AsRef::as_ref) {
            Some(Page::Library(l)) => &l.items,
            _ => &[],
        }
    }
    pub fn saved(&self, u: &str) -> bool {
        if let Some(value) = self.v.membership.get(u) {
            return *value;
        }
        if u.starts_with("spotify:track:") {
            self.likes.contains(u)
        } else {
            self.pages.iter().any(|(r, p)| {
                matches!(r, Route::Library(_))
                    && matches!(p.as_ref(),Page::Library(l) if l.items.iter().any(|i|i.uri==u))
            })
        }
    }
    pub fn artist_blocked(&self, uri: &str) -> bool {
        self.extra.blocked_artists.iter().any(|u| u == uri)
    }
    pub fn track_blocked(&self, track: &Track) -> bool {
        track.artists.iter().any(|a| self.artist_blocked(&a.uri))
    }
    pub fn sleep_status(&self) -> Option<String> {
        match self.v.sleep.as_ref()? {
            SleepTimer::Minutes { until, .. } => {
                let secs = until
                    .saturating_duration_since(Instant::now())
                    .as_secs()
                    .max(1);
                Some(format!("{}:{:02}", secs / 60, secs % 60))
            }
            SleepTimer::EndOfTrack { .. } => Some(tr("End of track").into()),
        }
    }
    pub fn set_sleep_minutes(&mut self, ctx: &mut Context, minutes: u64) {
        let until = Instant::now() + Duration::from_secs(minutes * 60);
        self.v.sleep = Some(SleepTimer::Minutes { until, minutes });
        self.apply_sleep_fade();
        ctx.toast(
            Some(Icon::Clock),
            &tf(
                "Sleep timer set for {count} minutes",
                &[("count", &minutes.to_string())],
            ),
        );
        ctx.request_repaint();
    }
    pub fn set_sleep_end_of_track(&mut self, ctx: &mut Context) {
        let Some(uri) = self.audio.now_playing.as_ref().map(|t| t.uri.clone()) else {
            ctx.toast(Some(Icon::Info), tr("Nothing is playing."));
            return;
        };
        self.v.sleep = Some(SleepTimer::EndOfTrack { uri });
        self.apply_sleep_fade();
        ctx.toast(
            Some(Icon::Clock),
            tr("Sleep timer set for the end of this track"),
        );
        ctx.request_repaint();
    }
    pub fn clear_sleep(&mut self, ctx: Option<&mut Context>) {
        self.v.sleep = None;
        self.apply_sleep_fade();
        if let Some(c) = ctx {
            c.toast(Some(Icon::Clock), tr("Sleep timer turned off"));
            c.request_repaint();
        }
    }
    pub fn remote_target(&self) -> Option<&str> {
        (!self.v.connect_remote.is_empty()).then_some(self.v.connect_remote.as_str())
    }
    pub fn remote_ab_active(&self) -> bool {
        self.v.remote_ab.markers() != mystify_player::AbRepeat::Off
    }

    /// The hidden/minimized app has no frame Context. Use a non-consuming
    /// current Connect snapshot so visible-mode error notifications aren't lost.
    pub fn poll_remote_ab_minimized(&mut self, local: &PlayerState) {
        if !self.remote_ab_active() { return; }
        let state = self.connect.snapshot();
        let device = if !self.extra.no_connect && !local.is_playing() && !local.audio_loading
            && self.v.connect_pending.is_none()
        {
            state.cluster.as_ref().filter(|c| c.active_is_remote(&self.extra.connect_id))
                .map(|c| c.active_device_id.as_str())
        } else { None };
        if let Some((key, ms)) = self.v.remote_ab.tick(&state, device, now_ms(), Instant::now()) {
            let receipt = self.connect.seek_ab(key, ms);
            self.v.remote_ab.requested(receipt, Instant::now(), ms);
        }
    }

    fn active_remote_id(&self, local: &PlayerState) -> Option<String> {
        if self.extra.no_connect || !self.v.connect.enabled || !self.v.connect.connected {
            return None;
        }
        let cluster = self.v.connect.cluster.as_ref()?;
        if !cluster.active_is_remote(&self.extra.connect_id) {
            return None;
        }
        if local.is_playing() || local.audio_loading {
            return None;
        }
        cluster.active().map(|_| cluster.active_device_id.clone())
    }
    fn pause_active(&mut self) {
        if let Some(id) = self.remote_target().map(str::to_owned) {
            self.connect.set_paused(&id, true);
        } else {
            self.player.send(PlayerCommand::SetPaused(true));
        }
    }
    pub fn seek_active(&mut self, ms: u64) {
        if let Some(id) = self.remote_target().map(str::to_owned) {
            if self.v.remote_ab.markers() != mystify_player::AbRepeat::Off {
                let key = connect::AbKey::current(&self.v.connect, &id);
                if let Some((key, target)) = self.v.remote_ab.seek(key, ms) {
                    let receipt = self.connect.seek_ab(key, target);
                    self.v.remote_ab.requested(receipt, Instant::now(), target);
                }
            } else {
                self.connect.seek(&id, ms);
            }
        } else {
            self.player.seek_ms(ms);
        }
    }
    /// Seeks `by` milliseconds from here, or from the last target while presses follow each other:
    /// the player reports its position late, and another device much later. Runs every frame, with
    /// 0 when nothing was pressed.
    pub fn seek_by(&mut self, ctx: &mut Context, by: i64) {
        let duration = self.audio.duration_ms;
        let Some(song) = self.audio.now_playing.as_ref().map(|t| &t.uri).filter(|_| duration > 0) else { return };
        let id = Id::new("seek-run");
        let mut run: SeekRun = ctx.take(id);
        if run.song != *song || ctx.time - run.at > 2. {
            if by == 0 {
                return;
            }
            run = SeekRun { song: song.clone(), to: self.audio.position_ms, at: ctx.time, sent: f64::NEG_INFINITY, waits: false }
        }
        if by != 0 {
            let played = if self.audio.is_playing() { ((ctx.time - run.at) * 1000.) as u64 } else { 0 };
            run.to = seek_target(run.to + played, by, duration);
            run.at = ctx.time;
            run.waits = true
        }
        // Whatever else was pressed may move the song too.
        let over = by == 0 && (ctx.input.pressed || !ctx.input.keys.is_empty());
        // Another device takes one request after the other, and Spotify limits how many.
        if run.waits && (over || self.remote_target().is_none() || ctx.time - run.sent >= 0.2) {
            self.seek_active(run.to);
            run.sent = ctx.time;
            run.waits = false
        }
        if run.waits {
            ctx.request_repaint_after(Duration::from_millis(200))
        }
        if !over {
            ctx.set(id, run)
        }
    }
    pub fn set_volume_active(&mut self, volume: f32) {
        if let Some(id) = self.remote_target().map(str::to_owned) {
            let locked = self
                .v
                .connect
                .cluster
                .as_ref()
                .and_then(|c| c.active())
                .is_some_and(|d| d.id == id && d.disable_volume);
            if !locked {
                self.connect.set_volume(&id, volume);
            }
        } else {
            self.player.set_volume(volume);
        }
    }
    pub fn toggle_shuffle_active(&mut self) {
        let on = !self.audio.shuffle;
        if let Some(id) = self.remote_target().map(str::to_owned) {
            self.connect.set_shuffle(&id, on);
        } else if on && css::spotify() && self.mixes(&self.audio.context_uri) {
            self.mixer.confirm = Some(mixer::MixAction::Shuffle);
        } else {
            self.player.set_shuffle(on);
        }
    }
    pub fn set_repeat_active(&mut self, mode: RepeatMode) {
        if let Some(id) = self.remote_target().map(str::to_owned) {
            self.connect
                .set_repeat(&id, mode == RepeatMode::Track, mode == RepeatMode::Context);
        } else {
            self.player.set_repeat(mode);
        }
    }
    pub fn cycle_repeat_active(&mut self) {
        let mode = match self.audio.repeat {
            RepeatMode::Off => RepeatMode::Context,
            RepeatMode::Context => RepeatMode::Track,
            RepeatMode::Track => RepeatMode::Off,
        };
        self.set_repeat_active(mode);
    }
    pub fn queue_track_active(&mut self, track: &Track, next: bool) {
        if let Some(id) = self.remote_target().map(str::to_owned) {
            self.connect.queue(&id, &track.uri, next);
        } else if next {
            self.player.play_next(track.clone());
        } else {
            self.player.add_to_queue(track.clone());
        }
    }
    pub fn connect_transfer(&mut self, ctx: &mut Context, from: &str, to: &str, paused: bool) {
        if !self.v.connect.connected {
            ctx.toast(Some(Icon::Warning), tr("Spotify Connect is offline."));
            return;
        }
        if from.is_empty() || to.is_empty() || from == to {
            return;
        }
        self.v.remote_ab.clear();
        self.v.connect_pending = Some((to.into(), ctx.time));
        self.connect.transfer(from, to, paused);
        ctx.request_repaint();
    }
    fn build_remote_state(
        &self,
        cluster: &connect::ClusterView,
        local: &PlayerState,
        now: u64,
    ) -> PlayerState {
        let remote = &cluster.player;
        let device = cluster.active();
        let cache = &self.v.remote_tracks;
        let track_for = |rt: &connect::RemoteTrackView, duration_ms: u64| {
            cache
                .get(&rt.uri)
                .cloned()
                .unwrap_or_else(|| remote_track_fallback(rt, duration_ms))
        };
        let duration = if remote.duration_ms > 0 {
            remote.duration_ms as u64
        } else {
            track_for(&remote.track, 0).duration_ms
        };
        let mut now_playing = if remote.track.uri.is_empty() {
            None
        } else {
            Some(track_for(&remote.track, duration))
        };
        if let Some(t) = now_playing.as_mut() {
            if t.duration_ms == 0 {
                t.duration_ms = duration;
            }
        }
        let upcoming: Vec<mystify_player::UpcomingItem> = remote
            .next
            .iter()
            .take(64)
            .enumerate()
            .map(|(i, rt)| {
                let track = track_for(rt, 0);
                let source = match rt.provider.as_str() {
                    "queue" => mystify_player::UpcomingSource::UserQueue(i),
                    "autoplay" => mystify_player::UpcomingSource::Autoplay(i),
                    _ => mystify_player::UpcomingSource::Context(i),
                };
                mystify_player::UpcomingItem { source, track }
            })
            .collect();
        let context_label = remote
            .context_metadata
            .get("context_description")
            .or_else(|| remote.context_metadata.get("context_title"))
            .or_else(|| remote.page_metadata.get("context_description"))
            .cloned()
            .or_else(|| {
                match self
                    .pages
                    .get(&Route::item(&remote.context_uri))
                    .map(AsRef::as_ref)
                {
                    Some(Page::List(p)) => Some(item_title(&p.uri, &p.title).to_owned()),
                    Some(Page::Album(a)) => Some(a.title.clone()),
                    Some(Page::Artist(a)) => Some(a.name.clone()),
                    Some(Page::Show(s, _)) => Some(s.show.name.clone()),
                    Some(Page::Track(t)) => Some(t.title.clone()),
                    _ => None,
                }
            })
            .or_else(|| {
                device.map(|d| {
                    if d.is_self {
                        tr("This computer").into()
                    } else {
                        tf("Playing on {device}", &[("device", &d.name)])
                    }
                })
            })
            .unwrap_or_else(|| tr("Connect").into());
        let mut volume = device.map(|d| d.volume()).unwrap_or(local.volume);
        if let Some(rv) = &self.v.connect_volume {
            if Some(rv.target.as_str()) == device.map(|d| d.id.as_str()) {
                volume = rv.value;
            }
        }
        let mut state = PlayerState::default();
        state.now_playing = now_playing;
        state.context_uri = remote.context_uri.clone();
        state.context_label = context_label;
        state.context_len = remote.index_track as usize + 1 + upcoming.len();
        state.context_revision = cluster.changed_timestamp_ms.max(0) as u64;
        state.context_index = remote.index_track as usize;
        state.shuffle = remote.shuffle;
        state.repeat = if remote.repeat_track {
            RepeatMode::Track
        } else if remote.repeat_context {
            RepeatMode::Context
        } else {
            RepeatMode::Off
        };
        state.auto_advance = local.auto_advance;
        state.audio_loading = remote.is_buffering;
        state.playing = remote.is_active_playing() && state.now_playing.is_some();
        state.paused = remote.is_paused;
        state.position_ms = remote.position_at(now);
        state.duration_ms = duration;
        state.ab_repeat_available = connect::AbKey::current(&self.v.connect, &cluster.active_device_id).is_some();
        if state.ab_repeat_available {
            state.ab_repeat = self.v.remote_ab.markers();
        }
        state.volume = volume.clamp(0., 1.);
        state.error_serial = local.error_serial;
        state.format_label.clear();
        state.upcoming = Arc::new(upcoming);
        state
    }
    fn sync_connect(&mut self, ctx: &mut Context) {
        if let Some(snapshot) = self.connect.changed() {
            let error_changed = snapshot.error_seq != self.v.connect.error_seq;
            let error = snapshot.error.clone();
            self.v.connect = snapshot;
            if error_changed {
                if let Some(message) = error {
                    ctx.toast(Some(Icon::Warning), connect_toast(&message));
                }
            }
        }
        let mut send_volume = None;
        if let Some(rv) = self.v.connect_volume.as_mut() {
            if ctx.time - rv.changed_at > 1.2 {
                self.v.connect_volume = None;
            } else if ctx.time - rv.sent_at >= 0.06 {
                rv.sent_at = ctx.time;
                send_volume = Some((rv.target.clone(), rv.value));
            }
        }
        if let Some((target, value)) = send_volume {
            let locked = self
                .v
                .connect
                .cluster
                .as_ref()
                .and_then(|c| c.device(&target))
                .is_some_and(|d| d.disable_volume);
            if !locked {
                self.connect.set_volume(&target, value);
            } else {
                self.v.connect_volume = None;
            }
        }
        if let Some((target, at)) = self.v.connect_pending.clone() {
            let active = self
                .v
                .connect
                .cluster
                .as_ref()
                .map(|c| c.active_device_id.as_str())
                .unwrap_or_default();
            if active == target || ctx.time - at > 8. {
                self.v.connect_pending = None;
            }
        }
        if !self.extra.no_connect && self.v.connect.enabled && self.v.connect.connected {
            if let Some(cluster) = self.v.connect.cluster.clone() {
                if cluster.active_is_remote(&self.extra.connect_id) {
                    let current = cluster.player.track.uri.as_str();
                    if current.starts_with("spotify:track:")
                        && cluster.player.duration_ms <= 10 * 60 * 1000
                        && self.v.connect_prefetched != current
                    {
                        self.v.connect_prefetched = current.to_string();
                        self.player.prefetch(current);
                    }
                    let uris: Vec<String> = std::iter::once(&cluster.player.track)
                        .chain(cluster.player.next.iter())
                        .take(24)
                        .map(|rt| rt.uri.clone())
                        .filter(|u| {
                            (u.starts_with("spotify:track:") || u.starts_with("spotify:episode:"))
                                && !self.v.remote_tracks.contains_key(u)
                                && !self.v.connect_fetching.contains(u)
                                && !self.v.connect_skipped.contains(u)
                        })
                        .collect();
                    if !uris.is_empty() && ctx.time - self.v.connect_fetch_at >= 0.8 {
                        self.v.connect_fetch_at = ctx.time;
                        for uri in &uris {
                            self.v.connect_fetching.insert(uri.clone());
                        }
                        self.jobs.connect_tracks(uris);
                    }
                }
            }
        }
    }
    pub fn sleep_poll(&mut self, ctx: Option<&mut Context>) {
        self.apply_sleep_fade();
        let Some(timer) = self.v.sleep.take() else {
            return;
        };
        let mut ended = false;
        match timer {
            SleepTimer::Minutes { until, minutes } => {
                if Instant::now() >= until {
                    if self.remote_target().is_none() || self.audio.is_playing() {
                        self.pause_active();
                    }
                    ended = true;
                } else {
                    self.v.sleep = Some(SleepTimer::Minutes { until, minutes });
                }
            }
            SleepTimer::EndOfTrack { uri } => {
                let now_uri = self.audio.now_playing.as_ref().map(|t| t.uri.as_str());
                if let Some(serial) = self.v.everyday.sleep_end {
                    if serial != self.local.finished_serial || (now_uri.is_none() && !self.local.audio_loading) {
                        ended = true;
                    } else {
                        let uri = now_uri.filter(|&s| s != uri).map(str::to_owned).unwrap_or(uri);
                        self.v.sleep = Some(SleepTimer::EndOfTrack { uri });
                    }
                } else if now_uri == Some(uri.as_str()) {
                    if self.audio.is_playing()
                        && self.audio.duration_ms > 0
                        && self.audio.position_ms.saturating_add(900) >= self.audio.duration_ms
                    {
                        self.pause_active();
                        ended = true;
                    } else {
                        self.v.sleep = Some(SleepTimer::EndOfTrack { uri });
                    }
                } else if let Some(new_uri) = now_uri {
                    self.v.sleep = Some(SleepTimer::EndOfTrack { uri: new_uri.to_owned() });
                } else {
                    ended = true;
                }
            }
        }
        if ended {
            self.apply_sleep_fade();
            if let Some(c) = ctx {
                c.toast(Some(Icon::Moon), tr("Sleep timer ended"));
                c.request_repaint();
            }
        }
    }
    pub fn check_saved(&mut self, u: &str) {
        if self.v.membership.contains_key(u) || self.pending.is_some() {
            return;
        }
        self.v.membership.insert(u.into(), self.saved(u));
        let j = self.jobs.clone();
        let rev = self.v.revision;
        let u = u.to_string();
        tokio::spawn(async move {
            if let Ok(data) = actions::are_in_library(&j.api, std::slice::from_ref(&u)).await {
                if let Some((_, saved)) = data.first() {
                    j.send(Event::Saved(u, rev, *saved))
                }
            }
        });
    }
    pub fn scan(&mut self) {
        if !self.v.scanning {
            self.v.scanning = true;
            let paths = self.prefs.local_folders.iter().chain(&self.prefs.local_files);
            self.jobs.scan(paths.cloned().collect())
        }
    }
    /// Adds one audio file, unless its folder is scanned anyway.
    pub fn add_file(&mut self, path: &std::path::Path) {
        if self.v.scanning {
            self.v.rescan = true
        }
        if self.prefs.add_local_file(path) {
            self.save()
        }
        self.scan()
    }
    pub fn add_folder(&mut self, path: String) {
        if self.v.scanning {
            self.v.rescan = true
        }
        if self.prefs.add_local_folder(path) {
            self.save()
        }
        self.scan()
    }
    pub fn sync_tray(&mut self) {
        let a = &self.audio;
        let tip = match a.now_playing.as_ref().filter(|_| a.playing || a.paused) {
            Some(t) => {
                let artists = t.artist_names.trim();
                if artists.is_empty() {
                    format!("Mystify — {}", t.title)
                } else {
                    format!("Mystify — {} — {}", t.title, artists)
                }
            }
            None => "Mystify".into(),
        };
        tray::status(&tip, a.is_playing());
    }
    pub fn start(&mut self, label: &str, uri: &str, ts: &[Track], idx: usize) {
        if ts.is_empty() {
            return;
        }
        let tracks: Vec<Track> = if self.extra.blocked_artists.is_empty() {
            ts.to_vec()
        } else {
            ts.iter()
                .filter(|t| !self.track_blocked(t))
                .cloned()
                .collect()
        };
        self.dj.cancel();
        self.v.radio_seq = self.v.radio_seq.wrapping_add(1);
        self.v.remote_ab.clear();
        self.v.started = true;
        self.v.pending_play = None;
        self.v.restore = None;
        if tracks.is_empty() {
            return;
        }
        // By place, not by song: a list may have the same one twice.
        let start = ts.iter().take(idx).filter(|t| !self.track_blocked(t)).count().min(tracks.len() - 1);
        self.player
            .play_context(label.into(), uri.into(), tracks, start)
    }
    pub fn single(&mut self, t: &Track) {
        if !t.is_playable() || self.track_blocked(t) {
            return;
        }
        self.dj.cancel();
        self.v.radio_seq = self.v.radio_seq.wrapping_add(1);
        self.v.remote_ab.clear();
        self.v.started = true;
        self.v.pending_play = None;
        self.v.restore = None;
        self.player.play_track(t.clone())
    }
    pub fn play_route(&mut self, ctx: &mut Context, r: Route) {
        // A pressed play button picks from DJ; opening the card only opens the menu.
        if mystify_core::dj::is_uri(r.uri()) {
            if self.dj_access == Some(true) {
                self.open_dj();
                self.dj_pick(ctx);
            } else {
                self.open_dj_checked(ctx);
            }
            return;
        }
        self.dj.cancel();
        if self.audio.is_context_active(r.uri()) && self.audio.error.is_none() {
            self.toggle();
            return;
        }
        self.v.restore = None;
        self.v.pending_play = Some(r.clone());
        if self.errors.contains_key(&r) {
            self.reload(r.clone())
        } else {
            self.ensure(&r)
        }
        self.resolve(ctx);
        self.resolve_queue(ctx)
    }

    /// Queues one or more playable, non-blocked tracks in order with a single toast summary.
    pub fn queue_tracks_batch(&mut self, ctx: &mut Context, tracks: &[Track]) {
        let mut added = 0usize;
        for t in tracks {
            if t.is_playable() && !self.track_blocked(t) {
                self.queue_track_active(t, false);
                added += 1;
            }
        }
        if added == 0 {
            ctx.toast(Some(Icon::Info), tr("No playable songs to queue."));
        } else if added == 1 {
            ctx.toast(Some(Icon::Queue), tr("Added to queue"));
        } else {
            ctx.toast(
                Some(Icon::Queue),
                &tf("Added {count} songs to queue", &[("count", &added.to_string())]),
            );
        }
    }

    /// Queues every playable song of a playlist or album, fetching the page first if needed.
    pub fn queue_route(&mut self, ctx: &mut Context, r: Route) {
        self.v.pending_queue = Some(r.clone());
        if self.errors.contains_key(&r) {
            self.reload(r.clone());
        } else {
            self.ensure(&r);
        }
        let had = self.v.pending_queue.is_some();
        self.resolve_queue(ctx);
        if had && self.v.pending_queue.is_some() {
            ctx.toast(Some(Icon::Queue), tr("Adding to queue…"));
        }
    }

    fn resolve_queue(&mut self, ctx: &mut Context) {
        let Some(r) = self.v.pending_queue.clone() else {
            return;
        };
        if self.loading.contains_key(&r) {
            let ready = self.pages.get(&r).and_then(|p| p.playback()).is_some_and(|(.., ts)| !ts.is_empty());
            if !ready {
                return;
            }
        }
        self.v.pending_queue = None;
        let tracks = match self.pages.get(&r).cloned().as_deref() {
            Some(Page::List(l)) => self.playlist_tracks_ordered(l),
            Some(Page::Episode(e)) => vec![e.as_track()],
            Some(other) => other.playback().map(|(.., ts)| ts.to_vec()).unwrap_or_default(),
            None => Vec::new(),
        };
        if !tracks.is_empty() {
            self.queue_tracks_batch(ctx, &tracks);
        } else if self.errors.contains_key(&r) {
            ctx.toast(Some(Icon::Warning), tr("Couldn’t load tracks to queue."));
        }
    }
    pub fn toggle(&mut self) {
        if let Some(id) = self.remote_target().map(str::to_owned) {
            let pause = self.audio.is_playing();
            self.connect.set_paused(&id, pause);
            return;
        }
        if self.audio.now_playing.is_some() {
            self.player.toggle_pause()
        } else if let Some(p) = self.pages.get(&Route::item(LIKED)).cloned() {
            if let Page::List(l) = p.as_ref() {
                let ts = self.playlist_tracks_ordered(l);
                self.start_collection(&l.title, &l.uri, &ts, None)
            } else if let Some((l, u, ts)) = p.playback() {
                self.start_collection(l, u, ts, None)
            }
        }
    }
    fn resolve(&mut self, ctx: &mut Context) {
        if self.v.restore.is_some() && self.player.snapshot().now_playing.is_some() {
            self.v.restore = None;
        }
        let restore = self.v.restore.is_some() && !self.v.started;
        let Some(r) = self
            .v
            .pending_play
            .clone()
            .or_else(|| self.v.restore.clone())
        else {
            return;
        };
        if self.loading.contains_key(&r) {
            // What is known already plays at once, if it has the song to go on with.
            let enough = self.pages.get(&r).and_then(|p| p.playback()).is_some_and(|(.., ts)| {
                !ts.is_empty() && (!restore || self.v.pending_play.is_some() || ts.iter().any(|t| t.uri == self.prefs.last_track_uri))
            });
            if !enough {
                return;
            }
        }
        self.v.pending_play = None;
        self.v.restore = None;
        let p = self.pages.get(&r).cloned();
        let data = match p.as_deref() {
            Some(Page::List(l)) => Some((
                l.title.clone(),
                l.uri.clone(),
                self.playlist_tracks_ordered(l),
            )),
            Some(Page::Episode(e)) => {
                let t = e.as_track();
                Some((t.title.clone(), t.uri.clone(), vec![t]))
            }
            Some(other) => other
                .playback()
                .map(|(l, u, ts)| (l.to_string(), u.to_string(), ts.to_vec())),
            None => None,
        };
        if restore {
            if let Some((_, _, ts)) = data.as_ref() {
                if let Some(idx) = ts.iter().position(|t| t.uri == self.prefs.last_track_uri) {
                    let position_ms = self.prefs.last_position_ms.min(ts[idx].duration_ms);
                    let (label, uri, ts) = data.expect("checked above");
                    self.player.send(PlayerCommand::Restore {
                        label,
                        uri,
                        tracks: ts,
                        index: idx,
                        position_ms,
                        volume: self.prefs.volume,
                    });
                    return;
                }
            }
            if let Some(other) = Route::link(&self.prefs.last_track_uri).filter(|k| *k != r) {
                self.ensure(&other);
                self.v.restore = Some(other)
            }
        } else if let Some((l, u, ts)) = data.filter(|x| !x.2.is_empty()) {
            self.start_collection(&l, &u, &ts, None)
        } else {
            ctx.toast(
                Some(Icon::Info),
                self.errors
                    .get(&r)
                    .copied()
                    .unwrap_or(tr("No audio available for this item")),
            )
        }
    }
    pub fn tick(&mut self, ctx: &mut Context) {
        #[cfg(windows)]
        setup::handoff(ctx, &mut self.setup_child);
        if self.v.loading_since.is_none() && self.loading.contains_key(&self.route) {
            self.v.loading_since = Some(ctx.time);
        }
        self.sync_connect(ctx);
        let local = self.player.snapshot();
        self.local = local.clone();
        self.mix_tick();
        let remote_id = self.active_remote_id(local.as_ref());
        if remote_id.is_some() && self.v.connect_remote.is_empty() && local.ab_repeat != mystify_player::AbRepeat::Off {
            self.player.send(PlayerCommand::SetAbRepeat {
                generation: local.playback_generation,
                action: mystify_player::AbRepeatAction::Clear,
            });
        }
        self.v.connect_remote = remote_id.unwrap_or_default();
        // Poll at most one guarded remote seek; never dispatch during transfer.
        let ab_device = if self.v.connect_pending.is_none() && !self.v.connect_remote.is_empty() {
            Some(self.v.connect_remote.as_str())
        } else { None };
        if let Some((key, ms)) = self.v.remote_ab.tick(&self.v.connect, ab_device, now_ms(), Instant::now()) {
            let receipt = self.connect.seek_ab(key, ms);
            self.v.remote_ab.requested(receipt, Instant::now(), ms);
        }
        let display = match self.v.connect.cluster.as_ref() {
            Some(cluster) if !self.v.connect_remote.is_empty() => {
                Arc::new(self.build_remote_state(cluster, local.as_ref(), now_ms()))
            }
            _ => local,
        };
        self.track_transition(ctx, &display);
        self.audio = display;
        self.tick_listening();
        self.tick_output_profile();
        self.tick_everyday(ctx);
        self.discover_tick(ctx);
        self.poll_playlist_add(ctx);
        self.touch_library();
        self.remember_played();
        self.dj_tick(ctx);
        self.sleep_poll(Some(ctx));
        self.extra.graphics.apply(ctx, self.extra.eco, self.extra.reduce);
        self.jobs.woken.store(false, std::sync::atomic::Ordering::Release);
        let drain_start = Instant::now();
        for n in 0..=32 {
            if n == 32 || (n >= 8 && drain_start.elapsed() >= Duration::from_millis(6)) {
                // Keep frames responsive while draining cached pages & covers on frame 1.
                ctx.request_repaint();
                break;
            }
            let Ok(event) = self.rx.try_recv() else { break };
            self.handle(ctx, event);
        }
        self.art.trim(ctx);
        self.sync_canvas(ctx);
        self.resolve(ctx);
        self.resolve_queue(ctx);
        self.report_playback_error(ctx);
        if self.local.finished_serial != self.v.finished {
            self.v.finished = self.local.finished_serial;
            self.v.seek = None
        }
        self.sync_tray();
        self.extensions_step(Some(ctx));
        if ctx.time > 0.5 {
            self.v.snapshot_ready = true
        }
        self.start_late_jobs(ctx.time);
        if ctx.time - self.v.saved_at > 15. && self.local.is_playing() {
            self.save_position_async();
            self.v.saved_at = ctx.time
        }
        ctx.request_repaint_after(self.next_frame_in(ctx))
    }

    fn report_playback_error(&mut self, ctx: &mut Context) {
        if self.local.error_serial == self.v.error_serial {
            return;
        }
        self.v.error_serial = self.local.error_serial;
        let Some(error) = self.local.error.as_deref() else { return };
        let code = playback_reason(error);
        let message = friendly(error);
        let label = if error.contains("http status 5") {
            format!("Spotify error ({code}). Try again later.")
        } else if message == tr("Couldn’t load this item. Check your connection and try again.") {
            format!("Playback stopped ({code}).")
        } else {
            message.to_owned()
        };
        ctx.toast(Some(Icon::Warning), label);
    }

    /// Checks that can wait until Home and the library have settled after the start.
    fn start_late_jobs(&mut self, now: f64) {
        if self.v.startup_deferred_done || now < 1.5 {
            return;
        }
        self.v.startup_deferred_done = true;
        if !cfg!(test) {
            self.jobs.dj_access();
            self.updater.check_quiet();
        }
        if !self.v.history_loading && self.v.history_at == 0. {
            self.v.history_loading = true;
            self.jobs.history();
        }
    }

    fn next_frame_in(&self, ctx: &Context) -> Duration {
        // What `Jobs` load wakes the window by itself.
        let busy = self.movie.busy() || self.dj.busy() || self.v.pending_play.is_some() || self.audio.audio_loading;
        Duration::from_millis(if !ctx.input.keys.is_empty() || ctx.input.released {
            20
        } else if busy {
            35
        } else if !self.audio.is_playing() {
            if ctx.input.focused { 2000 } else { 3000 }
        } else if self.v.expanded || matches!(self.v.pane, Pane::Lyrics | Pane::Details) {
            if ctx.input.focused { 125 } else { 250 }
        } else if ctx.input.focused {
            200
        } else {
            500
        })
    }
    fn sync_canvas(&mut self, ctx: &mut Context) {
        let uri = self
            .audio
            .now_playing
            .as_ref()
            .map(|t| t.uri.as_str())
            .unwrap_or_default();
        if uri != self.movie.uri {
            self.movie.clear(ctx);
            self.movie.uri = uri.to_owned();
            if !cfg!(windows) || !uri.starts_with("spotify:track:") {
                self.movie.available = Some(false);
            }
        }
        let can_canvas =
            cfg!(windows) && uri.starts_with("spotify:track:") && !ctx.software_renderer();
        let panel = (self.v.pane == Pane::Details || self.v.expanded)
            && !ctx.software_renderer()
            && !uri.is_empty();
        // Look up Canvas metadata as soon as a track starts, so opening Now Playing does not
        // depend on the first request completing. Failures are retried instead of cached as
        // "unavailable", which used to last until the next track change.
        if can_canvas
            && self.extra.canvas
            && self.movie.available.is_none()
            && self.movie.meta_task.is_none()
            && self.movie.meta_due(ctx.time)
        {
            let token = self.movie.next_token();
            self.movie.meta_task = Some(self.jobs.canvas_meta(uri.to_owned(), token));
        }
        let stage_without_lyrics = self.v.expanded
            && (self.v.stage.mode == 0
                || self.audio.now_playing.as_ref().is_none_or(|t| !self.stage_lyrics_ready_or_loading(t)));
        let visible = panel && (self.v.pane == Pane::Details || stage_without_lyrics);
        if !visible || !self.extra.canvas {
            // Let the closing animation finish and avoid decoding again on a quick reopen.
            if !self.extra.canvas || ctx.time - self.movie.last_visible > 1. {
                self.movie.release_video(ctx);
            }
            return;
        }
        self.movie.last_visible = ctx.time;
        if self.movie.available == Some(true)
            && self.movie.frames.is_empty()
            && self.movie.task.is_none()
            && self.movie.video_due(ctx.time)
        {
            if let Some(info) = self.movie.info.clone() {
                let token = self.movie.next_token();
                self.movie.task = Some(self.jobs.movie(uri.to_owned(), info, token));
            }
        }
    }
    /// Runs what was pressed in other windows, and takes or frees the keys when the setting changed.
    pub fn pump_hotkeys(&mut self, ctx: &mut Context) {
        if !self.extra.hotkeys {
            self.hotkeys = None;
            self.v.hotkeys_tried = false
        } else if !self.v.hotkeys_tried {
            self.v.hotkeys_tried = true;
            self.hotkeys = hotkeys::Hotkeys::start(ctx.waker())
        }
        while let Some(hotkey) = self.hotkeys.as_ref().and_then(|h| h.next()) {
            use hotkeys::Hotkey::*;
            match hotkey {
                Toggle => self.toggle(),
                Next => self.skip(1),
                Previous => self.skip(-1),
                Louder => self.set_volume_active((self.audio.volume + 0.05).min(1.)),
                Quieter => self.set_volume_active((self.audio.volume - 0.05).max(0.)),
            }
        }
    }
    pub fn windows(&mut self, win: Option<&Window>) {
        let Some(w) = win else { return };
        if self.extra.no_keys {
            self.media = None;
            self.v.media_tried = false
        } else if !self.v.media_tried {
            self.v.media_tried = true;
            self.media = media::Media::start(w, &self.player)
        }
        if let Some(m) = &mut self.media {
            self.v.media_error = m.sync(&self.audio).is_err()
        }
        if self.v.fullscreen != w.fullscreen().is_some() {
            chrome::native_frame(w, !self.v.fullscreen);
            w.set_fullscreen(self.v.fullscreen.then_some(Fullscreen::Borderless(None)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{iso, merge_search_history, restore_for_account, seek_target, RecentItem};

    #[test]
    fn times_look_like_those_of_spotify() {
        for (ms, text) in [(0, "1970-01-01T00:00:00Z"), (946_684_799_000, "1999-12-31T23:59:59Z"), (1_709_164_800_000, "2024-02-29T00:00:00Z"), (1_797_966_000_000, "2026-12-22T19:00:00Z"), (4_107_542_400_000, "2100-03-01T00:00:00Z")] {
            assert_eq!(iso(ms), text);
        }
    }
    #[test]
    fn seeking_stays_inside_the_song() {
        assert_eq!(seek_target(74_000, 5000, 197_000), 79_000);
        assert_eq!(seek_target(3000, -5000, 197_000), 0);
        assert_eq!(seek_target(194_000, 5000, 197_000), 196_000);
        assert_eq!(seek_target(0, 5000, 400), 0);
    }

    fn recent(uri: &str) -> RecentItem {
        RecentItem {
            uri: uri.into(),
            title: uri.into(),
            ..Default::default()
        }
    }

    #[test]
    fn playback_snapshot_follows_the_same_account() {
        assert!(restore_for_account("listener", "listener"));
        assert!(restore_for_account("Listener", "listener"));
        assert!(restore_for_account("", "listener"));
        assert!(restore_for_account("listener", ""));
        assert!(!restore_for_account("first", "second"));
    }

    #[test]
    fn search_history_keeps_only_local_and_server_searches() {
        let local = vec![recent("spotify:track:clicked"), recent("spotify:album:x")];
        let server = vec![
            recent("spotify:track:clicked"),
            recent("spotify:artist:y"),
            recent("spotify:track:hidden"),
        ];
        let hidden = vec!["spotify:track:hidden".to_string()];
        let items = merge_search_history(&local, &server, &hidden);
        let uris: Vec<_> = items.iter().map(|item| item.uri.as_str()).collect();
        assert_eq!(
            uris,
            vec![
                "spotify:track:clicked",
                "spotify:album:x",
                "spotify:artist:y"
            ]
        );
    }
}
