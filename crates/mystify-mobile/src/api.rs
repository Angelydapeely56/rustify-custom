//! Every operation the interface can ask for: a name and JSON in, JSON out.

use crate::connect::{Connect, Play};
use mystify_core::{actions, auth::login_rejected, catalog, login, lyrics};
use mystify_core::{ApiClient, AuthSession, Pathfinder, SpClient, SpotifyError};
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::RwLock;

/// Labels that the interface has words for. The text of an error can contain addresses and tokens.
#[derive(Debug, PartialEq)]
pub struct Problem(pub &'static str);

impl From<SpotifyError> for Problem {
    fn from(e: SpotifyError) -> Self {
        Self(match e {
            SpotifyError::MissingToken => "signed_out",
            SpotifyError::Http(_) => "offline",
            SpotifyError::Status { status: 401, .. } => "signed_out",
            SpotifyError::Status { status: 403, .. } => "denied",
            SpotifyError::Status { status: 404, .. } => "not_found",
            SpotifyError::Status { status: 429, .. } => "rate_limited",
            _ => "failed",
        })
    }
}

impl From<&'static str> for Problem {
    fn from(label: &'static str) -> Self {
        Self(label)
    }
}

type Answer = Result<Value, Problem>;

fn json_of(value: impl Serialize) -> Answer {
    serde_json::to_value(value).map_err(|_| Problem("failed"))
}

#[derive(Clone)]
struct Account {
    session: AuthSession,
    api: ApiClient,
    pf: Pathfinder,
    sp: SpClient,
    connect: Connect,
}

#[derive(Default)]
pub struct App {
    account: RwLock<Option<Account>>,
}

fn text<'a>(args: &'a Value, key: &str) -> &'a str {
    args[key].as_str().unwrap_or_default()
}

fn list(args: &Value, key: &str) -> Vec<String> {
    args[key].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_owned)).collect()
}

/// Players know Liked Songs by the name of their owner.
fn playable_context(uri: String, me: Option<&str>) -> String {
    match me {
        Some(me) if uri == catalog::COLLECTION_TRACKS_URI => format!("spotify:user:{me}:collection"),
        _ => uri,
    }
}

impl App {
    fn account(&self) -> Result<Account, Problem> {
        self.account.read().unwrap_or_else(|e| e.into_inner()).clone().ok_or(Problem("signed_out"))
    }

    pub fn connect(&self) -> Option<Connect> {
        self.account().ok().map(|a| a.connect)
    }

    fn enter(&self, session: AuthSession) {
        let api = ApiClient::from_session(&session);
        let id = mystify_core::user_data::stable_device_id();
        let account = Account {
            pf: Pathfinder::new(api.clone()),
            sp: SpClient::new(api.clone()),
            connect: Connect::new(session.clone(), id, "Mystify".into()),
            session,
            api,
        };
        if let Some(old) = self.account.write().unwrap_or_else(|e| e.into_inner()).replace(account) {
            old.connect.enable(false);
        }
    }

    /// Picks up the saved login. Asks Spotify nothing, so it works offline.
    async fn start(&self) -> Answer {
        if self.account().is_err() {
            if let Some(session) = AuthSession::saved() {
                self.enter(session);
            }
        }
        Ok(json!(self.account().is_ok()))
    }

    async fn login_poll(&self, args: &Value) -> Answer {
        let status = match login::poll_device_token(text(args, "device_code")).await {
            Err(e) if login::poll_retryable(&e) => "pending",
            Err(e) => return Err(e.into()),
            Ok(login::DevicePoll::Pending) => "pending",
            Ok(login::DevicePoll::SlowDown) => "slow_down",
            Ok(login::DevicePoll::Expired) => "expired",
            Ok(login::DevicePoll::Denied) => "denied",
            Ok(login::DevicePoll::Approved(mut stored)) => {
                let name = login::fetch_current_username(&stored.access_token).await;
                // The next start needs a name to accept the login without asking Spotify.
                stored.username = Some(name.filter(|n| !n.is_empty()).unwrap_or_else(|| "me".into()));
                login::save_stored_session(&stored)?;
                self.enter(AuthSession::saved().ok_or(Problem("failed"))?);
                "approved"
            }
        };
        Ok(json!(status))
    }

    pub async fn call(&self, op: &str, args: &Value) -> Answer {
        match op {
            "start" => return self.start().await,
            "login_start" => {
                let c = login::start_device_login(login::DEFAULT_SCOPES).await?;
                let url = if c.verification_uri_complete.is_empty() { &c.verification_uri } else { &c.verification_uri_complete };
                return Ok(json!({"device_code": c.device_code, "user_code": c.user_code, "url": url,
                    "expires_in": c.expires_in, "interval": c.interval.clamp(1, 60)}));
            }
            "login_poll" => return self.login_poll(args).await,
            "logout" => {
                if let Some(a) = self.account.write().unwrap_or_else(|e| e.into_inner()).take() {
                    a.connect.enable(false);
                }
                login::logout()?;
                return Ok(Value::Null);
            }
            _ => {}
        }
        let a = self.account()?;
        let answer = self.signed_in(&a, op, args).await;
        if answer == Err(Problem("signed_out")) || answer == Err(Problem("failed")) {
            // A revoked login fails while refreshing, which looks like any other refusal.
            if a.session.token().await.is_err_and(|e| login_rejected(&e)) {
                return Err(Problem("signed_out"));
            }
        }
        answer
    }

    async fn signed_in(&self, a: &Account, op: &str, args: &Value) -> Answer {
        let me = a.session.username().filter(|n| n != "me");
        let (me, uri) = (me.as_deref(), text(args, "uri"));
        let flag = args["on"].as_bool().unwrap_or(false);
        match op {
            "home" => json_of(catalog::load_home(&a.pf, text(args, "facet")).await?),
            "search" => json_of(catalog::load_search(&a.pf, text(args, "query")).await?),
            "library" => json_of(catalog::load_library_folder(&a.pf, me, Some(uri).filter(|u| !u.is_empty())).await?),
            "liked" => json_of(catalog::load_liked_songs_for(&a.sp, &a.api, me).await?),
            "playlist" => json_of(catalog::load_playlist_for(&a.sp, &a.api, uri, me).await?),
            "album" => json_of(catalog::load_album(&a.pf, uri).await?),
            "artist" => json_of(catalog::load_artist(&a.pf, uri).await?),
            "tracks" => json_of(catalog::load_tracks(&a.api, &list(args, "uris")).await),
            "lyrics" => json_of(lyrics::load_lyrics(&a.api, uri).await?),
            "profile" => json_of(actions::load_profile(&a.api).await?),
            "saved" => json_of(actions::are_in_library(&a.api, &list(args, "uris")).await?.into_iter().collect::<std::collections::HashMap<_, _>>()),
            "save" => {
                let uris = list(args, "uris");
                if flag { actions::add_to_library(&a.api, &uris, None).await? } else { actions::remove_from_library(&a.api, &uris).await? }
                Ok(Value::Null)
            }
            "add_to_playlist" => {
                actions::add_to_playlist(&a.api, uri, &list(args, "uris"), actions::PlaylistPosition::Bottom, None).await?;
                Ok(Value::Null)
            }
            "play" => {
                let mut play: Play = serde_json::from_value(args.clone()).map_err(|_| Problem("failed"))?;
                play.context = playable_context(play.context, me);
                a.connect.play(text(args, "target"), &play).await?;
                Ok(Value::Null)
            }
            _ => self.control(&a.connect, op, args, flag).await,
        }
    }

    async fn control(&self, connect: &Connect, op: &str, args: &Value, on: bool) -> Answer {
        let target = text(args, "target");
        match op {
            "connect" => connect.enable(on),
            "refresh" => connect.refresh().await?,
            "pause" | "resume" => connect.command(target, json!({"endpoint": op})).await?,
            "next" => connect.command(target, json!({"endpoint": "skip_next"})).await?,
            "previous" => connect.command(target, json!({"endpoint": "skip_prev"})).await?,
            "skip_to" => {
                let track = json!({"uri": text(args, "uri"), "uid": text(args, "uid")});
                connect.command(target, json!({"endpoint": "skip_next", "track": track})).await?
            }
            "seek" => {
                let ms = args["ms"].as_u64().unwrap_or(0);
                connect.command(target, json!({"endpoint": "seek_to", "value": ms, "position": ms})).await?
            }
            "shuffle" => connect.command(target, json!({"endpoint": "set_shuffling_context", "value": on})).await?,
            "repeat" => {
                let mode = text(args, "mode");
                connect.command(target, json!({"endpoint": "set_repeating_track", "value": mode == "track"})).await?;
                connect.command(target, json!({"endpoint": "set_repeating_context", "value": mode == "context"})).await?
            }
            "queue" => {
                let endpoint = if args["next"] == true { "play_as_next_in_queue" } else { "add_to_queue" };
                connect.command(target, json!({"endpoint": endpoint, "track": {"uri": text(args, "uri")}})).await?
            }
            "transfer" => connect.transfer(target, args["on"].as_bool()).await?,
            "volume" => connect.volume(target, args["volume"].as_f64().unwrap_or(0.) as f32).await?,
            _ => return Err(Problem("unknown_operation")),
        }
        Ok(Value::Null)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_become_labels_without_their_text() {
        let status = |status| Problem::from(SpotifyError::Status { status, body: "Bearer BQsecret".into() });
        assert_eq!(status(401), Problem("signed_out"));
        assert_eq!(status(404), Problem("not_found"));
        assert_eq!(status(500), Problem("failed"));
        assert_eq!(Problem::from(SpotifyError::MissingToken), Problem("signed_out"));
    }

    #[test]
    fn liked_songs_play_under_the_name_of_their_owner() {
        let liked = catalog::COLLECTION_TRACKS_URI.to_string();
        assert_eq!(playable_context(liked.clone(), Some("ana")), "spotify:user:ana:collection");
        assert_eq!(playable_context(liked.clone(), None), liked);
        assert_eq!(playable_context("spotify:album:b".into(), Some("ana")), "spotify:album:b");
    }

    #[tokio::test]
    async fn nothing_works_before_sign_in() {
        let app = App::default();
        for op in ["home", "play", "library", "nonsense"] {
            assert_eq!(app.call(op, &json!({})).await, Err(Problem("signed_out")), "{op}");
        }
    }

    /// The Kotlin side decodes the same file in its tests, so neither can rename a field alone.
    /// `MYSTIFY_WRITE_SHAPES=1 cargo test -p mystify-mobile` writes it anew.
    #[test]
    fn answers_have_the_shapes_that_kotlin_reads() {
        use catalog::*;
        let art = ImageSet { sources: vec![ImageSource { url: "https://i.scdn.co/image/a".into(), width: Some(64), height: Some(64) }] };
        let artist = ArtistRef { uri: "spotify:artist:a".into(), name: "Nova Vale".into() };
        let track = Track {
            uri: "spotify:track:a".into(), title: "Low Sun".into(), artists: vec![artist.clone()], artist_names: "Nova Vale".into(),
            album: Some(AlbumRef { uri: "spotify:album:b".into(), name: "Tides".into() }), duration_ms: 200_000, art: art.clone(),
            color: Some(0x304050), playable: true, explicit: true, ..Default::default()
        };
        let card = Card {
            uri: "spotify:album:b".into(), kind: EntityKind::Album, title: "Tides".into(), subtitle: "Nova Vale".into(), art: art.clone(),
            color: Some(0x304050), round: true, track: Some(track.clone()),
        };
        let mut state = crate::view::State::default();
        crate::view::apply(&mut state, &crate::view::tests::cluster(true), "me", 10_000);
        state.devices.sort_by(|a, b| a.id.cmp(&b.id));
        let shapes = json!({
            "home": HomeData {
                greeting: "Good evening".into(), chips: vec![HomeChip { id: "music".into(), label: "Music".into() }],
                sections: vec![HomeSection { uri: "s".into(), title: "For you".into(), subtitle: "New".into(), cards: vec![card.clone()] }],
            },
            "search_card": SearchData { top: Some(TopResult::Card(card.clone())), tracks: vec![track.clone()], albums: vec![card.clone()], artists: vec![card.clone()], playlists: vec![card.clone()], ..Default::default() },
            "search_track": SearchData { top: Some(TopResult::Track(track.clone())), ..Default::default() },
            "library": LibraryV3 { items: vec![LibraryItem { uri: "spotify:playlist:p".into(), kind: LibraryKind::Playlist, name: "Mornings".into(), subtitle: "You".into(), art: art.clone(), pinned: true, count: Some(3), ..Default::default() }], total_count: 1 },
            "playlist": PlaylistPage { uri: "spotify:playlist:p".into(), title: "Mornings".into(), description: "Slow".into(), owner: "You".into(), art: art.clone(), color: Some(1), tracks: vec![track.clone()], uids: vec!["u".into()], total_ms: 200_000, ..Default::default() },
            "album": AlbumPage { uri: "spotify:album:b".into(), title: "Tides".into(), artists: vec![artist], artist_names: "Nova Vale".into(), art: art.clone(), color: Some(1), tracks: vec![track.clone()], total_ms: 200_000, year: "2024".into(), ..Default::default() },
            "artist": ArtistPage { uri: "spotify:artist:a".into(), name: "Nova Vale".into(), monthly_listeners: 5, art: art.clone(), header_art: art.clone(), color: Some(1), top_tracks: vec![track], albums: vec![card.clone()], singles: vec![card], ..Default::default() },
            "lyrics": lyrics::Lyrics { sync_type: "LINE_SYNCED".into(), lines: vec![lyrics::LyricLine { start_ms: 1, end_ms: Some(2), words: "Ü la".into(), syllables: vec![lyrics::Syllable { start: 3, start_ms: 2, end_ms: Some(3) }] }], provider_display_name: Some("Musixmatch".into()), ..Default::default() },
            "profile": {"uri": "spotify:user:ana", "username": "ana", "display_name": "Ana", "avatar": art},
            "state": state,
        });
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../android/app/src/test/resources/shapes.json");
        if std::env::var_os("MYSTIFY_WRITE_SHAPES").is_some() {
            std::fs::write(path, serde_json::to_string_pretty(&shapes).unwrap() + "\n").unwrap();
        }
        let known: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&shapes.to_string()).unwrap(), known);
    }
}
