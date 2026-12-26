//! Native right-hand Friend Activity panel matching Spotify / Spotifast.
use super::*;
use mystify_core::friends::{format_activity_age, is_listening_now, FriendActivity, FriendContextKind};

const FRIENDS_REFRESH_INTERVAL: Duration = Duration::from_secs(15);

impl Desk {
    /// Triggers a background fetch of the listener's Friend Activity feed.
    pub fn refresh_friends(&mut self, force: bool) {
        if self.friends_loading {
            return;
        }
        if !force {
            if let Some(at) = self.friends_loaded_at {
                if at.elapsed() < FRIENDS_REFRESH_INTERVAL {
                    return;
                }
            }
        }
        self.friends_loading = true;
        if force {
            self.friends_error = None;
        }
        self.jobs.load_friends();
    }

    /// Renders the Friend Activity list inside the right side panel.
    pub fn friends_pane(&mut self, ui: &mut Ui) {
        let now_ms = session::now_ms();
        if self.v.pane == Pane::Friends {
            match self.friends_loaded_at {
                None if !self.friends_loading => self.refresh_friends(false),
                Some(at) if at.elapsed() >= FRIENDS_REFRESH_INTERVAL && !self.friends_loading => {
                    self.refresh_friends(false);
                }
                Some(at) if !self.friends_loading => {
                    let wait = FRIENDS_REFRESH_INTERVAL
                        .saturating_sub(at.elapsed())
                        .max(Duration::from_millis(200));
                    ui.ctx.request_repaint_after(wait);
                }
                _ => {}
            }
        }

        if self.friends_loading && self.friends.is_empty() {
            state(ui, Icon::User, tr("Loading friend activity"), tr("Fetching what your friends are playing"), None);
            return;
        }

        if let Some(err) = self.friends_error.clone() {
            if self.friends.is_empty() {
                state(
                    ui,
                    Icon::Warning,
                    tr("Could not load friend activity"),
                    &err,
                    None,
                );
                let retry = row(ui, 36.);
                let b = sub(retry, (retry.width() - 120.) * 0.5, 0., 120., 32.);
                let (r, h) = hit(ui, "friends-retry", b, tr("Try again"));
                ui.painter().fill(b, Corner::Capsule, Color::white(0.10 + 0.08 * h));
                center(ui, b, tr("Try again"), 12.5, Weight::Semibold, WHITE);
                if r.clicked() {
                    self.refresh_friends(true);
                }
                return;
            }
        }

        if self.friends.is_empty() {
            state(
                ui,
                Icon::User,
                tr("No friend activity yet"),
                tr("Friends who share their listening activity appear here"),
                None,
            );
            return;
        }

        let list = self.friends.clone();
        ScrollArea::new().id("friends-scroll").fade(6., 28.).show(ui, |ui| {
            ui.spacing = 4.;
            for (idx, friend) in list.iter().enumerate() {
                self.friend_row(ui, idx, friend, now_ms);
            }
        });
    }

    fn friend_row(&mut self, ui: &mut Ui, idx: usize, friend: &FriendActivity, now_ms: u64) {
        let a = row(ui, 68.);
        let row_hovered = ui.ctx.input.pointer.is_some_and(|p| a.contains(p));
        if row_hovered {
            ui.painter().fill(a, 10., Color::white(0.045));
        }

        // Circular avatar on the left (42x42) -> opens friend's profile.
        let avatar_rect = sub(a, 6., 13., 42., 42.);
        let art = if !friend.user.image_url.is_empty() {
            ImageSet {
                sources: vec![ImageSource {
                    url: friend.user.image_url.clone(),
                    width: Some(128),
                    height: Some(128),
                }],
            }
        } else {
            ImageSet::default()
        };
        self.cover(ui, avatar_rect, &art, true, Icon::User);
        if !friend.user.uri.is_empty() {
            let (avatar_r, _) = hit(ui, ("friend-avatar", idx), avatar_rect, &friend.user.name);
            if avatar_r.clicked() {
                self.visit(Route::User(friend.user.uri.clone()));
            }
        }

        let text_x = 58.;
        let right_reserve = 56.;
        let text_w = (a.width() - text_x - right_reserve).max(60.);

        // Line 1: Display name (-> friend profile) + static equalizer or relative age.
        let name_w = ui
            .ctx
            .measure(&friend.user.name, 13.2, Weight::Semibold)
            .x
            .min(text_w)
            .max(24.);
        let name_rect = sub(a, text_x, 9., name_w, 18.);
        let name_color = if !friend.user.uri.is_empty() {
            let (name_r, name_h) = hit(ui, ("friend-name", idx), name_rect, &friend.user.name);
            if name_r.clicked() {
                self.visit(Route::User(friend.user.uri.clone()));
            }
            WHITE.lerp(accent_color(), name_h * 0.65)
        } else {
            WHITE
        };
        text(ui, name_rect, &friend.user.name, 13.2, Weight::Semibold, name_color);

        if friend.playing || is_listening_now(friend.timestamp, now_ms) {
            const LEVELS: [f32; 4] = [0.6, 1.0, 0.45, 0.8];
            let base_x = a.right() - 24.;
            let base_y = a.top() + 24.;
            let mut p = ui.painter();
            for (bar, level) in LEVELS.into_iter().enumerate() {
                let bh = 12. * level;
                let bx = base_x + bar as f32 * 4.2;
                p.fill(rect(bx, base_y - bh, 2.4, bh), Corner::Capsule, accent_color());
            }
        } else {
            let age = format_activity_age(friend.timestamp, now_ms);
            if !age.is_empty() {
                let aw = ui.ctx.measure(&age, 11.2, Weight::Regular).x + 6.;
                text(
                    ui,
                    sub(a, a.width() - aw - 4., 10., aw, 16.),
                    &age,
                    11.2,
                    Weight::Regular,
                    muted_color(),
                );
            }
        }

        // Line 2: Track title (-> track/album) • Artist (-> artist).
        let line2_w = (a.width() - text_x - 8.).max(60.);
        let has_track = !friend.track.name.is_empty();
        let has_artist = !friend.track.artist_name.is_empty();
        let mut cursor_x = text_x;
        let mut remaining_w = line2_w;

        if has_track {
            let max_track_w = if has_artist {
                (line2_w * 0.65).max(40.)
            } else {
                line2_w
            };
            let track_w = ui
                .ctx
                .measure(&friend.track.name, 12., Weight::Regular)
                .x
                .min(max_track_w)
                .max(16.);
            let track_rect = sub(a, cursor_x, 28., track_w, 17.);
            let track_route = Route::link(&friend.track.uri)
                .or_else(|| Route::link(&friend.track.album_uri));
            let track_color = if let Some(route) = track_route {
                let (track_r, track_h) = hit(ui, ("friend-track", idx), track_rect, &friend.track.name);
                if track_r.clicked() {
                    self.visit(route);
                }
                muted_color().lerp(WHITE, track_h)
            } else {
                muted_color()
            };
            text(ui, track_rect, &friend.track.name, 12., Weight::Regular, track_color);
            cursor_x += track_w;
            remaining_w = (line2_w - (cursor_x - text_x)).max(0.);
        }

        if has_track && has_artist && remaining_w > 18. {
            let sep = " • ";
            let sep_w = ui.ctx.measure(sep, 12., Weight::Regular).x;
            text(ui, sub(a, cursor_x, 28., sep_w, 17.), sep, 12., Weight::Regular, muted_color());
            cursor_x += sep_w;
            remaining_w = (remaining_w - sep_w).max(0.);
        }

        if has_artist && remaining_w > 12. {
            let artist_w = ui
                .ctx
                .measure(&friend.track.artist_name, 12., Weight::Regular)
                .x
                .min(remaining_w)
                .max(12.);
            let artist_rect = sub(a, cursor_x, 28., artist_w, 17.);
            let artist_color = if let Some(route) = Route::link(&friend.track.artist_uri) {
                let (artist_r, artist_h) =
                    hit(ui, ("friend-artist", idx), artist_rect, &friend.track.artist_name);
                if artist_r.clicked() {
                    self.visit(route);
                }
                muted_color().lerp(WHITE, artist_h)
            } else {
                muted_color()
            };
            text(
                ui,
                artist_rect,
                &friend.track.artist_name,
                12.,
                Weight::Regular,
                artist_color,
            );
        }

        // Line 3: Context icon + playlist/album/artist name (-> context, except friend's Liked Songs).
        if !friend.context.name.is_empty() {
            let ctx_icon = match friend.context.kind {
                FriendContextKind::Playlist => Icon::Library,
                FriendContextKind::Album => Icon::Music,
                FriendContextKind::Artist => Icon::User,
                FriendContextKind::Other => Icon::Music,
            };
            let ctx_max_w = (a.width() - text_x - 24.).max(40.);
            let ctx_w = ui
                .ctx
                .measure(&friend.context.name, 11.3, Weight::Regular)
                .x
                .min(ctx_max_w)
                .max(16.);
            let ctx_rect = sub(a, text_x + 16., 45., ctx_w, 16.);
            let ctx_route = if friend.context.uri.starts_with("spotify:collection:") {
                None
            } else {
                Route::link(&friend.context.uri)
            };
            let ctx_color = if let Some(route) = ctx_route {
                let (ctx_r, ctx_h) = hit(ui, ("friend-ctx", idx), ctx_rect, &friend.context.name);
                if ctx_r.clicked() {
                    self.visit(route);
                }
                muted_color().lerp(WHITE, ctx_h)
            } else {
                muted_color()
            };
            ui.painter()
                .icon(vec2(a.left() + text_x + 6., a.top() + 53.), 12., ctx_icon, ctx_color);
            text(ui, ctx_rect, &friend.context.name, 11.3, Weight::Regular, ctx_color);
        }
    }
}
