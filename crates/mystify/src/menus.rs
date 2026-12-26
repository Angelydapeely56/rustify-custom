use super::*;
use mystify_core::actions::{PlaylistPosition as Position, RootlistPosition as Root};
use changes::Change;
use dialogs::{add_dialog, sign_out_dialog};
use rust_glass::geometry::smoothstep;

mod actions;
mod dialogs;
mod options;
mod submenu;

pub struct MenuExit {
    at: f64,
    confirmed: bool,
}

#[derive(Clone)]
pub enum Menu {
    ShuffleStyle,
    Lyric {
        line: String,
        full: String,
    },
    Create,
    Edit {
        uri: String,
        name: String,
        desc: String,
        folder: bool,
    },
    Delete(String, String),
    PlaylistAdd(LibraryItem, Box<Track>, AddCheck),
    /// Something an extension has to say, optionally with sections, progress, and action buttons.
    Message {
        run: Option<u64>,
        title: String,
        from: String,
        body: String,
        sections: Vec<extensions::ModalSection>,
        buttons: Vec<extensions::ModalButton>,
        progress: Option<f32>,
    },
    Logout,
    Clear,
    Song(Box<Track>, Option<(String, String)>),
    Artist {
        uri: String,
        name: String,
    },
    Library(LibraryItem),
    Details(String, String, bool),
    Move(String),
    /// The menu of a profile: its gear/settings and the "more" button.
    Profile { username: String, own: bool },
    /// Editing the listener's display name.
    ProfileEdit {
        username: String,
        name: String,
        original: String,
        avatar: ImageSet,
        saving: bool,
        error: bool,
    },
}
impl Menu {
    pub fn track(t: Track, src: Option<(String, String)>) -> Self {
        Self::Song(Box::new(t), src)
    }
    pub fn artist(artist: ArtistRef) -> Self {
        Self::Artist {
            uri: artist.uri,
            name: artist.name,
        }
    }
    pub fn library_item(item: &LibraryItem) -> Self {
        if item.kind == LibraryKind::Artist {
            Self::artist(ArtistRef {
                uri: item.uri.clone(),
                name: item.name.clone(),
            })
        } else {
            Self::Library(item.clone())
        }
    }
    /// A box in the middle of the window, in place of a list of actions. Signing out has its own.
    fn is_dialog(&self) -> bool {
        matches!(self, Edit { .. } | Delete(..) | PlaylistAdd(..) | Clear | ProfileEdit { .. } | Message { .. })
    }
    fn key(&self) -> String {
        match self {
            Song(t, src) => format!(
                "song:{}|{}",
                t.uri,
                src.as_ref()
                    .map(|(u, id)| format!("{u}:{id}"))
                    .unwrap_or_default()
            ),
            Artist { uri, .. } => format!("artist:{uri}"),
            Library(i) => format!("library:{}", i.uri),
            Details(u, ..) => format!("details:{u}"),
            ShuffleStyle => "shuffle-style".into(),
            Lyric { .. } => "lyric".into(),
            Create => "create".into(),
            Edit { uri, folder, .. } => format!("edit:{uri}:{folder}"),
            Delete(u, _) => format!("delete:{u}"),
            PlaylistAdd(item, track, _) => format!("add:{}:{}", item.uri, track.uri),
            Message { from, title, .. } => format!("message:{from}:{title}"),
            Move(u) => format!("move:{u}"),
            Logout => "logout".into(),
            Clear => "clear".into(),
            Profile { username, .. } => format!("profile:{username}"),
            ProfileEdit { username, .. } => format!("profile-edit:{username}"),
        }
    }
    pub fn same_target(&self, other: &Self) -> bool {
        self.key() == other.key()
    }
}

#[derive(Debug, Clone, Copy)]
pub enum SleepChoice {
    Minutes(u64),
    EndOfTrack,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddCheck {
    Checking,
    Duplicate,
    Incomplete,
    Ready,
}

fn check_add(list: &PlaylistPage, uri: &str) -> AddCheck {
    if list.tracks.iter().any(|t| t.uri == uri) {
        AddCheck::Duplicate
    } else if list.total_tracks > list.tracks.len() as u64 {
        AddCheck::Incomplete
    } else {
        AddCheck::Ready
    }
}

#[test]
fn duplicate_check_does_not_assume_an_incomplete_playlist_is_safe() {
    let mut list = PlaylistPage {
        tracks: vec![Track { uri: "a".into(), ..Default::default() }],
        total_tracks: 2,
        ..Default::default()
    };
    assert_eq!(check_add(&list, "a"), AddCheck::Duplicate);
    assert_eq!(check_add(&list, "b"), AddCheck::Incomplete);
    list.total_tracks = 1;
    assert_eq!(check_add(&list, "b"), AddCheck::Ready);
}

pub struct PickState {
    pub track: Track,
    pub query: String,
    pub folder: Option<LibraryItem>,
    pub items: Option<Vec<LibraryItem>>,
    pub loading: bool,
    pub request: u64,
    pub focus: bool,
    pub error: Option<&'static str>,
}
impl PickState {
    fn new(track: Track) -> Self {
        Self {
            track,
            query: String::new(),
            folder: None,
            items: None,
            loading: false,
            request: 0,
            focus: true,
            error: None,
        }
    }
}

pub enum Submenu {
    Sleep,
    Snooze,
    Artists(Vec<ArtistRef>),
    Pick(PickState),
}

#[derive(Clone)]
enum SubKind {
    Sleep,
    Snooze,
    Artists(Vec<ArtistRef>),
    Pick(Box<Track>),
}

struct Entry {
    icon: Icon,
    label: String,
    action: Option<Do>,
    submenu: Option<SubKind>,
    hint: Option<String>,
    divider: bool,
    danger: bool,
}
impl Entry {
    fn new(icon: Icon, label: impl Into<String>, action: Do) -> Self {
        Self {
            icon,
            label: label.into(),
            action: Some(action),
            submenu: None,
            hint: None,
            divider: false,
            danger: false,
        }
    }
    fn submenu(icon: Icon, label: impl Into<String>, kind: SubKind) -> Self {
        Self {
            icon,
            label: label.into(),
            action: None,
            submenu: Some(kind),
            hint: None,
            divider: false,
            danger: false,
        }
    }
    fn divider(mut self) -> Self {
        self.divider = true;
        self
    }
    fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
    fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
}

enum Do {
    Open(Route),
    Play(Route),
    QueueCollection(Route),
    Change(Change),
    Copy(String),
    CopyText {
        text: String,
        toast: &'static str,
    },
    Share(String),
    OpenUrl(String),
    Next(Menu),
    PlayTrack,
    PlayOnce,
    ShuffleMode(mystify_player::ShuffleMode),
    Snooze(u64),
    FavoriteArtist(String, String),
    Queue(bool),
    Edit(String),
    Pin(String, bool),
    Sleep(SleepChoice),
    Radio {
        label: String,
        context: String,
        seed: String,
    },
    Discover(discover::Seed),
    BlockArtist {
        uri: String,
        name: String,
        blocked: bool,
    },
    Credits(Box<Track>),
    Cover(String),
    CoverReset(String),
    Download(String),
    DownloadCancel(String),
    DownloadRemove(String),
    Export {
        tracks: Vec<Track>,
        source: String,
        pick: bool,
    },
    ExportCancel,
    SelectTracks(String),
    EditProfile(String),
    CopyProfile(String),
    /// An item of an extension: its run and its id.
    Extension(u64, u64),
}
use Menu::*;

pub fn copy(ctx: &mut Context, uri: &str) {
    let link = uri.strip_prefix("spotify:").map_or_else(
        || uri.to_owned(),
        |s| format!("https://open.spotify.com/{}", s.replace(':', "/")),
    );
    ctx.copy_text(link);
    ctx.toast(Some(Icon::Copy), tr("Link copied"))
}

/// Public link of a profile, with the share id Spotify adds when copying it.
fn profile_link(username: &str) -> String {
    let user = username.strip_prefix("spotify:user:").unwrap_or(username);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let si = nanos ^ (user.len() as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    format!("https://open.spotify.com/user/{user}?si={si:016x}")
}

const ROW_H: f32 = 38.;
const DIVIDER_H: f32 = 9.;
const MENU_PAD: f32 = 10.;
const DIALOG_PAD: f32 = 22.;
const PICK_W: f32 = 300.;

enum PickAction {
    Back,
    OpenFolder(LibraryItem),
    Add(LibraryItem, Track),
    Create(Track),
}

impl Desk {
    pub fn popup(&mut self, ctx: &mut Context, menu: Menu) {
        if matches!(&menu, Menu::Song(t, _) if t.narration.is_some()) {
            self.open_dj();
            return;
        }
        self.v.menu_focus = matches!(menu, Edit { .. } | ProfileEdit { .. });
        self.v.menu = Some(menu);
        self.v.menu_exit = None;
        self.v.menu_time = ctx.time;
        self.v.menu_pos = ctx.pointer_or(ctx.screen.center());
        self.v.submenu = None;
        self.v.submenu_time = ctx.time;
        ctx.set_focus(None);
        ctx.request_repaint()
    }

    /// Opens the profile details dialog for the listener's own profile.
    pub fn open_profile_edit(&mut self, ctx: &mut Context, username: &str) {
        let mut data = None;
        for page in self.pages.values() {
            match page.as_ref() {
                Page::User(u) if u.is_current_user || u.username == username => {
                    data = Some((u.display_name.clone(), u.image.clone()));
                    break;
                }
                Page::Profile(u) if u.username == username || u.username.is_empty() => {
                    data = Some((u.display_name.clone(), u.avatar.clone()));
                    break;
                }
                _ => {}
            }
        }
        let (display, avatar) = data.unwrap_or_default();
        let name = if display.is_empty() { username.to_string() } else { display };
        self.popup(
            ctx,
            ProfileEdit {
                username: username.strip_prefix("spotify:user:").unwrap_or(username).to_string(),
                name: name.clone(),
                original: name,
                avatar,
                saving: false,
                error: false,
            },
        );
    }
    fn dismiss_menu(&mut self, ctx: &mut Context, menu: Menu, confirmed: bool) {
        if matches!(menu, Edit { .. }) {
            self.v.create_add_track = None;
        }
        ctx.set_focus(None);
        ctx.request_repaint();
        if ctx.theme.reduce_motion {
            self.v.logout = confirmed && matches!(menu, Logout);
        } else {
            self.v.menu_exit = Some(MenuExit {
                at: ctx.time,
                confirmed,
            });
            self.v.menu = Some(menu);
        }
    }

    /// Dialogs sit in the middle of the window, menus where they were opened.
    fn menu_area(&self, ctx: &Context, m: &Menu, entries: &[Entry]) -> Rect {
        let size = Self::menu_size(ctx, m, entries);
        if m.is_dialog() || matches!(m, Logout) {
            Rect::from_center_size(ctx.screen.center(), size)
        } else {
            Rect::from_min_size(self.v.menu_pos, size).clamp_inside(ctx.screen.shrink(12.))
        }
    }
    fn menu_size(ctx: &Context, m: &Menu, entries: &[Entry]) -> Vec2 {
        let dialog = m.is_dialog();
        let w = if matches!(m, ProfileEdit { .. }) {
            448.
        } else if matches!(m, Message { sections, buttons, .. } if !sections.is_empty() || !buttons.is_empty()) {
            520.
        } else if dialog {
            428.
        } else if matches!(m, Song(..)) || matches!(m, Artist { .. }) {
            286.
        } else {
            278.
        };
        let content: f32 = entries
            .iter()
            .enumerate()
            .map(|(i, e)| ROW_H + if i > 0 && e.divider { DIVIDER_H } else { 0. })
            .sum();
        let h = match m {
            Edit { uri, folder, .. } if !uri.is_empty() && !*folder => 300.,
            Edit { .. } => 200.,
            ProfileEdit { .. } => 330.,
            Delete(..) | PlaylistAdd(..) | Clear => 206.,
            // About as much as the text needs. The rest scrolls.
            Message { body, sections, progress, .. } => {
                let mut lines: usize = body.lines().map(|l| l.chars().count().div_ceil(48).max(1)).sum();
                for s in sections {
                    if !s.heading.is_empty() {
                        lines += 2;
                    }
                    if !s.text.is_empty() {
                        lines += s.text.lines().map(|l| l.chars().count().div_ceil(48).max(1)).sum::<usize>();
                    }
                    lines += s.items.len();
                }
                let bar = if progress.is_some() { 26. } else { 0. };
                (lines as f32 * 22. + 156. + bar).clamp(200., 540.).min((ctx.screen.height() - 24.).max(200.))
            }
            _ => (content + MENU_PAD * 2. + 2.).clamp(62., (ctx.screen.height() - 24.).max(62.)),
        };
        vec2(w, h)
    }

    pub fn menu(&mut self, ctx: &mut Context) {
        let Some(mut m) = self.v.menu.take() else {
            self.extensions.close_menu();
            return;
        };
        let mut entries = self.entries(&m, ctx);
        if ctx.input.secondary_clicked && ctx.time > self.v.menu_time && self.v.menu_exit.is_none()
        {
            let pointer = ctx.input.pointer.unwrap_or(self.v.menu_pos);
            let covered = self.v.floating.iter().any(|f| f.contains(pointer));
            let target = self.v.right_targets[if covered { self.v.page_targets } else { 0 }..]
                .iter()
                .rev()
                .find(|(rect, _)| rect.contains(pointer))
                .map(|(_, menu)| menu.clone());
            let area = self.menu_area(ctx, &m, &entries);
            let sub_rect = self.v.submenu.as_ref().map(|sub| self.submenu_area(ctx, sub));
            let inside = area.contains(pointer) || sub_rect.is_some_and(|r| r.contains(pointer));
            if inside {
                // Right-clicks inside the open dialog/menu belong to its fields.
            } else if let Some(target_menu) = target {
                if target_menu.same_target(&m) {
                    self.dismiss_menu(ctx, m.clone(), false);
                    if self.v.menu_exit.is_none() {
                        return;
                    }
                } else {
                    self.v.menu = Some(target_menu.clone());
                    self.v.menu_exit = None;
                    self.v.menu_time = ctx.time;
                    self.v.menu_pos = pointer;
                    self.v.submenu = None;
                    self.v.submenu_time = ctx.time;
                    ctx.set_focus(None);
                    ctx.request_repaint();
                    m = target_menu;
                    entries = self.entries(&m, ctx);
                }
            } else {
                self.dismiss_menu(ctx, m.clone(), false);
                if self.v.menu_exit.is_none() {
                    return;
                }
            }
        }
        let closing = self.v.menu_exit.is_some();
        let entered = |now: f64| ((now - self.v.menu_time) / 0.18).clamp(0., 1.) as f32;
        let appear = |t: f32| 1. - (1. - t).powi(3);
        let (t, presence) = if let Some(exit) = &self.v.menu_exit {
            let progress = ((ctx.time - exit.at) / 0.15) as f32;
            if progress >= 1. || ctx.theme.reduce_motion {
                self.v.logout = exit.confirmed && matches!(m, Logout);
                self.v.menu_exit = None;
                self.v.submenu = None;
                ctx.set_focus(None);
                ctx.request_repaint();
                return;
            }
            let from = entered(exit.at);
            let fade = 1. - smoothstep(0., 1., progress);
            (from * (1. - progress), appear(from) * fade)
        } else if ctx.theme.reduce_motion {
            (1., 1.)
        } else {
            let t = entered(ctx.time);
            (t, appear(t))
        };
        if t < 1. || closing {
            ctx.request_repaint();
        }
        let mut escape = ctx.input.take_key(Key::Escape);
        if matches!(m, Logout) {
            match sign_out_dialog(ctx, self.v.menu_time, t, presence, closing, escape) {
                Some(confirmed) if !closing => self.dismiss_menu(ctx, m, confirmed),
                _ => self.v.menu = Some(m),
            }
            return;
        }
        if !closing && escape && self.v.submenu.is_some() {
            self.v.submenu = None;
            self.v.submenu_time = ctx.time;
            escape = false;
            ctx.set_focus(None);
            ctx.request_repaint();
        }
        let dialog = m.is_dialog();
        let area = self.menu_area(ctx, &m, &entries);
        let block = ctx.layer(Id::new("scrim"), Order::Modal);
        ctx.interact(
            Id::new("block"),
            ctx.screen,
            ctx.screen,
            block,
            Sense::Click,
        );
        let s = ctx.screen;
        ctx.painter(block, s).fill(
            s,
            0.,
            Color::black(if dialog { 0.52 * t } else { 0.14 * t }),
        );
        let mut submenu = self.v.submenu.take();
        let sub_rect_now = submenu.as_ref().map(|sub| self.submenu_area(ctx, sub));
        let mut close = escape;
        if ctx.input.pressed {
            if let Some(p) = ctx.input.pointer {
                if !area.contains(p) && !sub_rect_now.is_some_and(|r| r.contains(p)) {
                    close = true;
                }
            }
        }
        let mut selected: Option<Do> = None;
        let mut pick_action: Option<PickAction> = None;
        let mut rows = Rows::default();
        let offset = 1. - presence;
        let panel_rect = area.scale_from_center(1. - 0.08 * offset, 1. - 0.12 * offset);
        if dialog {
            ctx.clear_focus_list();
        }
        Panel::new(("options", self.v.menu_time.to_bits()), panel_rect)
            .presence(1. - offset)
            .order(Order::Popup)
            .padding(if dialog { DIALOG_PAD } else { MENU_PAD })
            .corner(if dialog { 24. } else { 22. })
            .show(ctx, |ui| {
                if closing || close {
                    freeze_menu(ui);
                }
                let a = ui.available();
                match &mut m {
                    Edit { uri, name, desc, folder } => {
                        selected = self.edit_dialog(ui, a, uri, name, desc, *folder, &mut close);
                    }
                    Message { .. } => self.message_dialog(ui, a, &m, &mut close),
                    PlaylistAdd(item, track, status) => {
                        selected = add_dialog(ui, a, item, track, *status, &mut close);
                    }
                    Delete(..) | Clear => selected = self.confirm_dialog(ui, a, &m, &mut close),
                    ProfileEdit { .. } => self.profile_dialog(ui, &mut m, &mut close),
                    _ => rows = menu_rows(ui, entries),
                }
            });
        selected = selected.or(rows.chosen);
        if let Some((kind, anchor)) = rows.open {
            if !submenu
                .as_ref()
                .is_some_and(|sub| Self::same_submenu(sub, &kind))
            {
                let sub = match kind {
                    SubKind::Sleep => Submenu::Sleep,
                    SubKind::Snooze => Submenu::Snooze,
                    SubKind::Artists(a) => Submenu::Artists(a),
                    SubKind::Pick(t) => Submenu::Pick(PickState::new(*t)),
                };
                let size = self.submenu_size(ctx, &sub);
                self.v.submenu_pos = Self::submenu_pos(ctx, anchor, size);
                self.v.submenu_time = ctx.time;
                submenu = Some(sub);
                ctx.request_repaint();
            }
        } else if rows.on_plain {
            submenu = None;
        }
        if let Some(mut sub) = submenu {
            let rect = self.submenu_area(ctx, &sub);
            self.v.submenu_pos = rect.min;
            let sub_presence = if closing {
                presence
            } else if ctx.theme.reduce_motion {
                1.
            } else {
                appear(((ctx.time - self.v.submenu_time) / 0.14).clamp(0., 1.) as f32)
            };
            if sub_presence < 1. || closing {
                ctx.request_repaint();
            }
            if sub_presence > 0.001 {
                Panel::new(("submenu", self.v.submenu_time.to_bits()), rect)
                    .presence(sub_presence)
                    .order(Order::Popup)
                    .padding(MENU_PAD)
                    .corner(22.)
                    .show(ctx, |ui| {
                        if closing || close {
                            freeze_menu(ui);
                        }
                        ui.opacity *= sub_presence;
                        match self.draw_submenu(ui, &mut sub) {
                            Some(SubAction::Do(d)) => selected = Some(d),
                            Some(SubAction::Pick(p)) => pick_action = Some(p),
                            None => {}
                        }
                    });
            }
            let stays = matches!(pick_action, None | Some(PickAction::Back | PickAction::OpenFolder(_)));
            if !closing && selected.is_none() && !close && stays {
                self.v.submenu = Some(sub);
            }
        }
        if closing {
            self.v.menu = Some(m);
        } else if let Some(action) = pick_action {
            self.pick(ctx, m, action);
        } else if let Some(d) = selected {
            self.v.submenu = None;
            ctx.set_focus(None);
            let song = if let Song(t, _) = m { Some(t) } else { None };
            self.perform(ctx, d, song.as_deref());
        } else if close {
            self.v.submenu = None;
            self.dismiss_menu(ctx, m, false);
        } else {
            self.v.menu = Some(m);
        }
    }
}

enum SubAction {
    Do(Do),
    Pick(PickAction),
}

struct SubRow {
    clicked: bool,
}

fn freeze_menu(ui: &mut Ui) {
    ui.enabled = false;
    // Cancel rust-glass's disabled tint; the panel already fades its contents.
    ui.opacity /= 0.4;
}

/// What the pointer did in the entries of a menu.
#[derive(Default)]
struct Rows {
    chosen: Option<Do>,
    /// The entry whose submenu opens.
    open: Option<(SubKind, Rect)>,
    /// The pointer is on an entry without a submenu.
    on_plain: bool,
}

fn menu_rows(ui: &mut Ui, entries: Vec<Entry>) -> Rows {
    let mut rows = Rows::default();
    if entries.is_empty() {
        para(ui, tr("No editable playlists. Create one in Your Library."));
    }
    ScrollArea::new().show(ui, |ui| {
        ui.spacing = 0.;
        for (n, entry) in entries.into_iter().enumerate() {
            if n > 0 && entry.divider {
                let sp = row(ui, DIVIDER_H);
                ui.painter().fill(
                    rect(sp.left() + 11., sp.center().y, sp.width() - 22., 1.),
                    0.,
                    Color::white(0.09),
                );
            }
            let b = row(ui, ROW_H);
            if !ui.clip.intersects(&b) {
                continue;
            }
            let (r, hv) = hit(ui, ("menu-item", n), b, &entry.label);
            let down = press(ui, &r);
            let item = b.shrink(down * 1.5);
            let danger = entry.danger;
            let icon_color = if danger || entry.icon == Icon::Heart {
                PINK
            } else {
                MUTED.lerp(WHITE, hv)
            };
            let text_color = if danger {
                PINK
            } else {
                WHITE.lerp(MUTED, 0.08 * (1. - hv))
            };
            let mut p = ui.painter();
            p.fill(item, 12., Color::white(0.105 * hv));
            p.stroke(item, 12., 1., Color::white(0.075 * hv));
            p.icon(
                vec2(item.left() + 20., item.center().y),
                18.,
                entry.icon,
                icon_color,
            );
            drop(p);
            let mut label_right = item.right() - 14.;
            if entry.submenu.is_some() {
                ui.painter().icon(
                    vec2(item.right() - 17., item.center().y),
                    15.,
                    Icon::ChevronRight,
                    MUTED.lerp(WHITE, hv),
                );
                label_right -= 22.;
            }
            if let Some(hint) = &entry.hint {
                let tw = ui.ctx.measure(hint, 12.5, Weight::Medium).x;
                text(
                    ui,
                    rect(
                        label_right - tw - 4.,
                        item.top(),
                        tw + 4.,
                        ROW_H,
                    ),
                    hint,
                    12.5,
                    Weight::Medium,
                    FAINT.lerp(MUTED, hv),
                );
                label_right -= tw + 10.;
            }
            text(
                ui,
                rect(
                    item.left() + 42.,
                    item.top(),
                    (label_right - item.left() - 42.).max(20.),
                    ROW_H,
                ),
                &entry.label,
                14.5,
                Weight::Medium,
                text_color,
            );
            if r.hovered {
                if let Some(kind) = entry.submenu.clone() {
                    rows.open = Some((kind, b));
                } else if entry.action.is_some() {
                    rows.on_plain = true;
                }
            }
            if r.clicked() {
                if let Some(action) = entry.action {
                    rows.chosen = Some(action);
                } else if let Some(kind) = entry.submenu.clone() {
                    rows.open = Some((kind, b));
                }
            }
        }
    });
    rows
}
