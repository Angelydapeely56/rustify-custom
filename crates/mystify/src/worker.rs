//! Network and blocking work live outside the render loop. Each signed-in
//! session owns a separate channel, so a late reply cannot reach a new account.
use super::*;
use native::decode_canvas;
use std::sync::atomic::{AtomicBool, Ordering};

pub enum DownloadOutcome {
    Done(Box<OfflinePlaylist>),
    Cancelled,
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct ExportSummary {
    pub saved: usize,
    pub failed: usize,
    pub last: String,
}

pub enum ExportOutcome {
    Done(ExportSummary),
    Cancelled,
    Failed(String),
}

pub enum Event {
    Outputs(Vec<(String, String)>),
    Account(String, String),
    Saved(String, u64, bool),
    Page(Route, u64, Result<Arc<Page>, &'static str>),
    /// The page as it was the last time, from the disk.
    Known(Route, u64, Page),
    /// `Err(true)` if the server does not have the picture. The bool is true
    /// when the bytes came from a local/disk cache and should show without a fade.
    Art(String, Result<(u32, u32, Vec<u8>, u32, Vec<u8>), bool>, bool),
    SearchMore(Route, SearchGroup, u64, Result<SearchData, &'static str>),
    Canvas(String, u64, Result<Option<canvas::CanvasInfo>, ()>),
    Movie(String, u64, Vec<Arc<Vec<u8>>>),
    History(Option<Vec<RecentItem>>),
    Changed(Result<Option<String>, &'static str>),
    Picked(Option<String>),
    Scanned(bool),
    Cache(Option<u64>),
    ArtistYear(String, Option<u32>),
    DjAccess(Option<bool>),
    /// Songs for the round of Quick discover with this number.
    Discover(u64, Result<Vec<Track>, &'static str>),
    Radio(String, String, u64, Result<Vec<Track>, &'static str>),
    LibraryFolder(String, u64, Result<Vec<LibraryItem>, &'static str>),
    Credits(String, Result<TrackCredits, &'static str>),
    Readings(String, Vec<mystify_core::readings::LineReading>),
    ConnectTracks(Vec<String>, Vec<Track>),
    DownloadProgress(String, String, usize, usize),
    DownloadDone(String, DownloadOutcome),
    ExportProgress(u64, String, usize, usize),
    ExportDone(u64, ExportOutcome),
    ProfileSaved(String, String, Result<(), ()>),
    PickedDownloadFolder(Option<String>),
    PickedExtension(Option<String>),
    PickedBackground(Option<String>),
    PickedTheme(Option<String>),
    PictureShared(listening::picture::Shared),
    /// Songs for an extension: its run, its request, and what they are for.
    ExtensionTracks(u64, u64, Vec<Track>, extensions::TrackUse),
    /// Friend Activity feed entries (or a short error message).
    Friends(Result<Vec<mystify_core::friends::FriendActivity>, String>),
}
#[derive(Clone)]
pub struct Jobs {
    pub api: ApiClient,
    pub user: String,
    pub tx: mpsc::Sender<Event>,
    /// The window knows that there is something to receive.
    pub woken: Arc<AtomicBool>,
    pub limit: Arc<tokio::sync::Semaphore>,
    pub tracks: Arc<std::sync::Mutex<HashMap<String, Track>>>,
    pub show_sort: Arc<std::sync::Mutex<HashMap<String, EpisodeSort>>>,
}
impl Jobs {
    pub fn send(&self, event: Event) {
        // One wake for all that comes before the next frame.
        if self.tx.send(event).is_ok() && !self.woken.swap(true, Ordering::AcqRel) {
            crate::tray::wake()
        }
    }
    /// Changes the display name of the signed-in listener.
    pub fn set_profile_name(&self, username: String, name: String) {
        let j = self.clone();
        tokio::spawn(async move {
            let sp = SpClient::new(j.api.clone());
            let res = sp.edit_profile_name(&username, &name).await.map_err(|_| ());
            j.send(Event::ProfileSaved(username, name, res));
        });
    }
    pub fn episode_sort(&self, uri: &str) -> EpisodeSort {
        self.show_sort
            .lock()
            .ok()
            .and_then(|sorts| sorts.get(uri).copied())
            .unwrap_or_default()
    }
    pub fn dj_access(&self) {
        let j = self.clone();
        tokio::spawn(async move {
            let available = mystify_core::dj::available(&j.api).await;
            j.send(Event::DjAccess(available))
        });
    }
    pub fn load_friends(&self) {
        let j = self.clone();
        tokio::spawn(async move {
            let result = mystify_core::friends::load_friend_activity(&j.api)
                .await
                .map_err(|e| e.to_string());
            j.send(Event::Friends(result));
        });
    }
    pub fn artist_year(&self, uri: String, total: u64) {
        let j = self.clone();
        tokio::spawn(async move {
            let pf = Pathfinder::new(j.api.clone());
            let year = mystify_core::catalog::load_artist_first_year(&pf, &uri, total).await;
            j.send(Event::ArtistYear(uri, year));
        });
    }
    /// `known` asks for the page as it was the last time too, until the current one is there.
    pub fn load(&self, r: Route, id: u64, known: bool) {
        let j = self.clone();
        if known {
            let (j, r) = (self.clone(), r.clone());
            tokio::task::spawn_blocking(move || {
                if let Some(page) = page_cache::load(&j.user, &r) {
                    j.send(Event::Known(r, id, page))
                }
            });
        }
        if r == Route::Profile {
            let profile = self.clone();
            tokio::spawn(async move {
                if let Ok((plan, market)) = actions::account_summary(&profile.api).await {
                    profile.send(Event::Account(plan, market))
                }
            });
        }
        tokio::spawn(async move {
            let data = tokio::time::timeout(Duration::from_secs(40), j.fetch(&r))
                .await
                .map_err(|_| tr("Request timed out. Try again."))
                .and_then(|x| x.map(Arc::new).map_err(|e| friendly(&e.to_string())));
            j.send(Event::Page(r, id, data));
        });
    }
    pub fn search_more(&self, r: Route, query: String, group: SearchGroup, offset: u64) {
        let j = self.clone();
        tokio::spawn(async move {
            let pf = Pathfinder::new(j.api.clone());
            let data = tokio::time::timeout(
                Duration::from_secs(40),
                load_search_page(&pf, &query, group, offset),
            )
            .await
            .map_err(|_| tr("Request timed out. Try again."))
            .and_then(|x| x.map_err(|e| friendly(&e.to_string())));
            j.send(Event::SearchMore(r, group, offset, data));
        });
    }
    pub(crate) async fn fetch(&self, r: &Route) -> Result<Page, SpotifyError> {
        #[cfg(feature = "lab")]
        if let Some(page) = lab::fixture::page(r).await {
            return page.map(|mut page| {
                if let Page::Show(show, tracks) = &mut page {
                    if show.show.is_podcast && self.episode_sort(&show.show.uri) == EpisodeSort::Newest {
                        show.episodes.reverse();
                        tracks.reverse();
                    }
                }
                page
            });
        }
        match self.fetch_online(r).await {
            Ok(page) => {
                let (user, r, copy) = (self.user.clone(), r.clone(), page.clone());
                // Not awaited: the page is to be seen first.
                tokio::task::spawn_blocking(move || page_cache::store(&user, &r, &copy));
                Ok(page)
            }
            Err(e) => {
                let offline = OfflineManifest::load_default();
                match r {
                    Route::Item(u, _) => offline
                        .get(u)
                        .map(|p| Page::List(p.to_page()))
                        .ok_or(e),
                    Route::Library(f) if f.is_empty() && !offline.is_empty() => {
                        Ok(Page::Library(offline.library()))
                    }
                    _ => Err(e),
                }
            }
        }
    }

    async fn fetch_online(&self, r: &Route) -> Result<Page, SpotifyError> {
        let api = &self.api;
        let pf = Pathfinder::new(api.clone());
        let sp = SpClient::new(api.clone());
        let user = (!self.user.is_empty()).then_some(self.user.as_str());
        Ok(match r {
            Route::Home(f) => Page::Home(load_home(&pf, f).await?),
            Route::Search(q) if q.is_empty() => Page::Browse(Vec::new()),
            Route::Search(q) => {
                Page::Search(load_search(&pf, q).await?)
            }
            Route::Library(f) => Page::Library(if f.is_empty() {
                load_library_v3(&pf, user).await?
            } else {
                load_library_folder(&pf, user, Some(f)).await?
            }),
            Route::Item(u, offset) => match u.split(':').nth(1) {
                Some("album") => Page::Album(load_album(&pf, u).await?),
                Some("artist") => Page::Artist(load_artist(&pf, u).await?),
                Some("show") => {
                    let p = match self.episode_sort(u) {
                        EpisodeSort::Oldest => podcast::load_show_oldest(&pf, u, *offset, 40).await?,
                        EpisodeSort::Newest => podcast::load_show(&pf, u, *offset, 40).await?,
                    };
                    let tracks = p.episodes.iter().map(|e| e.as_track()).collect();
                    Page::Show(p, tracks)
                }
                Some("episode") => Page::Episode(podcast::load_episode(&pf, u).await?),
                Some("track") => Page::Track(load_track(&pf, u).await?),
                Some("collection") if u == LIKED => {
                    Page::List(load_liked_songs_for(&sp, api, user).await?)
                }
                _ => Page::List(load_playlist_for(&sp, api, u, user).await?),
            },
            Route::User(u) => {
                let (profile, follow) = tokio::join!(
                    load_user_profile(&sp, u),
                    actions::is_following_users(api, std::slice::from_ref(u))
                );
                let mut profile = profile?;
                if let Ok(f) = follow {
                    if let Some((_, on)) = f.first() {
                        profile.is_following = *on;
                    }
                }
                if profile.is_current_user {
                    if let Ok(top) = load_user_top_artists(&pf, 10).await {
                        profile.top_artists = top;
                    }
                }
                Page::User(profile)
            }
            Route::Recents(n) => Page::Recent(load_recents(&pf, *n, 50).await?),
            Route::Releases => {
                let since = session::iso(session::now_ms().saturating_sub(90 * 86_400_000));
                let cards = mystify_core::releases::load_new_releases(&pf, user, &since).await?;
                Page::Cards(CardPage { title: "New releases".into(), subtitle: String::new(), cards })
            }
            Route::Profile | Route::Settings => Page::Profile(actions::load_profile(api).await?),
            Route::Files => Page::Files(
                tokio::task::spawn_blocking(local_files::all_tracks)
                    .await
                    .unwrap_or_default(),
            ),
            Route::Lyrics(u) => Page::Lyrics(lyrics::load_lyrics(api, u).await?),
            Route::Cards(_) | Route::Listening | Route::Discover | Route::Extensions(_) => {
                return Err(SpotifyError::Status {
                    status: 200,
                    body: "local page".into(),
                });
            }
        })
    }
    /// `full` keeps up to 1280 pixels instead of [`COVER_PX`].
    pub fn image(&self, url: String, avatar: bool, full: bool) {
        fn local_cover_bytes(url: &str) -> Option<Vec<u8>> {
            use std::path::Component;
            let (raw, root) = if let Some(raw) = url.strip_prefix("mystify-cover:") {
                (raw, mystify_core::user_data::data_dir().join("covers"))
            } else if let Some(raw) = url.strip_prefix("mystify-ext-asset:") {
                (raw, mystify_core::user_data::data_dir().join("extensions"))
            } else if let Some(raw) = url.strip_prefix(themes::PICTURE) {
                (raw, themes::folder())
            } else {
                return None;
            };
            let path = PathBuf::from(raw);
            if !path.is_absolute()
                || !path.starts_with(&root)
                || path.components().any(|c| c == Component::ParentDir)
            {
                return None;
            }
            let meta = std::fs::symlink_metadata(&path).ok()?;
            if !meta.file_type().is_file() || meta.len() > 16 * 1024 * 1024 {
                return None;
            }
            std::fs::read(&path).ok()
        }
        let j = self.clone();
        let flat = css::spotify();
        tokio::spawn(async move {
            let decode = move |data: Vec<u8>, store_url: Option<&str>| {
                if let Some(store_url) = store_url {
                    cover_cache::store(store_url, &data);
                }
                let img = image::load_from_memory(&data).ok()?;
                drop(data);
                let (avg, backdrop) = if flat {
                    let avg = img.thumbnail_exact(1, 1).to_rgb8().get_pixel(0, 0).0;
                    (avg, vec![0; 4])
                } else {
                    let small = img.thumbnail_exact(48, 48);
                    let avg = small.thumbnail_exact(1, 1).to_rgb8().get_pixel(0, 0).0;
                    let mut backdrop = small.blur(2.0).to_rgba8().into_raw();
                    // Lift dark covers and preserve the original hue under the contrast scrim.
                    for px in backdrop.chunks_exact_mut(4) {
                        let l = (px[0] as f32 + px[1] as f32 + px[2] as f32) / 3.;
                        for c in &mut px[..3] {
                            *c = (l * 1.12 + (*c as f32 - l) * 1.62).clamp(0., 255.) as u8
                        }
                    }
                    (avg, backdrop)
                };
                // Full-size previews and custom wallpapers stay crisp up to 1920 px.
                let most = if full { 1920 } else { COVER_PX };
                let img = if img.width().max(img.height()) > most {
                    img.resize(most, most, image::imageops::FilterType::Triangle)
                } else {
                    img
                };
                Some((
                    img.width(),
                    img.height(),
                    img.into_rgba8().into_raw(),
                    u32::from_be_bytes([0, avg[0], avg[1], avg[2]]),
                    backdrop,
                ))
            };
            let disk_url = url.clone();
            // Load and decode a cached cover in a single blocking job to avoid an extra thread hop.
            let cached_result = tokio::task::spawn_blocking(move || {
                let bytes = local_cover_bytes(&disk_url).or_else(|| cover_cache::load(&disk_url))?;
                Some(decode(bytes, None))
            })
            .await
            .ok()
            .flatten();
            if let Some(img) = cached_result {
                j.send(Event::Art(url, img.ok_or(false), true));
                return;
            }
            // The profile photo has its own slot, even while Home is fetching covers.
            let slot = if avatar {
                None
            } else {
                let Ok(slot) = j.limit.acquire().await else {
                    return;
                };
                Some(slot)
            };
            let data = tokio::time::timeout(
                Duration::from_secs(14),
                j.api
                    .get_public_bytes(&url, &[("User-Agent", "Spotify/1.3.14.3042")]),
            )
            .await;
            drop(slot);
            let gone = matches!(&data, Ok(Err(SpotifyError::Status { status: 404, .. })));
            let data = data.ok().and_then(Result::ok);
            #[cfg(feature = "lab")]
            let data = data.or_else(|| lab::fixture::image(&url));
            let store_url = url.clone();
            let img = tokio::task::spawn_blocking(move || {
                let data = data?;
                decode(data, Some(&store_url))
            })
            .await
            .ok()
            .flatten();
            j.send(Event::Art(url, img.ok_or(gone), false));
        });
    }
    pub fn tempos(&self, uris: Vec<String>, tx: mpsc::Sender<mixer::Loaded>) {
        let sp = SpClient::new(self.api.clone());
        tokio::spawn(async move {
            #[cfg(feature = "lab")]
            if lab::fixture::active() {
                let _ = tx.send(mixer::Loaded::Tempos(Some(lab::fixture::tempos(&uris))));
                return;
            }
            // What has arrived stays, also when a later request of a long list fails.
            for batch in uris.chunks(mystify_core::mix::TEMPO_BATCH) {
                let tempos = sp.tempos(batch).await.ok();
                let failed = tempos.is_none();
                let _ = tx.send(mixer::Loaded::Tempos(tempos));
                if failed {
                    break;
                }
            }
        });
    }
    pub fn grid(&self, uri: String, tx: mpsc::Sender<mixer::Loaded>) {
        let sp = SpClient::new(self.api.clone());
        tokio::spawn(async move {
            #[cfg(feature = "lab")]
            if lab::fixture::active() {
                let grid = lab::fixture::grid(&uri);
                let _ = tx.send(mixer::Loaded::Grid(uri, Some(grid)));
                return;
            }
            let grid = sp.grid(&uri).await.ok();
            let _ = tx.send(mixer::Loaded::Grid(uri, grid));
        });
    }
    pub fn outputs(&self) {
        let j = self.clone();
        tokio::task::spawn_blocking(move || j.send(Event::Outputs(Player::outputs())));
    }
    pub fn scan(&self, dirs: Vec<String>) {
        let j = self.clone();
        tokio::task::spawn_blocking(move || {
            let paths: Vec<_> = dirs.into_iter().map(PathBuf::from).collect();
            j.send(Event::Scanned(
                local_files::scan_and_register(&paths).is_ok(),
            ));
        });
    }
    pub fn pick_folder(&self) {
        let j = self.clone();
        tokio::task::spawn_blocking(move || j.send(Event::Picked(native::pick_folder())));
    }
    pub fn pick_download_folder(&self) {
        let j = self.clone();
        tokio::task::spawn_blocking(move || j.send(Event::PickedDownloadFolder(native::pick_folder())));
    }
    pub fn pick_extension(&self) {
        let j = self.clone();
        tokio::task::spawn_blocking(move || j.send(Event::PickedExtension(native::pick_extension())));
    }
    pub fn pick_theme(&self) {
        let j = self.clone();
        tokio::task::spawn_blocking(move || j.send(Event::PickedTheme(native::pick_theme())));
    }
    pub fn pick_background(&self) {
        let j = self.clone();
        tokio::task::spawn_blocking(move || j.send(Event::PickedBackground(native::pick_image())));
    }
    pub fn export_tracks(
        &self,
        id: u64,
        tracks: Vec<Track>,
        folder: String,
        cancel: Arc<AtomicBool>,
        quality: AudioQuality,
    ) {
        let j = self.clone();
        tokio::spawn(async move {
            let result = export_tracks_job(&j, id, tracks, &folder, &cancel, quality).await;
            j.send(Event::ExportDone(id, result));
        });
    }
    pub fn cache(&self, clear: bool) {
        let j = self.clone();
        tokio::task::spawn_blocking(move || {
            let cache = AudioCache::default_dir();
            let res = (|| -> std::io::Result<u64> {
                let mut bytes = 0;
                if cache.dir().is_dir() {
                    for entry in std::fs::read_dir(cache.dir())? {
                        let entry = entry?;
                        let p = entry.path();
                        if !entry.file_type()?.is_file()
                            || p.extension().and_then(|x| x.to_str()) != Some("ogg")
                            || !p.with_extension("fmt").is_file()
                        {
                            continue;
                        }
                        if clear {
                            std::fs::remove_file(&p)?;
                            std::fs::remove_file(p.with_extension("fmt"))?
                        } else {
                            bytes += entry.metadata()?.len()
                        }
                    }
                }
                if clear {
                    cover_cache::clear()?;
                    page_cache::clear();
                } else if let Ok(cover_bytes) = cover_cache::bytes() {
                    bytes = bytes.saturating_add(cover_bytes).saturating_add(page_cache::bytes());
                }
                Ok(bytes)
            })();
            j.send(Event::Cache(res.ok()))
        });
    }
    pub fn history(&self) {
        let j = self.clone();
        tokio::spawn(async move {
            let pf = Pathfinder::new(j.api.clone());
            let searches = tokio::time::timeout(Duration::from_secs(40), load_recent_searches(&pf))
                .await
                .ok()
                .and_then(Result::ok);
            j.send(Event::History(searches));
        });
    }
    pub fn remove_recent_searches(&self, uris: Vec<String>) {
        let j = self.clone();
        tokio::spawn(async move {
            let pf = Pathfinder::new(j.api.clone());
            let _ = remove_recent_searches(&pf, &uris).await;
        });
    }
    pub fn save_recent_search(&self, uri: String) {
        let j = self.clone();
        tokio::spawn(async move {
            let pf = Pathfinder::new(j.api.clone());
            let _ = save_recent_searches(&pf, &[uri]).await;
        });
    }
    pub fn radio(&self, label: String, context: String, seed: String, request: u64) {
        let j = self.clone();
        tokio::spawn(async move {
            let result = j.similar(&context, seed).await.map_err(|_| tr("Couldn't start radio. Try again."));
            j.send(Event::Radio(label, context, request, result));
        });
    }
    pub fn discover(&self, seed: discover::Seed, request: u64) {
        let j = self.clone();
        tokio::spawn(async move {
            let result = tokio::time::timeout(Duration::from_secs(40), j.similar(&seed.context, seed.track)).await;
            let result = result.ok().and_then(Result::ok).ok_or(tr("Couldn’t find similar songs. Try again."));
            j.send(Event::Discover(request, result));
        });
    }
    /// Songs similar to a song, an artist or a playlist. `seed` is a song of it, if one is known.
    async fn similar(&self, context: &str, mut seed: String) -> Result<Vec<Track>, SpotifyError> {
        #[cfg(feature = "lab")]
        if lab::fixture::active() {
            return Ok(lab::fixture::similar());
        }
        let sp = SpClient::new(self.api.clone());
        let pf = Pathfinder::new(self.api.clone());
        if seed.is_empty() && context.starts_with("spotify:artist:") {
            if let Ok(artist) = load_artist(&pf, context).await {
                seed = artist.top_tracks.first().map(|t| t.uri.clone()).unwrap_or_default();
            }
        } else if seed.is_empty() && context.starts_with("spotify:playlist:") {
            if let Ok(list) = load_playlist_for(&sp, &self.api, context, None).await {
                let songs: Vec<_> = list.tracks.iter().filter(|t| t.uri.starts_with("spotify:track:")).collect();
                if !songs.is_empty() {
                    seed = songs[session::now_ms() as usize % songs.len()].uri.clone();
                }
            }
        }
        if seed.is_empty() {
            seed = context.to_owned();
        }
        load_autoplay(&sp, &self.api, context, &seed).await
    }
    pub fn library_folder(&self, folder: String, request: u64) {
        let j = self.clone();
        tokio::spawn(async move {
            let pf = Pathfinder::new(j.api.clone());
            let user = (!j.user.is_empty()).then_some(j.user.as_str());
            let result = tokio::time::timeout(
                Duration::from_secs(40),
                load_library_folder(&pf, user, Some(&folder)),
            )
            .await
            .map_err(|_| tr("Request timed out. Try again."))
            .and_then(|x| {
                x.map(|library| library.items)
                    .map_err(|_| tr("Couldn't load this folder."))
            });
            j.send(Event::LibraryFolder(folder, request, result));
        });
    }
    pub fn readings(&self, uri: String, lines: Vec<String>) {
        let j = self.clone();
        tokio::task::spawn_blocking(move || j.send(Event::Readings(uri, mystify_core::readings::read(&lines))));
    }
    pub fn credits(&self, uri: String) {
        let j = self.clone();
        tokio::spawn(async move {
            let pf = Pathfinder::new(j.api.clone());
            let result = tokio::time::timeout(
                Duration::from_secs(40),
                load_track_credits(&pf, &uri),
            )
            .await
            .map_err(|_| tr("Request timed out. Try again."))
            .and_then(|x| x.map_err(|_| tr("Couldn't load credits.")));
            j.send(Event::Credits(uri, result));
        });
    }
    pub fn connect_tracks(&self, uris: Vec<String>) {
        let j = self.clone();
        tokio::spawn(async move {
            let out = j.tracks_of(&uris).await;
            j.send(Event::ConnectTracks(uris, out));
        });
    }
    pub fn extension_tracks(&self, run: u64, id: u64, uris: Vec<String>, to: extensions::TrackUse) {
        let j = self.clone();
        tokio::spawn(async move {
            let mut found = j.tracks_of(&uris).await;
            found.sort_by_key(|t| uris.iter().position(|u| *u == t.uri));
            j.send(Event::ExtensionTracks(run, id, found, to));
        });
    }
    /// The songs and episodes of `uris` that can be played.
    async fn tracks_of(&self, uris: &[String]) -> Vec<Track> {
        #[cfg(feature = "lab")]
        if lab::fixture::active() {
            return lab::fixture::all_tracks().into_iter().filter(|t| uris.contains(&t.uri)).collect();
        }
        let mut out = Vec::new();
        let tracks: Vec<String> = uris
            .iter()
            .filter(|u| u.starts_with("spotify:track:"))
            .cloned()
            .collect();
        if !tracks.is_empty() {
            out.extend(
                load_tracks(&self.api, &tracks)
                    .await
                    .into_iter()
                    .filter(|t| t.playable && t.title != "Unavailable track"),
            );
        }
        let pf = Pathfinder::new(self.api.clone());
        for uri in uris.iter().filter(|u| u.starts_with("spotify:episode:")) {
            if let Ok(ep) = podcast::load_episode(&pf, uri).await {
                out.push(ep.as_track());
            }
        }
        if let Ok(mut cache) = self.tracks.lock() {
            for track in &out {
                cache.insert(track.uri.clone(), track.clone());
            }
        }
        out
    }
    pub fn canvas_meta(&self, u: String, token: u64) -> tokio::task::JoinHandle<()> {
        let j = self.clone();
        tokio::spawn(async move {
            let pf = Pathfinder::new(j.api.clone());
            let result = canvas::load_canvas(&pf, &u).await.map_err(|_| ());
            j.send(Event::Canvas(u, token, result));
        })
    }
    pub fn movie(
        &self,
        u: String,
        info: canvas::CanvasInfo,
        token: u64,
    ) -> tokio::task::JoinHandle<()> {
        let j = self.clone();
        tokio::spawn(async move {
            let frames = async {
                let bytes = canvas::download_canvas(&j.api, &info).await.ok()?;
                if bytes.len() > 24 * 1024 * 1024 {
                    return None;
                }
                tokio::task::spawn_blocking(move || decode_canvas(bytes))
                    .await
                    .ok()?
            }
            .await
            .unwrap_or_default();
            j.send(Event::Movie(u, token, frames));
        })
    }
    pub fn download_playlist(
        &self,
        uri: String,
        snapshot: Option<OfflinePlaylist>,
        cancel: Arc<AtomicBool>,
        quality: AudioQuality,
    ) {
        let j = self.clone();
        tokio::spawn(async move {
            let cache = AudioCache::default_dir();
            let result = download_playlist_job(&j, &uri, snapshot, &cache, &cancel, quality).await;
            if matches!(result, DownloadOutcome::Cancelled | DownloadOutcome::Failed(_)) {
                OfflineManifest::cleanup_unsaved(&OfflineManifest::default_path(), &cache);
            }
            j.send(Event::DownloadDone(uri, result));
        });
    }
}

async fn wait_or_cancel<F: std::future::Future>(
    fut: F,
    cancel: &AtomicBool,
) -> Option<F::Output> {
    tokio::pin!(fut);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        tokio::select! {
            out = &mut fut => return Some(out),
            _ = tokio::time::sleep(Duration::from_millis(120)) => {}
        }
    }
}

async fn download_playlist_job(
    j: &Jobs,
    uri: &str,
    snapshot: Option<OfflinePlaylist>,
    cache: &AudioCache,
    cancel: &AtomicBool,
    quality: AudioQuality,
) -> DownloadOutcome {
    let playlist = match snapshot {
        Some(p) => p,
        None => {
            let sp = SpClient::new(j.api.clone()).with_quality(quality);
            let viewer = (!j.user.is_empty()).then_some(j.user.as_str());
            let loaded = wait_or_cancel(
                async {
                    if uri == LIKED {
                        load_liked_songs_for(&sp, &j.api, viewer).await
                    } else {
                        load_playlist_for(&sp, &j.api, uri, viewer).await
                    }
                },
                cancel,
            )
            .await;
            match loaded {
                None => return DownloadOutcome::Cancelled,
                Some(Ok(page)) => OfflinePlaylist::from(&page),
                Some(Err(e)) => return DownloadOutcome::Failed(download_error(&e)),
            }
        }
    };
    if cancel.load(Ordering::Relaxed) {
        return DownloadOutcome::Cancelled;
    }
    let uris = playlist.download_uris();
    if uris.is_empty() {
        return DownloadOutcome::Failed(tr("No playable tracks in this playlist.").into());
    }
    let total = uris.len();
    j.send(Event::DownloadProgress(
        playlist.uri.clone(),
        playlist.title.clone(),
        0,
        total,
    ));
    let sp = SpClient::new(j.api.clone()).with_quality(quality);
    for (idx, track_uri) in uris.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return DownloadOutcome::Cancelled;
        }
        if !cache.is_pinned(track_uri) {
            let result = wait_or_cancel(download_track(&sp, cache, track_uri), cancel).await;
            match result {
                None => return DownloadOutcome::Cancelled,
                Some(Err(e)) => {
                    if cancel.load(Ordering::Relaxed) {
                        return DownloadOutcome::Cancelled;
                    }
                    return DownloadOutcome::Failed(download_error(&e));
                }
                Some(Ok(())) => {}
            }
        }
        j.send(Event::DownloadProgress(
            playlist.uri.clone(),
            playlist.title.clone(),
            idx + 1,
            total,
        ));
    }
    if cancel.load(Ordering::Relaxed) {
        return DownloadOutcome::Cancelled;
    }
    DownloadOutcome::Done(Box::new(playlist))
}

async fn export_tracks_job(
    j: &Jobs,
    id: u64,
    tracks: Vec<Track>,
    folder: &str,
    cancel: &AtomicBool,
    quality: AudioQuality,
) -> ExportOutcome {
    let dir = PathBuf::from(folder);
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return ExportOutcome::Failed(tf(
            "Couldn't create the download folder: {error}",
            &[("error", &e.to_string())],
        ));
    }
    let sp = SpClient::new(j.api.clone()).with_quality(quality);
    let cache = AudioCache::default_dir();
    let total = tracks.len();
    let mut saved = 0usize;
    let mut failed = 0usize;
    let mut last_error = None;
    let mut last_saved = String::new();
    let first = tracks.first().map_or_else(String::new, |t| t.title.clone());
    j.send(Event::ExportProgress(id, first, 0, total));
    for (idx, track) in tracks.into_iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return ExportOutcome::Cancelled;
        }
        let title = track.title.clone();
        if idx > 0 {
            j.send(Event::ExportProgress(id, title.clone(), idx, total));
        }
        match wait_or_cancel(export_track(&sp, &cache, &track, &dir), cancel).await {
            None => return ExportOutcome::Cancelled,
            Some(Ok(_)) => {
                saved += 1;
                last_saved = title.clone();
            }
            Some(Err(e)) => {
                failed += 1;
                if last_error.is_none() {
                    last_error = Some(export_error(&e));
                }
            }
        }
        j.send(Event::ExportProgress(id, title, idx + 1, total));
    }
    if saved == 0 && failed > 0 {
        ExportOutcome::Failed(last_error.unwrap_or_else(|| {
            tr("Couldn't download this track. Check your connection and try again.").into()
        }))
    } else {
        ExportOutcome::Done(ExportSummary {
            saved,
            failed,
            last: last_saved,
        })
    }
}

async fn export_track(
    sp: &SpClient,
    cache: &AudioCache,
    track: &Track,
    dir: &std::path::Path,
) -> Result<PathBuf, SpotifyError> {
    if !track.playable
        || track.uri.is_empty()
        || !track.uri.starts_with("spotify:")
        || mystify_core::local_files::is_local_uri(&track.uri)
    {
        return Err(SpotifyError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "track is not downloadable",
        )));
    }
    let resolved = sp
        .resolved_track_uri(&track.uri)
        .await
        .unwrap_or_else(|| track.uri.clone());
    let cached = cache
        .get(&track.uri)
        .or_else(|| (resolved != track.uri).then(|| cache.get(&resolved)).flatten());
    let (format, data) = match cached {
        Some(v) => v,
        None => sp.fetch_decrypted_ogg(&resolved).await?,
    };
    let path = mystify_core::downloads::export_file_path(dir, track, format);
    let ext = mystify_core::downloads::audio_extension(format);
    let tmp = path.with_extension(format!("{ext}.part"));
    std::fs::write(&tmp, &data)?;
    if let Err(e) = std::fs::rename(&tmp, &path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(path)
}

fn export_error(e: &SpotifyError) -> String {
    let s = e.to_string();
    if s.contains("http status 429") || s.contains("rate-limited") {
        tr("Spotify rate limit reached. Wait a minute and try again.").into()
    } else if s.contains("http status 403") {
        tr("Some tracks can't be downloaded on your account.").into()
    } else {
        tr("Couldn't download this track. Check your connection and try again.").into()
    }
}

async fn download_track(
    sp: &SpClient,
    cache: &AudioCache,
    track_uri: &str,
) -> Result<(), SpotifyError> {
    let resolved = sp
        .resolved_track_uri(track_uri)
        .await
        .unwrap_or_else(|| track_uri.to_string());
    if let Some((format, data)) = cache.get(track_uri) {
        return cache.put_pinned(track_uri, format, &data);
    }
    if resolved != track_uri {
        if let Some((format, data)) = cache.get(&resolved) {
            return cache.put_pinned(track_uri, format, &data);
        }
    }
    let (format, data) = sp.fetch_decrypted_ogg(&resolved).await?;
    cache.put_pinned(track_uri, format, &data)
}

fn download_error(e: &SpotifyError) -> String {
    let s = e.to_string();
    if s.contains("http status 429") || s.contains("rate-limited") {
        tr("Spotify rate limit reached. Wait a minute and try again.").into()
    } else if s.contains("http status 403") {
        tr("Some tracks can’t be downloaded on your account.").into()
    } else {
        tr("Couldn't download this playlist. Check your connection and try again.").into()
    }
}

// Only short public Canvas clips. No audio, network protocols or persistent files.
// Native NV12 uploads reuse one GPU texture for the whole loop.
pub const VW: u32 = 288;
pub const VH: u32 = 512;
pub const FPS: f64 = 20.;
