//! Native right-hand Friend Activity panel matching Spotify / Spotifast.
use super::*;
use mystify_core::friends::{format_activity_age, is_listening_now, FriendActivity, FriendContextKind};

const FRIENDS_REFRESH_INTERVAL: Duration = Duration::from_secs(60);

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
        let refresh_due = self
            .friends_loaded_at
            .is_some_and(|at| at.elapsed() >= FRIENDS_REFRESH_INTERVAL);
        if (self.friends_loaded_at.is_none() || refresh_due) && !self.friends_loading {
            self.refresh_friends(false);
        }

        let head = row(ui, 30.);
        text(
            ui,
            sub(head, 4., 0., (head.width() - 40.).max(80.), 30.),
            tr("Listening activity"),
            15.,
            Weight::Bold,
            WHITE,
        );
        if icon(
            ui,
            "friends-refresh",
            sub(head, head.width() - 32., 0., 30., 30.),
            Icon::Repeat,
            tr("Refresh"),
            self.friends_loading,
        ) {
            self.refresh_friends(true);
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
        let (r, h) = hit(ui, ("friend-row", idx), a, &friend.user.name);
        if h > 0.01 {
            ui.painter().fill(a, 10., Color::white(0.055 * h));
        }

        // Circular avatar on the left (42x42).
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

        let text_x = 58.;
        let right_reserve = 56.;
        let text_w = (a.width() - text_x - right_reserve).max(60.);

        // Line 1: Display name + animated equalizer (now) or relative age.
        text(
            ui,
            sub(a, text_x, 9., text_w, 18.),
            &friend.user.name,
            13.2,
            Weight::Semibold,
            WHITE,
        );
        if is_listening_now(friend.timestamp, now_ms) {
            let base_x = a.right() - 22.;
            let base_y = a.top() + 24.;
            let t = ui.ctx.time;
            let heights = [
                5. + ((t * 5.2 + idx as f64).sin().abs() as f32) * 7.,
                4. + ((t * 6.4 + 1.3 + idx as f64).sin().abs() as f32) * 9.,
                5. + ((t * 4.7 + 2.6 + idx as f64).sin().abs() as f32) * 6.,
            ];
            let mut p = ui.painter();
            for (bar, bh) in heights.into_iter().enumerate() {
                let bx = base_x + bar as f32 * 4.5;
                p.fill(rect(bx, base_y - bh, 2.8, bh), Corner::Capsule, accent_color());
            }
            ui.ctx.request_repaint();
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

        // Line 2: Track title and artist.
        let track_line = if friend.track.artist_name.is_empty() {
            friend.track.name.clone()
        } else if friend.track.name.is_empty() {
            friend.track.artist_name.clone()
        } else {
            format!("{} • {}", friend.track.name, friend.track.artist_name)
        };
        let track_color = muted_color().lerp(WHITE, h);
        text(
            ui,
            sub(a, text_x, 28., (a.width() - text_x - 8.).max(60.), 17.),
            &track_line,
            12.,
            Weight::Regular,
            track_color,
        );

        // Line 3: Context icon + playlist/album/artist name.
        if !friend.context.name.is_empty() {
            let ctx_icon = match friend.context.kind {
                FriendContextKind::Playlist => Icon::Library,
                FriendContextKind::Album => Icon::Music,
                FriendContextKind::Artist => Icon::User,
                FriendContextKind::Other => Icon::Music,
            };
            ui.painter()
                .icon(vec2(a.left() + text_x + 6., a.top() + 53.), 12., ctx_icon, muted_color());
            text(
                ui,
                sub(a, text_x + 16., 45., (a.width() - text_x - 24.).max(40.), 16.),
                &friend.context.name,
                11.3,
                Weight::Regular,
                muted_color(),
            );
        }

        // Clicking a friend row opens their context (or user profile if context is empty).
        if r.clicked() {
            if let Some(route) = Route::link(&friend.context.uri) {
                self.visit(route);
            } else if !friend.user.uri.is_empty() {
                self.visit(Route::User(friend.user.uri.clone()));
            }
        }
    }
}
