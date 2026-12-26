//! What happens once something in a menu was chosen.
use super::*;

impl Desk {
    /// Goes on with the playlist picker of a song's menu.
    pub(super) fn pick(&mut self, ctx: &mut Context, m: Menu, action: PickAction) {
        match action {
            PickAction::Back => {
                if let Some(Submenu::Pick(pick)) = self.v.submenu.as_mut() {
                    pick.folder = None;
                    pick.items = None;
                    pick.loading = false;
                    pick.error = None;
                    pick.query.clear();
                    pick.focus = true;
                }
                self.v.menu = Some(m);
            }
            PickAction::OpenFolder(folder) => {
                let request = if let Some(Submenu::Pick(pick)) = self.v.submenu.as_mut() {
                    pick.request += 1;
                    pick.request
                } else {
                    1
                };
                self.open_pick_folder(folder, request);
                self.v.menu = Some(m);
            }
            PickAction::Add(item, track) => {
                self.v.submenu = None;
                ctx.set_focus(None);
                if item.kind == LibraryKind::LikedSongs {
                    if !self.saved(&track.uri) {
                        self.like(ctx, &track);
                    } else {
                        ctx.toast(Some(Icon::Info), tr("Already in Liked Songs"));
                    }
                } else {
                    let route = Route::item(&item.uri);
                    self.ensure(&route);
                    self.popup(ctx, PlaylistAdd(item, Box::new(track), AddCheck::Checking));
                    self.poll_playlist_add(ctx);
                }
            }
            PickAction::Create(track) => {
                self.v.create_add_track = Some(track);
                self.v.submenu = None;
                self.popup(
                    ctx,
                    Edit {
                        uri: String::new(),
                        name: String::new(),
                        desc: String::new(),
                        folder: false,
                    },
                );
            }
        }
    }

    /// Does what was chosen in a menu. `song` is the one the menu belongs to.
    pub(super) fn perform(&mut self, ctx: &mut Context, d: Do, song: Option<&Track>) {
        match d {
            Do::Change(Change::Like(t, _)) => self.like(ctx, &t),
            Do::Change(c) => self.change(ctx, c),
            Do::Open(r) => self.go(r),
            Do::Copy(u) => copy(ctx, &u),
            Do::CopyText { text, toast } => {
                ctx.copy_text(text);
                ctx.toast(Some(Icon::Check), tr(toast));
            }
            Do::Share(u) => copy(ctx, &u),
            Do::OpenUrl(u) => ctx
                .host_commands
                .push(rust_glass::context::HostCommand::OpenUrl(u)),
            Do::Play(r) => self.play_route(ctx, r),
            Do::QueueCollection(r) => self.queue_route(ctx, r),
            Do::Pin(u, on) => self.change(ctx, Change::Pin(u, on)),
            Do::Next(menu) => self.popup(ctx, menu),
            Do::Edit(u) => {
                if let Some(Page::List(p)) = self.pages.get(&Route::item(&u)).map(AsRef::as_ref)
                {
                    self.popup(
                        ctx,
                        Edit {
                            uri: u,
                            name: p.title.clone(),
                            desc: p.description.clone(),
                            folder: false,
                        },
                    )
                } else {
                    self.go(Route::item(&u));
                    self.v.edit_when_ready = Some(u)
                }
            }
            Do::PlayOnce => {
                if let Some(t) = self.playable(ctx, song) {
                    self.play_once(ctx, t);
                }
            }
            Do::ShuffleMode(mode) => {
                self.select_shuffle_mode(mode);
                if self.remote_target().is_some() {
                    ctx.toast(Some(Icon::Info), tr("Shuffle style applies on this computer."));
                } else if !self.audio.shuffle {
                    ctx.toast(Some(Icon::Shuffle), tr("Style saved. Click Shuffle to turn it on."));
                }
            }
            Do::Snooze(days) => {
                if let Some(t) = song {
                    self.snooze_song(ctx, t, days);
                }
            }
            Do::FavoriteArtist(uri, name) => self.toggle_favorite_artist(ctx, uri, name),
            Do::PlayTrack => {
                if let Some(t) = self.playable(ctx, song) {
                    self.single(t)
                }
            }
            Do::Queue(next) => {
                if let Some(t) = self.playable(ctx, song) {
                    self.queue_track_active(t, next);
                    ctx.toast(Some(Icon::Queue), if next { tr("Playing next") } else { tr("Added to queue") });
                }
            }
            Do::Sleep(choice) => match choice {
                SleepChoice::Minutes(minutes) => self.set_sleep_minutes(ctx, minutes),
                SleepChoice::EndOfTrack => self.set_sleep_end_of_track(ctx),
                SleepChoice::Cancel => self.clear_sleep(Some(ctx)),
            },
            Do::Radio { label, context, seed } => self.start_radio(ctx, label, context, seed),
            Do::Discover(seed) => self.start_discover(ctx, seed),
            Do::BlockArtist { uri, name, blocked } => self.block_artist(ctx, uri, &name, blocked),
            Do::Credits(track) => self.open_credits(ctx, *track),
            Do::Cover(u) => self.choose_playlist_cover(ctx, &u),
            Do::CoverReset(u) => self.set_playlist_cover(ctx, &u, None),
            Do::Download(u) => self.start_download(ctx, &u),
            Do::DownloadCancel(u) => self.cancel_download(ctx, &u),
            Do::DownloadRemove(u) => self.remove_download(ctx, &u),
            Do::Export {
                tracks,
                source,
                pick,
            } => {
                if pick {
                    self.pick_download_folder(
                        ctx,
                        Some(offline::ExportPick { tracks, source }),
                    );
                } else {
                    self.start_export(ctx, tracks, source, None);
                }
            }
            Do::ExportCancel => self.cancel_export(ctx),
            Do::Extension(run, id) => self.extensions.press_menu(run, id),
            Do::EditProfile(u) => self.open_profile_edit(ctx, &u),
            Do::CopyProfile(u) => {
                ctx.copy_text(profile_link(&u));
                ctx.toast(Some(Icon::Copy), tr("Link copied"))
            }
            Do::SelectTracks(uri) => {
                self.v.selecting = true;
                self.v.selection_uri = canonical_uri(&uri);
                self.v.selected_tracks.clear();
                self.v.selection_anchor = None;
                ctx.request_repaint();
            }
        }
    }

    /// The song, unless it is unavailable or its artist is blocked, which the listener is told.
    fn playable<'a>(&self, ctx: &mut Context, song: Option<&'a Track>) -> Option<&'a Track> {
        let song = song?;
        if !song.is_playable() {
            ctx.toast(Some(Icon::Info), tr("This song is not available."));
            return None;
        }
        if self.track_blocked(song) {
            ctx.toast(Some(Icon::Warning), tr("This artist is blocked."));
            return None;
        }
        Some(song)
    }

    fn start_radio(&mut self, ctx: &mut Context, label: String, context: String, seed: String) {
        let seed = if !seed.is_empty() {
            seed
        } else {
            self.audio
                .now_playing
                .as_ref()
                .filter(|t| {
                    t.uri == context || t.artists.iter().any(|a| a.uri == context)
                })
                .map(|t| t.uri.clone())
                .unwrap_or_default()
        };
        self.v.radio_seq = self.v.radio_seq.wrapping_add(1);
        let request = self.v.radio_seq;
        self.jobs.radio(label, context, seed, request);
        ctx.toast(Some(Icon::Music), tr("Starting radio…"));
    }

    fn block_artist(&mut self, ctx: &mut Context, uri: String, name: &str, blocked: bool) {
        if blocked {
            if !self.extra.blocked_artists.contains(&uri) {
                self.extra.blocked_artists.push(uri);
            }
            ctx.toast(
                Some(Icon::Info),
                &tf("{name} won't be played", &[("name", name)]),
            );
        } else {
            self.extra.blocked_artists.retain(|u| u != &uri);
            ctx.toast(
                Some(Icon::Info),
                &tf("{name} can be played again", &[("name", name)]),
            );
        }
        self.player
            .set_blocked_artists(self.extra.blocked_artists.clone());
        if blocked
            && self
                .audio
                .now_playing
                .as_ref()
                .is_some_and(|t| self.track_blocked(t))
        {
            let has_next = self
                .audio
                .upcoming
                .iter()
                .any(|u| !self.track_blocked(&u.track));
            if has_next {
                self.skip(1);
            } else if self.audio.is_playing() {
                self.player.send(PlayerCommand::SetPaused(true));
            }
        }
        self.save();
    }

    /// A dismissed dialog never schedules a write, even if its page arrives later.
    pub fn poll_playlist_add(&mut self, ctx: &mut Context) {
        if self.v.menu_exit.is_some() { return; }
        let Some(PlaylistAdd(item, track, AddCheck::Checking)) = &self.v.menu else { return };
        // The menu handles clicks after this poll. Give Cancel and Escape priority
        // if the load finishes in the same frame as the user's input.
        if ctx.time > self.v.menu_time && (ctx.input.down || ctx.input.released || ctx.input.keys.iter().any(|(key, _)| *key == Key::Escape)) {
            ctx.request_repaint();
            return;
        }
        let route = Route::item(&item.uri);
        let result = match self.pages.get(&route).map(AsRef::as_ref) {
            _ if self.loading.contains_key(&route) && ctx.time - self.v.menu_time < 12. => {
                ctx.request_repaint_after(Duration::from_millis(400));
                return;
            }
            Some(Page::List(l)) => check_add(l, &track.uri),
            _ => AddCheck::Incomplete,
        };
        if result == AddCheck::Ready {
            if let Some(PlaylistAdd(item, track, _)) = self.v.menu.take() {
                self.change(ctx, Change::Add(item.uri, *track, item.name));
            }
        } else if let Some(PlaylistAdd(_, _, status)) = &mut self.v.menu {
            *status = result;
        }
        ctx.request_repaint();
    }

    fn open_pick_folder(&mut self, folder: LibraryItem, request: u64) {
        if let Some(Submenu::Pick(pick)) = self.v.submenu.as_mut() {
            pick.folder = Some(folder);
            pick.items = None;
            pick.loading = true;
            pick.error = None;
            pick.query.clear();
            pick.request = request;
            pick.focus = true;
        }
        if let Some(Submenu::Pick(pick)) = self.v.submenu.as_ref() {
            if let Some(folder) = &pick.folder {
                self.jobs.library_folder(folder.uri.clone(), request);
            }
        }
    }
}
