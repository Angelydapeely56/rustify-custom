//! The window: the library on the left, the page next to it with the player floating over it,
//! and the inspector on the right.
use super::*;
use rust_glass::geometry::lerp;

/// Width of the library when it is folded to covers.
pub const RAIL: f32 = 70.;
/// The narrowest library with names. How wide it gets is up to the page.
const SHELF_MIN: f32 = 280.;
/// Narrowest and widest widths for the right side panel (Lyrics / Queue / Details).
pub const INSPECTOR_MIN: f32 = 280.;
pub const INSPECTOR_MAX: f32 = 640.;
/// Left-edge trigger zone (in points) that reveals the auto-hidden sidebar on hover.
const HOVER_TRIGGER_X: f32 = 20.;
/// Extra horizontal forgiveness outside the revealed sidebar before hiding it.
const HOVER_KEEP_MARGIN: f32 = 18.;
/// Brief grace delay (seconds) after the pointer leaves the hover sidebar before sliding shut.
const HOVER_HIDE_DELAY: f64 = 0.20;
/// The page next to the library keeps this, however far the edge between them is dragged.
pub const PAGE_MIN: f32 = 420.;
/// Between a panel and the page next to it, on top of the margin.
const GUTTER: f32 = 12.;
/// Narrower windows fold the library by themselves, and with the inspector open already these.
const NARROW: f32 = 940.;
const NARROW_WITH_PANE: f32 = 1100.;
const PLAYER: f32 = 980.;
pub const SLIDE: Tuning = Tuning::new(0.28, 1.);


/// Width of the library when its edge is dragged to `w`, with `room` for it. `None` folds it: there
/// is nothing between covers and names, so it goes to the closest.
fn shelf_at(w: f32, room: f32) -> Option<f32> {
    (w > (RAIL + SHELF_MIN) * 0.5).then(|| w.clamp(SHELF_MIN, room.max(SHELF_MIN)))
}

/// Clamped width for the right side panel when dragged to `w`, given `room` available.
pub fn inspector_at(w: f32, room: f32) -> f32 {
    let hi = room.min(INSPECTOR_MAX).max(INSPECTOR_MIN);
    w.clamp(INSPECTOR_MIN, hi)
}

/// Pure state transition for the hover-to-reveal sidebar.
/// Returns `(next_open, next_leave_at, wake_in_secs)`.
pub fn step_hover_sidebar(
    currently_open: bool,
    leave_at: Option<f64>,
    pointer: Option<Vec2>,
    top: f32,
    bottom: f32,
    open_right: f32,
    force_open: bool,
    hold_if_open: bool,
    now: f64,
) -> (bool, Option<f64>, Option<f64>) {
    if force_open {
        return (true, None, None);
    }
    let in_trigger = pointer.is_some_and(|p| p.x <= HOVER_TRIGGER_X && p.y >= top && p.y <= bottom);
    if !currently_open {
        return (in_trigger, None, None);
    }
    let in_keep = pointer.is_some_and(|p| {
        p.x <= open_right + HOVER_KEEP_MARGIN && p.y >= top - 8. && p.y <= bottom + 8.
    });
    if in_keep || hold_if_open {
        return (true, None, None);
    }
    let started = leave_at.unwrap_or(now);
    let elapsed = (now - started).max(0.);
    if elapsed >= HOVER_HIDE_DELAY {
        (false, None, None)
    } else {
        (true, Some(started), Some((HOVER_HIDE_DELAY - elapsed).max(0.01)))
    }
}

impl Desk {
    /// Closes the topmost thing, one per press.
    fn escape(&mut self, ctx: &mut Context) {
        if self.updater.visible() {
            let now = ctx.time;
            self.updater.dismiss(now);
            ctx.set_focus(None)
        } else if self.v.credits.is_some() {
            if let Some(m) = self.v.credits.as_mut() {
                if m.closing.is_none() {
                    m.closing = Some(ctx.time);
                }
            }
            ctx.set_focus(None)
        } else if self.v.artist_modal.is_some() {
            if self.v.artist_modal.as_ref().is_some_and(|m| m.closing_at.is_none()) {
                let now = ctx.time;
                self.close_artist_modal(now);
            }
            ctx.set_focus(None)
        } else if self.dj.open {
            self.dj_escape(ctx);
        } else if ctx.close_popups() {
        } else if self.v.search_history_open {
            self.v.search_history_open = false;
            ctx.set_focus(None)
        } else if self.v.collection_tools.lyrics.open && (self.v.expanded || self.v.pane == Pane::Lyrics) {
            self.v.collection_tools.lyrics = Default::default();
            ctx.set_focus(None)
        } else if self.v.playlist_find_typing {
            self.close_playlist_find(ctx)
        } else if self.v.library_typing {
            self.search_library(ctx, false)
        } else if self.v.searching || !self.v.query.is_empty() && !self.v.expanded {
            self.leave_search(ctx)
        } else if self.v.editing {
            ctx.set_focus(None)
        } else if self.v.playlist_find_open {
            self.close_playlist_find(ctx)
        } else if self.ab_available() && self.audio.ab_repeat != mystify_player::AbRepeat::Off {
            self.ab_action(mystify_player::AbRepeatAction::Clear);
        } else if self.v.fullscreen {
            self.v.fullscreen = false
        } else if self.v.pane != Pane::None {
            self.v.pane = Pane::None
        } else if self.v.expanded {
            self.v.expanded = false
        } else if self.v.library_search {
            self.search_library(ctx, false)
        } else if self.v.sidebar_hover_open {
            self.v.sidebar_hover_open = false;
            self.v.sidebar_leave_at = None;
        }
        self.v.editing = false
    }
    pub fn can_find(&self) -> bool {
        self.route == Route::Settings || self.on_playlist()
    }
    /// Whether the current page is a playlist (including Liked Songs).
    pub fn on_playlist(&self) -> bool {
        matches!(self.pages.get(&self.route).map(AsRef::as_ref), Some(Page::List(_)))
    }
    /// Open Ctrl+F playlist/settings search and focus its field.
    pub fn open_playlist_find(&mut self, ctx: &mut Context) {
        self.v.search_history_open = false;
        self.v.expanded = false;
        if self.v.fullscreen {
            self.v.fullscreen = false;
        }
        self.v.playlist_find_open = true;
        self.v.playlist_find_focus = true;
        ctx.request_repaint();
    }
    /// Close Ctrl+F and discard the page-specific matches.
    pub fn close_playlist_find(&mut self, ctx: &mut Context) {
        self.v.settings_find = Default::default();
        self.v.playlist_find_open = false;
        self.v.playlist_find_focus = false;
        self.v.playlist_find_typing = false;
        self.v.playlist_find_scroll_top = false;
        self.v.playlist_find_query.clear();
        self.v.playlist_find_matches = None;
        ctx.set_focus(None);
    }
    /// Clears the search, and leaves its results for the page it began on.
    fn leave_search(&mut self, ctx: &mut Context) {
        self.v.query.clear();
        self.v.search_at = None;
        self.v.searching = false;
        ctx.set_focus(None);
        if matches!(self.route, Route::Search(_)) && !self.v.past.is_empty() {
            self.history_back()
        }
    }
    fn keys(&mut self, ctx: &mut Context) {
        if !ctx.input.keys.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
        let command = |ctx: &mut Context, k: Key| {
            let keys = &mut ctx.input.keys;
            let count = keys.len();
            keys.retain(|(key, m)| !(*key == k && m.command));
            keys.len() != count
        };
        if (self.editing_mix() || self.mixer.confirm.is_some()) && css::spotify() {
            self.mix_keys(ctx);
            return;
        }
        self.discover_keys(ctx);
        if !self.editing_mix() && ctx.input.take_key(Key::Escape) {
            self.escape(ctx);
            return;
        }
        if self.updater.visible()
            || self.dj.editing
            || self.v.artist_modal.is_some()
            || self.v.credits.is_some()
            || self.editing_mix()
        {
            return;
        }
        if ctx.input.take_key(Key::F11) {
            ctx.close_popups();
            self.full_screen()
        }
        // Where words are the step, a text field keeps these.
        let editing = self.v.editing;
        let alt = |ctx: &mut Context, k: Key| {
            let keys = &mut ctx.input.keys;
            let count = keys.len();
            keys.retain(|(key, m)| editing || !(*key == k && m.alt && !m.command && !m.shift));
            keys.len() != count
        };
        if !editing && (ctx.input.take_back() || alt(ctx, Key::Left)) {
            ctx.close_popups();
            self.history_back();
            return;
        }
        if !editing && (ctx.input.take_forward() || alt(ctx, Key::Right)) {
            ctx.close_popups();
            self.history_forward();
            return;
        }
        if self.route == Route::Settings && self.v.playlist_find_typing && ctx.input.take_key(Key::Enter) {
            self.v.settings_find.next(ctx.input.modifiers.shift);
            return;
        }
        if command(ctx, Key::Char('f')) {
            if self.can_find() {
                self.open_playlist_find(ctx);
            } else {
                self.v.focus_search = true;
                self.v.expanded = false;
                if self.v.fullscreen {
                    self.v.fullscreen = false
                }
            }
        }
        if command(ctx, Key::Char('k')) {
            self.v.focus_search = true;
            self.v.expanded = false;
            if self.v.fullscreen {
                self.v.fullscreen = false
            }
        }
        if self.v.editing {
            return;
        }
        if command(ctx, Key::Char('j')) {
            self.jump_to_playing(ctx);
            return;
        }
        if command(ctx, Key::Char('h')) {
            self.go(Route::Listening);
            return;
        }
        if command(ctx, Key::Char('z')) {
            if !self.undo_song_removal(ctx) { self.undo_playback(ctx); }
            return;
        }
        if self.can_mini_player() {
            let before = ctx.input.keys.len();
            ctx.input.keys.retain(|(key, m)| !(*key == Key::Char('m') && m.command && m.shift));
            if ctx.input.keys.len() != before {
                self.v.mini_requested = true;
                return;
            }
        }
        let shift = |ctx: &mut Context, k: Key| {
            let keys = &mut ctx.input.keys;
            let count = keys.len();
            keys.retain(|(key, m)| !(*key == k && m.shift && !m.command));
            keys.len() != count
        };
        let seconds = 5 * (shift(ctx, Key::Right) as i64 - shift(ctx, Key::Left) as i64);
        self.seek_by(ctx, seconds * 1000);
        if ctx.input.take_key(Key::Space) {
            self.toggle()
        }
        // The DJ decides the order of its set.
        if self.audio.context_uri != mystify_core::dj::URI {
            if command(ctx, Key::Char('s')) {
                self.toggle_shuffle_active()
            }
            if command(ctx, Key::Char('r')) {
                self.cycle_repeat_active()
            }
        }
        let plain = |ctx: &mut Context, k: Key| {
            let keys = &mut ctx.input.keys;
            let count = keys.len();
            keys.retain(|(key, m)| !(*key == k && !m.command && !m.alt));
            keys.len() != count
        };
        if plain(ctx, Key::Char('l')) {
            if self.v.expanded {
                self.show_mode(if self.v.stage.mode == 1 { 0 } else { 1 })
            } else {
                self.flip(Pane::Lyrics)
            }
        }
        if plain(ctx, Key::Char('q')) {
            self.flip(Pane::Queue)
        }
        if command(ctx, Key::Left) {
            self.skip(-1)
        }
        if command(ctx, Key::Right) {
            self.skip(1)
        }
        if command(ctx, Key::Up) {
            self.set_volume_active((self.audio.volume + 0.05).min(1.))
        }
        if command(ctx, Key::Down) {
            self.set_volume_active((self.audio.volume - 0.05).max(0.))
        }
        if plain(ctx, Key::Char('m')) {
            self.mute()
        }
        ctx.input.keys.retain(|(key, m)| !self.extensions.key(*key, *m));
    }
    pub fn set_zoom(&mut self, ctx: &mut Context, percent: u16) {
        let percent = percent.clamp(MIN_ZOOM, MAX_ZOOM);
        if self.extra.percent() != percent {
            self.extra.zoom_percent = Some(percent);
            self.save();
            ctx.request_repaint();
        }
    }
    /// Starts a frame: shortcuts and the release notes. Returns whether the notes are up.
    fn begin(&mut self, ctx: &mut Context) -> bool {
        if let Some(percent) = display::zoom_input(ctx, self.extra.percent()) {
            self.set_zoom(ctx, percent);
        }
        self.v.right_targets.clear();
        let show_news = self.news.as_ref().is_some_and(|news| {
            news.visible()
                || (matches!(self.route, Route::Home(_))
                    && self.pages.contains_key(&self.route)
                    && !self.v.expanded
                    && !self.v.editing
                    && !self.dj.open
                    && self.v.menu.is_none()
                    && !self.updater.visible()
                    && !ctx.any_active())
        });
        if show_news {
            ctx.set_focus(None);
        } else if self.v.menu.is_none() {
            self.keys(ctx);
        }
        self.v.editing = false;
        show_news
    }
    /// Blurred artwork behind everything.
    fn backdrop(&mut self, ctx: &mut Context, g: ImageId) {
        let p = self.pages.get(&self.route).cloned();
        let color = self
            .audio
            .now_playing
            .as_ref()
            .and_then(|t| t.color.or_else(|| self.art.color(&t.art)));
        let hint = p.as_deref().and_then(Page::color);
        let wall = self
            .audio
            .now_playing
            .as_ref()
            .map(|t| &t.art)
            .filter(|a| !a.sources.is_empty())
            .or_else(|| match p.as_deref() {
                Some(Page::Home(h)) => h
                    .sections
                    .iter()
                    .flat_map(|s| &s.cards)
                    .find(|c| !c.art.sources.is_empty())
                    .map(|c| &c.art),
                Some(Page::Artist(a)) => Some(&a.art),
                Some(Page::Album(a)) => Some(&a.art),
                Some(Page::List(a)) => Some(&a.art),
                Some(Page::User(p)) if !p.image.sources.is_empty() => Some(&p.image),
                _ => None,
            });
        self.art.wallpaper(
            ctx,
            wall.filter(|_| !self.extra.plain),
            g,
            hint.or(color).unwrap_or(0x9a60ac),
            self.look.light,
        );
    }
    pub fn shell(&mut self, ctx: &mut Context, g: ImageId) {
        #[cfg(feature = "lab")]
        self.lab_keys(ctx);
        // Keep the live page behind the preview, but never click through it.
        let preview_input = self.v.enlarged_art.is_some().then(|| std::mem::take(&mut ctx.input));
        let show_news = self.begin(ctx);
        css::set_skin(self.extra.skin.unwrap_or_default());
        self.theme_step(ctx);
        self.look.apply(ctx);
        self.extra.graphics.apply(ctx, self.extra.eco, self.extra.reduce);
        css::apply_to_context(ctx, ACCENT);
        if css::spotify() {
            let all = ctx.screen;
            ctx.background().fill(all, 0., css::active().bg_top.unwrap_or(Color::BLACK));
            if let Some((art, dim)) = self.background_picture() {
                self.art.custom_wallpaper(ctx, &self.jobs, &art, dim);
            }
            self.spotify_layout(ctx)
        } else {
            if let Some((art, dim)) = self.background_picture() {
                let all = ctx.screen;
                ctx.background().fill(all, 0., css::active().bg_top.unwrap_or(Color::hex(0x141419)));
                if !self.art.custom_wallpaper(ctx, &self.jobs, &art, dim)
                    && self.extra.graphics != Graphics::Off
                {
                    self.backdrop(ctx, g);
                }
            } else if css::active().bg_bottom.is_some() && themes::is_own(&self.extra.theme) && self.extra.graphics == Graphics::Off {
                let all = ctx.screen;
                let theme = css::active();
                ctx.background().gradient(all, 0., theme.bg_top.unwrap_or(Color::BLACK), theme.bg_bottom.unwrap_or(Color::BLACK), vec2(0.25, 1.));
            } else if self.extra.graphics == Graphics::Off {
                let all = ctx.screen;
                ctx.background().fill(all, 0., css::active().bg_top.unwrap_or(Color::hex(0x141419)));
            } else {
                self.backdrop(ctx, g);
            }
            self.layout(ctx)
        }
        self.overlays(ctx, show_news);
        if let Some(input) = preview_input {
            ctx.input = input;
            self.artwork_view(ctx);
        }
        if self.v.color_dirty && !ctx.input.down {
            self.save();
            self.v.color_dirty = false;
        }
        // Task Manager can terminate us without a shutdown event.
        let changed = !cfg!(test) && self.v.snapshot_ready && (self.prefs.volume != self.local.volume
            || (self.local.context_uri != mystify_core::dj::URI
                && (self.prefs.shuffle != self.local.shuffle
                    || self.prefs.auto_advance != self.local.auto_advance
                    || !self.prefs.repeat.eq_ignore_ascii_case(match self.local.repeat {
                        RepeatMode::Off => "off", RepeatMode::Context => "context", RepeatMode::Track => "track",
                    }))));
        if self.extra.open_pane != self.v.pane || (changed && !ctx.input.down) {
            self.extra.open_pane = self.v.pane;
            self.save();
        }
        #[cfg(feature = "lab")]
        self.tuner(ctx);
    }
    fn layout(&mut self, ctx: &mut Context) {
        let (t, s) = (self.look, ctx.screen);
        let gap = t.gap;
        self.v.library_typing = false;
        self.v.playlist_find_typing = false;
        let top = if self.v.fullscreen { gap } else { chrome::top_inset(42.) };
        let side_open = self.v.pane != Pane::None;
        if side_open {
            self.v.last_pane = self.v.pane;
        }
        let most = s.width() - 3. * gap - 2. * GUTTER - PAGE_MIN;
        let inspector_room = (s.width() - RAIL - PAGE_MIN - 4. * gap - 2. * GUTTER).max(INSPECTOR_MIN);
        let inspector_r = (side_open && !self.v.fullscreen && inspector_room > INSPECTOR_MIN + 1.)
            .then(|| self.pull_inspector(ctx, t.side, inspector_room));
        let side_w = self.inspector_width(t.side, inspector_room);
        let (edge, room) = self.fit_library(ctx, most, side_open, side_w);
        let slide = |ctx: &mut Context, name: &str, on: bool| ctx.animate_bool(Id::new(name), on, SLIDE).clamp(0., 1.);
        let fold = slide(ctx, "library-fold", self.v.rail);
        let pane = slide(ctx, "inspector", side_open);
        let away = slide(ctx, "library-away", self.v.fullscreen && self.v.expanded);
        let expand = slide(ctx, "expand", self.v.expanded);
        let lang_ease = if self.v.lang_at > 0. && !self.extra.reduce {
            let v = ((ctx.time - self.v.lang_at) / 0.34).clamp(0., 1.) as f32;
            if v < 1. {
                ctx.request_repaint();
            }
            Some(v * v * (3. - 2. * v))
        } else {
            None
        };
        let lang_alpha = lang_ease.unwrap_or(1.);
        let lang_slide = lang_ease.map_or(0., |e| 8. * (1. - e));

        // Below everything, the player bar takes its room from the panels at the sides.
        // With both side panels open the title would disappear below 400 px.
        let tight = side_open && s.width() - RAIL - side_w - 4. * gap - 2. * GUTTER < PAGE_MIN;
        let wide = slide(ctx, "wide-bar", self.extra.wide_bar || tight);
        let whole = s.width() - 2. * gap;
        let whole_h = if whole < playback::COMPACT_BAR { 104. } else { 76. };
        let h = s.bottom() - top - gap - (whole_h + gap) * wide * (1. - expand);
        let w = lerp(self.library_width(room), RAIL, fold);
        let auto_hide = self.extra.auto_hide_sidebar && !(self.v.fullscreen && self.v.expanded);
        let hover_t = if auto_hide {
            self.update_hover_sidebar(ctx, top, top + h, gap + w)
        } else {
            self.v.sidebar_hover_open = false;
            self.v.sidebar_leave_at = None;
            1.
        };
        let shelf = if auto_hide {
            rect(gap - (w + gap + 8.) * (1. - hover_t), top, w, h)
        } else {
            rect(gap - (w + gap) * away, top, w, h)
        };
        let inspector = rect(s.right() - (side_w + gap) * pane, top, side_w, h);
        let left_bound = if auto_hide { gap } else { shelf.right() + gap };
        let area = Rect { min: vec2(left_bound, s.top()), max: vec2(inspector.left() - gap, s.bottom()) };
        let page = area.shrink2(vec2(GUTTER, 0.));

        if !auto_hide {
            if away < 0.999 {
                Panel::new("library", shelf).padding(0.).corner(t.radius).show(ctx, |ui| {
                    ui.clip = ui.clip.intersect(shelf);
                    let opacity = ui.opacity;
                    ui.opacity = opacity * lang_alpha;
                    if fold > 0.5 { self.rail(ui, edge.is_none()) } else { self.shelf(ui) }
                    ui.opacity = opacity;
                });
            } else {
                self.dj_button(rect(-99., -99., 32., 32.))
            }
            self.library_edge(ctx, shelf, edge, room);
        } else {
            self.library_edge(ctx, shelf, edge.filter(|_| hover_t > 0.98), room);
        }
        let finder = expand < 0.5;
        let field = rect(page.center().x - page.width().min(560.) * 0.5, top, page.width().min(560.), 44.);
        let inset = if finder { field.bottom() + 16. } else { top + GUTTER };
        if finder {
            Panel::new("finder", field).padding(4.).corner(Corner::Capsule).show(ctx, |ui| {
                let opacity = ui.opacity;
                ui.opacity = opacity * lang_alpha;
                self.search_box(ui, field.width() - 8., tr("Search Mystify"));
                ui.opacity = opacity;
            });
        }
        let bar_w = lerp(page.width().min(PLAYER), whole, wide);
        let small = bar_w < playback::COMPACT_BAR;
        let bar_h = if small { 104. } else { 76. };
        let bar = rect(lerp(page.center().x - page.width().min(PLAYER) * 0.5, gap, wide), s.bottom() - gap - bar_h, bar_w, bar_h);
        let list_find = self.v.playlist_find_open && self.can_find() && expand < 0.5;
        let list_find_w = page.width().min(440.);
        let list_find_rect = rect(page.center().x - list_find_w * 0.5, field.bottom() + 8., list_find_w, 44.);
        self.v.floating = [
            if expand < 0.5 { bar } else { Rect::default() },
            if finder { field } else { Rect::default() },
            if list_find { list_find_rect } else { Rect::default() },
            if auto_hide && hover_t > 0.05 { shelf } else { Rect::default() },
        ];
        self.content(ctx, page, (1. - expand * 2.).max(0.), (inset, bar_h + gap + 20.), (28., 72.), lang_alpha, lang_slide);
        self.v.page_targets = self.v.right_targets.len();
        if auto_hide {
            if hover_t > 0.005 {
                let overlay_mat = Material { dark_range: (0.06, 0.22), ..ctx.theme.thick };
                Panel::new("library", shelf)
                    .padding(0.)
                    .corner(t.radius)
                    .material(overlay_mat)
                    .order(Order::Bar)
                    .presence(hover_t)
                    .show(ctx, |ui| {
                        ui.clip = ui.clip.intersect(shelf);
                        let opacity = ui.opacity;
                        ui.opacity = opacity * lang_alpha;
                        if fold > 0.5 { self.rail(ui, edge.is_none()) } else { self.shelf(ui) }
                        ui.opacity = opacity;
                    });
            } else {
                self.dj_button(rect(-99., -99., 32., 32.));
            }
            self.draw_sidebar_peek(ctx, top, top + h, 1. - hover_t);
        }
        if expand < 0.999 {
            // Denser than other glass: bright covers scroll right below the times.
            let dense = Material { dark_range: (0.05, 0.2), ..ctx.theme.thick };
            let corner = if small { t.radius } else { bar_h * 0.5 };
            Panel::new("player", bar).padding(0.).corner(corner).material(dense).presence(1. - expand).show(ctx, |ui| {
                let opacity = ui.opacity;
                ui.opacity = opacity * lang_alpha;
                self.player_bar(ui, bar, small);
                ui.opacity = opacity;
            });
        }
        if expand > 0.001 {
            self.stage(ctx, Rect { min: vec2(page.left(), top), max: vec2(page.right(), s.bottom() - gap) }, expand)
        }
        if pane > 0.001 {
            Panel::new("inspector", inspector).padding(16.).corner(t.radius).show(ctx, |ui| {
                let opacity = ui.opacity;
                ui.opacity = opacity * lang_alpha;
                self.inspector(ui);
                ui.opacity = opacity;
            });
        }
        self.inspector_edge(ctx, inspector, inspector_r.filter(|_| pane > 0.99), inspector_room);
        self.playlist_find_bar(ctx, list_find_rect, list_find, lang_alpha);
        self.recent_searches(ctx);
        self.library_menu(ctx);
        self.more_menu(ctx, if expand > 0.5 { f32::MAX } else { bar_w })
    }
    /// Folds the library where the window has no room for it. `most` is what it may take while no
    /// side panel is open. Returns its edge, unless that is stuck, and the room there is for it.
    pub fn fit_library(&mut self, ctx: &mut Context, most: f32, side_open: bool, side_width: f32) -> (Option<Response>, f32) {
        let room = most - if side_open { side_width + self.look.gap } else { 0. };
        // Zoom leaves the smallest window a hair short of its size.
        let fits = room > SHELF_MIN - 0.5;
        self.v.library_stuck = most <= SHELF_MIN - 0.5;
        // What is opened by hand in a narrow window folds again with the next wide one.
        self.v.library_narrow = ctx.screen.width() < if side_open { NARROW_WITH_PANE } else { NARROW };
        self.v.library_open &= self.v.library_narrow;
        let edge = (fits && !self.v.fullscreen).then(|| self.pull_library(ctx, room));
        self.v.rail = !fits || if self.v.library_narrow { !self.v.library_open } else { self.extra.compact };
        (edge, room)
    }
    /// Width of the right side panel (Lyrics / Queue / Details) when open.
    pub fn inspector_width(&self, default_w: f32, room: f32) -> f32 {
        let w = if self.extra.inspector_width > 0. { self.extra.inspector_width } else { default_w };
        inspector_at(w, room)
    }
    /// Resizes the right side panel while its left edge is dragged, or with arrow keys.
    /// Double-clicking the edge resets it to the default width.
    pub fn pull_inspector(&mut self, ctx: &mut Context, default_w: f32, room: f32) -> Response {
        let id = Id::new("inspector-edge");
        let layer = ctx.layer(id, Order::Bar);
        let r = ctx.interact(id, self.v.inspector_edge, Rect::EVERYTHING, layer, Sense::Drag);
        let now = self.inspector_width(default_w, room);
        let mut reset = ctx.input.double_clicked && r.hovered;
        let mut to = ctx.take_access_number(id).map(|w| w as f32);
        if r.pressed {
            self.v.inspector_pull = now;
        } else if r.held && r.delta.x != 0. {
            self.v.inspector_pull -= r.delta.x;
            to = Some(self.v.inspector_pull);
        }
        if r.focused {
            if ctx.input.take_key(Key::Left) {
                to = Some(now + 20.);
            } else if ctx.input.take_key(Key::Right) {
                to = Some(now - 20.);
            } else if ctx.input.take_key(Key::Enter) || ctx.input.take_key(Key::Space) {
                reset = true;
            }
        }
        if reset {
            self.extra.inspector_width = 0.;
            self.save();
        } else if let Some(w) = to {
            self.extra.inspector_width = inspector_at(w.round(), room);
            if !r.held {
                self.save();
            }
        }
        if r.released {
            self.save();
        }
        if r.hovered || r.held {
            ctx.cursor = rust_glass::context::Cursor::ResizeHorizontal;
        }
        r
    }
    /// Updates hover-to-reveal sidebar state and returns its `[0, 1]` slide animation value.
    pub fn update_hover_sidebar(&mut self, ctx: &mut Context, top: f32, bottom: f32, open_right: f32) -> f32 {
        let force_open = self.v.library_search
            || self.v.library_typing
            || ctx.popup_open(Self::sort_id())
            || ctx.dragged::<library::DraggedSongs>().is_some()
            || ctx.dragged::<library::DraggedLibraryItem>().is_some();
        let hold_if_open = self.v.menu.is_some() || ctx.input.down;
        let (next_open, next_leave, wake_in) = step_hover_sidebar(
            self.v.sidebar_hover_open,
            self.v.sidebar_leave_at,
            ctx.input.pointer,
            top,
            bottom,
            open_right,
            force_open,
            hold_if_open,
            ctx.time,
        );
        self.v.sidebar_hover_open = next_open;
        self.v.sidebar_leave_at = next_leave;
        if let Some(secs) = wake_in {
            ctx.request_repaint_after(Duration::from_secs_f64(secs));
        }
        ctx.animate_bool(Id::new("library-hover"), next_open, SLIDE).clamp(0., 1.)
    }
    /// Draws a subtle left-edge indicator pill while the auto-hidden sidebar is tucked away.
    pub fn draw_sidebar_peek(&self, ctx: &mut Context, top: f32, bottom: f32, hidden: f32) {
        if hidden <= 0.05 {
            return;
        }
        let layer = ctx.layer(Id::new("library-peek"), Order::Bar);
        let mid_y = (top + bottom) * 0.5;
        let pill = Rect::from_center_size(vec2(5.5, mid_y), vec2(3., 56.));
        ctx.painter(layer, ctx.screen).fill(pill, Corner::Capsule, Color::white(0.24 * hidden));
    }
    /// The drag handle between the page and the right side panel.
    pub fn inspector_edge(&mut self, ctx: &mut Context, panel: Rect, r: Option<Response>, room: f32) {
        let gap = self.look.gap;
        let a = rect(panel.left() - gap, panel.top(), gap + 4., panel.height());
        self.v.inspector_edge = if r.is_some() { a } else { Rect::default() };
        let Some(r) = r else { return };
        let layer = ctx.layer(r.id, Order::Bar);
        let mut ui = Ui::new(ctx, layer, r.id, a);
        let t = ui.ctx.animate_bool(r.id.with("hover"), r.hovered || r.held, Tuning::SNAP);
        let line = Rect::from_center_size(vec2(panel.left() - gap * 0.5, a.center().y), vec2(3., (a.height() - 2. * self.look.radius).max(24.)));
        ui.painter().fill(line, Corner::Capsule, Color::white(0.32 * t));
        ui.focus_ring(r.id, line, 5.);
        if let Some(n) = ui.access(r.id, rust_glass::accessibility::Role::Slider, a) {
            let max = room.min(INSPECTOR_MAX).max(INSPECTOR_MIN);
            n.label(tr("Side panel width")).numeric(panel.width().into(), INSPECTOR_MIN.into(), max.into(), None);
        }
        ui.ctx.focusable(r.id);
    }
    /// Width of the library when it is open.
    pub fn library_width(&self, room: f32) -> f32 {
        let w = if self.extra.library_width > 0. { self.extra.library_width } else { self.look.side };
        w.clamp(SHELF_MIN, room.max(SHELF_MIN))
    }
    /// Resizes the library while its edge is held, or with the arrow keys. A press without a drag
    /// opens a folded one.
    fn pull_library(&mut self, ctx: &mut Context, room: f32) -> Response {
        let id = Id::new("library-edge");
        let layer = ctx.layer(id, Order::Bar);
        let r = ctx.interact(id, self.v.library_edge, Rect::EVERYTHING, layer, Sense::Drag);
        let (folded, open) = (self.v.rail, self.library_width(room));
        let now = if folded { RAIL } else { open };
        // Opening it is not a wish for the width it happens to have in this window.
        let mut unfold = false;
        let mut to = ctx.take_access_number(id).map(|w| w as f32);
        if r.pressed {
            self.v.library_pull = now
        } else if r.held && r.delta.x != 0. {
            self.v.library_pull += r.delta.x;
            to = Some(self.v.library_pull)
        } else if r.released && folded {
            unfold = (self.v.library_pull - RAIL).abs() < 4.
        }
        if r.focused && folded && (ctx.input.take_key(Key::Right) || ctx.input.take_key(Key::Enter)) {
            unfold = true
        } else if r.focused && !folded {
            if ctx.input.take_key(Key::Right) {
                to = Some(now + 20.)
            } else if ctx.input.take_key(Key::Left) {
                // A step below the narrowest is as far as the covers.
                to = Some(if now > SHELF_MIN { (now - 20.).max(SHELF_MIN) } else { RAIL })
            }
        }
        if let Some(w) = to {
            let w = shelf_at(w.round(), room);
            self.fold_library(w.is_none());
            self.extra.library_width = w.unwrap_or(self.extra.library_width)
        } else if unfold {
            self.fold_library(false)
        }
        if r.released || to.is_some() && !r.held {
            self.save()
        }
        if r.hovered || r.held {
            ctx.cursor = rust_glass::context::Cursor::ResizeHorizontal
        }
        r
    }
    /// The gap between the library and the page. It shows a line while it can be dragged.
    pub fn library_edge(&mut self, ctx: &mut Context, shelf: Rect, r: Option<Response>, room: f32) {
        let gap = self.look.gap;
        let a = rect(shelf.right() - 4., shelf.top(), gap + 4., shelf.height());
        self.v.library_edge = if r.is_some() { a } else { Rect::default() };
        let Some(r) = r else { return };
        let layer = ctx.layer(r.id, Order::Bar);
        let mut ui = Ui::new(ctx, layer, r.id, a);
        let t = ui.ctx.animate_bool(r.id.with("hover"), r.hovered || r.held, Tuning::SNAP);
        let line = Rect::from_center_size(vec2(shelf.right() + gap * 0.5, a.center().y), vec2(3., a.height() - 2. * self.look.radius));
        ui.painter().fill(line, Corner::Capsule, Color::white(0.32 * t));
        ui.focus_ring(r.id, line, 5.);
        if let Some(p) = r.pointer.filter(|_| r.hovered && self.v.rail) {
            beside(&mut ui, r.id, Rect::from_center_size(vec2(line.right(), p.y), Vec2::ZERO), tr("Open library"))
        }
        if let Some(n) = ui.access(r.id, rust_glass::accessibility::Role::Slider, a) {
            n.label(tr("Library width")).numeric(shelf.width().into(), RAIL.into(), room.into(), None);
        }
        ui.ctx.focusable(r.id)
    }
    /// Menus, dialogs and the DJ, above whatever the layout has drawn.
    fn overlays(&mut self, ctx: &mut Context, show_news: bool) {
        self.dj_panel(ctx);
        self.menu(ctx);
        self.credits_modal(ctx);
        self.artist_modal(ctx);
        if !css::spotify() {
            self.mix_editor(ctx);
        } else {
            self.mix_dialog(ctx);
        }
        if show_news {
            if self.news.as_mut().is_some_and(|news| news.show(ctx)) {
                self.news = None;
                ctx.request_repaint();
            }
        } else {
            self.updater.show(ctx, self.extra.reduce);
        }
        self.dj_dismiss(ctx);
        self.draw_song_drag_preview(ctx);
    }
    /// The page of the current route with its transitions. `insets` keep room for bars that
    /// float over `body`, `fade` dissolves the edges.
    pub fn content(
        &mut self,
        ctx: &mut Context,
        body: Rect,
        chrome: f32,
        insets: (f32, f32),
        fade: (f32, f32),
        lang_alpha: f32,
        lang_slide: f32,
    ) {
        let p = self.pages.get(&self.route).cloned();
        if let Some(m) = self.v.cover_morph.clone() {
            let ready = p.is_some();
            let x = if m.at >= 0. {
                ((ctx.time - m.at).max(0.) / MORPH_DURATION).clamp(0., 1.) as f32
            } else {
                0.
            };
            let fade = if ready {
                if self.v.page_in_at > 0. {
                    ((ctx.time - self.v.page_in_at) / MORPH_DURATION).clamp(0., 1.) as f32
                } else {
                    x
                }
            } else {
                0.
            };
            if m.at >= 0. && x >= 1. && ready && fade >= 1. {
                self.v.cover_morph = None;
            }
        }
        let transition = self.v.transition;
        let reveal = matches!(transition, Transition::Reveal);
        if reveal && self.v.entered < 0. {
            self.v.entered = ctx.time;
        }
        let t = if ctx.theme.reduce_motion || !reveal {
            0.
        } else {
            (1. - ((ctx.time - self.v.entered) as f32 / PAGE_FADE as f32).clamp(0., 1.)).powi(3)
        };
        let slide = match transition {
            Transition::Slide(_) | Transition::SlideX(_) | Transition::Morph
                if !ctx.theme.reduce_motion =>
            {
                if self.v.transition_at < 0. {
                    self.v.transition_at = ctx.time;
                }
                let morph = matches!(transition, Transition::Morph);
                let sign = match transition {
                    Transition::Slide(s) | Transition::SlideX(s) => s,
                    _ => 0.,
                };
                let x = ((ctx.time - self.v.transition_at).max(0.) as f32
                    / if morph { MORPH_DURATION as f32 } else { 0.24 })
                .clamp(0., 1.);
                let ease_out = |v: f32| {
                    let v = v.clamp(0., 1.);
                    1. - (1. - v).powi(3)
                };
                let smooth = |v: f32| {
                    let v = v.clamp(0., 1.);
                    v * v * (3. - 2. * v)
                };
                let (out, inn) = if morph {
                    (smooth(x / 0.72), ease_out(x))
                } else {
                    (ease_out(x / 0.26), ease_out((x - 0.20) / 0.80))
                };
                if x < 1. {
                    ctx.request_repaint();
                }
                Some((
                    if morph { 0. } else { sign },
                    out,
                    inn,
                    !morph && matches!(transition, Transition::SlideX(_)),
                ))
            }
            _ => None,
        };
        let (mut new_dx, mut new_dy, old_dx, old_dy, slide_a, old_a) = match slide {
            Some((sign, out, inn, true)) => (
                sign * 16. * (1. - inn),
                0.,
                -sign * 8. * out,
                0.,
                inn,
                1. - out,
            ),
            Some((sign, out, inn, false)) => (
                0.,
                sign * 12. * (1. - inn),
                0.,
                -sign * 8. * out,
                inn,
                1. - out,
            ),
            None => (0., 0., 0., 0., 1., 0.),
        };
        // A page that opens from a card comes in from the side, under the flying cover.
        if matches!(transition, Transition::Morph) && slide.is_some() {
            new_dx = 19. * (1. - slide_a);
            new_dy = 0.;
        }
        let page_in = if matches!(transition, Transition::Morph) && self.v.page_in_at > 0. {
            let v = ((ctx.time - self.v.page_in_at) / MORPH_DURATION).clamp(0., 1.) as f32;
            if v < 1. {
                ctx.request_repaint();
            }
            1. - (1. - v).powi(3)
        } else {
            1.
        };
        if t > 0. {
            ctx.request_repaint()
        }
        if chrome <= 0.001 {
            return;
        }
        let hero = Self::hero_slot(body, insets.0);
        let mut page_scroll = 0.;
        // Between the library and the page a cover flies over the glass, not under it.
        let over = self.v.cover_morph.as_ref().is_some_and(|m| [m.from, m.to].iter().any(|r| r.width() > 1. && r.left() < body.left() - GUTTER));
        region(ctx, "content", body, |ui| {
            let clip = if css::spotify() { body.expand2(vec2(if matches!(&self.route, Route::Search(q) if !q.is_empty()) { spotify::SIDE } else { 0. }, 0.)) } else { body.expand(42.) };
            ui.clip = clip;
            if let Some((_, _, inn, _)) = slide {
                if old_a > 0.001 {
                    if let Some(old_route) = self.v.prev_route.clone() {
                        let old_page = self.v.prev_page.clone();
                        if old_page.is_some() || !old_route.loads() {
                            let base_opacity = (1. - t) * chrome;
                            ui.add_enabled(false, |ui| {
                                ui.opacity = (base_opacity * old_a).clamp(0., 1.);
                                self.v.rendering_old = true;
                                self.page_view(
                                    ui,
                                    &old_route,
                                    old_page.as_deref(),
                                    body.translate(vec2(old_dx, old_dy)),
                                    insets,
                                    fade,
                                );
                                self.v.rendering_old = false;
                            });
                        }
                    }
                }
                if inn >= 1. {
                    self.v.prev_page = None;
                    self.v.prev_route = None;
                }
            }
            ui.opacity = (1. - t) * chrome * slide_a * page_in * lang_alpha;
            let route = self.route.clone();
            page_scroll = self.page_view(
                ui,
                &route,
                p.as_deref(),
                body.translate(vec2(new_dx, new_dy + lang_slide)),
                insets,
                fade,
            );
            self.v.page_scroll = page_scroll;
            ui.opacity = 1.;
            if !over {
                self.draw_cover_morph(ui, Some(body), hero, p.is_some(), page_scroll)
            }
        });
        if over {
            let id = Id::new("flying-cover");
            let (layer, all) = (ctx.layer(id, Order::Window), ctx.screen);
            self.draw_cover_morph(&mut Ui::new(ctx, layer, id, all), None, hero, p.is_some(), page_scroll)
        }
        let spinner_alpha = if let Some(done) = self.v.loading_done {
            let v = ((ctx.time - done) / SPINNER_FADE).clamp(0., 1.) as f32;
            if v >= 1. {
                self.v.loading_done = None;
                self.v.loading_out_from = 0.;
                0.
            } else {
                ctx.request_repaint();
                self.v.loading_out_from * (1. - v * v * (3. - 2. * v))
            }
        } else if p.is_none() {
            if let Some(since) = self.v.loading_since {
                let v = ((ctx.time - since) / SPINNER_FADE).clamp(0., 1.) as f32;
                if v < 1. {
                    ctx.request_repaint();
                }
                1. - (1. - v).powi(3)
            } else {
                0.
            }
        } else {
            0.
        };
        if spinner_alpha > 0.002 && !ctx.theme.reduce_motion {
            region(ctx, "loading", body, |ui| {
                spinner(ui, body.center(), spinner_alpha)
            });
        }
    }
    /// The search field: debounced, opens pasted links, Enter keeps the query.
    pub fn search_box(&mut self, ui: &mut Ui, w: f32, hint: &str) {
        let submit = ui.ctx.input.key(Key::Enter) && !self.dj.editing && self.v.menu.is_none();
        // The icon and the margins of the field take 50 points.
        let short = fitted(ui, hint, &TextStyle::new(ui.ctx.theme.body_size), w - 50.);
        let hint = short.as_ref().map_or(hint, |t| t.as_str());
        let r = ui.add(TextEdit::new(&mut self.v.query).search().hint(hint).width(w));
        ui.ctx.access_label(r.id, tr("Search"));
        self.v.search_rect = r.rect;
        if std::mem::take(&mut self.v.focus_search) {
            ui.ctx.set_focus(Some(r.id));
            ui.ctx.request_repaint()
        }
        let had = std::mem::replace(&mut self.v.searching, r.focused);
        self.v.editing |= r.focused;
        if r.focused && !had && self.v.query.trim().is_empty() {
            self.v.search_history_open = true;
            self.refresh_history(ui.ctx.time, false)
        }
        if r.changed {
            self.v.search_history_open = false;
            self.v.search_at = Some(ui.ctx.time + 0.31)
        }
        let submit = submit && r.focused;
        if !submit && self.v.search_at.is_none_or(|at| ui.ctx.time < at) {
            return;
        }
        self.v.search_at = None;
        self.v.search_history_open = false;
        let q = self.v.query.trim().to_owned();
        if let Some(route) = Route::link(&q) {
            ui.ctx.set_focus(None);
            self.go(route)
        } else if q.is_empty() {
            if matches!(self.route, Route::Search(_)) {
                if !self.v.past.is_empty() {
                    self.history_back()
                } else {
                    self.switch(Route::home())
                }
            }
        } else if matches!(self.route, Route::Search(_)) {
            // Typing on refines the page in place, so Back leaves the search in one step.
            self.route = Route::Search(q.clone());
            self.v.transition = Transition::Reveal;
            self.v.transition_at = -1.;
            self.v.entered = -1.;
            let r = self.route.clone();
            self.ensure(&r)
        } else {
            self.go(Route::Search(q.clone()))
        }
        if submit {
            if !q.is_empty() {
                self.extra.remember(&q);
            }
            ui.ctx.set_focus(None)
        }
    }
    /// Floating Ctrl+F field shared by settings and playlists.
    pub fn playlist_find_bar(&mut self, ctx: &mut Context, panel: Rect, open: bool, alpha: f32) {
        let t = ctx.animate_bool(Id::new("playlist-find"), open, Tuning::SNAP);
        if t <= 0.001 && !open {
            return;
        }
        let mut p = Panel::new("playlist-find", panel)
            .presence(t)
            .order(Order::Window)
            .padding(4.)
            .corner(Corner::Capsule);
        if css::spotify() {
            p = p.material(Material {
                tint: Some(crate::spotify::raised_color()),
                shadow: 0.4,
                ..Material::REGULAR
            });
        }
        let mut close = false;
        p.show(ctx, |ui| {
            ui.opacity *= t * alpha;
            ui.enabled = open;
            let a = ui.available();
            let close_w = 32.;
            let close_rect = sub(a, a.width() - close_w - 2., (a.height() - close_w) * 0.5, close_w, close_w);
            let hint = if self.route == Route::Settings { tr("Find in settings") } else { tr("Find in playlist") };
            let count_text = (!self.v.playlist_find_query.trim().is_empty())
                .then_some(self.v.playlist_find_matches)
                .flatten()
                .map(|(matched, total)| format!("{matched} / {total}"));
            let count_w = count_text
                .as_deref()
                .map_or(0., |s| ui.ctx.measure(s, 12., Weight::Medium).x + 12.);
            let input_w = (a.width() - close_w - count_w - 8.).max(80.);
            let r = ui.in_rect("playlist-find-input", sub(a, 0., 0., input_w, a.height()), |ui| {
                ui.add(
                    TextEdit::new(&mut self.v.playlist_find_query)
                        .search()
                        .hint(hint)
                        .width(input_w),
                )
            });
            ui.ctx.access_label(r.id, hint);
            if std::mem::take(&mut self.v.playlist_find_focus) {
                ui.ctx.set_focus(Some(r.id));
                ui.ctx.request_repaint();
            }
            if r.changed {
                if self.route == Route::Settings {
                    self.v.settings_find = settings::Find::new(&self.v.playlist_find_query);
                } else {
                    self.v.playlist_find_scroll_top = true;
                }
            }
            self.v.playlist_find_typing = r.focused;
            self.v.editing |= r.focused;
            if let Some(s) = count_text.as_deref() {
                right(ui, sub(a, input_w, 0., count_w - 4., a.height()), s, 12., Weight::Medium, MUTED);
            }
            close = icon(ui, "playlist-find-close", close_rect, Icon::Close, tr("Close"), false);
        });
        if close {
            self.close_playlist_find(ctx);
        }
    }
    /// What was opened from the search before, below its field while that is empty.
    pub fn recent_searches(&mut self, ctx: &mut Context) {
        const LINE: f32 = 52.;
        const MAX_RECENT: usize = 5;
        let t = ctx.animate_bool(Id::new("recent-searches"), self.v.search_history_open, Tuning::SNAP);
        if t <= 0.001 && !self.v.search_history_open {
            return;
        }
        let field = self.v.search_rect;
        let mut items = self.history_items();
        items.truncate(MAX_RECENT);
        let w = field.width().clamp(380., 560.);
        let top = field.bottom() + 12.;
        let footer = if items.is_empty() { 0. } else { 44. };
        let tall = 32. + items.len().max(1) as f32 * LINE + footer + 24.;
        let x = (field.left() - 12.).clamp(self.look.gap, (ctx.screen.right() - w - self.look.gap).max(self.look.gap));
        let panel = rect(x, top, w, tall.min(ctx.screen.bottom() - top - self.look.gap));
        if self.v.search_history_open {
            let i = &ctx.input;
            let outside = i.pressed && i.pointer.is_some_and(|p| !panel.contains(p) && !field.contains(p));
            let left = !self.v.searching && !i.down && !i.pressed && !i.released;
            if outside || left || !i.focused || self.v.fullscreen {
                self.v.search_history_open = false
            }
        }
        let open = self.v.search_history_open;
        let loading = self.v.history_loading;
        let (mut gone, mut clear) = (None, false);
        let mut opened: Option<(RecentItem, Rect)> = None;
        Panel::new("recent-searches", panel).presence(t).order(Order::Window).padding(12.).corner(self.look.radius).show(ctx, |ui| {
            ui.opacity *= t;
            ui.enabled = open;
            ui.spacing = 0.;
            let a = row(ui, 32.);
            text(ui, sub(a, 8., 0., a.width() - 16., 28.), tr("Recent searches"), 14., Weight::Semibold, MUTED);
            if items.is_empty() {
                let a = row(ui, LINE);
                text(ui, sub(a, 8., 0., a.width() - 16., 32.), if loading { tr("Loading…") } else { tr("What you open from the search shows up here") }, 14., Weight::Regular, MUTED)
            } else {
                let h = ui.available_height() - footer;
                ScrollArea::new().id("recent").height(h).fade(4., 14.).show_rows(ui, LINE, items.len(), |ui, range| {
                    for i in range {
                        let item = &items[i];
                        let b = row(ui, LINE);
                        let title = item_title(&item.uri, &item.title);
                        let (r, _) = hit(ui, ("recent", &item.uri), b, title);
                        let inside = ui.ctx.input.pointer.is_some_and(|p| b.contains(p) && ui.clip.contains(p));
                        let h = ui.ctx.animate_bool(r.id.with("inside"), inside, Tuning::SNAP);
                        ui.painter().fill(b, 12., Color::white(0.08 * h));
                        let person = item.uri.starts_with("spotify:user:");
                        let round = item.kind == EntityKind::Artist || person || item.uri.starts_with("spotify:author:");
                        let art = sub(b, 6., 6., 40., 40.);
                        self.cover(ui, art, &item.art, round, if person { Icon::User } else { Icon::Music });
                        text(ui, sub(b, 58., 6., b.width() - 104., 22.), title, 14.5, Weight::Semibold, WHITE);
                        text(ui, sub(b, 58., 28., b.width() - 104., 18.), &i18n::subtitle(&item.subtitle), 12.5, Weight::Regular, MUTED);
                        let old = ui.opacity;
                        ui.opacity *= h;
                        if icon(ui, ("forget", &item.uri), sub(b, b.width() - 42., 9., 34., 34.), Icon::Close, tr("Remove from recent searches"), false) {
                            gone = Some(item.uri.clone())
                        } else if r.clicked() {
                            opened = Some((item.clone(), art))
                        }
                        ui.opacity = old;
                    }
                });
                let a = sub(ui.available(), 0., 8., ui.available_width(), 32.);
                let clear_w = button_width(ui, tr("Clear"), 13., 28., 64.);
                clear = chip(ui, "clear", sub(a, 6., 0., clear_w, 32.), tr("Clear"), 13., false)
            }
        });
        if let Some(uri) = gone {
            self.remove_history_item(&uri)
        }
        if clear {
            self.clear_history()
        }
        if let Some((item, from)) = opened {
            ctx.set_focus(None);
            match Route::link(&item.uri) {
                Some(route) => {
                    let round = item.kind == EntityKind::Artist;
                    if !self.morph_open_overlay(route.clone(), item.art, round, Icon::Music, from) {
                        self.go(route)
                    }
                }
                None => self.go(Route::Search(item.title)),
            }
        }
    }
    pub fn history_buttons(&mut self, ui: &mut Ui, a: Rect) {
        let w = a.width() * 0.5;
        for (i, ic, label, on) in [(0., Icon::ChevronLeft, "Back", !self.v.past.is_empty()), (1., Icon::ChevronRight, "Forward", !self.v.forward.is_empty())] {
            let b = sub(a, i * w, 0., w, a.height());
            if !on {
                ui.painter().icon(b.center(), 19., ic, Color::white(0.26))
            } else if icon(ui, label, b, ic, tr(label), false) {
                if i == 0. { self.history_back() } else { self.history_forward() }
            }
        }
    }
    /// The listener's picture, which opens the settings.
    pub fn me(&mut self, ui: &mut Ui, a: Rect) {
        let (r, h) = hit(ui, "me", a, tr("Profile and settings"));
        let art = match self.pages.get(&Route::Profile).map(AsRef::as_ref) {
            Some(Page::Profile(p)) => p.avatar.clone(),
            _ => ImageSet::default(),
        };
        self.cover(ui, a, &art, true, Icon::User);
        let on = self.route == Route::Settings;
        ui.painter().stroke(a.expand(2.), Corner::Capsule, 1.5, Color::white(h * 0.8).lerp(accent_color(), on as u8 as f32));
        if r.hovered && self.v.rail {
            beside(ui, r.id, a, tr("Profile and settings"))
        } else if r.hovered {
            tooltip(ui.ctx, r.id, a, tr("Profile and settings"))
        }
        if r.clicked() {
            if self.route != Route::Settings {
                self.v.next_transition = Some(Transition::SlideX(1.0));
            }
            self.go(Route::Settings)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_library_stops_at_its_limits_and_folds_below_them() {
        assert_eq!(shelf_at(350., 900.), Some(350.));
        assert_eq!(shelf_at(2000., 900.), Some(900.), "never up to the right side of the window");
        assert_eq!(shelf_at(2000., 279.9), Some(SHELF_MIN), "the smallest window has room for the narrowest one");
        assert_eq!(shelf_at(200., 900.), Some(SHELF_MIN));
        assert_eq!(shelf_at(150., 900.), None);
        assert_eq!(shelf_at(-40., 900.), None);
    }

    #[test]
    fn the_right_side_panel_stays_within_bounds() {
        assert_eq!(inspector_at(380., 900.), 380.);
        assert_eq!(inspector_at(120., 900.), INSPECTOR_MIN);
        assert_eq!(inspector_at(900., 900.), INSPECTOR_MAX);
        assert_eq!(inspector_at(500., 420.), 420., "clamps to remaining room when window is tighter");
        assert_eq!(inspector_at(500., 200.), INSPECTOR_MIN, "never shrinks below minimum width");
    }

    #[test]
    fn hover_sidebar_reveals_on_left_edge_and_hides_after_grace_delay() {
        // Closed + pointer in middle -> stays closed
        let (open, leave, _) = step_hover_sidebar(false, None, Some(vec2(500., 400.)), 40., 800., 300., false, false, 1.0);
        assert!(!open && leave.is_none());

        // Closed + pointer at left edge -> opens immediately
        let (open, leave, _) = step_hover_sidebar(false, None, Some(vec2(8., 400.)), 40., 800., 300., false, false, 1.0);
        assert!(open && leave.is_none());

        // Open + pointer inside sidebar -> stays open with no leave timer
        let (open, leave, _) = step_hover_sidebar(true, Some(1.0), Some(vec2(240., 400.)), 40., 800., 300., false, false, 1.1);
        assert!(open && leave.is_none());

        // Open + pointer leaves -> stays open during grace window, schedules wakeup
        let (open, leave, wake) = step_hover_sidebar(true, None, Some(vec2(500., 400.)), 40., 800., 300., false, false, 2.0);
        assert!(open && leave == Some(2.0) && wake.is_some());

        // Open + pointer still away past grace delay -> closes
        let (open, leave, wake) = step_hover_sidebar(true, Some(2.0), Some(vec2(500., 400.)), 40., 800., 300., false, false, 2.25);
        assert!(!open && leave.is_none() && wake.is_none());

        // Open + context menu active while pointer moves away -> stays pinned open
        let (open, leave, _) = step_hover_sidebar(true, None, Some(vec2(500., 400.)), 40., 800., 300., false, true, 3.0);
        assert!(open && leave.is_none());
    }
}
