//! What the background jobs have to say, and what becomes of it.
use super::*;

impl Desk {
    pub(super) fn handle(&mut self, ctx: &mut Context, event: Event) {
        match event {
            Event::Outputs(list) => self.v.outputs = Some(list),
            Event::Account(plan, market) => {
                self.v.plan = plan;
                self.v.market = market;
                if self.dj_access != Some(true) && !cfg!(test) {
                    self.jobs.dj_access()
                }
            }
            Event::DjAccess(Some(allowed)) => self.set_dj_access(allowed),
            Event::DjAccess(None) => (),
            Event::Saved(u, rev, value) => {
                if rev == self.v.revision {
                    self.v.membership.insert(u, value);
                }
            }
            Event::SearchMore(r, group, offset, result) => self.search_more_loaded(ctx, r, group, offset, result),
            Event::Known(r, id, page) => self.page_known(ctx, r, id, page),
            Event::Page(r, id, result) => self.page_loaded(ctx, r, id, result),
            Event::Art(u, img, cached) => self.art.insert_with(ctx, u, img, cached),
            Event::Canvas(u, token, result) => self.canvas_found(ctx, &u, token, result),
            Event::Movie(u, token, frames) => self.canvas_decoded(ctx, &u, token, frames),
            Event::History(searches) => {
                if let Some(s) = searches {
                    self.v.history_searches = s;
                }
                self.v.history_loading = false;
                self.v.history_at = ctx.time;
            }
            Event::Changed(result) => self.finish_change(ctx, result),
            Event::Picked(Some(path)) => self.add_folder(path),
            Event::Picked(None) => (),
            Event::Scanned(ok) => self.scanned(ctx, ok),
            Event::Cache(b) => {
                self.v.cache_bytes = b;
                if b.is_none() {
                    ctx.toast(Some(Icon::Warning), tr("Couldn’t access the audio cache"))
                }
            }
            Event::ArtistYear(uri, year) => {
                self.v.artist_years.insert(uri, year);
            }
            Event::Radio(label, context, request, result) => self.radio_loaded(ctx, &label, &context, request, result),
            Event::Discover(request, result) => self.discover_loaded(ctx, request, result),
            Event::LibraryFolder(folder, request, result) => self.folder_loaded(ctx, &folder, request, result),
            Event::Readings(uri, found) => {
                self.v.readings.insert(uri, Some(Arc::new(found)));
                ctx.request_repaint()
            }
            Event::Credits(uri, result) => self.credits_loaded(ctx, &uri, result),
            Event::ConnectTracks(requested, tracks) => self.remote_tracks_loaded(requested, tracks),
            Event::ExtensionTracks(run, id, tracks, to) => self.extension_tracks(run, id, tracks, to),
            Event::PickedExtension(Some(path)) => self.install_extension(ctx, std::path::Path::new(&path)),
            Event::PickedExtension(None) => (),
            Event::PickedBackground(Some(path)) => self.set_custom_background(ctx, Some(&path)),
            Event::PickedBackground(None) => (),
            Event::PickedTheme(Some(path)) => self.install_theme(ctx, std::path::Path::new(&path)),
            Event::PickedTheme(None) => (),
            Event::PictureShared(result) => self.picture_shared(ctx, result),
            Event::DownloadProgress(uri, title, done, total) => self.download_progress(ctx, &uri, &title, done, total),
            Event::DownloadDone(uri, outcome) => self.download_done(ctx, &uri, outcome),
            Event::ExportProgress(id, title, done, total) => self.export_progress(ctx, id, &title, done, total),
            Event::ExportDone(id, outcome) => self.export_done(ctx, id, outcome),
            Event::PickedDownloadFolder(path) => self.picked_download_folder(ctx, path),
            Event::ProfileSaved(username, name, result) => self.profile_saved(ctx, &username, &name, result),
            Event::Friends(result) => {
                self.friends_loading = false;
                self.friends_loaded_at = Some(Instant::now());
                match result {
                    Ok(list) => {
                        self.friends = list;
                        self.friends_error = None;
                    }
                    Err(err) => {
                        self.friends_error = Some(err);
                    }
                }
                ctx.request_repaint();
            }
        }
    }

    fn search_more_loaded(
        &mut self,
        ctx: &mut Context,
        r: Route,
        group: SearchGroup,
        offset: u64,
        result: Result<SearchData, &'static str>,
    ) {
        let key = (r, group);
        self.v.search_loading.remove(&key);
        match result {
            Ok(more) => {
                // Skip a reply for a page that was loaded again since.
                if let Some(page) = self.pages.get_mut(&key.0).filter(|p| {
                    matches!(p.as_ref(), Page::Search(s) if s.next.get(&group) == Some(&offset))
                }) {
                    let page = Arc::make_mut(page);
                    if let Page::Search(s) = page {
                        s.extend(group, more);
                        if group == SearchGroup::Playlists {
                            apply_playlist_covers(page, &self.extra.playlist_covers);
                        }
                    }
                }
            }
            Err(e) => {
                self.v.search_errors.insert(key, e);
            }
        }
        ctx.request_repaint();
    }

    /// An earlier copy of a page, shown until the current one is here.
    fn page_known(&mut self, ctx: &mut Context, r: Route, id: u64, page: Page) {
        if self.loading.get(&r) != Some(&id) || self.pages.contains_key(&r) {
            return;
        }
        match &page {
            Page::Profile(user) => self.art.preload_avatar(ctx, &self.jobs, &user.avatar, self.extra.artwork),
            Page::List(l) if r.uri() == LIKED => self.remember_likes(l),
            _ => (),
        }
        self.v.stale.insert(r.clone());
        self.show_page(ctx, r, Arc::new(page));
        ctx.request_repaint();
    }

    fn page_loaded(
        &mut self,
        ctx: &mut Context,
        r: Route,
        id: u64,
        result: Result<Arc<Page>, &'static str>,
    ) {
        if self.loading.get(&r) != Some(&id) {
            return;
        }
        self.loading.remove(&r);
        let foreseen = self.v.foreseen.remove(&r);
        let stale = self.v.stale.remove(&r);
        match result {
            Ok(_) if r == self.route && matches!(r, Route::Home(_)) && self.pages.contains_key(&r) && !stale => {
                self.v.loading_since = None;
            }
            Ok(page) => self.page_ready(ctx, r, page),
            Err(e) => self.page_failed(ctx, r, e, foreseen, stale),
        }
    }

    fn page_ready(&mut self, ctx: &mut Context, r: Route, page: Arc<Page>) {
        match page.as_ref() {
            Page::Artist(_) | Page::Album(_) | Page::Show(..) | Page::Episode(_) => self.check_saved(r.uri()),
            Page::List(l) => {
                if l.owner != "You" && l.uri != LIKED {
                    self.check_saved(&l.uri)
                }
                if r.uri() == LIKED {
                    self.remember_likes(l)
                }
            }
            Page::Profile(user) => {
                self.art.preload_avatar(ctx, &self.jobs, &user.avatar, self.extra.artwork);
                if self.jobs.user != user.username && !user.username.is_empty() {
                    self.jobs.user = user.username.clone();
                    self.reload(Route::library())
                }
            }
            _ => (),
        }
        self.forget_old_pages();
        if self.route == r && self.v.edit_when_ready.as_deref() == Some(r.uri()) {
            self.v.edit_when_ready = None;
            if let Page::List(l) = page.as_ref() {
                if l.owner == "You" {
                    self.popup(
                        ctx,
                        menus::Menu::Edit {
                            uri: l.uri.clone(),
                            name: l.title.clone(),
                            desc: l.description.clone(),
                            folder: false,
                        },
                    );
                }
            }
        }
        self.show_page(ctx, r, page);
    }

    fn page_failed(&mut self, ctx: &mut Context, r: Route, error: &'static str, foreseen: bool, stale: bool) {
        if self.v.edit_when_ready.as_deref() == Some(r.uri()) {
            self.v.edit_when_ready = None;
        }
        // Home does without them.
        if r == Route::Releases {
            return;
        }
        let current = r == self.route;
        let shown = self.pages.contains_key(&r);
        if shown && (current || !stale) {
            ctx.toast(
                Some(Icon::Warning),
                tr("Couldn’t refresh. Showing the previous result."),
            )
        }
        if current {
            self.v.loading_out_from = self.spinner_opacity(ctx.time);
            self.v.loading_since = None;
            self.v.loading_done = Some(ctx.time);
        }
        // A page nobody asked for yet gets another try when it is opened.
        let unasked = foreseen && !current && self.v.pending_play.as_ref() != Some(&r);
        if !shown && !unasked {
            self.errors.insert(r, error);
        }
    }

    fn show_page(&mut self, ctx: &Context, r: Route, mut page: Arc<Page>) {
        self.arrives(ctx.time, &r);
        if !self.extra.playlist_covers.is_empty() {
            apply_playlist_covers(Arc::make_mut(&mut page), &self.extra.playlist_covers);
        }
        let library = matches!(r, Route::Library(_));
        let redirect = self.check_song_release_redirect(&r, &page);
        self.pages.insert(r.clone(), page);
        self.own_sections(&r);
        if library {
            // A search shows folders too, so any of them can change it.
            self.v.found = Default::default();
            self.mark_played()
        }
        if let Some(track_route) = redirect {
            self.switch(track_route);
        }
    }

    /// The page of `r` is about to be there. The first time it comes in with a motion.
    fn arrives(&mut self, now: f64, r: &Route) {
        if *r != self.route {
            return;
        }
        if !self.pages.contains_key(r) {
            self.v.loading_out_from = self.spinner_opacity(now);
            self.v.entered = now;
            self.v.page_in_at = now;
            self.v.loading_done = Some(now);
        }
        self.v.loading_since = None;
    }

    /// How far the loading spinner has faded in.
    fn spinner_opacity(&self, now: f64) -> f32 {
        self.v.loading_since.map_or(0., |t| {
            let v = ((now - t) / SPINNER_FADE).clamp(0., 1.) as f32;
            1. - (1. - v).powi(3)
        })
    }

    /// Keeps only pages the listener is likely to see again once there are many.
    fn forget_old_pages(&mut self) {
        if self.pages.len() <= 12 {
            return;
        }
        self.pages.retain(|k, _| {
            *k == self.route
                || matches!(k, Route::Profile | Route::Home(_) | Route::Library(_) | Route::Releases)
                || k.uri() == LIKED
                || (matches!(k, Route::Search(_)) && (self.v.past.contains(k) || self.v.forward.contains(k)))
                || Some(k) == self.v.restore.as_ref()
                || Some(k) == self.v.pending_play.as_ref()
        });
    }

    fn remember_likes(&mut self, list: &PlaylistPage) {
        self.likes = list.tracks.iter().map(|t| t.uri.clone()).collect();
    }

    fn canvas_found(&mut self, ctx: &Context, uri: &str, token: u64, result: Result<Option<canvas::CanvasInfo>, ()>) {
        if self.movie.uri != uri || self.movie.token != token || self.movie.meta_task.take().is_none() {
            return;
        }
        match result {
            Ok(Some(info)) => self.movie.meta_loaded(info),
            Ok(None) => self.movie.meta_missing(),
            Err(()) => self.movie.meta_failed(ctx.time),
        }
    }

    fn canvas_decoded(&mut self, ctx: &Context, uri: &str, token: u64, frames: Vec<Arc<Vec<u8>>>) {
        if self.movie.uri != uri || self.movie.token != token || self.movie.task.take().is_none() {
            return;
        }
        if frames.is_empty() {
            self.movie.video_failed(ctx.time);
        } else {
            self.movie.video_loaded(ctx.time, frames);
        }
    }

    fn scanned(&mut self, ctx: &mut Context, ok: bool) {
        self.v.scanning = false;
        if std::mem::take(&mut self.v.rescan) {
            self.scan()
        } else if ok {
            self.reload(Route::Files);
            ctx.toast(Some(Icon::Check), tr("Local files updated"))
        } else {
            ctx.toast(
                Some(Icon::Warning),
                tr("Scan failed. Check your music folders."),
            )
        }
    }

    fn radio_loaded(&mut self, ctx: &mut Context, label: &str, context: &str, request: u64, result: Result<Vec<Track>, &'static str>) {
        if request != self.v.radio_seq {
            return;
        }
        match result {
            Ok(mut tracks) => {
                tracks.retain(|t| !self.track_blocked(t));
                if tracks.is_empty() {
                    ctx.toast(Some(Icon::Warning), tr("No playable tracks for this radio."));
                } else {
                    self.start_collection(label, context, &tracks, None);
                }
            }
            Err(message) => ctx.toast(Some(Icon::Warning), message),
        }
    }

    fn folder_loaded(&mut self, ctx: &mut Context, folder: &str, request: u64, result: Result<Vec<LibraryItem>, &'static str>) {
        let Some(menus::Submenu::Pick(pick)) = self.v.submenu.as_mut() else { return };
        if pick.request != request || pick.folder.as_ref().is_none_or(|f| f.uri != folder) {
            return;
        }
        pick.loading = false;
        pick.error = result.as_ref().err().copied();
        if let Some(message) = pick.error {
            ctx.toast(Some(Icon::Warning), message);
        }
        pick.items = result.ok();
    }

    fn credits_loaded(&mut self, ctx: &mut Context, uri: &str, result: Result<TrackCredits, &'static str>) {
        if self.v.side_credits.0 == uri {
            self.v.side_credits.1 = result.as_ref().ok().cloned();
            ctx.request_repaint()
        }
        if let Some(m) = self.v.credits.as_mut().filter(|m| m.track.uri == uri) {
            match result {
                Ok(data) => m.data = Some(data),
                Err(_) => m.error = true,
            }
            ctx.request_repaint();
        }
    }

    fn remote_tracks_loaded(&mut self, requested: Vec<String>, tracks: Vec<Track>) {
        self.v.connect_fetching.clear();
        for track in tracks {
            self.v.remote_tracks.insert(track.uri.clone(), track);
        }
        for uri in requested {
            if !self.v.remote_tracks.contains_key(&uri) {
                self.v.connect_skipped.insert(uri);
            }
        }
        if self.v.remote_tracks.len() > 400 {
            self.v.remote_tracks.clear();
        }
    }

    fn profile_saved(&mut self, ctx: &mut Context, username: &str, name: &str, result: Result<(), ()>) {
        ctx.request_repaint();
        if result.is_err() {
            if let Some(menus::Menu::ProfileEdit { saving, error, .. }) = self.v.menu.as_mut() {
                *saving = false;
                *error = true;
            }
            return;
        }
        for page in self.pages.values_mut() {
            match Arc::make_mut(page) {
                Page::User(u) if u.is_current_user || u.username == username => u.display_name = name.into(),
                Page::Profile(p) if p.username == username || p.username.is_empty() => p.display_name = name.into(),
                _ => {}
            }
        }
        self.v.menu = None;
        self.v.menu_exit = None;
        ctx.set_focus(None);
        ctx.toast(Some(Icon::Check), tr("Profile updated"));
    }
}
