//! Serialize dependent writes. Keep just the affected page Arcs for rollback.
use super::*;
use actions::{PlaylistPosition as Position, RootlistPosition as Root};
#[derive(Clone)]
pub enum Change {
    Like(Track, bool),
    LikeMany(Vec<Track>),
    Save(LibraryItem, bool),
    Follow(String, bool),
    Pin(String, bool),
    Create(String, bool),
    /// A new playlist with these songs.
    Collect(String, Vec<String>),
    Edit(String, String, String),
    Public(String, bool),
    Delete(String),
    Add(String, Track, String),
    AddMany(String, Vec<Track>, String),
    Restore(String, Track, Position),
    Remove(String, String),
    Move(String, String, Position),
    Place(String, Root),
}
use Change::*;
pub struct Undo {
    pages: Pages,
    keys: Vec<Route>,
    delete: Option<String>,
    message: &'static str,
    membership: Option<(String, bool)>,
    liked: Vec<(String, bool)>,
    notice: Option<extensions::ChangeNotice>,
    restore: Option<Change>,
    recent: Option<(String, String)>,
    forget_undo: bool,
}

/// Use the row ID beside the one being removed. A URI can occur more than once.
fn restore_at(l: &PlaylistPage, uid: &str) -> Option<Change> {
    if uid.is_empty() || l.uids.len() != l.tracks.len() {
        return None;
    }
    let i = l.uids.iter().position(|id| id == uid)?;
    let position = match l.uids.get(i + 1).filter(|next| !next.is_empty()) {
        Some(next) => Position::BeforeUid(next.clone()),
        None if i == 0 => Position::Top,
        None if !l.uids[i - 1].is_empty() => Position::AfterUid(l.uids[i - 1].clone()),
        None => Position::Bottom,
    };
    Some(Restore(l.uri.clone(), l.tracks[i].clone(), position))
}

fn insert_at(uids: &[String], pos: &Position, fallback: usize) -> usize {
    match pos {
        Position::Top => 0,
        Position::Bottom => uids.len(),
        Position::BeforeUid(k) => uids.iter().position(|x| x == k).unwrap_or(fallback),
        Position::AfterUid(k) => uids.iter().position(|x| x == k).map_or(fallback, |j| j + 1),
    }
}
impl Change {
    fn message(&self) -> &'static str {
        match self {
            Like(_, true) | LikeMany(_) => tr("Added to Liked Songs"),
            Like(_, false) => tr("Removed from Liked Songs"),
            Save(i, true) if i.kind == LibraryKind::Artist => tr("Following"),
            Save(i, false) if i.kind == LibraryKind::Artist => tr("Unfollowed"),
            Save(_, true) => tr("Saved to Your Library"),
            Save(_, false) => tr("Removed from Your Library"),
            Follow(_, true) => tr("Following"),
            Follow(_, false) => tr("Unfollowed"),
            Pin(_, true) => tr("Pinned"),
            Pin(_, false) => tr("Unpinned"),
            Create(_, true) => tr("Folder created"),
            Create(_, false) | Collect(..) => tr("Playlist created"),
            Edit(..) => tr("Changes saved"),
            Public(_, true) => tr("Made public"),
            Public(_, false) => tr("Made private"),
            Delete(_) => tr("Removed from library"),
            Add(..) | AddMany(..) => tr("Added to playlist"),
            Restore(..) => tr("Song restored"),
            Remove(..) => tr("Removed from playlist"),
            Move(..) => tr("Track moved"),
            Place(..) => tr("Playlist moved"),
        }
    }
    async fn apply(self, j: &Jobs) -> Result<Option<String>, SpotifyError> {
        let a = &j.api;
        let user = &j.user;
        match self {
            Like(t, true) => actions::like_tracks(a, &[t.uri]).await?,
            Like(t, false) => actions::unlike_tracks(a, &[t.uri]).await?,
            LikeMany(ts) => {
                let uris: Vec<String> = ts.into_iter().map(|t| t.uri).collect();
                actions::like_tracks(a, &uris).await?;
            }
            Save(i, on) => match (i.kind, on) {
                (LibraryKind::Playlist, true) => {
                    actions::add_to_rootlist(a, user, &[i.uri], Root::Top).await?
                }
                (LibraryKind::Playlist, false) => {
                    actions::remove_from_rootlist(a, user, &[i.uri]).await?
                }
                (_, true) => actions::add_to_library(a, &[i.uri], None).await?,
                (_, false) => actions::remove_from_library(a, &[i.uri]).await?,
            },
            Follow(u, true) => actions::follow_users(a, &[u]).await?,
            Follow(u, false) => actions::unfollow_users(a, &[u]).await?,
            Pin(u, true) => actions::pin_library_item(a, &u).await?,
            Pin(u, false) => actions::unpin_library_item(a, &u).await?,
            Create(name, true) => {
                actions::create_folder(a, user, &name, Root::Top).await?;
            }
            Create(name, false) => {
                return Ok(Some(
                    actions::create_playlist(a, user, &name, Root::Top).await?,
                ))
            }
            Collect(name, uris) => {
                let playlist = actions::create_playlist(a, user, &name, Root::Top).await?;
                actions::add_to_playlist(a, &playlist, &uris, Position::Bottom, None).await?;
                return Ok(Some(playlist));
            }
            Edit(u, n, _) if u.contains(":folder:") => {
                actions::rename_folder(a, user, &u, &n).await?
            }
            Edit(u, n, d) => {
                actions::update_playlist_metadata(
                    a,
                    &u,
                    actions::PlaylistMetadataUpdate {
                        name: Some(&n),
                        description: (!d.is_empty()).then_some(d.as_str()),
                        clear_description: d.is_empty(),
                    },
                )
                .await?
            }
            Public(u, on) => actions::set_playlist_public(a, user, &u, on).await?,
            Delete(u) if u.contains(":folder:") => actions::delete_folder(a, user, &u).await?,
            Delete(u) => actions::delete_playlist(a, user, &u).await?,
            Add(u, t, _) => actions::add_to_playlist(a, &u, &[t.uri], Position::Bottom, None).await?,
            AddMany(u, ts, _) => {
                let uris: Vec<String> = ts.into_iter().map(|t| t.uri).collect();
                actions::add_to_playlist(a, &u, &uris, Position::Bottom, None).await?;
            }
            Restore(u, t, pos) => actions::add_to_playlist(a, &u, &[t.uri], pos, None).await?,
            Remove(u, id) => actions::remove_from_playlist(a, &u, &[id]).await?,
            Move(u, id, pos) => actions::move_playlist_items(a, &u, &[id], pos).await?,
            Place(u, pos) => actions::move_in_rootlist(a, user, &[u], pos).await?,
        }
        Ok(None)
    }
    fn keys(&self) -> Vec<Route> {
        match self {
            Follow(u, _) => vec![Route::User(u.clone())],
            Like(..) | LikeMany(_) => vec![Route::item(LIKED), Route::library()],
            Add(u, ..) | AddMany(u, ..) | Restore(u, ..) | Remove(u, _) | Move(u, ..) | Edit(u, ..) | Public(u, _)
                if !u.contains(":folder:") =>
            {
                vec![Route::item(u), Route::library()]
            }
            _ => vec![Route::library()],
        }
    }
    fn preview(&self, p: &mut Page, root: bool) {
        match p {
            Page::User(p) => {
                if let Follow(_, value) = self {
                    p.is_following = *value
                }
            }
            Page::Library(lib) => {
                let items = &mut lib.items;
                match self {
                    Save(i, true) if root => items.insert(0, LibraryItem { added_at: session::iso(session::now_ms()), ..i.clone() }),
                    Save(i, false) => items.retain(|x| x.uri != i.uri),
                    Delete(u) => items.retain(|x| x.uri != *u),
                    Create(n, f) if root => items.insert(
                        0,
                        LibraryItem {
                            name: n.clone(),
                            kind: if *f {
                                LibraryKind::Folder
                            } else {
                                LibraryKind::Playlist
                            },
                            subtitle: tr("Saving…").into(),
                            added_at: session::iso(session::now_ms()),
                            ..Default::default()
                        },
                    ),
                    Edit(u, n, _) => {
                        if let Some(i) = items.iter_mut().find(|x| x.uri == *u) {
                            i.name = n.clone()
                        }
                    }
                    Pin(u, val) => {
                        if let Some(i) = items.iter_mut().find(|x| x.uri == *u) {
                            i.pinned = *val
                        }
                        items.sort_by_key(|x| !x.pinned)
                    }
                    Place(u, pos) => {
                        if let Some(i) = items.iter().position(|x| x.uri == *u) {
                            let x = items.remove(i);
                            match pos {
                                Root::Top if root => items.insert(0, x),
                                Root::Bottom if root => items.push(x),
                                Root::BeforeUri(target) if root && !target.starts_with("spotify:end-group:") => {
                                    let dest = items.iter().position(|it| it.uri == *target).unwrap_or(items.len());
                                    items.insert(dest, x);
                                }
                                Root::AfterUri(target) if root => {
                                    let dest = items
                                        .iter()
                                        .position(|it| it.uri == *target)
                                        .map_or(items.len(), |j| j + 1);
                                    items.insert(dest, x);
                                }
                                _ => (),
                            }
                        }
                    }
                    _ => (),
                }
            }
            Page::List(l) => {
                match self {
                    Like(t, true) => {
                        l.tracks.insert(0, t.clone());
                        l.uids.insert(0, String::new())
                    }
                    LikeMany(ts) => {
                        for t in ts.iter().rev() {
                            l.tracks.insert(0, t.clone());
                            l.uids.insert(0, String::new())
                        }
                    }
                    Like(t, false) => {
                        if let Some(i) = l.tracks.iter().position(|x| x.uri == t.uri) {
                            l.tracks.remove(i);
                            if i < l.uids.len() {
                                l.uids.remove(i);
                            }
                        }
                    }
                    Edit(_, n, d) => {
                        l.title = n.clone();
                        l.description = d.clone()
                    }
                    Add(_, t, _) => {
                        l.tracks.push(t.clone());
                        l.uids.push(String::new())
                    }
                    AddMany(_, ts, _) => {
                        for t in ts {
                            l.tracks.push(t.clone());
                            l.uids.push(String::new())
                        }
                    }
                    Restore(_, t, pos) => {
                        l.uids.resize(l.tracks.len(), String::new());
                        let i = insert_at(&l.uids, pos, l.tracks.len());
                        l.tracks.insert(i, t.clone());
                        l.uids.insert(i, String::new());
                    }
                    Remove(_, id) | Move(_, id, _)
                        if !id.is_empty() && l.uids.len() == l.tracks.len() =>
                    {
                        if let Some(i) = l.uids.iter().position(|x| x == id) {
                            let t = l.tracks.remove(i);
                            let uid = l.uids.remove(i);
                            if let Move(_, _, pos) = self {
                                let dest = insert_at(&l.uids, pos, i);
                                l.tracks.insert(dest, t);
                                l.uids.insert(dest, uid)
                            }
                        }
                    }
                    _ => (),
                }
                l.total_tracks = l.tracks.len() as u64;
                l.total_ms = l.tracks.iter().map(|t| t.duration_ms).sum()
            }
            _ => (),
        }
    }
}
impl Desk {
    pub fn undo_song_removal(&mut self, ctx: &mut Context) -> bool {
        let Some((change, when)) = self.v.collection_tools.last_removal.as_ref() else {
            return false;
        };
        if when.elapsed() > Duration::from_secs(30) {
            self.v.collection_tools.last_removal = None;
            return false;
        }
        self.change(ctx, change.clone());
        true
    }

    pub fn can_restore_song(&self, uri: &str) -> bool {
        self.pending.is_none() && self.v.collection_tools.last_removal.as_ref().is_some_and(|(c, at)| {
            at.elapsed() <= Duration::from_secs(30) && match c {
                Restore(u, ..) => u == uri,
                Like(_, true) => uri == LIKED || uri == LIKED_SONGS_URI,
                _ => false,
            }
        })
    }

    pub fn change(&mut self, ctx: &mut Context, c: Change) {
        if self.pending.is_some() {
            ctx.toast(Some(Icon::Clock), tr("Wait for the current edit to finish"));
            return;
        }
        let restore = match &c {
            Remove(u, uid) => match self.pages.get(&Route::item(u)).map(AsRef::as_ref) {
                Some(Page::List(l)) => restore_at(l, uid),
                _ => None,
            },
            Like(t, false) => Some(Like(t.clone(), true)),
            _ => None,
        };
        let recent = match &c {
            Add(u, _, name) | AddMany(u, _, name) => Some((u.clone(), name.clone())),
            Create(name, false) if self.v.create_add_track.is_some() => Some((String::new(), name.clone())),
            _ => None,
        };
        let forget_undo = match &c {
            Restore(..) => true,
            Like(t, true) => matches!(&self.v.collection_tools.last_removal, Some((Like(old, true), _)) if t.uri == old.uri),
            Add(u, t, _) => matches!(&self.v.collection_tools.last_removal, Some((Restore(list, old, _), _)) if u == list && t.uri == old.uri),
            Delete(u) => self.can_restore_song(u),
            _ => false,
        };
        let mut keys = c.keys();
        if !matches!(c, Like(..) | LikeMany(_) | Follow(..) | Add(..) | AddMany(..) | Restore(..) | Remove(..) | Move(..)) {
            keys.extend(
                self.pages
                    .keys()
                    .filter(|r| matches!(r,Route::Library(u) if !u.is_empty()))
                    .cloned(),
            );
        }
        let mut old = Pages::new();
        for r in &keys {
            self.loading.remove(r);
            if let Some(p) = self.pages.get_mut(r) {
                old.insert(r.clone(), p.clone());
                c.preview(Arc::make_mut(p), r == &Route::library())
            }
        }
        let liked = match &c {
            Like(t, _) => vec![(t.uri.clone(), self.likes.contains(&t.uri))],
            LikeMany(ts) => ts.iter().map(|t| (t.uri.clone(), self.likes.contains(&t.uri))).collect(),
            _ => Vec::new(),
        };
        if let Like(t, val) = &c {
            if *val {
                self.likes.insert(t.uri.clone());
            } else {
                self.likes.remove(&t.uri);
            }
        } else if let LikeMany(ts) = &c {
            for t in ts {
                self.likes.insert(t.uri.clone());
            }
        }
        self.v.revision += 1;
        let membership = if let Save(i, value) = &c {
            Some((
                i.uri.clone(),
                self.v
                    .membership
                    .insert(i.uri.clone(), *value)
                    .unwrap_or(!value),
            ))
        } else {
            None
        };
        let notice = match &c {
            Like(t, on) => Some(extensions::ChangeNotice::Library {
                add: *on,
                uris: vec![t.uri.clone()],
            }),
            LikeMany(ts) => Some(extensions::ChangeNotice::Library {
                add: true,
                uris: ts.iter().map(|t| t.uri.clone()).collect(),
            }),
            Add(u, t, _) | Restore(u, t, _) => Some(extensions::ChangeNotice::Playlist {
                uri: u.clone(),
                operation: "add",
                uris: vec![t.uri.clone()],
            }),
            AddMany(u, ts, _) => Some(extensions::ChangeNotice::Playlist {
                uri: u.clone(),
                operation: "add",
                uris: ts.iter().map(|t| t.uri.clone()).collect(),
            }),
            Remove(u, _) => Some(extensions::ChangeNotice::Playlist {
                uri: u.clone(),
                operation: "remove",
                uris: Vec::new(),
            }),
            Move(u, ..) => Some(extensions::ChangeNotice::Playlist {
                uri: u.clone(),
                operation: "move",
                uris: Vec::new(),
            }),
            _ => None,
        };
        self.pending = Some(Undo {
            pages: old,
            keys,
            delete: if let Delete(u) = &c {
                Some(u.clone())
            } else {
                None
            },
            message: c.message(),
            membership,
            liked,
            notice,
            restore,
            recent,
            forget_undo,
        });
        let j = self.jobs.clone();
        tokio::spawn(async move {
            let result = match tokio::time::timeout(Duration::from_secs(40), c.apply(&j)).await {
                Ok(Ok(new)) => Ok(new),
                _ => Err(tr("Couldn’t save changes. Refreshing from Spotify.")),
            };
            j.send(Event::Changed(result));
        });
    }
    pub fn finish_change(&mut self, ctx: &mut Context, res: Result<Option<String>, &'static str>) {
        let Some(undo) = self.pending.take() else {
            return;
        };
        let mut add_after = None;
        match res {
            Err(msg) => {
                self.v.create_add_track = None;
                if let Some((u, value)) = undo.membership {
                    self.v.membership.insert(u, value);
                }
                for (u, was) in undo.liked {
                    if was {
                        self.likes.insert(u);
                    } else {
                        self.likes.remove(&u);
                    }
                }
                self.pages.extend(undo.pages);
                if let Some(Page::List(l)) = self.pages.get(&Route::item(LIKED)).map(AsRef::as_ref)
                {
                    self.likes = l.tracks.iter().map(|t| t.uri.clone()).collect()
                }
                ctx.toast(Some(Icon::Warning), msg)
            }
            Ok(new) => {
                if let Some(inverse) = undo.restore {
                    self.v.collection_tools.last_removal = Some((inverse, Instant::now()));
                    ctx.request_repaint_after(Duration::from_secs(31));
                    ctx.toast(Some(Icon::Check), format!("{} · {}", undo.message, tr("Ctrl+Z to undo")));
                } else {
                    if undo.forget_undo {
                        self.v.collection_tools.last_removal = None;
                    }
                    ctx.toast(Some(Icon::Check), undo.message);
                }
                if let Some((u, name)) = &undo.recent {
                    if !u.is_empty() {
                        self.remember_playlist(u, name);
                    }
                }
                if let Some((u, _)) = &undo.membership {
                    if self.v.membership.get(u) == Some(&false) {
                        self.forget_playlist(u);
                    }
                }
                if let Some(notice) = undo.notice {
                    self.extensions.notify_change(&notice);
                }
                if let Some(u) = undo.delete {
                    self.forget_playlist(&u);
                    self.pages.remove(&Route::item(&u));
                    self.pages.remove(&Route::Library(u.clone()));
                    if self.route.uri() == u {
                        self.go(Route::library())
                    }
                }
                if let Some(u) = new {
                    if let Some(track) = self.v.create_add_track.take() {
                        let name = undo.recent.map(|(_, name)| name).unwrap_or_default();
                        add_after = Some(Change::Add(u, track, name));
                    } else {
                        self.go(Route::item(&u))
                    }
                }
            }
        }
        for k in undo.keys {
            if k == Route::library() || self.pages.contains_key(&k) {
                self.reload(k)
            }
        }
        if let Some(change) = add_after {
            self.change(ctx, change);
        }
    }
    pub fn like(&mut self, ctx: &mut Context, t: &Track) {
        if t.uri.starts_with("spotify:episode:") {
            self.change(
                ctx,
                Save(
                    LibraryItem {
                        uri: t.uri.clone(),
                        name: t.title.clone(),
                        art: t.art.clone(),
                        ..Default::default()
                    },
                    !self.saved(&t.uri),
                ),
            )
        } else if t.uri.starts_with("spotify:track:") {
            if !self.pages.contains_key(&Route::item(LIKED)) {
                self.reload(Route::item(LIKED));
                ctx.toast(Some(Icon::Clock), tr("Refreshing Liked Songs"));
                return;
            }
            self.change(ctx, Like(t.clone(), !self.saved(&t.uri)))
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn undo_restores_the_right_copy_and_position() {
        let make = |title: &str| Track { uri: "same".into(), title: title.into(), ..Default::default() };
        for id in ["a", "b", "c"] {
            let list = PlaylistPage {
                uri: "p".into(),
                tracks: vec![make("first"), make("second"), make("third")],
                uids: vec!["a".into(), "b".into(), "c".into()],
                ..Default::default()
            };
            let inverse = restore_at(&list, id).unwrap();
            let mut page = Page::List(list);
            Remove("p".into(), id.into()).preview(&mut page, false);
            inverse.preview(&mut page, false);
            let Page::List(restored) = page else { panic!() };
            assert_eq!(restored.tracks.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["first", "second", "third"]);
            assert_eq!(restored.uids.len(), restored.tracks.len());
        }
    }
    #[test]
    fn moving_duplicates_uses_row_ids() {
        let t = Track {
            uri: "same".into(),
            ..Default::default()
        };
        let mut p = Page::List(PlaylistPage {
            tracks: vec![t.clone(), t.clone(), t],
            uids: vec!["a".into(), "b".into(), "c".into()],
            ..Default::default()
        });
        Move("p".into(), "a".into(), Position::AfterUid("b".into())).preview(&mut p, false);
        Remove("p".into(), "c".into()).preview(&mut p, false);
        let Page::List(l) = p else { panic!() };
        assert_eq!(l.uids, ["b", "a"]);
        assert_eq!(l.total_tracks, 2);
    }
}
