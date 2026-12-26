//! What each menu offers.
use super::*;

/// Shift turns "Share" into "Copy link".
fn share_entry(uri: &str, ctx: &Context) -> Entry {
    if ctx.input.modifiers.shift {
        Entry::new(Icon::Copy, tr("Copy link"), Do::Copy(uri.to_owned()))
    } else {
        Entry::new(Icon::Share, tr("Share"), Do::Share(uri.to_owned()))
    }
}

impl Desk {
    /// What is in a menu, with the items of extensions at its end.
    pub(super) fn entries(&mut self, m: &Menu, ctx: &Context) -> Vec<Entry> {
        let mut list = self.options(m, ctx);
        let (uri, context) = match m {
            Song(t, src) => (&t.uri, src.as_ref().map_or("", |s| &s.0)),
            Artist { uri, .. } | Details(uri, ..) => (uri, ""),
            Library(i) => (&i.uri, ""),
            _ => return list,
        };
        let key = m.key();
        self.extensions.open_menu(key.clone(), vec![uri.clone()], context.to_owned());
        for (n, (run, id, name, icon, disabled)) in self.extensions.menu_items(&key).into_iter().enumerate() {
            let mut entry = Entry::new(icon, name, Do::Extension(run, id));
            entry.divider = n == 0;
            if disabled {
                entry.action = None
            }
            list.push(entry)
        }
        list
    }

    fn options(&self, m: &Menu, ctx: &Context) -> Vec<Entry> {
        let mut list = Vec::new();
        match m {
            ShuffleStyle => {
                use mystify_player::ShuffleMode;
                for (mode, label) in Self::shuffle_choices() {
                    let icon = if mode == self.shuffle_mode() { Icon::Check } else { Icon::Shuffle };
                    let hint = match mode {
                        ShuffleMode::Random => tr("Any order"),
                        ShuffleMode::Balanced => tr("Space out artists"),
                        ShuffleMode::Fresh => tr("Less recent first"),
                    };
                    list.push(Entry::new(icon, label, Do::ShuffleMode(mode)).hint(hint));
                }
            }
            Lyric { line, full } => {
                if !line.trim().is_empty() {
                    list.push(Entry::new(
                        Icon::Copy,
                        tr("Copy line"),
                        Do::CopyText {
                            text: line.trim().to_owned(),
                            toast: "Copied line",
                        },
                    ));
                }
                if !full.is_empty() {
                    list.push(Entry::new(
                        Icon::Lyrics,
                        tr("Copy full lyrics"),
                        Do::CopyText {
                            text: full.clone(),
                            toast: "Copied lyrics",
                        },
                    ));
                }
            }
            Create => {
                for folder in [false, true] {
                    list.push(Entry::new(
                        if folder { Icon::Folder } else { Icon::Music },
                        if folder {
                            tr("New folder")
                        } else {
                            tr("New playlist")
                        },
                        Do::Next(Edit {
                            uri: String::new(),
                            name: String::new(),
                            desc: String::new(),
                            folder,
                        }),
                    ))
                }
            }
            Song(t, src) => return self.song_options(t, src.as_ref(), ctx),
            Artist { uri, name } => return self.artist_options(uri, name, ctx),
            Library(i) if i.kind == LibraryKind::Folder => {
                list.push(Entry::new(
                    Icon::Folder,
                    tr("Open folder"),
                    Do::Open(Route::Library(i.uri.clone())),
                ));
                list.push(Entry::new(
                    Icon::Pencil,
                    tr("Rename"),
                    Do::Next(Edit {
                        uri: i.uri.clone(),
                        name: i.name.clone(),
                        desc: String::new(),
                        folder: true,
                    }),
                ));
                list.push(
                    Entry::new(
                        Icon::Trash,
                        tr("Delete folder"),
                        Do::Next(Delete(i.uri.clone(), i.name.clone())),
                    )
                    .danger(),
                );
            }
            Library(i) => {
                let own = i.kind == LibraryKind::Playlist && i.subtitle == "You";
                return self.collection_options(&i.uri, &i.name, own, Some(i), false);
            }
            Details(u, name, own) => {
                let item = self.library().iter().find(|i| i.uri == *u);
                return self.collection_options(u, name, *own, item, true);
            }
            Move(u) => {
                list.push(Entry::new(
                    Icon::ArrowUp,
                    tr("Top of library"),
                    Do::Change(Change::Place(u.clone(), Root::Top)),
                ));
                list.push(Entry::new(
                    Icon::Download,
                    tr("Bottom of library"),
                    Do::Change(Change::Place(u.clone(), Root::Bottom)),
                ));
                for f in self
                    .library()
                    .iter()
                    .filter(|i| i.kind == LibraryKind::Folder)
                {
                    if let Some((_, hash)) = f.uri.rsplit_once(":folder:") {
                        list.push(Entry::new(
                            Icon::Folder,
                            f.name.clone(),
                            Do::Change(Change::Place(
                                u.clone(),
                                Root::BeforeUri(format!("spotify:end-group:{hash}")),
                            )),
                        ))
                    }
                }
            }
            Profile { username, own } => {
                if *own {
                    list.push(Entry::new(
                        Icon::Pencil,
                        tr("Edit profile"),
                        Do::EditProfile(username.clone()),
                    ));
                }
                list.push(Entry::new(
                    Icon::Link,
                    tr("Copy link to profile"),
                    Do::CopyProfile(username.clone()),
                ));
            }
            _ => (),
        }
        list
    }

    fn song_options(&self, t: &Track, src: Option<&(String, String)>, ctx: &Context) -> Vec<Entry> {
        let mut list = Vec::new();
        let local = local_files::is_local_uri(&t.uri);
        let available = t.is_playable();
        if available {
            list.push(Entry::new(Icon::Play, tr("Play"), Do::PlayTrack));
            list.push(Entry::new(Icon::Play, tr("Play once"), Do::PlayOnce));
            list.push(Entry::new(Icon::Forward, tr("Play next"), Do::Queue(true)));
        }
        if !local {
            let mut add = Entry::submenu(
                Icon::Plus,
                tr("Add to playlist"),
                SubKind::Pick(Box::new(t.clone())),
            );
            if available {
                add = add.divider();
            }
            list.push(add);
            if t.uri.starts_with("spotify:track:") {
                let saved = self.saved(&t.uri);
                list.push(Entry::new(
                    Icon::Heart,
                    if saved {
                        tr("Remove from Liked Songs")
                    } else {
                        tr("Add to Liked Songs")
                    },
                    Do::Change(Change::Like(t.clone(), !saved)),
                ));
            }
        }
        if available {
            list.push(Entry::new(
                Icon::Queue,
                tr("Add to queue"),
                Do::Queue(false),
            ));
        }
        if !local && offline::can_download(t) {
            list.push(Entry::new(
                Icon::Download,
                tr("Download"),
                Do::Export {
                    tracks: vec![t.clone()],
                    source: String::new(),
                    pick: false,
                },
            ));
            list.push(Entry::new(
                Icon::Folder,
                tr("Download to…"),
                Do::Export {
                    tracks: vec![t.clone()],
                    source: String::new(),
                    pick: true,
                },
            ));
        }
        let sleep =
            Entry::submenu(Icon::Clock, tr("Sleep timer"), SubKind::Sleep).divider();
        list.push(if let Some(hint) = self.sleep_status() {
            sleep.hint(hint)
        } else {
            sleep
        });
        if self.snoozed(t) {
            list.push(Entry::new(Icon::Clock, tr("Stop snoozing"), Do::Snooze(0)));
        } else {
            list.push(Entry::submenu(Icon::Clock, tr("Snooze song"), SubKind::Snooze));
        }
        if !local {
            list.push(
                Entry::new(
                    Icon::Music,
                    tr("Go to track radio"),
                    Do::Radio {
                        label: tf("{name} Radio", &[("name", &t.title)]),
                        context: t.uri.clone(),
                        seed: t.uri.clone(),
                    },
                )
                .divider(),
            );
            if t.uri.starts_with("spotify:track:") {
                list.push(discover_entry(discover::Seed::song(t)));
            }
            let artists: Vec<ArtistRef> = t
                .artists
                .iter()
                .filter(|a| !a.uri.is_empty() && a.uri.starts_with("spotify:artist:"))
                .cloned()
                .collect();
            if artists.len() == 1 {
                list.push(Entry::new(
                    Icon::User,
                    tr("Go to artist"),
                    Do::Open(Route::item(&artists[0].uri)),
                ));
            } else if artists.len() > 1 {
                list.push(Entry::submenu(
                    Icon::User,
                    tr("Go to artist"),
                    SubKind::Artists(artists),
                ));
            }
            if let Some(al) = t.album.as_ref().filter(|a| !a.uri.is_empty()) {
                list.push(Entry::new(
                    Icon::Layers,
                    tr("Go to album"),
                    Do::Open(Route::item(&al.uri)),
                ));
            }
            if t.uri.starts_with("spotify:track:") {
                list.push(Entry::new(
                    Icon::Info,
                    tr("View credits"),
                    Do::Credits(Box::new(t.clone())),
                ));
            }
            if let Some((u, id)) = src {
                if let Some(Page::List(p)) =
                    self.pages.get(&Route::item(u)).map(AsRef::as_ref)
                {
                    if let Some(i) = p.uids.iter().position(|v| v == id) {
                        let mv = |pos| Do::Change(Change::Move(u.clone(), id.clone(), pos));
                        let mut added = false;
                        let mut add = |entry: Entry| {
                            if !added {
                                list.push(Entry {
                                    divider: true,
                                    ..entry
                                });
                                added = true;
                            } else {
                                list.push(entry);
                            }
                        };
                        if self.playlist_sort_for(u, false).key == PlaylistSort::Custom {
                            if i > 0 {
                                add(Entry::new(
                                    Icon::ChevronUp,
                                    tr("Move up"),
                                    mv(Position::BeforeUid(p.uids[i - 1].clone())),
                                ));
                                add(Entry::new(
                                    Icon::ArrowUp,
                                    tr("Move to top"),
                                    mv(Position::Top),
                                ))
                            }
                            if i + 1 < p.uids.len() {
                                add(Entry::new(
                                    Icon::ChevronDown,
                                    tr("Move down"),
                                    mv(Position::AfterUid(p.uids[i + 1].clone())),
                                ));
                                add(Entry::new(
                                    Icon::Download,
                                    tr("Move to bottom"),
                                    mv(Position::Bottom),
                                ))
                            }
                        }
                        add(Entry::new(
                            Icon::Trash,
                            tr("Remove from playlist"),
                            Do::Change(Change::Remove(u.clone(), id.clone())),
                        )
                        .danger())
                    }
                }
            }
            list.push(share_entry(&t.uri, ctx).divider());
        }
        list
    }

    fn artist_options(&self, uri: &str, name: &str, ctx: &Context) -> Vec<Entry> {
        let mut list = Vec::new();
        let following = self.saved(uri);
        list.push(Entry::new(
            if following { Icon::Check } else { Icon::Plus },
            if following {
                tr("Unfollow")
            } else {
                tr("Follow")
            },
            Do::Change(Change::Save(
                LibraryItem {
                    uri: uri.to_owned(),
                    kind: LibraryKind::Artist,
                    name: name.to_owned(),
                    ..Default::default()
                },
                !following,
            )),
        ));
        if !uri.is_empty() {
            list.push(self.favorite_entry(uri, name));
        }
        let blocked = self.artist_blocked(uri);
        list.push(Entry::new(
            Icon::Minus,
            if blocked {
                tr("Allow this artist")
            } else {
                tr("Don't play this artist")
            },
            Do::BlockArtist {
                uri: uri.to_owned(),
                name: name.to_owned(),
                blocked: !blocked,
            },
        ));
        list.push(Entry::new(
            Icon::Music,
            tr("Go to artist radio"),
            Do::Radio {
                label: tf("{name} Radio", &[("name", name)]),
                context: uri.to_owned(),
                seed: String::new(),
            },
        ));
        list.push(discover_entry(discover::Seed { name: name.to_owned(), context: uri.to_owned(), track: String::new() }));
        list.push(Entry::new(
            Icon::Warning,
            tr("Report"),
            Do::OpenUrl("https://support.spotify.com/content-policy-reporting/".into()),
        ));
        list.push(share_entry(uri, ctx));
        list
    }

    /// The menu of an album, a playlist or anything else with a page. `details` is set when it
    /// belongs to the open page, where its songs can be saved and selected.
    fn collection_options(
        &self,
        u: &str,
        name: &str,
        own: bool,
        item: Option<&LibraryItem>,
        details: bool,
    ) -> Vec<Entry> {
        let mut list = Vec::new();
        let u = match item.map(|i| i.kind) {
            Some(LibraryKind::LikedSongs) => LIKED.into(),
            Some(LibraryKind::YourEpisodes) => {
                format!("spotify:playlist:{YOUR_EPISODES_PLAYLIST_ID}")
            }
            _ => u.to_owned(),
        };
        list.push(Entry::new(
            Icon::Play,
            tr("Play"),
            Do::Play(Route::item(&u)),
        ));
        if u.starts_with("spotify:playlist:")
            || u.starts_with("spotify:album:")
            || u == LIKED
            || matches!(item.map(|i| i.kind), Some(LibraryKind::LikedSongs))
        {
            list.push(Entry::new(
                Icon::Queue,
                tr("Add to queue"),
                Do::QueueCollection(Route::item(&u)),
            ));
        }
        list.push(Entry::new(
            Icon::ChevronRight,
            tr("Open"),
            Do::Open(Route::item(&u)),
        ));
        if u.starts_with("spotify:artist:") {
            list.push(self.favorite_entry(&u, name));
        }
        if let Some(i) = item {
            list.push(Entry::new(
                Icon::Pin,
                if i.pinned {
                    tr("Unpin")
                } else {
                    tr("Pin to library")
                },
                Do::Pin(i.uri.clone(), !i.pinned),
            ));
            if i.kind == LibraryKind::Playlist {
                list.push(Entry::new(
                    Icon::Folder,
                    tr("Move to:"),
                    Do::Next(Move(u.clone())),
                ))
            }
            if !own
                && !matches!(i.kind, LibraryKind::LikedSongs | LibraryKind::YourEpisodes)
            {
                list.push(Entry::new(
                    Icon::Minus,
                    tr("Remove from library"),
                    Do::Change(Change::Save(i.clone(), false)),
                ))
            }
        }
        if own {
            list.push(Entry::new(
                Icon::Pencil,
                tr("Edit details"),
                Do::Edit(u.clone()),
            ));
            list.push(Entry::new(
                Icon::Eye,
                tr("Make public"),
                Do::Change(Change::Public(u.clone(), true)),
            ));
            list.push(Entry::new(
                Icon::User,
                tr("Make private"),
                Do::Change(Change::Public(u.clone(), false)),
            ));
            list.push(
                Entry::new(
                    Icon::Trash,
                    tr("Delete playlist"),
                    Do::Next(Delete(u.clone(), name.to_owned())),
                )
                .danger(),
            );
        }
        if u.starts_with("spotify:playlist:") {
            list.push(discover_entry(discover::Seed { name: name.to_owned(), context: u.clone(), track: String::new() }));
        }
        if u.starts_with("spotify:playlist:")
            || u == LIKED
            || matches!(item.map(|i| i.kind), Some(LibraryKind::LikedSongs))
        {
            list.push(Entry::new(
                Icon::Photo,
                tr("Set custom cover"),
                Do::Cover(u.clone()),
            ));
            if self.extra.playlist_covers.contains_key(&u) {
                list.push(Entry::new(
                    Icon::Trash,
                    tr("Remove custom cover"),
                    Do::CoverReset(u.clone()),
                ));
            }
            if self
                .download
                .as_ref()
                .is_some_and(|d| canonical_uri(&d.uri) == canonical_uri(&u))
            {
                list.push(Entry::new(
                    Icon::Close,
                    tr("Cancel download"),
                    Do::DownloadCancel(u.clone()),
                ));
            } else if self.is_downloaded(&u) {
                list.push(Entry::new(
                    Icon::Trash,
                    tr("Remove download"),
                    Do::DownloadRemove(u.clone()),
                ));
            } else {
                list.push(Entry::new(
                    Icon::Download,
                    tr("Download for offline listening"),
                    Do::Download(u.clone()),
                ));
            }
        }
        if details {
            let exporting_here = self
                .v
                .export
                .as_ref()
                .is_some_and(|e| canonical_uri(&e.source) == canonical_uri(&u));
            if exporting_here {
                list.push(Entry::new(
                    Icon::Close,
                    tr("Cancel download"),
                    Do::ExportCancel,
                ));
            }
            if let Some(tracks) = self.export_tracks_for(&u) {
                if !exporting_here {
                    list.push(Entry::new(
                        Icon::Download,
                        tr("Download all tracks"),
                        Do::Export {
                            tracks: tracks.clone(),
                            source: u.clone(),
                            pick: false,
                        },
                    ));
                    list.push(Entry::new(
                        Icon::Folder,
                        tr("Download all to…"),
                        Do::Export {
                            tracks: tracks.clone(),
                            source: u.clone(),
                            pick: true,
                        },
                    ));
                }
                if tracks.len() > 1 {
                    list.push(Entry::new(
                        Icon::CheckCircle,
                        tr("Select tracks"),
                        Do::SelectTracks(u.clone()),
                    ));
                }
            }
        }
        list.push(Entry::new(Icon::Link, tr("Copy link"), Do::Copy(u)));
        list
    }

    fn favorite_entry(&self, uri: &str, name: &str) -> Entry {
        let favorite = self.favorite_artists().iter().any(|c| c.uri == uri);
        Entry::new(
            Icon::Heart,
            if favorite { tr("Remove from favorites") } else { tr("Add to favorite artists") },
            Do::FavoriteArtist(uri.into(), name.into()),
        )
    }
}

fn discover_entry(seed: discover::Seed) -> Entry {
    Entry::new(Icon::Wave, tr("Quick discover"), Do::Discover(seed))
}
