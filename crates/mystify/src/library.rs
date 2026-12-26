//! The library: the column that is always there, its cover grid, track tables, local files and settings.
use super::*;
use menus::Menu;
use rust_glass::widgets::scroll::{scroll_offset, scroll_to, set_scroll_offset};
use std::rc::Rc;

/// Library filters. At most four choices; none selected means everything.
pub const KINDS: [&str; 6] = ["Playlists", "Albums", "Artists", "Podcasts", "Audiobooks", "Folders"];

/// Payload carried when dragging one or more songs onto a sidebar playlist, queue, or within
/// the listener's own custom-ordered playlist to rearrange rows.
#[derive(Clone)]
pub struct DraggedSongs {
    pub tracks: Vec<Track>,
    pub reorder: Option<(String, String)>,
}

/// Payload carried when dragging a playlist or folder in the library sidebar to rearrange it.
#[derive(Clone)]
pub struct DraggedLibraryItem {
    pub uri: String,
    pub name: String,
    pub kind: LibraryKind,
    pub art: ImageSet,
}

/// Only real Spotify tracks can be dropped into playlists or Liked Songs.
pub fn can_drag_track(t: &Track) -> bool {
    t.uri.starts_with("spotify:track:")
}

/// Whether a sidebar library item accepts dropped songs.
fn can_accept_song_drop(i: &LibraryItem) -> bool {
    matches!(i.kind, LibraryKind::LikedSongs | LibraryKind::Playlist)
}

/// Whether a sidebar library item can be dragged to reorder or place in a folder.
fn can_drag_library_item(i: &LibraryItem) -> bool {
    matches!(i.kind, LibraryKind::Playlist | LibraryKind::Folder)
}

/// Horizontal insertion line drawn while dragging a row or sidebar item to reorder it.
fn draw_drop_line(ui: &mut Ui, b: Rect, after: bool) {
    let y = if after { b.bottom() - 1.5 } else { b.top() + 0.5 };
    let line = rect(b.left() + 8., y, (b.width() - 16.).max(12.), 2.5);
    ui.painter().fill(line, 1.25, accent_color());
    ui.painter().fill(
        Rect::from_center_size(vec2(line.left(), line.center().y), Vec2::splat(7.)),
        Corner::Capsule,
        accent_color(),
    );
}

/// Map an original row into the full playback order, keeping repeated URIs distinct.
fn playback_index(order: Option<&[usize]>, source: usize) -> Option<usize> {
    match order {
        Some(order) => order.iter().position(|&i| i == source),
        None => Some(source),
    }
}

#[test]
fn filtered_row_starts_in_the_full_sorted_context() {
    let sorted = [3, 1, 0, 2];
    let filtered = [1, 2];
    assert_eq!(playback_index(Some(&sorted), filtered[1]), Some(3));
    assert_eq!(playback_index(None, filtered[0]), Some(1));
    assert_eq!(playback_index(Some(&sorted), 4), None);
}
/// Height of an entry in the column: with its cover, as a line of text, and as a cover in the rail.
const ITEM: f32 = 46.;
const LINE: f32 = 30.;
const RAIL_ITEM: f32 = 54.;
/// Widths that covers in the column come close to, with a name below them and without.
const COVER: f32 = 124.;
const SMALL_COVER: f32 = 80.;

/// A filtered and sorted library, kept until something it is made of changes.
pub struct Found {
    page: Arc<Page>,
    /// How many pages there were for a search. The folders it looks into are among them.
    pages: usize,
    kind: Option<usize>,
    owner: Option<PlaylistOwnerFilter>,
    sort: LibrarySort,
    q: String,
    items: Rc<Vec<LibraryItem>>,
}
/// How an entry is drawn: a line of text, a cover next to two lines, or just a cover this large.
#[derive(Clone, Copy)]
enum Shape {
    Line,
    Row,
    Cover(f32),
}
/// A track table.
pub struct Rows<'a> {
    pub name: &'a str,
    pub uri: &'a str,
    pub tracks: &'a [Track],
    /// Row order into `tracks`, when the listener sorted the list.
    pub order: Option<&'a [usize]>,
    /// Set for the listener's own playlist: its rows can be moved and removed from the menu.
    pub own: Option<&'a PlaylistPage>,
    pub limit: usize,
    /// Album pages leave covers out, they would all be the same.
    pub art: bool,
}
pub fn item_route(i: &LibraryItem) -> Option<Route> {
    match i.kind {
        LibraryKind::YourEpisodes => Some(Route::item(&format!("spotify:playlist:{YOUR_EPISODES_PLAYLIST_ID}"))),
        LibraryKind::Folder => Some(Route::Library(i.uri.clone())),
        _ => Route::link(&i.uri),
    }
}
/// "Album, Vera Lund": the kind first, then whatever is known.
pub fn item_line(i: &LibraryItem) -> String {
    use LibraryKind::*;
    let raw_kind = match i.kind {
        Playlist => "Playlist",
        Album => "Album",
        Artist => "Artist",
        Show | YourEpisodes | Episode => "Podcast",
        Audiobook => "Audiobook",
        Folder => "Folder",
        LikedSongs | Other => "",
    };
    let kind = tr(raw_kind);
    let count = i.count.filter(|_| i.kind == LikedSongs && i.subtitle.is_empty()).map(|n| {
        let count = n.to_string();
        if n == 1 {
            tf("{count} song", &[("count", &count)])
        } else {
            tf("{count} songs", &[("count", &count)])
        }
    });
    let more = count.as_deref().unwrap_or(&i.subtitle);
    // Spotify repeats the kind for artists, in English whichever language Mystify speaks.
    let more = if more == kind || more == raw_kind || !readable(more) { "" } else { i18n::label(more) };
    [kind, more].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(if css::spotify() { " • " } else { ", " })
}
/// Owners who never chose a name come as a generated id, which tells a reader nothing.
pub fn readable(name: &str) -> bool {
    let generated = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    !(name.len() >= 20 && name.bytes().all(generated) && name.bytes().any(|b| b.is_ascii_digit()))
}
fn item_icon(i: &LibraryItem) -> Icon {
    match i.kind {
        LibraryKind::LikedSongs => Icon::Heart,
        LibraryKind::Folder => Icon::Folder,
        LibraryKind::Artist => Icon::User,
        LibraryKind::Show | LibraryKind::YourEpisodes | LibraryKind::Episode => Icon::Mic,
        _ => Icon::Music,
    }
}
fn item_card(i: &LibraryItem) -> Card {
    let round = i.kind == LibraryKind::Artist;
    let uri = item_route(i).map_or_else(|| i.uri.clone(), |r| r.uri().to_owned());
    let title = item_title(&i.uri, &i.name).to_owned();
    Card { uri, kind: if round { EntityKind::Artist } else { EntityKind::Other }, title, subtitle: item_line(i), art: i.art.clone(), color: i.color, round, track: None }
}
/// Whether an entry belongs under `kind`, an index into [`KINDS`]. Folders hold playlists, so
/// they are under both.
fn fits(i: &LibraryItem, kind: usize) -> bool {
    use LibraryKind::*;
    match kind {
        0 => matches!(i.kind, Playlist | LikedSongs | Folder),
        1 => i.kind == Album,
        2 => i.kind == Artist,
        3 => matches!(i.kind, Show | YourEpisodes | Episode),
        4 => i.kind == Audiobook,
        _ => i.kind == Folder,
    }
}
/// The later of the days an entry was played and saved.
fn used(i: &LibraryItem) -> &str {
    if i.played_at > i.added_at { &i.played_at } else { &i.added_at }
}
/// Sorts by creator: what is yours, then everybody else by name, then what has no creator.
fn creator(i: &LibraryItem) -> (u8, String, String) {
    let by = match i.kind {
        LibraryKind::LikedSongs | LibraryKind::YourEpisodes => "You",
        LibraryKind::Artist => &i.name,
        LibraryKind::Folder => "",
        _ => Some(&*i.subtitle).filter(|s| readable(s)).unwrap_or_default(),
    };
    (if by == "You" { 0 } else if by.is_empty() { 2 } else { 1 }, by.to_lowercase(), i.name.to_lowercase())
}
/// Whether a library entry matches the playlist owner sub-filter (`By you` or `By Spotify`).
fn fits_owner(i: &LibraryItem, owner: PlaylistOwnerFilter) -> bool {
    match owner {
        PlaylistOwnerFilter::ByYou => {
            i.kind == LibraryKind::LikedSongs
                || (i.kind == LibraryKind::Playlist && i.subtitle.eq_ignore_ascii_case("You"))
        }
        PlaylistOwnerFilter::BySpotify => {
            i.kind == LibraryKind::Playlist && i.subtitle.eq_ignore_ascii_case("Spotify")
        }
    }
}
/// Entries of one kind that match `q`, sorted, pinned ones first.
fn filter<'a>(
    all: impl Iterator<Item = &'a LibraryItem>,
    kind: Option<usize>,
    owner: Option<PlaylistOwnerFilter>,
    q: &str,
    sort: LibrarySort,
) -> Vec<LibraryItem> {
    let q = q.trim().to_lowercase();
    let mut seen = HashSet::new();
    let owner = owner.filter(|_| kind == Some(0));
    let mut out: Vec<_> = all
        .filter(|i| {
            // Every artist has the subtitle "Artist", so it says nothing about a match.
            kind.is_none_or(|k| fits(i, k))
                && owner.is_none_or(|o| fits_owner(i, o))
                && (q.is_empty() || i.name.to_lowercase().contains(&q) || i.kind != LibraryKind::Artist && i.subtitle.to_lowercase().contains(&q))
        })
        .filter(|i| q.is_empty() || seen.insert(&i.uri))
        .cloned()
        .collect();
    // All of these are stable: what has no date keeps the order Spotify sent.
    match sort {
        LibrarySort::Recents => out.sort_by(|a, b| used(b).cmp(used(a))),
        LibrarySort::Added => out.sort_by(|a, b| b.added_at.cmp(&a.added_at)),
        LibrarySort::Name => out.sort_by_cached_key(|i| i.name.to_lowercase()),
        LibrarySort::Creator => out.sort_by_cached_key(creator),
        LibrarySort::Custom => {}
    }
    // Liked Songs and Your Episodes were never saved on a day, and would end up last for it.
    let undated = |i: &LibraryItem| {
        matches!(i.kind, LibraryKind::LikedSongs | LibraryKind::YourEpisodes)
            && match sort {
                LibrarySort::Recents => used(i).is_empty(),
                LibrarySort::Added => i.added_at.is_empty(),
                _ => false,
            }
    };
    out.sort_by_key(|i| (!i.pinned, !undated(i)));
    out
}

impl Desk {
    /// What the column and the library page show, or the `whole` library for the rail.
    pub fn found(&mut self, whole: bool) -> Option<Rc<Vec<LibraryItem>>> {
        // Folded, the field of the library is gone, and so is what it filtered.
        let q = if whole { "" } else { self.library_filter() }.to_owned();
        let kind = self.v.kind.filter(|_| !whole);
        let owner = self.v.playlist_owner.filter(|_| !whole && kind == Some(0));
        self.sorted(whole as usize, &Route::library(), kind, owner, q)
    }
    /// What the library is searched for. The field on top of the Spotify version leaves it alone.
    fn library_filter(&self) -> &str {
        if self.v.library_search && !self.v.rail {
            &self.v.library_query
        } else {
            ""
        }
    }
    fn sorted(
        &mut self,
        slot: usize,
        route: &Route,
        kind: Option<usize>,
        owner: Option<PlaylistOwnerFilter>,
        q: String,
    ) -> Option<Rc<Vec<LibraryItem>>> {
        let page = self.pages.get(route)?.clone();
        let sort = self.extra.library_sort;
        let search = !q.trim().is_empty();
        let pages = if search { self.pages.len() } else { 0 };
        if let Some(f) = self.v.found[slot].as_ref().filter(|f| {
            Arc::ptr_eq(&f.page, &page) && (f.pages, f.kind, f.owner, f.sort) == (pages, kind, owner, sort) && f.q == q
        }) {
            return Some(f.items.clone());
        }
        // A search looks into folders too. Those that are not loaded yet join in when they arrive.
        let (mut lists, mut n, mut seen) = (vec![page.clone()], 0, HashSet::new());
        while search && n < lists.len() {
            if let Page::Library(l) = &*lists[n].clone() {
                for i in l.items.iter().filter(|i| i.kind == LibraryKind::Folder && seen.insert(i.uri.clone())) {
                    let folder = Route::Library(i.uri.clone());
                    if self.errors.contains_key(&folder) && !self.loading.contains_key(&folder) {
                        self.errors.remove(&folder);
                        self.reload(folder.clone());
                    } else {
                        self.ensure(&folder);
                    }
                    lists.extend(self.pages.get(&folder).cloned())
                }
            }
            n += 1
        }
        let all = lists.iter().flat_map(|p| match &**p {
            Page::Library(l) => &l.items[..],
            _ => &[],
        });
        let items = Rc::new(filter(all, kind, owner, &q, sort));
        self.v.found[slot] = Some(Found { page, pages, kind, owner, sort, q, items: items.clone() });
        Some(items)
    }
    fn places(&self) -> [(Icon, &'static str, Route, bool); 3] {
        [
            (Icon::Home, "Home", Route::home(), matches!(self.route, Route::Home(_))),
            (Icon::Clock, "Recents", Route::Recents(0), matches!(self.route, Route::Recents(_))),
            (Icon::Folder, "Local files", Route::Files, self.route == Route::Files),
        ]
    }
    pub fn visit(&mut self, route: Route) {
        let index = sidebar_index(&route).unwrap_or_default();
        self.navigate_side(route, index)
    }
    pub fn fold_library(&mut self, fold: bool) {
        if self.v.library_narrow {
            self.v.library_open = !fold;
        }
        if fold {
            self.v.searching = false;
        }
        if self.extra.compact != fold {
            self.extra.compact = fold;
            self.save()
        }
    }
    /// Toggles auto-hide (hover-to-reveal) mode for the library sidebar.
    pub fn toggle_auto_hide_sidebar(&mut self) {
        self.extra.auto_hide_sidebar = !self.extra.auto_hide_sidebar;
        // Keep it open while the pointer is still over the button so it hides smoothly on leave.
        self.v.sidebar_hover_open = self.extra.auto_hide_sidebar;
        self.v.sidebar_leave_at = None;
        self.save();
    }
    /// The library column: search, places, and everything saved.
    pub fn shelf(&mut self, ui: &mut Ui) {
        let a = ui.available();
        let w = a.width() - 32.;
        self.history_buttons(ui, sub(a, 8., 12., 68., 36.));
        let dj = self.dj_access == Some(true);
        let mut rx = a.width() - 90.;
        self.dj_button(sub(a, rx, 13., 34., 34.));
        if dj {
            rx -= 34.;
        }
        if self.can_mini_player() {
            if icon(
                ui,
                "mini",
                sub(a, rx, 13., 34., 34.),
                Icon::ArrowsIn,
                tr("Mini player"),
                false,
            ) {
                self.v.mini_requested = true;
            }
            rx -= 34.;
        }
        if icon(
            ui,
            "extensions-tab",
            sub(a, rx, 13., 34., 34.),
            Icon::Layers,
            tr("Extensions"),
            matches!(self.route, Route::Extensions(_)),
        ) {
            self.visit(Route::extensions());
        }
        rx -= 34.;
        if rx >= 74. {
            if icon(
                ui,
                "friends-toggle",
                sub(a, rx, 13., 34., 34.),
                Icon::User,
                tr("Listening activity"),
                self.v.pane == Pane::Friends,
            ) {
                self.flip(Pane::Friends);
            }
            rx -= 34.;
        }
        if rx >= 74. {
            let tip = if self.extra.auto_hide_sidebar {
                tr("Pin sidebar")
            } else {
                tr("Auto-hide sidebar")
            };
            if icon(
                ui,
                "auto-hide-sidebar",
                sub(a, rx, 13., 34., 34.),
                Icon::Pin,
                tip,
                self.extra.auto_hide_sidebar,
            ) {
                self.toggle_auto_hide_sidebar();
            }
        }
        self.me(ui, sub(a, a.width() - 46., 15., 30., 30.));
        let b = sub(a, 16., 60., w, 48.);
        let cell = (w - 8.) / 3.;
        for (n, (i, label, route, on)) in self.places().into_iter().enumerate() {
            let c = sub(b, n as f32 * (cell + 4.), 0., cell, 48.);
            let (r, h) = hit(ui, label, c, tr(label));
            let t = ui.ctx.animate_bool(r.id.with("on"), on, Tuning::SNAP);
            let color = muted_color().lerp(WHITE, h.max(t));
            ui.painter().fill(c, 14., Color::white(0.13 * t + 0.07 * h * (1. - t)));
            ui.painter().icon(vec2(c.center().x, c.top() + 17.), 18., i, color);
            center(ui, sub(c, 0., 27., cell, 16.), tr(label), 12., Weight::Medium, color);
            if r.clicked() {
                self.visit(route)
            }
        }
        let b = sub(a, 16., 124., w, 28.);
        let library = tr("Library");
        let name = ui.ctx.measure(library, 17., Weight::Bold).x;
        text(ui, sub(b, 0., 0., name + 4., 28.), library, 17., Weight::Bold, WHITE);
        if icon(ui, "fold", sub(b, name + 4., 0., 28., 28.), Icon::Sidebar, tr("Show covers only"), false) {
            self.fold_library(true)
        }
        if icon(ui, "search", sub(b, w - 92., 0., 28., 28.), Icon::Search, tr("Search in Library"), self.v.library_search) {
            self.search_library(ui.ctx, !self.v.library_search)
        }
        self.sort_button(ui, sub(b, w - 60., 0., 28., 28.), tr("Sort and view"));
        if icon(ui, "create", sub(b, w - 28., 0., 28., 28.), Icon::Plus, tr("Create playlist or folder"), false) {
            self.popup(ui.ctx, Menu::Create)
        }
        let mut y = 160.;
        if self.v.library_search {
            self.library_field(ui, sub(a, 16., y, w, 36.));
            y += 46.
        }
        let kinds = self.kinds(ui, sub(a, 16., y, w, 28.));
        let bottom = self.update_banner(ui, a);
        self.items(
            ui,
            Rect {
                min: vec2(a.left(), a.top() + y + 8. + kinds),
                max: vec2(a.max.x, a.max.y - bottom),
            },
            false,
        )
    }
    /// Dismissible update button pinned to the bottom of the library sidebar.
    pub fn update_banner(&mut self, ui: &mut Ui, a: Rect) -> f32 {
        let Some(version) = self
            .updater
            .banner_version(&self.extra.dismissed_update)
            .map(str::to_owned)
        else {
            return 0.;
        };
        let card = sub(a, 14., a.height() - 52., (a.width() - 28.).max(80.), 40.);
        let close_rect = Rect::from_center_size(vec2(card.right() - 18., card.center().y), Vec2::splat(26.));
        let main_rect = Rect {
            min: card.min,
            max: vec2((close_rect.left() - 2.).max(card.left() + 40.), card.max.y),
        };
        let label = tf("Update to {version}", &[("version", &version)]);
        let (r, h) = hit(ui, "sidebar-update", main_rect, &label);
        let (cr, ch) = hit(ui, "sidebar-update-dismiss", close_rect, tr("Dismiss"));
        let mut p = ui.painter();
        p.fill(card, 12., accent_color().fade(0.14 + 0.08 * h));
        p.stroke(card, 12., 1., accent_color().fade(0.32 + 0.18 * h));
        p.icon(vec2(card.left() + 18., card.center().y), 16., Icon::Download, accent_color());
        if ch > 0.01 {
            p.fill(close_rect, 8., Color::white(0.12 * ch));
        }
        p.icon(close_rect.center(), 13., Icon::Close, muted_color().lerp(WHITE, ch));
        drop(p);
        text(
            ui,
            rect(card.left() + 34., card.top(), (main_rect.width() - 36.).max(20.), card.height()),
            &label,
            13.,
            Weight::Semibold,
            WHITE,
        );
        if cr.clicked() {
            self.extra.dismissed_update = version;
            self.save();
            ui.ctx.request_repaint();
        } else if r.clicked() {
            self.updater.open_offer(ui.ctx.time);
            ui.ctx.request_repaint();
        }
        58.
    }
    /// The search field of the library alone.
    pub fn library_field(&mut self, ui: &mut Ui, a: Rect) {
        let r = ui.in_rect("library-find", a, |ui| ui.add(TextEdit::new(&mut self.v.library_query).search().hint(tr("Name or creator")).width(a.width())));
        ui.ctx.access_label(r.id, tr("Library search"));
        if std::mem::take(&mut self.v.library_focus) {
            ui.ctx.set_focus(Some(r.id))
        }
        self.v.library_typing = r.focused;
        self.v.editing |= r.focused
    }
    /// Opens or closes the search of the library alone. It leaves the page next to it as it is.
    pub fn search_library(&mut self, ctx: &mut Context, on: bool) {
        self.v.library_search = on;
        self.v.library_focus = on;
        // It looks into folders, and gets another chance with those that did not load.
        self.errors.retain(|r, _| !matches!(r, Route::Library(u) if !u.is_empty()));
        self.v.library_query.clear();
        self.v.found = Default::default();
        if !on && std::mem::take(&mut self.v.library_typing) {
            ctx.set_focus(None)
        }
    }
    pub fn sort_id() -> Id {
        Id::new("library-sort")
    }
    pub fn sort_button(&mut self, ui: &mut Ui, a: Rect, label: &str) {
        self.v.library_sort = a;
        let on = ui.ctx.popup_open(Self::sort_id());
        if icon(ui, "sort", a, Icon::Sort, label, on) {
            ui.ctx.toggle_popup(Self::sort_id())
        }
    }
    /// Sort orders, and views of the column. It stays open, so they can be tried one after another.
    pub fn library_menu(&mut self, ctx: &mut Context) {
        let anchor = std::mem::take(&mut self.v.library_sort);
        if anchor.width() < 1. && ctx.popup_open(Self::sort_id()) {
            ctx.set_popup(Self::sort_id(), false)
        }
        // Next to the column, or it would cover what it sorts.
        let at = (!self.v.rail).then(|| vec2(self.v.library_edge.right(), anchor.top()));
        rust_glass::widgets::popup::popup_at(ctx, Self::sort_id(), anchor, at, 208., |ui| {
            let title = |ui: &mut Ui, s: &str| {
                let a = row(ui, 28.);
                text(ui, sub(a, 12., 2., a.width() - 24., 26.), s, 12.5, Weight::Semibold, MUTED)
            };
            let before = (self.extra.library_sort, self.extra.library_view);
            title(ui, tr("Sort by"));
            for (sort, label) in LibrarySort::ALL {
                if ui.add(MenuItem::new(tr(label)).checked(sort == before.0)).clicked() {
                    self.extra.library_sort = sort
                }
            }
            // The page of the library is always a grid.
            if !self.v.rail {
                title(ui, tr("View as"));
                for (view, label, i) in LibraryView::ALL {
                    if ui.add(MenuItem::new(tr(label)).icon(i).checked(view == before.1)).clicked() {
                        self.extra.library_view = view
                    }
                }
            }
            if before != (self.extra.library_sort, self.extra.library_view) {
                self.save()
            }
        })
    }
    /// Filters for the kinds the library has, in as many lines as they need. Returns their height.
    pub fn kinds(&mut self, ui: &mut Ui, a: Rect) -> f32 {
        let size = 12.5;
        let all = self.library();
        // When Playlists is active, expose "By you" and "By Spotify" sub-filters right beside it.
        if self.v.kind == Some(0) {
            let mut choices: Vec<(u8, &str, bool)> = vec![(0, tr(KINDS[0]), true)];
            let has_you = self.v.playlist_owner == Some(PlaylistOwnerFilter::ByYou)
                || all.iter().any(|i| fits_owner(i, PlaylistOwnerFilter::ByYou));
            let has_spotify = self.v.playlist_owner == Some(PlaylistOwnerFilter::BySpotify)
                || all.iter().any(|i| fits_owner(i, PlaylistOwnerFilter::BySpotify));
            if has_you {
                choices.push((1, tr("By you"), self.v.playlist_owner == Some(PlaylistOwnerFilter::ByYou)));
            }
            if has_spotify {
                choices.push((2, tr("By Spotify"), self.v.playlist_owner == Some(PlaylistOwnerFilter::BySpotify)));
            }
            let words: Vec<f32> = choices.iter().map(|(_, label, _)| ui.ctx.measure(label, size, Weight::Semibold).x).collect();
            let spare = (a.width() + 4. - words.iter().map(|w| w + 4.).sum::<f32>()) / words.len().max(1) as f32;
            let pad = if spare < 14. { 22. } else { spare.min(28.) };
            let widths: Vec<f32> = words.iter().map(|w| w + pad).collect();
            let at = flow(&widths, 4., a.width());
            for (n, (tag, label, on)) in choices.into_iter().enumerate() {
                if chip(ui, ("kind-sub", tag), sub(a, at[n].0, at[n].1 as f32 * 32., widths[n], 28.), label, size, on) {
                    match tag {
                        0 => {
                            self.v.kind = None;
                            self.v.playlist_owner = None;
                        }
                        1 => {
                            self.v.playlist_owner = (!on).then_some(PlaylistOwnerFilter::ByYou);
                        }
                        _ => {
                            self.v.playlist_owner = (!on).then_some(PlaylistOwnerFilter::BySpotify);
                        }
                    }
                }
            }
            return 28. + 32. * at.last().map_or(0, |p| p.1) as f32;
        }
        // The chosen one stays even when nothing is left of its kind, so it can be turned off.
        let shown: Vec<usize> = (0..KINDS.len()).filter(|k| self.v.kind == Some(*k) || all.iter().any(|i| fits(i, *k))).collect();
        let words: Vec<f32> = shown.iter().map(|k| ui.ctx.measure(tr(KINDS[*k]), size, Weight::Semibold).x).collect();
        let spare = (a.width() + 4. - words.iter().map(|w| w + 4.).sum::<f32>()) / words.len().max(1) as f32;
        let pad = if spare < 14. { 22. } else { spare.min(28.) };
        let widths: Vec<f32> = words.iter().map(|w| w + pad).collect();
        let at = flow(&widths, 4., a.width());
        for (n, i) in shown.into_iter().enumerate() {
            let on = self.v.kind == Some(i);
            if chip(ui, ("kind", i), sub(a, at[n].0, at[n].1 as f32 * 32., widths[n], 28.), tr(KINDS[i]), size, on) {
                self.v.kind = (!on).then_some(i);
                self.v.playlist_owner = None;
            }
        }
        28. + 32. * at.last().map_or(0, |p| p.1) as f32
    }
    pub fn items(&mut self, ui: &mut Ui, a: Rect, rail: bool) {
        let route = Route::library();
        let line = sub(a, 16., 4., a.width() - 32., 36.);
        let Some(items) = self.found(rail) else {
            if self.errors.contains_key(&route) {
                if !rail {
                    text(ui, line, tr("Couldn’t load your library"), 13., Weight::Regular, MUTED);
                }
                if icon(ui, "again", sub(a, a.width() * 0.5 - 18., 40., 36., 36.), Icon::Repeat, tr("Try again"), false) {
                    self.reload(route)
                }
            } else {
                ui.in_rect("wait", a.shrink2(vec2(16., 4.)), |ui| {
                    spinner(ui, sub(a, 16., 18., 22., 22.).center(), 1.)
                });
            }
            return;
        };
        if items.is_empty() {
            let q = self.library_filter().trim();
            let what = match self.v.kind {
                None => tr("Nothing").to_string(),
                Some(k) => {
                    let kind = tr(KINDS[k]);
                    let kind = if i18n::current() == Language::English { kind.to_lowercase() } else { kind.to_string() };
                    tf("No {kind}", &[("kind", &kind)])
                }
            };
            let s = if q.is_empty() {
                tf("{what} in your library yet", &[("what", &what)])
            } else {
                tf("{what} in your library for “{q}”", &[("what", &what), ("q", q)])
            };
            text(ui, line, &s, 13., Weight::Regular, MUTED);
            return;
        }
        let (sort, view) = (self.extra.library_sort, self.extra.library_view);
        let (item, rail_item) = if css::spotify() { (64., 64.) } else { (ITEM, RAIL_ITEM) };
        let (shape, h, cols) = match view {
            _ if rail => (Shape::Cover(rail_item - if css::spotify() { 16. } else { 8. }), rail_item, 1),
            LibraryView::CompactList => (Shape::Line, LINE, 1),
            LibraryView::CompactGrid => {
                let w = a.width() - 24.;
                let cols = (w / (SMALL_COVER + 8.)).round().max(2.) as usize;
                (Shape::Cover(w / cols as f32 - 8.), w / cols as f32, cols)
            }
            _ => (Shape::Row, item, 1),
        };
        self.v.shelf_row = self.v.shelf_row.min(items.len() - 1);
        let mut moved = None;
        ui.in_rect("list", a, |ui| {
            ui.spacing = 0.;
            let grid = !rail && view == LibraryView::Grid;
            let key = ui.make_id("filter");
            let now = if rail {
                Id::new(sort)
            } else {
                Id::new((self.v.kind, self.v.playlist_owner, &self.v.query, &self.v.library_query, sort, view))
            };
            if ui.ctx.try_get::<Id>(key) != Some(now) {
                ui.ctx.set(key, now);
                set_scroll_offset(ui, if grid { "covers" } else { "items" }, Vec2::ZERO);
                self.v.shelf_row = 0
            }
            if grid {
                // The filter stays, so several matches can be opened in a row.
                let q = self.v.query.clone();
                ScrollArea::new().id("covers").content_width(a.width() - 32.).fade(8., 24.).insets(6., 16.).show(ui, |ui| self.covers(ui, &items, COVER));
                self.v.query = q;
                return;
            }
            ScrollArea::new().id("items").fade(8., 24.).insets(0., 12.).show_rows(ui, h, items.len().div_ceil(cols), |ui, range| {
                for line in range {
                    let b = row(ui, h);
                    for n in line * cols..((line + 1) * cols).min(items.len()) {
                        let c = if cols > 1 { sub(b, 12. + (n % cols) as f32 * h, 0., h, h) } else { b.shrink2(vec2(8., 0.)) };
                        if let Some(step) = self.item(ui, c, &items[n], n, shape, cols) {
                            let next = n.saturating_add_signed(step).min(items.len() - 1);
                            self.v.shelf_row = next;
                            ui.ctx.set_focus(Some(ui.make_id(("item", &items[next].uri))));
                            moved = Some((next / cols) as f32 * h)
                        }
                    }
                }
            });
            if let Some(y) = moved {
                let at = scroll_offset(ui, "items").y;
                let lo = (y + h * 2. - a.height()).max(0.).min(y);
                scroll_to(ui, "items", vec2(0., at.clamp(lo, y)))
            }
        })
    }
    /// One library entry in `c`, with `cols` of them in a line. Returns a step when the arrow keys
    /// leave it.
    fn item(&mut self, ui: &mut Ui, c: Rect, i: &LibraryItem, n: usize, shape: Shape, cols: usize) -> Option<isize> {
        let id = ui.make_id(("item", &i.uri));
        let display = item_title(&i.uri, &i.name);
        self.v.right_targets.push((c, Menu::library_item(i)));
        let r = ui.interact(id, c, Sense::Click);
        if let Some(node) = ui.access(id, rust_glass::accessibility::Role::Button, c) {
            node.label(display);
        }
        if n == self.v.shelf_row {
            ui.ctx.focusable(id)
        }
        let h = ui.ctx.animate_bool(id.with("hover"), r.hovered, Tuning::SNAP);
        let route = item_route(i);
        if r.hovered {
            self.foresee(ui.ctx, route.clone())
        }
        let open = route.as_ref().is_some_and(|x| x.uri() == self.route.uri());
        let t = ui.ctx.animate_bool(id.with("on"), open, Tuning::SNAP);
        let plays = self.audio.is_context_active(route.as_ref().map_or(&i.uri, |r| r.uri()));
        let flat = css::spotify();
        let radius = if flat { 6. } else { 12. };
        if can_drag_library_item(i) && ui.ctx.input.down && ui.ctx.is_active(id) && ui.ctx.dragged_id().is_none()
            && ui.ctx.input.pointer.is_some_and(|p| (p - ui.ctx.input.press_origin).length() > 6.)
        {
            ui.ctx.start_drag(
                id,
                Box::new(DraggedLibraryItem {
                    uri: i.uri.clone(),
                    name: display.to_owned(),
                    kind: i.kind,
                    art: i.art.clone(),
                }),
                vec2(22., 22.),
                vec2(224., 42.),
            );
        }
        let dragging_songs = ui.ctx.dragged::<DraggedSongs>().is_some() && can_accept_song_drop(i);
        let dragged_lib = ui.ctx.dragged::<DraggedLibraryItem>();
        let can_drop_lib = dragged_lib
            .as_ref()
            .is_some_and(|d| d.uri != i.uri && can_drag_library_item(i));
        let drop_rect = c.intersect(ui.clip);
        let drop_valid = drop_rect.width() > 0. && drop_rect.height() > 0.;
        let drop_over_songs = dragging_songs && drop_valid && ui.ctx.drag_over::<DraggedSongs>(drop_rect);
        let drop_over_lib = can_drop_lib && drop_valid && ui.ctx.drag_over::<DraggedLibraryItem>(drop_rect);
        let into_folder = drop_over_lib
            && i.kind == LibraryKind::Folder
            && dragged_lib.as_ref().is_some_and(|d| d.kind == LibraryKind::Playlist)
            && ui.ctx.input.pointer.is_some_and(|p| {
                let band = c.height() * 0.25;
                p.y >= c.top() + band && p.y <= c.bottom() - band
            });
        if drop_over_songs || into_folder {
            ui.painter().fill(c, radius, accent_color().fade(0.26));
            ui.painter().stroke(c, radius, 1.5, accent_color().fade(0.85));
        } else if dragging_songs {
            ui.painter().fill(c, radius, accent_color().fade(0.08).lerp(Color::white(0.14), t));
        } else {
            ui.painter().fill(c, radius, Color::white(0.14 * t + 0.07 * h * (1. - t)));
        }
        if drop_over_lib && !into_folder {
            let after = ui.ctx.input.pointer.is_some_and(|p| p.y >= c.center().y);
            draw_drop_line(ui, c, after);
        }
        if dragging_songs {
            if let Some(dragged) = ui.ctx.take_drop::<DraggedSongs>(drop_rect) {
                self.drop_songs_on_library_item(ui.ctx, i, dragged.tracks);
            }
        }
        if can_drop_lib {
            if let Some(dragged) = ui.ctx.take_drop::<DraggedLibraryItem>(drop_rect) {
                let pos = if into_folder {
                    i.uri
                        .rsplit_once(":folder:")
                        .map(|(_, hash)| actions::RootlistPosition::BeforeUri(format!("spotify:end-group:{hash}")))
                } else {
                    let after = ui.ctx.input.pointer.is_some_and(|p| p.y >= c.center().y);
                    Some(if after {
                        actions::RootlistPosition::AfterUri(i.uri.clone())
                    } else {
                        actions::RootlistPosition::BeforeUri(i.uri.clone())
                    })
                };
                if let Some(pos) = pos {
                    if !into_folder && self.extra.library_sort != LibrarySort::Custom {
                        self.extra.library_sort = LibrarySort::Custom;
                        self.save();
                    }
                    self.change(ui.ctx, changes::Change::Place(dragged.uri, pos));
                }
            }
        }
        let color = if plays { accent_color() } else { WHITE };
        let line = item_line(i);
        match shape {
            Shape::Cover(z) => {
                let art = Rect::from_center_size(c.center(), Vec2::splat(z));
                self.item_art(ui, art, i);
                if plays {
                    let m = Rect::from_center_size(art.max - vec2(9., 9.), vec2(20., 20.));
                    ui.painter().fill(m, 6., ink_color().fade(0.9));
                    bars(ui, m.center(), 11., self.audio.is_playing())
                }
                if r.hovered && cols > 1 {
                    tooltip(ui.ctx, id, c, display)
                } else if r.hovered {
                    beside(ui, id, c, display)
                }
            }
            Shape::Row => {
                let (z, x, name, weight, small) = if flat { (48., 68., 16., Weight::Regular, 14.) } else { (36., 54., 14.5, Weight::Semibold, 12.5) };
                let mid = c.height() * 0.5;
                self.item_art(ui, sub(c, 8., mid - z * 0.5, z, z), i);
                let w = c.width() - x - if plays { 32. } else { 8. };
                // Without a second line the name sits in the middle.
                let y = if line.is_empty() && !i.pinned { mid - 11. } else { mid - 19. };
                text(ui, sub(c, x, y, w, 21.), display, name, weight, color);
                let pin = if i.pinned { 16. } else { 0. };
                if i.pinned {
                    ui.painter().icon(vec2(c.left() + x + 6., c.top() + mid + 10.), 13., Icon::Pin, accent_color())
                }
                text(ui, sub(c, x + pin, mid + 1., w - pin, 18.), &line, small, Weight::Regular, MUTED)
            }
            Shape::Line => {
                let w = c.width() - 16. - if plays || i.pinned { 24. } else { 0. };
                let name = ui.ctx.measure(display, 14., Weight::Semibold).x + 10.;
                text(ui, sub(c, 8., 0., w, c.height()), display, 14., Weight::Semibold, color);
                // Less than this holds no word.
                if w - name > 40. {
                    text(ui, sub(c, 8. + name, 0.5, w - name, c.height()), &line, 12.5, Weight::Regular, MUTED)
                }
                if i.pinned && !plays {
                    ui.painter().icon(vec2(c.right() - 16., c.center().y), 13., Icon::Pin, accent_color())
                }
            }
        }
        if plays && !matches!(shape, Shape::Cover(_)) {
            bars(ui, vec2(c.right() - 18., c.center().y), 14., self.audio.is_playing())
        }
        ui.focus_ring(id, c.shrink(3.), 10.);
        if r.hovered {
            ui.ctx.cursor = rust_glass::context::Cursor::Pointer
        }
        if r.clicked()
            && ui.ctx.dragged::<DraggedSongs>().is_none()
            && ui.ctx.dragged::<DraggedLibraryItem>().is_none()
        {
            self.v.shelf_row = n;
            match route {
                Some(route) => {
                    // The filter stays, so several matches can be opened in a row.
                    let q = self.v.query.clone();
                    self.navigate_side(route, 5 + n);
                    self.v.query = q
                }
                None => self.open(ui.ctx, &i.uri),
            }
        } else if r.secondary_clicked {
            self.popup(ui.ctx, Menu::library_item(i))
        }
        if !r.focused {
            return None;
        }
        let line = cols as isize;
        let keys = [(Key::Down, line), (Key::Up, -line), (Key::Right, 1), (Key::Left, -1)];
        let keys = &keys[..if cols > 1 { 4 } else { 2 }];
        keys.iter().find(|(k, _)| ui.ctx.input.take_key(*k)).map(|(_, step)| *step)
    }
    fn item_art(&mut self, ui: &mut Ui, a: Rect, i: &LibraryItem) {
        if i.kind == LibraryKind::Folder {
            folder_art(ui, a)
        } else {
            self.cover(ui, a, &i.art, i.kind == LibraryKind::Artist, item_icon(i))
        }
    }
    /// The library folded to covers. A press on its edge opens it again.
    pub fn rail(&mut self, ui: &mut Ui, history: bool) {
        let a = ui.available();
        let all = (Icon::Library, "Library", Route::library(), matches!(self.route, Route::Library(_)));
        let ext = (Icon::Layers, "Extensions", Route::extensions(), matches!(self.route, Route::Extensions(_)));
        let places = self.places().into_iter().chain([all, ext]);
        let mut y = 16.;
        self.me(ui, sub(a, a.width() * 0.5 - 15., y, 30., 30.));
        if icon(
            ui,
            "friends-toggle-rail",
            sub(a, a.width() * 0.5 - 17., y + 34., 34., 34.),
            Icon::User,
            tr("Listening activity"),
            self.v.pane == Pane::Friends,
        ) {
            self.flip(Pane::Friends);
        }
        y += 36.;
        if history {
            self.history_buttons(ui, sub(a, a.width() * 0.5 - 28., y + 34., 56., 30.));
            y += 70.;
        } else {
            y += 42.;
        }
        for (n, (i, label, route, on)) in places.enumerate() {
            let b = sub(a, a.width() * 0.5 - 22., y + n as f32 * 36., 44., 34.);
            let (r, h) = hit(ui, label, b, tr(label));
            let t = ui.ctx.animate_bool(r.id.with("on"), on, Tuning::SNAP);
            ui.painter().fill(b, 12., Color::white(0.14 * t + 0.07 * h * (1. - t)));
            ui.painter().icon(b.center(), 19., i, muted_color().lerp(WHITE, h.max(t)));
            if r.hovered {
                beside(ui, r.id, b, tr(label))
            }
            if r.clicked() {
                self.visit(route)
            }
        }
        y += 180.;
        let tip = if self.extra.auto_hide_sidebar {
            tr("Pin sidebar")
        } else {
            tr("Auto-hide sidebar")
        };
        if icon(
            ui,
            "auto-hide-sidebar",
            sub(a, a.width() * 0.5 - 17., y + 2., 34., 34.),
            Icon::Pin,
            tip,
            self.extra.auto_hide_sidebar,
        ) {
            self.toggle_auto_hide_sidebar();
        }
        y += 38.;
        self.dj_button(sub(a, a.width() * 0.5 - 17., y + 2., 34., 34.));
        if self.dj_access == Some(true) {
            y += 40.
        }
        self.items(ui, Rect { min: vec2(a.left(), a.top() + y + 8.), max: a.max }, true)
    }
    /// The library as covers, for people who search by eye. It follows the filters of the column.
    pub fn library_page(&mut self, ui: &mut Ui, route: &Route) {
        ui.spacing = 0.;
        let root = route.uri().is_empty();
        let name = self.library().iter().find(|i| i.uri == route.uri()).map_or_else(|| tr("Library").to_string(), |i| item_title(&i.uri, &i.name).to_string());
        page_title(ui, &name);
        ui.space(12.);
        if root && self.v.rail {
            let a = Rect::from_min_size(ui.next_pos(), vec2(ui.available_width(), 32.));
            let kinds = self.kinds(ui, sub(a, 0., 0., (a.width() - 80.).min(480.), 28.));
            row(ui, kinds);
            self.sort_button(ui, sub(a, a.width() - 68., -2., 32., 32.), tr("Sort"));
            if icon(ui, "create", sub(a, a.width() - 32., -2., 32., 32.), Icon::Plus, tr("Create playlist or folder"), false) {
                self.popup(ui.ctx, Menu::Create)
            }
            ui.space(16.);
        }
        let items = if root { self.found(false) } else { self.sorted(2, route, None, None, String::new()) }.unwrap_or_default();
        if items.is_empty() {
            let (title, hint) = if root {
                (tr("Nothing here"), tr("Choose another filter, or clear the search"))
            } else {
                (tr("This folder is empty"), tr("Move playlists here from their menu"))
            };
            state(ui, if root { Icon::Library } else { Icon::Folder }, title, hint, None);
            return;
        }
        self.covers(ui, &items, self.look.card)
    }
    /// Covers about `wish` wide with their names below, as many in a line as fit.
    fn covers(&mut self, ui: &mut Ui, items: &[LibraryItem], wish: f32) {
        let w = ui.available_width();
        let gap = self.look.space;
        let cols = ((w + gap) / (wish + gap)).round().max(2.) as usize;
        let z = (w + gap) / cols as f32 - gap;
        for (n, b) in cells(ui, items.len(), cols, vec2(gap, gap + 2.), z + 46.) {
            let i = &items[n];
            if i.kind != LibraryKind::Folder {
                self.tile(ui, ("tile", &i.uri), b, &item_card(i), Menu::library_item(i));
                continue;
            }
            let title = item_title(&i.uri, &i.name);
            let (r, h) = hit(ui, ("tile", &i.uri), b, title);
            self.v.right_targets.push((b, Menu::library_item(i)));
            folder_art(ui, sub(b, 0., 0., z, z));
            text(ui, sub(b, 1., z + 7., z - 2., 21.), title, 14.5, Weight::Semibold, WHITE.lerp(accent_color(), h));
            text(ui, sub(b, 1., z + 27., z - 2., 19.), &item_line(i), 13., Weight::Regular, MUTED);
            if r.clicked() {
                self.go(Route::Library(i.uri.clone()))
            } else if r.secondary_clicked {
                self.popup(ui.ctx, Menu::library_item(i))
            }
        }
    }
    pub fn current(&self, u: &str) -> bool {
        self.audio.now_playing.as_ref().is_some_and(|t| t.uri == u)
    }
    pub fn playing(&self, u: &str) -> bool {
        self.audio.is_playing() && (self.current(u) || self.audio.is_context_active(u))
    }
    /// Pressing this row pauses or resumes instead of starting over.
    fn is_here(&self, u: &str, t: &Track, _idx: usize) -> bool {
        self.current(&t.uri) && self.audio.context_uri == u
    }
    pub fn play_index(&mut self, name: &str, u: &str, ts: &[Track], idx: usize, now: f64) {
        if ts.get(idx).is_none_or(|t| !t.is_playable() || self.track_blocked(t)) {
            return;
        }
        if self.is_here(u, &ts[idx], idx) {
            if self.v.recent_start.as_ref().is_some_and(|(uri, at)| uri == &ts[idx].uri && now - *at < 0.45) {
                return;
            }
            self.toggle()
        } else {
            self.v.recent_start = Some((ts[idx].uri.clone(), now));
            self.start(name, u, ts, idx)
        }
    }
    pub fn selected_tracks_in(&self, list: &Rows) -> Vec<Track> {
        if self.v.selected_tracks.is_empty() {
            return Vec::new();
        }
        let len = list.order.map_or(list.tracks.len(), |o| o.len().min(list.tracks.len()));
        let mut out = Vec::new();
        for i in 0..len {
            let src = list.order.map_or(i, |o| o.get(i).copied().unwrap_or(i));
            if let Some(t) = list.tracks.get(src) {
                if self.v.selected_tracks.contains(&t.uri) {
                    out.push(t.clone());
                }
            }
        }
        out
    }

    fn clear_track_selection(&mut self) {
        self.v.selecting = false;
        self.v.selected_tracks.clear();
        self.v.selection_uri.clear();
        self.v.selection_anchor = None;
    }

    /// Starts carrying one or more tracks once a pointer press drags past the slop threshold.
    pub fn maybe_start_song_drag(
        &self,
        ctx: &mut Context,
        id: Id,
        tracks: impl FnOnce() -> Vec<Track>,
    ) {
        self.maybe_start_song_drag_with_reorder(ctx, id, None, tracks);
    }

    /// Like [`Self::maybe_start_song_drag`], optionally carrying source playlist `(uri, uid)`
    /// so dropping onto another row in the same custom-ordered playlist reorders it directly.
    fn maybe_start_song_drag_with_reorder(
        &self,
        ctx: &mut Context,
        id: Id,
        reorder: Option<(String, String)>,
        tracks: impl FnOnce() -> Vec<Track>,
    ) {
        if ctx.input.down
            && ctx.is_active(id)
            && ctx.dragged_id().is_none()
            && ctx.input.pointer.is_some_and(|p| (p - ctx.input.press_origin).length() > 6.)
        {
            let tracks: Vec<Track> = tracks().into_iter().filter(can_drag_track).collect();
            if !tracks.is_empty() {
                let reorder = (tracks.len() == 1).then_some(reorder).flatten();
                ctx.start_drag(
                    id,
                    Box::new(DraggedSongs { tracks, reorder }),
                    vec2(22., 22.),
                    vec2(236., 44.),
                );
            }
        }
    }

    /// Adds dragged song(s) to the sidebar playlist or Liked Songs entry they were dropped onto.
    pub fn drop_songs_on_library_item(
        &mut self,
        ctx: &mut Context,
        item: &LibraryItem,
        tracks: Vec<Track>,
    ) {
        let mut tracks: Vec<Track> = tracks.into_iter().filter(can_drag_track).collect();
        if tracks.is_empty() {
            return;
        }
        if item.kind == LibraryKind::LikedSongs {
            tracks.retain(|t| !self.saved(&t.uri));
            if tracks.is_empty() {
                ctx.toast(Some(Icon::Info), tr("Already in Liked Songs"));
            } else if tracks.len() == 1 {
                self.like(ctx, &tracks[0]);
            } else {
                self.change(ctx, changes::Change::LikeMany(tracks));
                self.clear_track_selection();
            }
            return;
        }
        if item.kind != LibraryKind::Playlist {
            return;
        }
        let route = Route::item(&item.uri);
        let existing: HashSet<String> = self
            .pages
            .get(&route)
            .and_then(|p| match p.as_ref() {
                Page::List(l) => Some(l.tracks.iter().map(|t| t.uri.clone()).collect()),
                _ => None,
            })
            .unwrap_or_default();
        if tracks.len() == 1 {
            let track = tracks.into_iter().next().unwrap();
            if existing.contains(&track.uri) {
                self.popup(
                    ctx,
                    Menu::PlaylistAdd(item.clone(), Box::new(track), menus::AddCheck::Duplicate),
                );
            } else {
                self.change(
                    ctx,
                    changes::Change::Add(item.uri.clone(), track, item.name.clone()),
                );
            }
            return;
        }
        if !existing.is_empty() {
            tracks.retain(|t| !existing.contains(&t.uri));
        }
        if tracks.is_empty() {
            ctx.toast(Some(Icon::Info), tr("Already in playlist"));
        } else {
            self.change(
                ctx,
                changes::Change::AddMany(item.uri.clone(), tracks, item.name.clone()),
            );
            self.clear_track_selection();
        }
    }

    /// Floating preview chip drawn under the pointer while dragging songs or library items.
    pub fn draw_song_drag_preview(&mut self, ctx: &mut Context) {
        if let (Some(dragged), Some(b)) = (ctx.dragged::<DraggedLibraryItem>(), ctx.drag_rect()) {
            let layer = ctx.layer(Id::new("library-drag-preview"), Order::Tooltip);
            let mut ui = Ui::new(ctx, layer, Id::new("library-drag-preview"), b);
            ui.clip = Rect::EVERYTHING;
            let bg = Color::rgba(0.11, 0.11, 0.14, 0.94);
            ui.painter().fill(b, 12., bg);
            ui.painter().stroke(b, 12., 1.2, accent_color().fade(0.75));
            let art = sub(b, 7., 6., 30., 30.);
            if dragged.kind == LibraryKind::Folder {
                folder_art(&mut ui, art);
            } else {
                self.cover(&mut ui, art, &dragged.art, false, Icon::Music);
            }
            let text_w = (b.width() - 56.).max(20.);
            text(&mut ui, sub(b, 44., 0., text_w, b.height()), &dragged.name, 13., Weight::Semibold, WHITE);
            return;
        }
        let (Some(dragged), Some(b)) = (ctx.dragged::<DraggedSongs>(), ctx.drag_rect()) else {
            return;
        };
        let Some(first) = dragged.tracks.first() else {
            return;
        };
        let count = dragged.tracks.len();
        let layer = ctx.layer(Id::new("song-drag-preview"), Order::Tooltip);
        let mut ui = Ui::new(ctx, layer, Id::new("song-drag-preview"), b);
        ui.clip = Rect::EVERYTHING;
        let bg = Color::rgba(0.11, 0.11, 0.14, 0.94);
        ui.painter().fill(b, 12., bg);
        ui.painter().stroke(b, 12., 1.2, accent_color().fade(0.75));
        self.cover(&mut ui, sub(b, 7., 7., 30., 30.), &first.art, false, Icon::Music);
        let title = if count > 1 {
            tf("{count} songs", &[("count", &count.to_string())])
        } else {
            item_title(&first.uri, &first.title).to_owned()
        };
        let subtitle = if count > 1 {
            item_title(&first.uri, &first.title).to_owned()
        } else {
            first.artist_names.clone()
        };
        let text_w = (b.width() - 72.).max(20.);
        if subtitle.is_empty() {
            text(&mut ui, sub(b, 44., 0., text_w, b.height()), &title, 13., Weight::Semibold, WHITE);
        } else {
            text(&mut ui, sub(b, 44., 5., text_w, 18.), &title, 13., Weight::Semibold, WHITE);
            text(&mut ui, sub(b, 44., 22., text_w, 16.), &subtitle, 11.5, Weight::Regular, MUTED);
        }
        ui.painter().icon(vec2(b.right() - 18., b.center().y), 16., Icon::Plus, accent_color());
    }

    fn click_track_row_selection(&mut self, ui: &mut Ui, list: &Rows, display_index: usize, shift: bool) {
        let key = canonical_uri(list.uri);
        if !self.v.selecting || self.v.selection_uri != key {
            self.v.selecting = true;
            self.v.selection_uri = key;
            self.v.selected_tracks.clear();
            self.v.selection_anchor = None;
        }
        let len = list.order.map_or(list.tracks.len(), |o| o.len().min(list.tracks.len()));
        let idx_at = |i: usize| list.order.map_or(i, |o| o.get(i).copied().unwrap_or(i));
        let at = |i: usize| list.tracks.get(idx_at(i));
        if shift {
            if let Some(anchor) = self.v.selection_anchor {
                let (a, b) = if anchor <= display_index {
                    (anchor, display_index)
                } else {
                    (display_index, anchor)
                };
                for i in a..=b.min(len.saturating_sub(1)) {
                    if let Some(t) = at(i) {
                        if offline::can_download(t) {
                            self.v.selected_tracks.insert(t.uri.clone());
                        }
                    }
                }
                self.v.selection_anchor = Some(display_index);
                ui.ctx.request_repaint();
                return;
            }
        }
        if let Some(t) = at(display_index) {
            if offline::can_download(t) {
                if !self.v.selected_tracks.remove(&t.uri) {
                    self.v.selected_tracks.insert(t.uri.clone());
                }
                self.v.selection_anchor = Some(display_index);
                ui.ctx.request_repaint();
            }
        }
    }

    fn track_selection_bar(&mut self, ui: &mut Ui, list: &Rows) {
        let a = row(ui, 44.);
        ui.painter().fill(a, 8., Color::white(0.06));
        let tracks = self.selected_tracks_in(list);
        let count = self.v.selected_tracks.len();
        let label = if count == 0 {
            tr("Select tracks").to_string()
        } else {
            tf("{count} selected", &[("count", &count.to_string())])
        };
        let room = (a.width() - 340.).max(110.);
        let l = clamp(ui, &label, 13.5, Weight::Semibold, room, 1);
        ui.painter().text(vec2(a.left() + 14., a.center().y - l.size.y * 0.5), &l, WHITE);
        let can = !tracks.is_empty();
        let mut x = a.right() - 8.;
        let cancel_w = 32.;
        let cancel = rect(x - cancel_w, a.top() + 6., cancel_w, 32.);
        let clear = icon(ui, "select-cancel", cancel, Icon::Close, tr("Cancel"), false);
        x -= cancel_w + 8.;
        let dl = tr("Download");
        let dl_w = (ui.ctx.measure(dl, 13.5, Weight::Semibold).x + 44.).max(94.);
        let dl_rect = rect(x - dl_w, a.top() + 6., dl_w, 32.);
        let old = ui.enabled;
        ui.enabled = old && can;
        let download = pill(ui, "select-download", dl_rect, dl, Some(Icon::Download), false);
        ui.enabled = old;
        x -= dl_w + 8.;
        let to_label = tr("Download to…");
        let to_w = (ui.ctx.measure(to_label, 13.5, Weight::Semibold).x + 44.).max(112.);
        let mut to_folder = false;
        if x - to_w > a.left() + 90. {
            let to_rect = rect(x - to_w, a.top() + 6., to_w, 32.);
            ui.enabled = old && can;
            to_folder = pill(ui, "select-download-to", to_rect, to_label, Some(Icon::Folder), false);
            ui.enabled = old;
        }
        if clear {
            self.clear_track_selection();
            ui.ctx.request_repaint();
        } else if can && download {
            let source = list.uri.to_string();
            self.clear_track_selection();
            self.start_export(ui.ctx, tracks, source, None);
        } else if can && to_folder {
            let source = list.uri.to_string();
            self.clear_track_selection();
            self.pick_download_folder(ui.ctx, Some(offline::ExportPick { tracks, source }));
        }
    }

    pub fn rows(&mut self, ui: &mut Ui, list: Rows) {
        let order = list.order;
        self.rows_with_order(ui, list, order);
    }

    pub fn rows_with_order(&mut self, ui: &mut Ui, list: Rows, playback: Option<&[usize]>) {
        let (w, h) = (ui.available_width(), self.look.row);
        let ts = list.tracks;
        let len = list.order.map_or(ts.len(), |o| o.len().min(ts.len()));
        let has_album = !list.uri.starts_with("spotify:album:")
            && ts.iter().take(30).any(|t| t.album.as_ref().is_some_and(|a| !a.name.is_empty()));
        let mix = self.mixes(list.uri);
        if mix {
            self.want_tempos(list.uri, ts.len(), ts.iter().map(|t| t.uri.as_str()))
        }
        let has_plays = !mix && ts.iter().take(30).any(|t| t.playcount.is_some());
        let flat = css::spotify();
        if self.v.selecting && canonical_uri(list.uri) == self.v.selection_uri {
            self.track_selection_bar(ui, &list);
        }
        let choosing = self.v.selecting && canonical_uri(list.uri) == self.v.selection_uri;
        let liked_page = list.uri == LIKED || list.uri == LIKED_SONGS_URI || self.route.uri() == LIKED;
        let has_added = liked_page || ts.iter().take(30).any(|t| !t.added_at.is_empty());
        let can_reorder = list.own.is_some()
            && self.playlist_sort_for(list.uri, liked_page).key == PlaylistSort::Custom
            && !(self.v.playlist_find_open && !self.v.playlist_find_query.trim().is_empty());
        let text_x = if list.art { 46. + h } else { 46. };
        let cols = compute_track_columns(
            w,
            text_x,
            mix,
            has_album,
            has_added,
            has_plays,
            self.extra.track_columns,
        );
        // Spotify leaves the popular songs of an artist without one.
        let names = if flat {
            !list.uri.starts_with("spotify:artist:")
        } else {
            cols.show_album || cols.show_plays || cols.show_added || cols.show_time || cols.tempo_w > 0.
        };
        if names {
            let a = row(ui, if flat { 34. } else { 26. });
            let size = if flat { 12.5 } else { 12. };
            let a = sub(a, 0., 0., w, if flat { 32. } else { 26. });
            if flat {
                center(ui, sub(a, 0., 0., 42., 26.), "#", size, Weight::Regular, MUTED);
                ui.painter().fill(sub(a, 0., 31., w, 1.), 0., Color::white(0.1))
            }
            text(ui, sub(a, if flat { 46. } else { text_x }, 0., cols.title_w.min(120.), 26.), tr("Title"), size, Weight::Medium, MUTED);
            if cols.tempo_w > 0. {
                text(ui, sub(a, cols.tempo_x, 0., 60., 26.), tr("BPM"), size, Weight::Medium, MUTED);
                text(ui, sub(a, cols.tempo_x + 76., 0., 70., 26.), tr("Key"), size, Weight::Medium, MUTED)
            }
            if cols.show_album {
                text(ui, sub(a, cols.album_x, 0., cols.album_w.min(120.), 26.), tr("Album"), size, Weight::Medium, MUTED);
            }
            if cols.show_added {
                text(ui, sub(a, cols.date_x, 0., TrackColumnLayout::DATE_W, 26.), tr("Date added"), size, Weight::Medium, MUTED);
            }
            if cols.show_plays {
                right(ui, sub(a, cols.plays_x, 0., TrackColumnLayout::PLAYS_W, 26.), tr("Plays"), size, Weight::Medium, MUTED);
            }
            if cols.show_time {
                if flat {
                    ui.painter().icon(vec2(a.left() + cols.time_x + 42., a.top() + 13.), 17., Icon::Clock, muted_color())
                } else {
                    right(ui, sub(a, cols.time_x, 0., 50., 26.), tr("Time"), size, Weight::Medium, MUTED)
                }
            }
        }
        let n = list.limit.min(len);
        // Between two songs there is their transition.
        let step = h + if mix { mixer::GAP } else { 0. };
        let area = row(ui, step * n as f32);
        self.locate_song(ui, ts, list.order, n, area.top(), step);
        // Only rows in view are laid out, so three thousand cost the same as twenty.
        let first = ((ui.clip.top() - area.top()) / step).floor().max(0.) as usize;
        let last = (((ui.clip.bottom() - area.top()) / step).ceil().max(0.) as usize).min(n);
        for i in first..last {
            let src = list.order.map_or(i, |o| o.get(i).copied().unwrap_or(i));
            let Some(t) = ts.get(src) else { continue };
            let b = sub(area, 0., step * i as f32, w, if flat { h } else { h - 2. });
            let mid = |x: f32, w: f32| sub(b, x, 0., w, b.height());
            let id = ui.make_id(("row", list.limit, i, &t.uri));
            let source = list.own.and_then(|l| l.uids.get(src).filter(|x| !x.is_empty()).map(|x| (list.uri.to_owned(), x.clone())));
            self.v.right_targets.push((b, Menu::track(t.clone(), source.clone())));
            let name = if t.title.is_empty() {
                tr("Untitled")
            } else {
                item_title(&t.uri, &t.title)
            };
            let (r, _) = hit(ui, id, b, name);
            let available = t.is_playable();
            if can_drag_track(t) && !choosing {
                let reorder = can_reorder.then(|| source.clone()).flatten();
                self.maybe_start_song_drag_with_reorder(ui.ctx, r.id, reorder, || {
                    if !self.v.selected_tracks.is_empty() && self.v.selected_tracks.contains(&t.uri) {
                        self.selected_tracks_in(&list)
                    } else {
                        vec![t.clone()]
                    }
                });
            }
            if can_reorder {
                if let Some((ref target_uri, ref target_uid)) = source {
                    let reorder_match = ui.ctx.dragged::<DraggedSongs>().and_then(|d| d.reorder.clone());
                    if let Some((drag_uri, drag_uid)) = reorder_match {
                        if drag_uri == *target_uri && drag_uid != *target_uid {
                            let drop_rect = b.intersect(ui.clip);
                            if drop_rect.width() > 0. && drop_rect.height() > 0. {
                                if ui.ctx.drag_over::<DraggedSongs>(drop_rect) {
                                    let after = ui.ctx.input.pointer.is_some_and(|p| p.y >= b.center().y);
                                    draw_drop_line(ui, b, after);
                                }
                                if ui.ctx.take_drop::<DraggedSongs>(drop_rect).is_some() {
                                    let after = ui.ctx.input.pointer.is_some_and(|p| p.y >= b.center().y);
                                    let pos = if after {
                                        actions::PlaylistPosition::AfterUid(target_uid.clone())
                                    } else {
                                        actions::PlaylistPosition::BeforeUid(target_uid.clone())
                                    };
                                    self.change(ui.ctx, changes::Change::Move(drag_uri, drag_uid, pos));
                                }
                            }
                        }
                    }
                }
            }
            let menu_open = matches!(&self.v.menu, Some(Menu::Song(song, _)) if song.uri == t.uri);
            let inside = r.hovered || self.over(ui, b) || menu_open;
            let hover = ui.ctx.animate_bool(id.with("inside"), inside, Tuning::SNAP);
            let play_hover = if available { hover } else { 0. };
            let on = available && self.current(&t.uri);
            let pickable = offline::can_download(t);
            let picked = choosing && pickable && self.v.selected_tracks.contains(&t.uri);
            if flat {
                let base = Color::white(0.1 * play_hover);
                ui.painter().fill(b, 4., base.lerp(accent_color().fade(0.2), if picked { 1. } else { 0. }));
            } else {
                let base = Color::white(0.075 * play_hover).lerp(accent_color().fade(0.13), if on { 1. } else { 0. });
                ui.painter().fill(b, h * 0.24, base.lerp(accent_color().fade(0.16), if picked { 1. } else { 0. }));
            }
            self.highlight_song(ui, t, i, b);
            let row_opacity = ui.opacity;
            if !available {
                ui.opacity *= 0.42;
            }
            let index = mid(0., 42.);
            if choosing && pickable {
                let c = index.center();
                if picked {
                    ui.painter().icon(c, 19., Icon::CheckCircle, accent_color());
                } else {
                    let ring = Rect::from_center_size(c, Vec2::splat(18.));
                    ui.painter().stroke(ring, Corner::Capsule, 1.6, WHITE.fade(0.4 + 0.35 * hover));
                }
            } else if play_hover > 0.01 {
                let glyph = if self.audio.is_playing() && self.is_here(list.uri, t, i) { Icon::Pause } else { Icon::Play };
                ui.painter().icon(index.center(), 15., glyph, WHITE.fade(play_hover));
            }
            if on && play_hover < 0.99 && !(choosing && pickable) {
                let old = ui.opacity;
                ui.opacity *= 1. - play_hover;
                bars(ui, index.center(), 15., self.audio.is_playing());
                ui.opacity = old;
            } else if play_hover < 0.99 && !(choosing && pickable) {
                center(ui, index, &(i + 1).to_string(), if flat { 14.5 } else { 13. }, Weight::Regular, muted_color().fade(1. - play_hover));
            }
            if list.art {
                let z = if flat { 40. } else { h - 10. };
                self.cover(ui, sub(b, if flat { 46. } else { 42. }, (b.height() - z) * 0.5, z, z), &t.art, false, Icon::Music);
            }
            let artists = !t.artist_names.is_empty();
            let y = b.height() * 0.5;
            let title = sub(b, text_x, if artists { y - 20. } else { y - 11. }, cols.title_w, 22.);
            let (size, weight) = if flat { (14.5, Weight::Regular) } else { (14.5, Weight::Semibold) };
            let title_color = if !available { MUTED } else if on { accent_color() } else { WHITE };
            text(ui, title, name, size, weight, title_color);
            let mut on_artist = false;
            if artists {
                let artists_x = if t.explicit {
                    text_x + explicit_badge(ui, sub(b, text_x, y, 14., 18.))
                } else {
                    text_x
                };
                let artists_w = (cols.title_w - (artists_x - text_x)).max(10.);
                on_artist = self.artist_line(ui, id.with("by"), sub(b, artists_x, y, artists_w, 18.), t, 12.2);
            }
            if let Some(tempo) = self.tempo(&t.uri).filter(|_| cols.tempo_w > 0.).cloned() {
                text(ui, mid(cols.tempo_x, 60.), &format!("{:.0}", tempo.bpm), 12.5, Weight::Regular, MUTED);
                mixer::key_chip(ui, mid(cols.tempo_x + 76., 60.), &tempo)
            }
            // The player passes over what it cannot play.
            let later = (i + 1..n).filter(|_| mix && t.is_playable()).filter_map(|n| ts.get(list.order.map_or(n, |o| o[n])));
            if let Some(next) = later.into_iter().find(|t| t.is_playable() && !self.track_blocked(t)) {
                self.transition_chip(ui, id.with("transition"), sub(area, if flat { 46. } else { 42. }, step * i as f32 + h, w - 46., mixer::GAP), list.uri, [t, next])
            }
            if let Some(al) = t.album.as_ref().filter(|_| cols.show_album) {
                let a = mid(cols.album_x, cols.album_w);
                if link_text_ex(ui, id.with("album"), a, &al.name, 12.2, Weight::Regular, MUTED).0 && !al.uri.is_empty() {
                    self.open(ui.ctx, &al.uri)
                }
            }
            if cols.show_added {
                let when = format_added_at(&t.added_at);
                if !when.is_empty() {
                    text(ui, mid(cols.date_x, TrackColumnLayout::DATE_W), &when, 12.2, Weight::Regular, MUTED);
                }
            }
            if let Some(n) = t.playcount.filter(|_| cols.show_plays) {
                right(ui, mid(cols.plays_x, TrackColumnLayout::PLAYS_W), &format_count(n), 12.2, Weight::Regular, MUTED);
            }
            if cols.show_time {
                let time = if t.duration_ms == 0 {
                    "–".into()
                } else if flat && mix {
                    format_ms(t.duration_ms.saturating_add(500))
                } else {
                    format_ms(t.duration_ms)
                };
                right(ui, mid(cols.time_x, 50.), &time, 12.2, Weight::Regular, MUTED);
            }
            ui.opacity = row_opacity;
            // Keep Unlike and options visible on hover so users can clean up unavailable tracks.
            self.heart(ui, id.with("like"), sub(b, cols.heart_x, y - 17., 34., 34.), t, hover);
            let old = ui.opacity;
            ui.opacity *= hover;
            let dots = icon(ui, id.with("dots"), sub(b, w - 38., y - 17., 34., 34.), Icon::Ellipsis, tr("Song options"), false);
            ui.opacity = old;
            if !available && r.hovered {
                tooltip(ui.ctx, id.with("unavailable"), title, tr("Song unavailable"));
            }
            if dots || r.secondary_clicked && !on_artist {
                self.popup(ui.ctx, Menu::track(t.clone(), source))
            } else if r.clicked() && ui.ctx.dragged::<DraggedSongs>().is_none() {
                let mods = ui.ctx.input.modifiers;
                if choosing {
                    if pickable {
                        self.click_track_row_selection(ui, &list, i, mods.shift);
                    }
                } else if (mods.command || mods.ctrl || mods.shift) && pickable {
                    self.click_track_row_selection(ui, &list, i, mods.shift);
                    ui.ctx.request_repaint();
                } else if !available {
                    ui.ctx.toast(Some(Icon::Info), tr("This song is not available."));
                } else if self.track_blocked(t) {
                    ui.ctx.toast(Some(Icon::Warning), tr("This artist is blocked."))
                } else {
                    if let Route::Search(q) = &self.route {
                        let q = q.clone();
                        self.extra.remember(&q);
                        self.remember_history(recent_item_from_track(t));
                        if self.current(&t.uri) {
                            if self.v.recent_start.as_ref().is_some_and(|(uri, at)| uri == &t.uri && ui.ctx.time - *at < 0.45) {
                                continue;
                            }
                            self.toggle();
                        } else {
                            self.v.recent_start = Some((t.uri.clone(), ui.ctx.time));
                            self.single(t);
                        }
                        continue;
                    }
                    let ordered: Vec<Track>;
                    let Some(start) = playback_index(playback, src) else { continue };
                    let play_ts: &[Track] = if let Some(o) = playback {
                        ordered = o.iter().filter_map(|&j| ts.get(j).cloned()).collect();
                        &ordered
                    } else {
                        ts
                    };
                    self.play_index(list.name, list.uri, play_ts, start, ui.ctx.time)
                }
            }
        }
    }
    pub fn files(&mut self, ui: &mut Ui, ts: &[Track]) {
        ui.spacing = 0.;
        page_title(ui, tr("Local files"));
        let folders = self.prefs.local_folders.clone();
        if folders.is_empty() && ts.is_empty() {
            if state(ui, Icon::Folder, tr("No music folders yet"), tr("Add one or drop it here: MP3, M4A, AAC, FLAC, Ogg, WAV"), Some((tr("Add folder"), Icon::Plus))) {
                self.jobs.pick_folder()
            }
            return;
        }
        ui.space(12.);
        for (i, path) in folders.iter().enumerate() {
            let a = row(ui, 36.);
            let (_, h) = hit(ui, ("folder", i), a, path);
            ui.painter().fill(a, 10., Color::white(0.05 * h));
            ui.painter().icon(vec2(a.left() + 14., a.center().y), 17., Icon::Folder, muted_color());
            text(ui, sub(a, 34., 0., a.width() - 76., 36.), path, 14., Weight::Regular, muted_color().lerp(WHITE, h));
            if !self.v.scanning && icon(ui, ("remove", i), sub(a, a.width() - 34., 1., 34., 34.), Icon::Close, tr("Remove folder"), false) {
                self.forget_folder(path)
            }
        }
        let files = self.prefs.local_files.len();
        if files > 0 {
            let a = row(ui, 36.);
            let label = tf("Separate files: {count}", &[("count", &files.to_string())]);
            ui.painter().icon(vec2(a.left() + 14., a.center().y), 17., Icon::Music, muted_color());
            text(ui, sub(a, 34., 0., a.width() - 76., 36.), &label, 14., Weight::Regular, muted_color());
            if !self.v.scanning && icon(ui, "remove-files", sub(a, a.width() - 34., 1., 34., 34.), Icon::Close, tr("Remove these files from the list"), false) {
                self.forget_files()
            }
        }
        ui.space(8.);
        let a = row(ui, 36.);
        let add = button_width(ui, tr("Add folder"), 14., 51., 126.);
        let label = if self.v.scanning { tr("Scanning…") } else { tr("Rescan") };
        let rescan = button_width(ui, label, 14., 51., 118.);
        // The filter needs its 120 points more than this button its words.
        let words = a.width() >= add + rescan + 144.;
        let rescan = if words { rescan } else { 36. };
        if pill(ui, "add", sub(a, 0., 0., add, 36.), tr("Add folder"), Some(Icon::Plus), false) {
            self.jobs.pick_folder()
        }
        let b = sub(a, add + 8., 0., rescan, 36.);
        if if words { pill(ui, "rescan", b, label, Some(Icon::Repeat), false) } else { icon(ui, "rescan", b, Icon::Repeat, label, false) } {
            self.scan()
        }
        let w = (a.width() - add - rescan - 24.).clamp(120., 320.);
        self.v.editing |= ui.in_rect("local-filter", sub(a, a.width() - w, 0., w, 36.), |ui| ui.add(TextEdit::new(&mut self.v.local_filter).search().hint(tr("Filter")).width(w)).focused);
        ui.space(12.);
        let q = self.v.local_filter.trim().to_lowercase();
        let filter = (!q.is_empty()).then(|| ts.iter().enumerate()
            .filter(|(_, t)| pages::track_matches_filter(t, &q))
            .map(|(i, _)| i).collect::<Vec<_>>());
        if filter.as_ref().map_or(ts.is_empty(), Vec::is_empty) {
            let (title, hint) = if q.is_empty() {
                (tr("No songs in these folders"), tr("Add another one, or rescan after copying music here"))
            } else {
                (tr("No songs match the filter"), tr("Try part of a title or an artist"))
            };
            state(ui, Icon::Music, title, hint, None);
        } else {
            self.rows_with_order(ui, Rows { name: tr("Local files"), uri: LOCAL, tracks: ts, order: filter.as_deref(), own: None, limit: usize::MAX, art: ui.available_width() >= pages::TIGHT }, None)
        }
    }
    fn forget_folder(&mut self, path: &str) {
        self.prefs.local_folders.retain(|p| p != path);
        self.forget(vec![path.into()])
    }
    fn forget_files(&mut self) {
        let files = std::mem::take(&mut self.prefs.local_files);
        self.forget(files.into_iter().map(PathBuf::from).collect())
    }
    /// Takes what is in `gone` from the list, except for what another entry still covers.
    fn forget(&mut self, gone: Vec<PathBuf>) {
        self.save();
        let jobs = self.jobs.clone();
        self.v.scanning = true;
        let keep: Vec<_> = self.prefs.local_folders.iter().chain(&self.prefs.local_files).map(PathBuf::from).collect();
        tokio::task::spawn_blocking(move || {
            let mut files = local_files::load_registry();
            files.retain(|f| !gone.iter().any(|g| f.path.starts_with(g)) || keep.iter().any(|k| f.path.starts_with(k)));
            jobs.send(Event::Scanned(local_files::save_registry(&files).is_ok()))
        });
    }
    pub fn setting(&self, ui: &mut Ui, label: &str) -> Rect {
        // Three choices next to each other need the lower limit. The label wraps then.
        let size = (ui.available_width() * 0.47).clamp(190., 266.);
        self.setting_with(ui, label, size)
    }
    /// A line with a control of width `size` at its end. A label without enough room wraps.
    pub fn setting_with(&self, ui: &mut Ui, label: &str, size: f32) -> Rect {
        let w = ui.available_width();
        let l = ui.layout_text(label, &TextStyle::new(15.).weight(Weight::Medium).wrap(w - size - 35.));
        let a = row(ui, (l.size.y + 24.).max(48.).round());
        let mut p = ui.painter();
        let theme = css::active();
        let bg = theme.surface_bg.unwrap_or_else(|| Color::white(0.052));
        let border = theme.surface_border.unwrap_or_else(|| Color::white(0.07));
        let fg = theme.text.unwrap_or(WHITE);
        let radius = theme.card_radius.unwrap_or(12.);
        p.fill(a, radius, bg.fade(theme.surface_opacity.unwrap_or(1.0)));
        p.stroke(a, radius, 1., border);
        p.text(vec2(a.left() + 15., (a.center().y - l.size.y * 0.5).round()), &l, fg);
        self.v.settings_find.mark(ui, a, label);
        sub(a, w - size - 14., (a.height() * 0.5 - 17.).round(), size, 34.)
    }
    pub fn setting_switch(&self, ui: &mut Ui, label: &str, value: bool) -> bool {
        self.keyed_switch(ui, label, label, value)
    }
    /// For labels that are not unique.
    pub fn keyed_switch(&self, ui: &mut Ui, key: &str, label: &str, mut value: bool) -> bool {
        let a = self.setting_with(ui, label, 52.);
        let r = ui.in_rect(key, sub(a, 0., 3., 52., 32.), |ui| ui.add(Toggle::new(&mut value).scale(0.86).tint(accent_color())));
        ui.ctx.access_label(r.id, label);
        r.changed()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn library_lines_say_each_thing_once_and_hide_generated_names() {
        let line = |kind, subtitle: &str| item_line(&LibraryItem { kind, subtitle: subtitle.into(), ..Default::default() });
        assert_eq!(line(LibraryKind::Artist, "Artist"), "Artist");
        assert_eq!(line(LibraryKind::Playlist, "31abcdefghijklmnopqrstuvw0xy"), "Playlist");
        assert_eq!(line(LibraryKind::Playlist, "Loop Collective"), "Playlist, Loop Collective");
        assert_eq!(line(LibraryKind::Album, "Vera Lund"), "Album, Vera Lund");
        let counted = |kind| item_line(&LibraryItem { kind, count: Some(4), ..Default::default() });
        assert_eq!(counted(LibraryKind::LikedSongs), "4 songs");
        assert_eq!(counted(LibraryKind::Folder), "Folder");
    }
    #[test]
    fn filters_by_kind_and_text_and_keeps_pins_on_top() {
        let item = |name: &str, kind, pinned| LibraryItem { name: name.into(), uri: name.into(), kind, pinned, ..Default::default() };
        let all = [item("Ochre", LibraryKind::Album, false), item("Road", LibraryKind::Playlist, false), item("Дорога", LibraryKind::Playlist, true)];
        let names = |kind, q| filter(all.iter(), kind, None, q, LibrarySort::Recents).into_iter().map(|i| i.name).collect::<Vec<_>>();
        assert_eq!(names(None, ""), ["Дорога", "Ochre", "Road"], "without dates the order stays as it came");
        assert_eq!(names(Some(0), ""), ["Дорога", "Road"]);
        assert_eq!(names(None, " дОРо "), ["Дорога"]);
        assert!(names(Some(2), "").is_empty());
        let vera = LibraryItem { subtitle: "Artist".into(), ..item("Vera", LibraryKind::Artist, false) };
        assert!(filter([vera].iter(), None, None, "artist", LibrarySort::Name).is_empty(), "every artist is an Artist");
        let twice = [item("Road", LibraryKind::Playlist, false), item("Road", LibraryKind::Playlist, false)];
        assert_eq!(filter(twice.iter(), None, None, "road", LibrarySort::Name).len(), 1, "a list and its folder both have it");
    }
    #[test]
    fn sorts_the_library_five_ways_and_filters_playlist_owners() {
        let item = |name: &str, kind, by: &str, added: &str, played: &str| LibraryItem { name: name.into(), kind, subtitle: by.into(), added_at: added.into(), played_at: played.into(), ..Default::default() };
        let all = [
            item("Mix", LibraryKind::Playlist, "You", "2026-01-05T00:00:00Z", ""),
            item("Trips", LibraryKind::Folder, "", "", ""),
            item("ember", LibraryKind::Album, "Vera Lund", "2026-01-01T00:00:00Z", "2026-02-01T00:00:00Z"),
            item("Night Ferry", LibraryKind::Artist, "Artist", "2026-01-09T00:00:00Z", ""),
            item("Liked Songs", LibraryKind::LikedSongs, "", "", ""),
            item("Discover Weekly", LibraryKind::Playlist, "Spotify", "2026-01-02T00:00:00Z", ""),
            item("Coast", LibraryKind::Playlist, "31abcdefghijklmnopqrstuvw0xy", "2026-01-03T00:00:00Z", "2025-12-01T00:00:00Z"),
        ];
        let names = |sort| filter(all.iter(), None, None, "", sort).into_iter().map(|i| i.name).collect::<Vec<_>>();
        assert_eq!(names(LibrarySort::Recents), ["Liked Songs", "ember", "Night Ferry", "Mix", "Coast", "Discover Weekly", "Trips"]);
        assert_eq!(names(LibrarySort::Added), ["Liked Songs", "Night Ferry", "Mix", "Coast", "Discover Weekly", "ember", "Trips"]);
        assert_eq!(names(LibrarySort::Name), ["Coast", "Discover Weekly", "ember", "Liked Songs", "Mix", "Night Ferry", "Trips"]);
        assert_eq!(names(LibrarySort::Creator), ["Liked Songs", "Mix", "Night Ferry", "Discover Weekly", "ember", "Coast", "Trips"], "a generated name is no creator");
        assert_eq!(names(LibrarySort::Custom), ["Mix", "Trips", "ember", "Night Ferry", "Liked Songs", "Discover Weekly", "Coast"], "custom preserves rootlist order");
        let by_you: Vec<_> = filter(all.iter(), Some(0), Some(PlaylistOwnerFilter::ByYou), "", LibrarySort::Custom)
            .into_iter().map(|i| i.name).collect();
        assert_eq!(by_you, ["Mix", "Liked Songs"]);
        let by_spotify: Vec<_> = filter(all.iter(), Some(0), Some(PlaylistOwnerFilter::BySpotify), "", LibrarySort::Custom)
            .into_iter().map(|i| i.name).collect();
        assert_eq!(by_spotify, ["Discover Weekly"]);
    }
    #[test]
    fn track_columns_protect_title_and_never_overlap() {
        let all = TrackColumns::default();
        let text_x = 98.;
        // Ultra-narrow: drops optional columns including time to keep title readable.
        let narrow = compute_track_columns(360., text_x, false, true, true, true, all);
        assert!(!narrow.show_album && !narrow.show_added && !narrow.show_plays && !narrow.show_time);
        assert!(narrow.title_w >= 170.);
        // Medium narrow: keeps time, hides album/date/plays so title stays >= MIN_TITLE.
        let small = compute_track_columns(560., text_x, false, true, true, true, all);
        assert!(small.show_time && !small.show_album && !small.show_added && !small.show_plays);
        assert!(small.title_w >= TrackColumnLayout::MIN_TITLE);
        // Medium: adds album first, before date added and plays.
        let med = compute_track_columns(720., text_x, false, true, true, true, all);
        assert!(med.show_album && med.show_time);
        assert!(!med.show_added && !med.show_plays);
        assert!(med.title_w >= TrackColumnLayout::MIN_TITLE);
        assert!(med.album_x + med.album_w <= med.plays_x);
        // Wide: shows all columns with zero overlap between title, album, plays, date, heart, time.
        let wide = compute_track_columns(1200., text_x, false, true, true, true, all);
        assert!(wide.show_album && wide.show_added && wide.show_plays && wide.show_time);
        assert!(text_x + wide.title_w < wide.album_x);
        assert!(wide.album_x + wide.album_w <= wide.plays_x);
        assert!(wide.plays_x + TrackColumnLayout::PLAYS_W <= wide.date_x);
        assert!(wide.date_x + TrackColumnLayout::DATE_W <= wide.heart_x);
        assert!(wide.heart_x + 34. <= wide.time_x);
        // User toggles hide specific columns cleanly and reclaim width.
        let hidden = TrackColumns { hide_album: true, hide_added: true, hide_plays: true, hide_time: true };
        let minimal = compute_track_columns(1200., text_x, false, true, true, true, hidden);
        assert!(!minimal.show_album && !minimal.show_added && !minimal.show_plays && !minimal.show_time);
        assert!(minimal.title_w > 980.);
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct TrackColumnLayout {
    pub show_album: bool,
    pub show_added: bool,
    pub show_plays: bool,
    pub show_time: bool,
    pub tempo_w: f32,
    pub title_w: f32,
    pub tempo_x: f32,
    pub album_x: f32,
    pub album_w: f32,
    pub plays_x: f32,
    pub date_x: f32,
    pub heart_x: f32,
    pub time_x: f32,
}

impl TrackColumnLayout {
    pub const MIN_TITLE: f32 = 220.;
    pub const DATE_W: f32 = 132.;
    pub const PLAYS_W: f32 = 92.;
}

pub(crate) fn compute_track_columns(
    w: f32,
    text_x: f32,
    mix: bool,
    has_album: bool,
    has_added: bool,
    has_plays: bool,
    prefs: TrackColumns,
) -> TrackColumnLayout {
    const MIN_ALBUM: f32 = 140.;
    const PLAYS_SLOT: f32 = 108.;
    const DATE_SLOT: f32 = TrackColumnLayout::DATE_W + 16.;
    const TEMPO_W: f32 = 150.;

    let right_no_time = (w - 78.).max(text_x + 80.);
    let show_time = !prefs.hide_time && (w - 132. - text_x) >= TrackColumnLayout::MIN_TITLE;
    let (time_x, heart_x, cols_right) = if show_time {
        let tx = w - 92.;
        (tx, tx - 34., tx - 40.)
    } else {
        (w, w - 76., right_no_time)
    };

    let avail = (cols_right - text_x).max(60.);
    let tempo_w = if mix && avail >= TrackColumnLayout::MIN_TITLE + TEMPO_W + 18. {
        TEMPO_W
    } else {
        0.
    };
    let mut extra = (avail - tempo_w - TrackColumnLayout::MIN_TITLE).max(0.);

    // Keep Album longest; drop Plays first, then Date added, then Album as window shrinks.
    let want_album = has_album && !prefs.hide_album;
    let want_added = has_added && !prefs.hide_added;
    let want_plays = has_plays && !prefs.hide_plays;

    let mut show_album = want_album && extra >= MIN_ALBUM + 14.;
    if show_album {
        extra -= MIN_ALBUM + 14.;
    }
    let can_added = !want_album || show_album;
    let show_added = can_added && want_added && extra >= DATE_SLOT;
    if show_added {
        extra -= DATE_SLOT;
    }
    let can_plays = can_added && (!want_added || show_added);
    let show_plays = can_plays && want_plays && extra >= PLAYS_SLOT;

    let date_x = if show_added { cols_right - TrackColumnLayout::DATE_W } else { cols_right };
    let plays_x = if show_plays { date_x - PLAYS_SLOT } else { date_x };
    let free = (plays_x - text_x - tempo_w - 12.).max(60.);

    let (title_w, tempo_x, album_x, album_w) = if show_album {
        let t_w = (free * 0.58)
            .max(TrackColumnLayout::MIN_TITLE)
            .min((free - (MIN_ALBUM + 14.)).max(TrackColumnLayout::MIN_TITLE.min(free)));
        let tx = text_x + t_w + 18.;
        let ax = tx + tempo_w;
        let aw = (plays_x - ax - 14.).max(0.);
        if aw < 120. {
            show_album = false;
            (free, text_x + free + 18., plays_x, 0.)
        } else {
            (t_w, tx, ax, aw)
        }
    } else {
        let t_w = free;
        (t_w, text_x + t_w + 18., plays_x, 0.)
    };

    TrackColumnLayout {
        show_album,
        show_added,
        show_plays,
        show_time,
        tempo_w,
        title_w,
        tempo_x,
        album_x,
        album_w,
        plays_x,
        date_x,
        heart_x,
        time_x,
    }
}
