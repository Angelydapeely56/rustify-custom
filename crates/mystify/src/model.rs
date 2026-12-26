use super::*;
pub use crate::i18n::Language;
pub use mystify_core::spclient::AudioQuality;

pub const LIKED: &str = COLLECTION_TRACKS_URI;
pub const LOCAL: &str = "mystify:files";
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Route {
    Home(String),
    Search(String),
    Library(String),
    Item(String, u64),
    Recents(u64),
    /// Loaded for the home page, which shows them in a section.
    Releases,
    Files,
    Listening,
    /// Quick discover.
    Discover,
    Settings,
    /// Extensions gallery (`""`) or a single extension's detail page (`"<file>"`).
    Extensions(String),
    Profile,
    Lyrics(String),
    User(String),
    /// A grid of cards opened from a shelf's "Show all" button.
    Cards(String),
}
impl Route {
    pub fn home() -> Self {
        Self::Home(String::new())
    }
    pub fn library() -> Self {
        Self::Library(String::new())
    }
    pub fn extensions() -> Self {
        Self::Extensions(String::new())
    }
    pub fn extension(file: &str) -> Self {
        Self::Extensions(file.to_owned())
    }
    pub fn item(u: &str) -> Self {
        Self::Item(if u == LIKED_SONGS_URI { LIKED } else { u }.into(), 0)
    }
    /// Whether it shows a [`Page`] that has to be loaded. The others draw what the app knows.
    pub fn loads(&self) -> bool {
        !matches!(self, Self::Settings | Self::Listening | Self::Discover | Self::Extensions(_))
    }
    pub fn uri(&self) -> &str {
        match self {
            Self::Item(u, _) | Self::Library(u) => u,
            Self::Files => LOCAL,
            _ => "",
        }
    }
    pub fn link(raw: &str) -> Option<Self> {
        let raw = raw.trim();
        let uri = if let Some(link) = raw.strip_prefix("https://open.spotify.com/") {
            let mut parts = link
                .split(['?', '#'])
                .next()?
                .trim_matches('/')
                .split('/')
                .rev();
            let id = parts.next()?;
            format!("spotify:{}:{id}", parts.next()?)
        } else {
            raw.to_owned()
        };
        if mystify_core::dj::is_uri(&uri) {
            return Some(Self::item(mystify_core::dj::URI));
        }
        let mut parts = uri.split(':');
        if parts.next() != Some("spotify") {
            return None;
        }
        let k = parts.next()?;
        let id = parts.next()?;
        if id.is_empty()
            || !id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        {
            return None;
        }
        if k == "user" && parts.next() == Some("folder") {
            return Some(Self::Library(uri));
        }
        if k == "user" {
            return Some(Self::User(uri));
        }
        matches!(
            k,
            "track"
                | "playlist"
                | "artist"
                | "album"
                | "episode"
                | "show"
                | "collection"
                | "audiobook"
                | "chapter"
        )
        .then(|| {
            Self::item(
                &uri.replace("spotify:audiobook:", "spotify:show:")
                    .replace("spotify:chapter:", "spotify:episode:"),
            )
        })
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub enum Page {
    Home(HomeData),
    Browse(Vec<BrowseCard>),
    Search(SearchData),
    Library(LibraryV3),
    List(PlaylistPage),
    Album(AlbumPage),
    Artist(ArtistPage),
    Show(ShowPage, Vec<Track>),
    Episode(podcast::Episode),
    Track(Track),
    Recent(RecentsPage),
    Files(Vec<Track>),
    Profile(actions::UserProfile),
    Lyrics(lyrics::Lyrics),
    User(UserProfileView),
    Cards(CardPage),
}
/// All the cards of one shelf on their own page.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct CardPage {
    pub title: String,
    pub subtitle: String,
    pub cards: Vec<Card>,
}
impl Page {
    pub fn playback(&self) -> Option<(&str, &str, &[Track])> {
        Some(match self {
            Self::List(p) => (item_title(&p.uri, &p.title), &p.uri, &p.tracks),
            Self::Album(p) => (&p.title, &p.uri, &p.tracks),
            Self::Artist(p) => (&p.name, &p.uri, &p.top_tracks),
            Self::Show(p, ts) => (&p.show.name, &p.show.uri, ts),
            Self::Track(t) => (&t.title, &t.uri, std::slice::from_ref(t)),
            Self::Files(ts) => (tr("Local Files"), LOCAL, ts),
            Self::Search(s) => (tr("Search"), "", &s.tracks),
            _ => return None,
        })
    }
    pub fn color(&self) -> Option<u32> {
        match self {
            Self::List(p) => p.color,
            Self::Album(p) => p.color,
            Self::Artist(p) => p.color,
            Self::Show(p, _) => p.show.color,
            Self::Episode(e) => e.color,
            Self::Track(t) => t.color,
            _ => None,
        }
    }
}

/// Local playlist cover art, keyed by the playlist URI. The image is copied
/// into the app's data dir and loaded by the worker without network requests.
pub fn playlist_cover_art(path: &str) -> ImageSet {
    ImageSet {
        sources: vec![ImageSource {
            url: format!("mystify-cover:{path}"),
            width: Some(640),
            height: Some(640),
        }],
    }
}

pub fn custom_background_art(path: &str) -> ImageSet {
    ImageSet {
        sources: vec![ImageSource {
            url: format!("mystify-cover:{path}"),
            width: Some(1920),
            height: Some(1080),
        }],
    }
}

pub fn apply_playlist_covers(page: &mut Page, covers: &HashMap<String, String>) {
    let card = |c: &mut Card| {
        if let Some(path) = covers.get(&c.uri) {
            c.art = playlist_cover_art(path);
        }
    };
    match page {
        Page::List(l) => {
            if let Some(path) = covers.get(&l.uri) {
                l.art = playlist_cover_art(path);
            }
        }
        Page::Library(l) => {
            for item in &mut l.items {
                if item.kind == LibraryKind::Playlist {
                    if let Some(path) = covers.get(&item.uri) {
                        item.art = playlist_cover_art(path);
                    }
                }
            }
        }
        Page::Home(h) => {
            for section in &mut h.sections {
                for c in &mut section.cards {
                    card(c);
                }
            }
        }
        Page::Search(s) => {
            if let Some(TopResult::Card(c)) = s.top.as_mut() {
                card(c);
            }
            for c in &mut s.playlists {
                card(c);
            }
        }
        Page::Recent(r) => {
            for item in &mut r.items {
                if let Some(path) = covers.get(&item.uri) {
                    item.art = playlist_cover_art(path);
                }
            }
        }
        _ => {}
    }
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum BarTool {
    Lyrics, Queue, Details, Devices, Output, Friends, Mini, Full, Song, Canvas, Shuffle, Repeat, Like,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BarTools(pub [BarTool; 3]);

impl Default for BarTools {
    fn default() -> Self {
        Self([BarTool::Lyrics, BarTool::Queue, BarTool::Devices])
    }
}

impl BarTools {
    pub fn place(&mut self, slot: usize, tool: BarTool) {
        if let Some(from) = self.0.iter().position(|&t| t == tool) {
            self.0.swap(from, slot);
        } else {
            self.0[slot] = tool;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub enum Pane {
    #[default]
    None,
    Queue,
    Lyrics,
    Connect,
    AudioOutput,
    Details,
    Friends,
}
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Transition {
    #[default]
    None,
    Reveal,
    Slide(f32),
    SlideX(f32),
    Morph,
}
pub const MORPH_DURATION: f64 = 0.26;
pub const PAGE_FADE: f64 = 0.26;
pub const SPINNER_FADE: f64 = 0.26;
pub struct ArtworkPreview {
    pub art: ImageSet,
    pub source: Rect,
    pub round: bool,
    pub gallery: bool,
    pub opened: f64,
    pub closing: Option<(f64, f32)>,
}

#[derive(Clone)]
pub struct CoverMorph {
    pub art: ImageSet,
    /// Whether the cover is a circle where the flight starts and where it ends.
    pub round: [bool; 2],
    pub fallback: Icon,
    pub from: Rect,
    pub to: Rect,
    pub dest_route: Route,
    pub at: f64,
    pub reverse: bool,
}
#[derive(Clone)]
pub struct MorphBack {
    pub origin: Route,
    pub dest: Route,
    pub art: ImageSet,
    /// Whether the cover is a circle in the card and on the page.
    pub round: [bool; 2],
    pub fallback: Icon,
    pub card: Rect,
    pub hero: Option<Rect>,
}
#[derive(Clone)]
pub struct ArtistModal {
    pub uri: String,
    pub gallery: usize,
    pub pending: Option<usize>,
    pub dir: f32,
    pub at: f64,
    pub opened: f64,
    pub closing_at: Option<f64>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ExtensionsView {
    #[default]
    Grid,
    List,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum FpsLimit {
    Fps60,
    Fps90,
    #[default]
    #[serde(alias = "Monitor")]
    Adaptive,
}
impl FpsLimit {
    pub fn interval(self) -> Option<std::time::Duration> {
        match self {
            Self::Fps60 => Some(std::time::Duration::from_micros(16_666)),
            Self::Fps90 => Some(std::time::Duration::from_micros(11_111)),
            Self::Adaptive => None,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ArtworkQuality {
    Low,
    #[default]
    Default,
    Highest,
}
impl ArtworkQuality {
    pub const ALL: [Self; 3] = [Self::Low, Self::Default, Self::Highest];

    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Default => "Default",
            Self::Highest => "Highest",
        }
    }
}
/// The two versions of the interface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Skin {
    #[default]
    Glass,
    Spotify,
}
impl Skin {
    pub const ALL: [(Self, &'static str); 2] = [(Self::Spotify, "Mystify"), (Self::Glass, "Liquid Glass")];
}
/// How the line that is being sung lights up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum LyricMode {
    Word,
    Line,
    #[default]
    Fill,
}
impl LyricMode {
    pub const ALL: [(Self, &'static str); 3] = [(Self::Word, "By word"), (Self::Line, "By line"), (Self::Fill, "Fill")];
}
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct WindowBounds {
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
}
impl WindowBounds {
    pub fn sanitized(self) -> Option<Self> {
        (self.width.is_finite()
            && self.height.is_finite()
            && (400.0..=16384.0).contains(&self.width)
            && (300.0..=16384.0).contains(&self.height))
            .then_some(self)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CloseBehavior {
    MinimizeToTray,
    #[default]
    Quit,
}
/// How the library column shows what is saved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum LibraryView {
    CompactList,
    #[default]
    List,
    CompactGrid,
    Grid,
}
impl LibraryView {
    pub const ALL: [(Self, &'static str, Icon); 4] = [
        (Self::CompactList, "Compact list", Icon::ListCompact),
        (Self::List, "Default list", Icon::List),
        (Self::CompactGrid, "Compact grid", Icon::GridSmall),
        (Self::Grid, "Default grid", Icon::Grid),
    ];
}
/// Order of the library. Pinned entries stay on top in all of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum LibrarySort {
    #[default]
    Recents,
    Added,
    Name,
    Creator,
    Custom,
}
impl LibrarySort {
    pub const ALL: [(Self, &'static str); 5] = [
        (Self::Recents, "Recents"),
        (Self::Added, "Recently added"),
        (Self::Name, "Alphabetical"),
        (Self::Creator, "Creator"),
        (Self::Custom, "Custom order"),
    ];
}

/// Optional owner sub-filter shown when the Playlists filter is selected in the library.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlaylistOwnerFilter {
    ByYou,
    BySpotify,
}
pub const DEFAULT_ZOOM: u16 = 125;
pub const MIN_ZOOM: u16 = 50;
pub const MAX_ZOOM: u16 = 300;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Graphics {
    Maximum,
    #[default]
    Medium,
    Off,
}

impl Graphics {
    pub fn apply(self, ctx: &mut Context, eco: bool, reduce: bool) {
        ctx.quality = match self {
            Self::Off => Quality::Low,
            _ if eco => Quality::Low,
            Self::Maximum => Quality::Full,
            Self::Medium => Quality::Reduced,
        };
        ctx.theme.reduce_motion = reduce || self == Self::Off;
        let face = if css::spotify() {
            Some(css::active().popup.unwrap_or(Color::hex(0x282828)))
        } else if self == Self::Off {
            Some(css::active().popup.unwrap_or(Color::hex(0x24232b)))
        } else {
            None
        };
        ctx.set_flat_surface(face);
    }
}

impl Extras {
    pub fn percent(&self) -> u16 {
        // Original versions stored signed ten-percent steps. Leave that key readable.
        self.zoom_percent.unwrap_or_else(|| (100 + 10 * i16::from(self.zoom.clamp(-5, 20))) as u16)
            .clamp(MIN_ZOOM, MAX_ZOOM)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaylistSort {
    #[default]
    Custom,
    Title,
    Artist,
    Album,
    Added,
    Duration,
}
impl PlaylistSort {
    pub fn default_desc(self) -> bool {
        matches!(self, Self::Added)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PlaylistSortSetting {
    pub key: PlaylistSort,
    pub desc: bool,
}
impl PlaylistSortSetting {
    pub fn new(key: PlaylistSort) -> Self {
        Self {
            key,
            desc: key.default_desc(),
        }
    }
}
pub const PLAYLIST_SORTS: [PlaylistSort; 6] = [
    PlaylistSort::Custom,
    PlaylistSort::Title,
    PlaylistSort::Artist,
    PlaylistSort::Album,
    PlaylistSort::Added,
    PlaylistSort::Duration,
];
/// Order of a podcast's episodes. Oldest first unless the listener picks otherwise.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EpisodeSort {
    #[default]
    Oldest,
    Newest,
}
impl EpisodeSort {
    pub const ALL: [Self; 2] = [Self::Oldest, Self::Newest];
    pub fn label(self) -> &'static str {
        match self {
            Self::Oldest => tr("Oldest first"),
            Self::Newest => tr("Newest first"),
        }
    }
}
pub const LIKED_SORTS: [PlaylistSort; 5] = [
    PlaylistSort::Added,
    PlaylistSort::Title,
    PlaylistSort::Artist,
    PlaylistSort::Album,
    PlaylistSort::Duration,
];
pub fn playlist_sort_label(key: PlaylistSort, liked: bool) -> &'static str {
    match key {
        PlaylistSort::Custom => tr("Custom order"),
        PlaylistSort::Title => tr("Title"),
        PlaylistSort::Artist => tr("Artist"),
        PlaylistSort::Album => tr("Album"),
        PlaylistSort::Added if liked => tr("Recently added"),
        PlaylistSort::Added => tr("Added to playlist"),
        PlaylistSort::Duration => tr("Duration"),
    }
}
pub fn playlist_sort_order(tracks: &[Track], setting: PlaylistSortSetting) -> Vec<usize> {
    let mut order: Vec<usize> = (0..tracks.len()).collect();
    if setting.key == PlaylistSort::Custom || tracks.len() < 2 {
        return order;
    }
    let desc = setting.desc;
    order.sort_by(|&ia, &ib| {
        let a = &tracks[ia];
        let b = &tracks[ib];
        let cmp = match setting.key {
            PlaylistSort::Custom => std::cmp::Ordering::Equal,
            PlaylistSort::Title => a.title.to_lowercase().cmp(&b.title.to_lowercase()),
            PlaylistSort::Artist => a
                .artist_names
                .to_lowercase()
                .cmp(&b.artist_names.to_lowercase()),
            PlaylistSort::Album => {
                let an = a.album.as_ref().map_or("", |x| x.name.as_str());
                let bn = b.album.as_ref().map_or("", |x| x.name.as_str());
                an.to_lowercase().cmp(&bn.to_lowercase())
            }
            PlaylistSort::Added => {
                return match (a.added_at.is_empty(), b.added_at.is_empty()) {
                    (true, true) => std::cmp::Ordering::Equal,
                    (true, false) => std::cmp::Ordering::Greater,
                    (false, true) => std::cmp::Ordering::Less,
                    _ if desc => b.added_at.cmp(&a.added_at),
                    _ => a.added_at.cmp(&b.added_at),
                };
            }
            PlaylistSort::Duration => a.duration_ms.cmp(&b.duration_ms),
        };
        if desc {
            cmp.reverse()
        } else {
            cmp
        }
    });
    order
}
/// Seconds a crossfade can take.
pub const MAX_CROSSFADE: u8 = 12;

/// How loud songs are once they are brought to one level.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum VolumeLevel {
    Loud,
    #[default]
    Normal,
    Quiet,
}
impl VolumeLevel {
    pub const ALL: [(Self, &str); 3] = [(Self::Loud, "Loud"), (Self::Normal, "Normal"), (Self::Quiet, "Quiet")];
    /// The levels Spotify uses.
    pub fn lufs(self) -> f32 {
        match self {
            Self::Loud => -11.,
            Self::Normal => -14.,
            Self::Quiet => -19.,
        }
    }
}

/// Which optional columns are hidden in playlist and album track lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct TrackColumns {
    pub hide_album: bool,
    pub hide_added: bool,
    pub hide_plays: bool,
    pub hide_time: bool,
}
impl TrackColumns {
    pub fn visible_count(&self) -> usize {
        usize::from(!self.hide_album)
            + usize::from(!self.hide_added)
            + usize::from(!self.hide_plays)
            + usize::from(!self.hide_time)
    }
}

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Extras {
    pub everyday: everyday::Preferences,
    pub device_profiles: device_profiles::Profiles,
    pub collection_tools: collection_tools::Preferences,
    pub no_local_history: bool,
    pub bar_tools: BarTools,
    pub track_columns: TrackColumns,
    pub open_pane: Pane,
    pub open_settings: HashSet<String>,
    /// Version of the interface. `None` until the listener has chosen one.
    pub skin: Option<Skin>,
    /// Id of a theme in [`themes::PRESETS`]. Empty for the colors of the version itself.
    pub theme: String,
    pub custom_colors: themes::Palette,
    /// The extensions that are on.
    pub extensions: Vec<extensions::Enabled>,
    /// Layout chosen in the Extensions tab (Grid or List).
    #[serde(default)]
    pub extensions_view: ExtensionsView,
    pub last_volume: Option<f32>,
    pub history: Vec<String>,
    /// Songs played here, the latest first.
    pub played: Vec<RecentItem>,
    /// Sections of the home page in the order the listener gave them, and those they turned off,
    /// with the title they had then.
    pub home_order: Vec<String>,
    pub home_hidden: Vec<(String, String)>,
    pub home_hidden_groups: Vec<String>,
    /// The new releases that Home has shown already.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen_releases: Option<Vec<String>>,
    /// The player bar reaches over the whole window.
    pub wide_bar: bool,
    pub no_normalize: bool,
    pub volume_level: VolumeLevel,
    pub no_gapless: bool,
    pub crossfade: bool,
    /// 0 is the usual length, see [`Extras::crossfade_secs`].
    pub crossfade_length: u8,
    pub canvas: bool,
    pub reduce: bool,
    /// The library is folded to covers.
    pub compact: bool,
    /// Auto-hide the left library sidebar and reveal it as an overlay when hovering the left edge.
    #[serde(default)]
    pub auto_hide_sidebar: bool,
    pub library_view: LibraryView,
    pub library_sort: LibrarySort,
    /// Width the listener gave the library. 0 is the usual one.
    pub library_width: f32,
    /// Width the listener gave the right side panel (Lyrics / Queue / Details). 0 is the usual one.
    pub inspector_width: f32,
    /// Fraction of the stage width given to the Cover/Controls column when Lyrics are open. 0 is the default.
    #[serde(default)]
    pub stage_split: f32,
    /// Legacy zoom in tens of percentage points relative to 100%.
    pub zoom: i8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zoom_percent: Option<u16>,
    pub graphics: Graphics,
    pub eco: bool,
    pub fps_limit: FpsLimit,
    pub close_behavior: CloseBehavior,
    /// One-time migration so existing installs switch from the legacy tray default to Quit.
    #[serde(default)]
    pub close_behavior_v2: bool,
    /// Local custom background image path inside `data_dir()/covers` (works in both Liquid Glass and Mystify skins).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_background: Option<String>,
    /// Readability dim overlay strength (0..=85%) applied over the custom background image.
    #[serde(default = "default_bg_dim")]
    pub custom_background_dim: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_bounds: Option<WindowBounds>,
    /// Version the listener dismissed from the sidebar update banner.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub dismissed_update: String,
    pub plain: bool,
    pub output: Option<String>,
    pub audio_quality: AudioQuality,
    pub download_quality: AudioQuality,
    pub quality_split: bool,
    /// Change it with [`Desk::set_artwork`].
    pub artwork: ArtworkQuality,
    #[serde(default)]
    pub language: Option<Language>,
    pub no_keys: bool,
    /// Shortcuts that work in other windows too.
    #[serde(default)]
    pub hotkeys: bool,
    pub no_connect: bool,
    /// Spotify is not told what is played here.
    pub no_history: bool,
    pub custom_css: bool,
    pub skip_dj_speech: bool,
    #[serde(default)]
    pub dj_access: Option<bool>,
    pub connect_id: String,
    #[serde(default = "normal_size")]
    pub lyric_size: usize,
    pub offset: i32,
    pub lyric_mode: LyricMode,
    /// Kana above kanji.
    #[serde(default)]
    pub no_furigana: bool,
    /// Japanese, Korean and Chinese in Latin letters below the words.
    #[serde(default)]
    pub lyric_latin: bool,
    /// From before there were modes. [`Desk::new`] turns it into one.
    #[serde(skip_serializing)]
    pub no_sweep: bool,
    /// Offline cache of search-history entities; listening history is separate.
    #[serde(default)]
    pub local_recent: Vec<RecentItem>,
    #[serde(default)]
    pub search_history_v2: bool,
    #[serde(default)]
    pub hidden_recent: Vec<String>,
    #[serde(default)]
    pub blocked_artists: Vec<String>,
    pub eq_enabled: bool,
    #[serde(default = "flat_eq")]
    pub eq_gains: [f32; EQ_BANDS],
    pub eq_preset: usize,
    pub eq_pro: bool,
    pub eq_detail: [f32; 6],
    pub eq_preamp: Option<f32>,
    pub eq_no_spectrum: bool,
    #[serde(
        default,
        alias = "eq_underwater",
        deserialize_with = "crate::equalizer::deserialize_effect_index"
    )]
    pub eq_effect: u8,
    pub eq_saved: Vec<(String, equalizer::Curve)>,
    pub eq_devices: HashMap<String, equalizer::Profile>,
    pub eq_name: Option<String>,
    #[serde(default)]
    pub playlist_sort: HashMap<String, PlaylistSortSetting>,
    /// Episode order picked per podcast. Missing means oldest first.
    #[serde(default)]
    pub show_sort: HashMap<String, EpisodeSort>,
    /// Playlists whose songs go over into each other, by URI.
    pub mixes: HashMap<String, mixer::Mix>,
    /// Whether the new Mix effects and looping controls were opted into.
    #[serde(default)]
    pub mix_effects: bool,
    /// Local cover images (playlist URI -> file path inside the data dir).
    #[serde(default)]
    pub playlist_covers: HashMap<String, String>,
    /// Folder track downloads are saved to. `None` means the system Downloads folder.
    #[serde(default)]
    pub download_dir: Option<String>,
}
fn normal_size() -> usize {
    1
}
fn default_bg_dim() -> u8 {
    45
}
fn flat_eq() -> [f32; EQ_BANDS] {
    [0.0; EQ_BANDS]
}
pub const EQ_CUSTOM: usize = EQ_PRESETS.len();
pub const EQ_PRESETS: &[(&str, [f32; EQ_BANDS])] = &[
    ("Flat", [0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Acoustic", [4.0, 3.0, 1.0, 1.5, 2.5, 2.0]),
    ("Bass Booster", [5.0, 4.0, 3.0, 1.0, 0.0, 0.0]),
    ("Bass Reducer", [-3.0, -3.0, -1.0, 0.0, 0.0, 0.0]),
    ("Classical", [4.0, 3.0, 0.0, 0.0, 0.0, 3.0]),
    ("Dance", [5.0, 3.0, 0.0, 1.0, 3.0, 4.0]),
    ("Deep", [4.0, 2.0, 0.0, 1.0, 3.0, 2.0]),
    ("Electronic", [4.0, 2.0, 0.0, 0.0, 3.0, 5.0]),
    ("Hip-Hop", [5.0, 3.0, 0.0, 1.0, 2.0, 1.0]),
    ("Jazz", [3.0, 1.0, 0.0, 1.0, 2.0, 3.0]),
    ("Latin", [3.0, 0.0, 0.0, 1.0, 3.0, 4.0]),
    ("Loudness", [5.0, 3.0, 0.0, 0.0, 3.0, 4.0]),
    ("Lounge", [3.0, 0.0, 0.0, 0.0, 2.0, 3.0]),
    ("Piano", [3.0, 1.0, 0.0, 1.0, 2.0, 3.0]),
    ("Pop", [-1.0, -1.0, 2.0, 3.0, 2.0, 0.0]),
    ("R&B", [4.0, 2.0, 0.0, 1.0, 2.0, 1.0]),
    ("Rock", [4.0, 2.0, 0.0, 1.0, 3.0, 4.0]),
    ("Small Speakers", [4.0, 2.0, 0.0, -1.0, -2.0, -2.0]),
    ("Spoken Word", [-2.0, -1.0, 0.0, 2.0, 3.0, 1.0]),
    ("Treble Booster", [0.0, 0.0, 0.0, 1.0, 3.0, 5.0]),
    ("Treble Reducer", [0.0, 0.0, 0.0, -2.0, -3.0, -3.0]),
    ("Vocal Booster", [-1.0, -2.0, 0.0, 3.0, 3.0, 2.0]),
];
impl Extras {
    pub fn crossfade_secs(&self) -> u8 {
        if self.crossfade_length == 0 { 5 } else { self.crossfade_length.min(MAX_CROSSFADE) }
    }
    /// Tells the player how loud songs are, and how they follow each other.
    pub fn apply_sound(&self, player: &Player) {
        player.set_level((!self.no_normalize).then(|| self.volume_level.lufs()));
        player.send(PlayerCommand::SetTransitions {
            gapless: !self.no_gapless,
            crossfade_ms: if self.crossfade { u64::from(self.crossfade_secs()) * 1000 } else { 0 },
        });
    }
    pub fn toggle_mute(&mut self, current: f32) -> f32 {
        if current > 0.0 {
            self.last_volume = Some(current);
            0.0
        } else {
            self.last_volume.unwrap_or(0.3)
        }
    }

    pub fn remember(&mut self, q: &str) {
        if q.trim().is_empty() {
            return;
        }
        self.history.retain(|s| !s.eq_ignore_ascii_case(q));
        self.history.insert(0, q.into());
        self.history.truncate(10)
    }
}
pub type Pages = HashMap<Route, Arc<Page>>;
/// A horizontal shelf being dragged with the mouse.
#[derive(Clone, Debug)]
pub struct StripDrag {
    pub key: String,
    pub active: bool,
    pub origin: Vec2,
    pub start_scroll: f32,
    pub last_x: f32,
    pub last_time: f64,
    pub velocity: f32,
}
/// Momentum left after a horizontal shelf is released.
#[derive(Clone, Debug)]
pub struct StripInertia {
    pub key: String,
    pub scroll: f32,
    pub velocity: f32,
}
impl StripInertia {
    /// Advances momentum by `dt`, stopping at either end, and returns the new offset.
    pub fn step(&mut self, dt: f32, max: f32) -> f32 {
        if dt <= 0.0 || max <= 0.0 || self.velocity.abs() <= 15.0 {
            self.velocity = 0.0;
            self.scroll = self.scroll.clamp(0.0, max.max(0.0));
            return self.scroll;
        }
        self.scroll = (self.scroll + self.velocity * dt).clamp(0.0, max);
        if (self.scroll <= 0.0 && self.velocity < 0.0)
            || (self.scroll >= max && self.velocity > 0.0)
        {
            self.velocity = 0.0;
        }
        self.velocity *= (-dt * 4.0).exp();
        if self.velocity.abs() <= 15.0 {
            self.velocity = 0.0;
        }
        self.scroll
    }
    pub fn moving(&self) -> bool {
        self.velocity != 0.0
    }
}
#[derive(Default)]
pub struct View {
    pub everyday: everyday::View,
    pub device_profiles: device_profiles::Monitor,
    pub collection_tools: collection_tools::View,
    pub listening: listening::Listening,
    #[cfg(all(test, feature = "lab"))]
    pub test_interface: Option<std::path::PathBuf>,
    pub card_seq: u64,
    pub eq: equalizer::Editor,
    pub plan: String,
    pub market: String,
    pub edit_when_ready: Option<String>,
    pub membership: HashMap<String, bool>,
    pub revision: u64,
    pub radio_seq: u64,
    pub own: own_sections::OwnSections,
    pub discover: discover::Discover,
    pub remote_ab: connect::RemoteAbRepeat,
    pub mini_requested: bool,
    pub mini_artwork: mini::MiniArtwork,
    pub mini_lyrics: mini::MiniLyricsCache,
    pub recent_start: Option<(String, f64)>,
    pub past: Vec<Route>,
    pub forward: Vec<Route>,
    pub entered: f64,
    pub query: String,
    pub search_at: Option<f64>,
    pub focus_search: bool,
    /// Some text field has the keyboard, so letters are not shortcuts.
    pub editing: bool,
    /// The search field has it.
    pub searching: bool,
    /// Library filter, an index into `library::KINDS`. `None` shows everything.
    pub kind: Option<usize>,
    /// The library entry Tab lands on. Up and Down move it, so the list is one stop, not forty.
    pub shelf_row: usize,
    /// The filtered library, the whole one and the open folder, in order. Kept until something
    /// they depend on changes.
    pub found: [Option<library::Found>; 3],
    /// The search of the library alone: whether it is open, has the keyboard, and what it says.
    pub library_search: bool,
    pub library_typing: bool,
    pub library_focus: bool,
    pub library_query: String,
    /// On-demand Ctrl+F filter inside a playlist (hidden until Ctrl+F is pressed).
    pub playlist_find_open: bool,
    pub playlist_find_focus: bool,
    pub playlist_find_typing: bool,
    pub playlist_find_scroll_top: bool,
    pub playlist_find_query: String,
    pub playlist_find_matches: Option<(usize, usize)>,
    /// The button that the menu of sort orders and views grows from.
    pub library_sort: Rect,
    /// The list that played last, and since when which ones did. Spotify learns that later.
    pub library_last: String,
    pub library_played: HashMap<String, String>,
    /// The library shows covers only.
    pub rail: bool,
    /// The window is narrow enough to fold the library by itself, and the listener opened it.
    pub library_narrow: bool,
    pub library_open: bool,
    /// The window is too narrow for the library to open at all, as in a small tile.
    pub library_stuck: bool,
    /// Where the edge of the library was drawn, and how far it is dragged, past limits too.
    pub library_edge: Rect,
    pub library_pull: f32,
    /// Where the resize edge of the right side panel was drawn, and how far it is dragged.
    pub inspector_edge: Rect,
    pub inspector_pull: f32,
    /// Whether the auto-hidden left sidebar is currently revealed by pointer hover.
    pub sidebar_hover_open: bool,
    /// Timestamp when the pointer left the revealed hover sidebar (for brief hide grace delay).
    pub sidebar_leave_at: Option<f64>,
    /// Lists and texts that were asked to show everything.
    pub opened: HashSet<String>,
    /// Home categories stay in place while the next one loads.
    pub chips: Vec<HomeChip>,
    /// The Home facet that is sliding out while another one slides in.
    pub home_prev: Option<HomeData>,
    pub home_dir: f32,
    pub home_at: f64,
    /// Glass that floats over the page: the player, search, playlist find bar, and hover sidebar.
    pub floating: [Rect; 4],
    /// How far the page is scrolled.
    pub page_scroll: f32,
    /// Horizontal shelf being dragged, and the momentum after letting go.
    pub strip_drag: Option<StripDrag>,
    pub strip_inertia: Option<StripInertia>,
    /// The line of buttons in the head of a list, where the Spotify version puts its sort order.
    pub head_actions: Rect,
    /// What the sidebar showed last, and what fades out of it since `pane_at`.
    pub pane_seen: Option<Pane>,
    pub pane_prev: Option<Pane>,
    pub pane_at: f64,
    /// 0 for the queue, 1 for what was played before.
    pub queue_tab: u8,
    pub queue_tab_at: f64,
    /// Credits of the song in the sidebar, once they are there.
    pub side_credits: (String, Option<TrackCredits>),
    /// By song. `None` while they are worked out.
    pub readings: HashMap<String, Option<Arc<Vec<mystify_core::readings::LineReading>>>>,
    /// The song that went into the played ones last.
    pub played_last: String,
    /// The button the player menu grows from, also used by the expanded player.
    pub more: Rect,
    pub settings_find: settings::Find,
    pub settings_tab: settings::SettingsTab,
    pub all_themes: bool,
    pub color_dirty: bool,
    /// The sizes that the theme set in the last frame.
    pub theme_shape: [Option<f32>; 4],
    pub enlarged_art: Option<ArtworkPreview>,
    pub local_filter: String,
    pub pane: Pane,
    pub last_pane: Pane,
    pub expanded: bool,
    pub seek: Option<f32>,
    pub menu: Option<menus::Menu>,
    pub menu_pos: Vec2,
    pub menu_time: f64,
    pub menu_focus: bool,
    pub menu_exit: Option<menus::MenuExit>,
    pub submenu: Option<menus::Submenu>,
    pub submenu_pos: Vec2,
    pub submenu_time: f64,
    pub right_targets: Vec<(Rect, menus::Menu)>,
    /// How many of them belong to the page, and so lie under the player.
    pub page_targets: usize,
    pub create_add_track: Option<Track>,
    pub sleep: Option<SleepTimer>,
    pub credits: Option<credits::Modal>,
    pub logout: bool,
    pub proxy: proxy::Form,
    /// The proxy changed, so the session has to be built again.
    pub reconnect: bool,
    /// Settings asked for it. `Mystify::update` has the window and the timings it needs.
    pub copy_debug_info: bool,
    pub cache_bytes: Option<u64>,
    pub scanning: bool,
    pub rescan: bool,
    pub error_serial: u64,
    pub empty_next_serial: u64,
    pub finished: u64,
    pub saved_at: f64,
    pub snapshot_ready: bool,
    /// Parts of the settings that are open.
    pub unfolded: HashSet<&'static str>,
    pub pending_play: Option<Route>,
    pub pending_queue: Option<Route>,
    pub playlist_owner: Option<PlaylistOwnerFilter>,
    pub restore: Option<Route>,
    pub started: bool,
    pub outputs: Option<Vec<(String, String)>>,
    pub fullscreen: bool,
    pub media_tried: bool,
    pub hotkeys_tried: bool,
    pub media_error: bool,
    pub stage: stage::Stage,
    pub loading_done: Option<f64>,
    pub loading_out_from: f32,
    pub loading_since: Option<f64>,
    /// Pages from the disk that the current ones have not replaced yet.
    pub stale: HashSet<Route>,
    /// What the pointer rests on, since when, and what was loaded for that.
    pub foresee: Option<(Route, f64)>,
    pub foreseen: HashSet<Route>,
    pub page_in_at: f64,
    pub cover_morph: Option<CoverMorph>,
    pub morph_back: Option<MorphBack>,
    pub hero_current: Option<(Route, Rect)>,
    pub rendering_old: bool,
    pub search_history_open: bool,
    pub search_rect: Rect,
    pub history_searches: Vec<RecentItem>,
    pub history_loading: bool,
    pub history_at: f64,
    /// Kind of results the search page is narrowed to.
    pub search_filter: usize,
    /// When the current UI language was picked, for the fade/slide swap.
    pub lang_at: f64,
    /// Scroll position of each search page and filter. The state of a scroll
    /// area is forgotten when it is not drawn for a while.
    pub search_scroll: HashMap<(Route, usize), Place>,
    /// Where the endless list of the search page drawn last starts on screen.
    pub search_list: Option<(ListKind, f32)>,
    pub search_loading: HashSet<(Route, SearchGroup)>,
    pub search_errors: HashMap<(Route, SearchGroup), &'static str>,
    pub transition: Transition,
    pub transition_at: f64,
    pub next_transition: Option<Transition>,
    pub side_index: usize,
    pub prev_route: Option<Route>,
    pub prev_page: Option<Arc<Page>>,
    pub artist_modal: Option<ArtistModal>,
    pub artist_years: HashMap<String, Option<u32>>,
    pub bar_old: Option<Track>,
    pub bar_since: f64,
    pub bar_sign: f32,
    pub connect: connect::ConnectState,
    pub remote_tracks: HashMap<String, Track>,
    pub connect_fetching: HashSet<String>,
    pub connect_skipped: HashSet<String>,
    pub connect_fetch_at: f64,
    pub connect_remote: String,
    pub connect_prefetched: String,
    pub connect_pending: Option<(String, f64)>,
    pub connect_volume: Option<RemoteVolume>,
    pub connect_active: Option<connect::DeviceView>,
    pub connect_prev_active: Option<connect::DeviceView>,
    pub connect_switch_at: f64,
    /// Track export to a folder the listener can open in any player.
    pub export: Option<offline::ActiveExport>,
    pub export_queue: Vec<offline::ExportRequest>,
    pub export_seq: u64,
    pub pending_download_pick: Option<offline::ExportPick>,
    /// Track selection mode in the song table.
    pub selecting: bool,
    pub selection_uri: String,
    pub selected_tracks: HashSet<String>,
    pub selection_anchor: Option<usize>,
    /// Pending album-vs-solo-song navigation `(album_route, track_route)` when the album wasn't cached yet.
    pub open_song_release: Option<(Route, Route)>,
    /// Search/filter query inside the Extensions tab.
    pub extensions_query: String,
    /// Whether non-critical startup requests (update check, DJ probe, search history) have been fired.
    pub startup_deferred_done: bool,
    /// Cached sorted/filtered playlist row order keyed by `(tracks_ptr, tracks_len, sort, query)`.
    pub list_order: Option<(usize, usize, PlaylistSortSetting, String, std::rc::Rc<Vec<usize>>)>,
}
/// An endless list on the search page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ListKind {
    Tracks,
    Cards,
}
impl ListKind {
    /// Items in a row and the height of a row, in a list this wide.
    pub fn rows(self, width: f32) -> (usize, f32) {
        match self {
            Self::Tracks => (1, 60.),
            Self::Cards => {
                let (count, gap, w) = card_columns(width);
                (count, w + 59. + gap)
            }
        }
    }
}
/// Number of cards in a row of this width, the gap and the width of a card.
pub fn card_columns(width: f32) -> (usize, f32, f32) {
    let count = (width / 166.).floor().clamp(3., 10.) as usize;
    let gap = 18.;
    (count, gap, (width + gap) / count as f32 - gap)
}
/// A scroll position that stays at the same item when the width changes, and
/// with it the number of cards in a row.
#[derive(Clone, Copy, Debug, Default)]
pub struct Place {
    pub y: f32,
    /// The list, and where it starts in the content.
    list: Option<(ListKind, f32)>,
    width: f32,
    /// The item at the top, and how much of its row is scrolled away. There is
    /// none while the page is above the list.
    pub item: Option<usize>,
    part: f32,
}
impl Place {
    /// Takes over a position the reader scrolled to. The item stays the same
    /// if the position did, so going through several widths adds up to nothing.
    pub fn scrolled(&mut self, y: f32) {
        if (y - self.y).abs() <= 0.5 {
            return;
        }
        self.y = y;
        self.item = None;
        if let Some((kind, top)) = self.list.filter(|(_, top)| y > *top) {
            let (count, height) = kind.rows(self.width);
            let row = ((y - top) / height).round();
            self.item = Some(row as usize * count);
            self.part = (y - top) / height - row;
        }
    }
    /// Notes the layout of this frame. Returns `true` if the position moved.
    pub fn laid_out(&mut self, list: Option<(ListKind, f32)>, width: f32) -> bool {
        let same = self.width == width
            && match (self.list, list) {
                (Some((a, x)), Some((b, y))) => a == b && (x - y).abs() <= 1.,
                (a, b) => a == b,
            };
        if same {
            return false;
        }
        let old = self.y;
        let first = self.list.is_none();
        (self.list, self.width) = (list, width);
        if first {
            self.y = f32::NEG_INFINITY;
            self.scrolled(old);
        } else if let (Some(item), Some((kind, top))) = (self.item, list) {
            let (count, height) = kind.rows(width);
            self.y = (top + ((item / count) as f32 + self.part) * height).max(0.);
        }
        (self.y - old).abs() > 0.5
    }
    pub fn resized(&mut self, width: f32) -> bool {
        self.laid_out(self.list, width)
    }
}
#[derive(Clone)]
pub struct RemoteVolume {
    pub target: String,
    pub value: f32,
    pub changed_at: f64,
    pub sent_at: f64,
}
pub enum SleepTimer {
    Minutes {
        until: std::time::Instant,
        minutes: u64,
    },
    EndOfTrack {
        uri: String,
    },
}

/// Only allow fixed categories and numeric HTTP statuses into local diagnostics.
/// Playback errors may contain private paths, URLs or server response text.
pub fn playback_reason(e: &str) -> String {
    let lower = e.to_ascii_lowercase();
    let status = lower.split_once("http status ").and_then(|(_, s)| s.get(..3))
        .and_then(|n| n.parse::<u16>().ok()).filter(|n| (100..600).contains(n));
    let reason = [
        ("output", "output"), ("local file", "local-file"), ("decode error", "decoder"),
        ("no supported audio format", "format"), ("no playable", "format"),
        ("metadata", "metadata"), ("audio authorization", "authorization"), ("xmeta", "metadata"), ("clienttoken", "client-session"),
        ("storage-resolve", "storage"), ("cdn", "audio-server"),
        ("playplay", "authorization"), ("token refresh", "session"),
        ("no access token", "session"), ("denied", "access-denied"),
        ("cache", "cache"), ("timeout", "timeout"), ("timed out", "timeout"),
        ("download cancelled", "cancelled"), ("cannot be played", "unavailable"),
        ("http error", "network"), ("json error", "response"),
        ("io error", "io"),
    ].into_iter().find(|(needle, _)| lower.contains(needle)).map(|(_, code)| code).unwrap_or("playback");
    match status {
        Some(n) => format!("{reason} HTTP {n}"),
        None => reason.to_owned(),
    }
}

#[test]
fn diagnostics_do_not_echo_the_server_body() {
    assert_eq!(playback_reason("Playback error: http status 500: metadata /secret"), "metadata HTTP 500");
    assert_eq!(playback_reason("Decode error: C:/personal/secret"), "decoder");
    assert_eq!(playback_reason("Playback error: http status 500: audio authorization"), "authorization HTTP 500");
}

pub fn friendly(e: &str) -> &'static str {
    if e.starts_with("Transition preview") {
        tr("Transition preview unavailable")
    } else if e.contains("http status 429") {
        tr("Spotify rate limit reached. Wait a minute and try again.")
    } else if e.contains("http status 403") {
        tr("This track can’t be played on your account. It may be restricted by explicit-content settings, unavailable in your region, or require Premium.")
    } else if e.contains("http status 401")
        || e.contains("token refresh failed")
        || e.contains("no access token")
    {
        tr("Session expired. Sign in again from Settings.")
    } else if e.contains("output") {
        tr("Check your audio output device and try again.")
    } else if e.contains("local file") {
        tr("File unavailable. Rescan your music folders.")
    } else if e.starts_with("Decode error:") {
        "Audio decoding failed. Try another streaming quality."
    } else if e.contains("no supported audio format") || e.contains("no playable") {
        "No compatible audio. Try another streaming quality."
    } else if e.contains("no CDN URL") || e.contains("storage-resolve") {
        "Audio server unavailable. Check proxy settings."
    } else if e.contains("cache entry") {
        "Cached audio could not be opened."
    } else if e.contains("http status 5") {
        "Spotify service unavailable. Try again shortly."
    } else if e.contains("http status 404") || e.contains("this track cannot be played") {
        "This item is unavailable for playback."
    } else if e.contains("timed out") {
        "Playback timed out. Check the network or proxy."
    } else {
        tr("Couldn’t load this item. Check your connection and try again.")
    }
}
/// Order of the places in the library column. Pages slide in from the side they are on.

fn parse_iso_seconds(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 19 {
        return None;
    }
    let num = |start: usize, len: usize| -> Option<i64> {
        std::str::from_utf8(&b[start..start + len]).ok()?.parse().ok()
    };
    let (y, m, d) = (num(0, 4)?, num(5, 2)?, num(8, 2)?);
    let (hh, mm, ss) = (num(11, 2)?, num(14, 2)?, num(17, 2)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || hh > 23 || mm > 59 || ss > 60 {
        return None;
    }
    Some(days_from_civil(y, m, d) * 86_400 + hh * 3_600 + mm * 60 + ss)
}

pub(crate) fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub(crate) fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (y + i64::from(m <= 2), m, d)
}

fn ago_key(lang: Language, n: i64, unit: &str) -> String {
    let one = match lang {
        Language::Russian => n % 10 == 1 && n % 100 != 11,
        _ => n == 1,
    };
    let few = matches!(lang, Language::Russian | Language::Polish) && {
        let last = n % 10;
        let last2 = n % 100;
        (2..=4).contains(&last) && !(12..=14).contains(&last2)
    };
    if one {
        format!("{{count}} {unit} ago")
    } else if few {
        format!("{{count}} {unit}s few ago")
    } else if matches!(lang, Language::Russian | Language::Polish) {
        format!("{{count}} {unit}s many ago")
    } else {
        format!("{{count}} {unit}s ago")
    }
}

pub fn format_added_at(iso: &str) -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let Some(ts) = parse_iso_seconds(iso) else {
        return String::new();
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let diff = (now - ts).max(0);
    if diff < 60 {
        return tr("Just now").into();
    }
    let lang = i18n::current();
    let (n, unit) = if diff < 3_600 {
        (diff / 60, "minute")
    } else if diff < 86_400 {
        (diff / 3_600, "hour")
    } else if diff < 7 * 86_400 {
        (diff / 86_400, "day")
    } else if diff < 28 * 86_400 {
        (diff / (7 * 86_400), "week")
    } else {
        let (y, m, d) = civil_from_days(ts.div_euclid(86_400));
        if lang == Language::English {
            const MONTHS: [&str; 12] = [
                "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
            ];
            return format!("{} {}, {}", MONTHS[(m - 1) as usize], d, y);
        }
        return i18n::numeric_date(Some(y), m as u32, d as u32);
    };
    tf(&ago_key(lang, n, unit), &[("count", &n.to_string())])
}

pub fn sidebar_index(route: &Route) -> Option<usize> {
    match route {
        Route::Search(_) => Some(0),
        Route::Home(_) => Some(1),
        Route::Recents(_) => Some(2),
        Route::Files => Some(3),
        Route::Library(_) => Some(4),
        Route::Extensions(_) => Some(5),
        _ => None,
    }
}
/// Name of a list or track, with Spotify's built-in ones translated.
pub fn item_title<'a>(uri: &str, title: &'a str) -> &'a str {
    if matches!(uri, COLLECTION_TRACKS_URI | LIKED_SONGS_URI) {
        tr("Liked Songs")
    } else if matches!(title, "Your Episodes" | "Unavailable track" | "Unknown track") {
        tr(title)
    } else {
        title
    }
}
pub fn as_card(t: &Track) -> Card {
    Card {
        uri: t.uri.clone(),
        kind: EntityKind::Track,
        title: t.title.clone(),
        subtitle: t.artist_names.clone(),
        art: t.art.clone(),
        color: t.color,
        round: false,
        track: Some(t.clone()),
    }
}
pub fn recent_item_from_card(c: &Card) -> RecentItem {
    RecentItem {
        uri: c.uri.clone(),
        kind: c.kind,
        title: c.title.clone(),
        subtitle: strip_html(&c.subtitle),
        art: c.art.clone(),
        color: c.color,
        added_at: String::new(),
    }
}
pub fn recent_item_from_track(t: &Track) -> RecentItem {
    RecentItem {
        uri: t.uri.clone(),
        kind: if t.uri.starts_with("spotify:episode:") {
            EntityKind::Other
        } else {
            EntityKind::Track
        },
        title: t.title.clone(),
        subtitle: t.artist_names.clone(),
        art: t.art.clone(),
        color: t.color,
        added_at: String::new(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_place_stays_at_its_item_through_widths() {
        let list = Some((ListKind::Cards, 57.));
        let mut p = Place::default();
        p.scrolled(4000.);
        p.laid_out(list, 1076.);
        let (y, item) = (p.y, p.item.unwrap());
        assert!(y == 4000. && item > 0 && item % 6 == 0);
        // A drawer slides open and shut: every width on the way is drawn.
        for w in (500..=1076).rev().chain(500..=1076) {
            p.resized(w as f32);
            p.scrolled(p.y);
            p.laid_out(list, w as f32);
            let (count, height) = ListKind::Cards.rows(w as f32);
            let top = 57. + (item / count) as f32 * height;
            assert!((p.y - top).abs() <= height * 0.51, "width {w}");
            assert_eq!(p.item, Some(item));
        }
        assert!((p.y - y).abs() < 0.5);

        // Songs keep their row when the shelves above them grow.
        let mut p = Place::default();
        p.scrolled(3000.);
        p.laid_out(Some((ListKind::Tracks, 2000.)), 1076.);
        assert!(p.laid_out(Some((ListKind::Tracks, 2150.)), 900.));
        assert!((p.y - 3150.).abs() < 0.5);
    }

    #[test]
    fn mute_preserves_quiet_volume_across_restart() {
        let mut prefs: Extras = serde_json::from_str("{}").unwrap();
        assert_eq!(prefs.toggle_mute(0.0), 0.3);
        assert_eq!(prefs.toggle_mute(0.02), 0.0);
        let mut restored: Extras =
            serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
        assert_eq!(restored.toggle_mute(0.0), 0.02);
    }
    #[test]
    fn equalizer_prefs_roundtrip_and_defaults() {
        let mut prefs = Extras::default();
        assert!(!prefs.eq_enabled);
        assert_eq!(prefs.eq_gains, [0.0; EQ_BANDS]);
        assert_eq!(prefs.eq_preset, 0);
        prefs.eq_enabled = true;
        prefs.eq_gains = EQ_PRESETS[2].1;
        prefs.eq_preset = 2;
        let restored: Extras =
            serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
        assert!(restored.eq_enabled);
        assert_eq!(restored.eq_gains, prefs.eq_gains);
        assert_eq!(restored.eq_preset, 2);
        let legacy: Extras = serde_json::from_str("{\"history\":[]}").unwrap();
        assert!(!legacy.eq_enabled);
        assert_eq!(legacy.eq_gains, [0.0; EQ_BANDS]);
        assert_eq!(legacy.eq_preset, 0);
        for (name, gains) in EQ_PRESETS {
            assert!(
                gains.iter().all(|g| g.abs() <= EQ_MAX_DB),
                "preset {name} out of range"
            );
        }
    }
    #[test]
    fn links() {
        assert_eq!(
            Route::link("https://open.spotify.com/intl-de/album/abcdef?si=x"),
            Some(Route::item("spotify:album:abcdef"))
        );
        assert_eq!(
            Route::link("spotify:playlist:37i9dQZF1F5p3rmiWPIYgZ"),
            Some(Route::item(LIKED))
        );
        assert_eq!(Route::link("other:track:abc"), None);
        assert_eq!(
            Route::link("spotify:user:a:folder:b"),
            Some(Route::Library("spotify:user:a:folder:b".into()))
        );
    }
    #[test]
    fn frame_rate_limit_defaults_to_adaptive() {
        let extras: Extras = serde_json::from_str("{}").unwrap();
        assert_eq!(extras.fps_limit, FpsLimit::Adaptive);
        assert_eq!(extras.close_behavior, CloseBehavior::Quit);
        assert!(!extras.close_behavior_v2);
        assert_eq!(extras.extensions_view, ExtensionsView::Grid);
        assert_eq!(extras.custom_background, None);
        assert_eq!(extras.custom_background_dim, 45);
        let legacy: Extras = serde_json::from_str(r#"{"close_behavior":"MinimizeToTray"}"#).unwrap();
        assert_eq!(legacy.close_behavior, CloseBehavior::MinimizeToTray);
        assert!(!legacy.close_behavior_v2);
        assert_eq!(extras.window_bounds, None);
        assert!(WindowBounds { width: 1200., height: 800., maximized: false }.sanitized().is_some());
        assert!(WindowBounds { width: 100., height: 800., maximized: false }.sanitized().is_none());
        assert!(WindowBounds { width: f32::NAN, height: 800., maximized: false }.sanitized().is_none());
        assert_eq!(extras.audio_quality, AudioQuality::Auto);
        assert_eq!(extras.artwork, ArtworkQuality::Default);
        assert_eq!(extras.language, None);
        assert!(!extras.custom_css);
        assert_eq!(
            FpsLimit::Fps60.interval(),
            Some(std::time::Duration::from_micros(16_666))
        );
        assert_eq!(
            FpsLimit::Fps90.interval(),
            Some(std::time::Duration::from_micros(11_111))
        );
        assert_eq!(FpsLimit::Adaptive.interval(), None);
    }
    #[test]
    fn podcast_order_defaults_to_oldest_and_persists_per_show() {
        let extras: Extras = serde_json::from_str(r#"{"show_sort":{"spotify:show:x":"newest"}}"#).unwrap();
        assert_eq!(extras.show_sort.get("spotify:show:x"), Some(&EpisodeSort::Newest));
        let None = extras.show_sort.get("spotify:show:other") else { panic!("unexpected order") };
        assert_eq!(EpisodeSort::default(), EpisodeSort::Oldest);
        assert_eq!(EpisodeSort::ALL.map(EpisodeSort::label), ["Oldest first", "Newest first"]);
    }
    #[test]
    fn history() {
        let mut x = Extras::default();
        for n in 0..15 {
            x.remember(&n.to_string())
        }
        x.remember("12");
        assert_eq!(x.history.len(), 10);
        assert_eq!(x.history[0], "12");
    }
    #[test]
    fn strip_inertia_moves_decays_and_stops_at_the_end() {
        let mut i = StripInertia {
            key: "albums".into(),
            scroll: 100.0,
            velocity: 800.0,
        };
        let after = i.step(0.016, 10_000.0);
        assert!(after > 100.0 && i.moving());
        let mut last = after;
        for _ in 0..200 {
            let now = i.step(0.016, 10_000.0);
            assert!(now >= last);
            last = now;
        }
        assert!(!i.moving());
        let mut edge = StripInertia {
            key: "albums".into(),
            scroll: 990.0,
            velocity: 900.0,
        };
        assert_eq!(edge.step(0.016, 1000.0), 1000.0);
        assert!(!edge.moving());
        let mut back = StripInertia {
            key: "albums".into(),
            scroll: 10.0,
            velocity: -900.0,
        };
        assert_eq!(back.step(0.016, 1000.0), 0.0);
        assert!(!back.moving());
    }
}
