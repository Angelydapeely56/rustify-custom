//! Controls players on the listener's account through Spotify Connect. This app shows up as a
//! hidden device that cannot play, because Spotify only talks to registered devices.

use crate::view::{apply, State};
use crate::wire::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use futures_util::{SinkExt, StreamExt};
use mystify_core::client::{SPOTIFY_DESKTOP_VERSION, SPOTIFY_USER_AGENT};
use mystify_core::AuthSession;
use protobuf::{Message, MessageField};
use serde_json::{json, Value};
use std::io::Read;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::watch;
use tokio::time::timeout;
use tokio_tungstenite::{
    tungstenite::{
        handshake::{client::generate_key, derive_accept_key},
        protocol::Role,
        Message as Frame,
    },
    WebSocketStream,
};
use uuid::Uuid;

const BASE: &str = "https://spclient.wg.spotify.com/connect-state/v1";
type Socket = WebSocketStream<reqwest::Upgraded>;
/// Errors are fixed labels: the text of a transport error can contain the access token.
pub type Result<T> = std::result::Result<T, &'static str>;

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

fn registration(id: &str, name: &str) -> PutStateRequest {
    PutStateRequest {
        member_type: MemberType::CONNECT_STATE.into(),
        put_state_reason: PutStateReason::NEW_CONNECTION.into(),
        client_side_timestamp: now_ms() as u64,
        message_id: 1,
        device: MessageField::some(crate::wire::Device {
            device_info: MessageField::some(DeviceInfo {
                name: name.into(),
                device_id: id.into(),
                device_type: DeviceType::SMARTPHONE.into(),
                device_software_version: SPOTIFY_DESKTOP_VERSION.into(),
                spirc_version: "3.2.6".into(),
                can_play: false,
                client_id: "65b708073fc0480ea92a077233ca87bd".into(),
                capabilities: MessageField::some(Capabilities {
                    can_be_player: false,
                    hidden: true,
                    is_observable: true,
                    command_acks: true,
                    needs_full_player_state: true,
                    supports_playlist_v2: true,
                    supports_gzip_pushes: true,
                    supported_types: vec!["audio/track".into(), "audio/episode".into()],
                    ..Default::default()
                }),
                ..Default::default()
            }),
            player_state: MessageField::some(RemoteState::new()),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn payload(value: &Value) -> Option<Vec<u8>> {
    const LIMIT: u64 = 2 * 1024 * 1024;
    let data = STANDARD.decode(value.as_str()?).ok()?;
    if !data.starts_with(&[0x1f, 0x8b]) {
        return Some(data);
    }
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(&data[..]).take(LIMIT + 1).read_to_end(&mut out).ok()?;
    (out.len() as u64 <= LIMIT).then_some(out)
}

/// The cluster in a pushed message, if it is one.
fn pushed(v: &Value) -> Option<Cluster> {
    if v["uri"].as_str()? != "hm://connect-state/v1/cluster" {
        return None;
    }
    ClusterUpdate::parse_from_bytes(&payload(&v["payloads"][0])?).ok()?.cluster.into_option()
}

/// Opens a WebSocket through `http`, because tungstenite knows no proxies.
async fn dealer(http: &reqwest::Client, token: &str) -> Result<Socket> {
    let mut url = reqwest::Url::parse("https://dealer.g2.spotify.com:443/").unwrap();
    url.query_pairs_mut().append_pair("access_token", token);
    let key = generate_key();
    let response = http
        .get(url)
        .header("Connection", "Upgrade")
        .header("Upgrade", "websocket")
        .header("Sec-WebSocket-Version", "13")
        .header("Sec-WebSocket-Key", &key)
        .header("User-Agent", SPOTIFY_USER_AGENT)
        .header("App-Platform", "Win32")
        .header("Spotify-App-Version", SPOTIFY_DESKTOP_VERSION)
        .send()
        .await
        .map_err(|_| "offline")?;
    let accept = response.headers().get("Sec-WebSocket-Accept");
    if response.status() != reqwest::StatusCode::SWITCHING_PROTOCOLS
        || accept.is_none_or(|a| a.as_bytes() != derive_accept_key(key.as_bytes()).as_bytes())
    {
        return Err("refused");
    }
    let upgraded = response.upgrade().await.map_err(|_| "offline")?;
    Ok(WebSocketStream::from_raw_socket(upgraded, Role::Client, None).await)
}

async fn receive(socket: &mut Socket) -> Result<Value> {
    loop {
        match socket.next().await {
            Some(Ok(Frame::Text(text))) => {
                if let Ok(value) = serde_json::from_str(&text) {
                    return Ok(value);
                }
            }
            Some(Ok(Frame::Ping(_))) => socket.flush().await.map_err(|_| "offline")?,
            Some(Ok(Frame::Pong(_))) => return Ok(json!({"type": "pong"})),
            Some(Ok(Frame::Close(_))) | Some(Err(_)) | None => return Err("offline"),
            Some(Ok(_)) => {}
        }
    }
}

#[derive(Clone)]
struct Client {
    connection: String,
    id: String,
    session: AuthSession,
    http: reqwest::Client,
}

enum Body<'a> {
    Json(&'a Value),
    Proto(Vec<u8>),
}

impl Client {
    async fn send(&self, method: reqwest::Method, path: &str, body: Body<'_>) -> Result<Vec<u8>> {
        let (kind, bytes) = match body {
            Body::Json(v) => ("application/json", v.to_string().into_bytes()),
            Body::Proto(b) => ("application/x-protobuf", b),
        };
        for again in [true, false] {
            let token = self.session.token().await.map_err(|_| "signed_out")?;
            let sent = self
                .http
                .request(method.clone(), format!("{BASE}/{path}"))
                .bearer_auth(&token)
                .header("X-Spotify-Connection-Id", &self.connection)
                .header("Content-Type", kind)
                .header("Accept", kind)
                .header(reqwest::header::CONTENT_LENGTH, bytes.len())
                .body(bytes.clone())
                .send()
                .await
                .map_err(|_| "offline")?;
            match sent.status().as_u16() {
                200..=299 => return sent.bytes().await.map(|b| b.to_vec()).map_err(|_| "offline"),
                401 if again => {
                    let _ = self.session.refresh_after_unauthorized(&token).await;
                }
                401 => return Err("signed_out"),
                403 => return Err("denied"),
                404 => return Err("device_gone"),
                429 => return Err("rate_limited"),
                _ => return Err("failed"),
            }
        }
        Err("signed_out")
    }

    async fn cluster(&self) -> Result<Cluster> {
        let data = self.send(reqwest::Method::GET, &format!("cluster?device_id={}", self.id), Body::Proto(vec![])).await?;
        Cluster::parse_from_bytes(&data).map_err(|_| "failed")
    }

    async fn command(&self, target: &str, command: &Value) -> Result<()> {
        let body = json!({"command": command, "connection_type": "CONNECT", "intent_id": Uuid::new_v4().to_string()});
        let path = format!("player/command/from/{}/to/{target}", self.id);
        self.send(reqwest::Method::POST, &path, Body::Json(&body)).await.map(|_| ())
    }

    async fn transfer(&self, from: &str, to: &str, paused: bool) -> Result<()> {
        let body = json!({"transfer_options": {
            "restore_paused": if paused { "pause" } else { "resume" },
            "restore_position": "extrapolate",
        }});
        self.send(reqwest::Method::POST, &format!("connect/transfer/from/{from}/to/{to}"), Body::Json(&body)).await.map(|_| ())
    }
}

/// A song to start, inside what it is played from.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct Play {
    pub context: String,
    pub track: String,
    pub uid: String,
    pub shuffle: Option<bool>,
}

impl Play {
    fn command(&self) -> Value {
        let context = if self.context.is_empty() { &self.track } else { &self.context };
        let mut skip = json!({});
        if !self.track.is_empty() && self.track != *context {
            skip["track_uri"] = json!(self.track);
        }
        if !self.uid.is_empty() {
            skip["track_uid"] = json!(self.uid);
        }
        let mut options = json!({"license": "premium"});
        if skip != json!({}) {
            options["skip_to"] = skip;
        }
        if let Some(on) = self.shuffle {
            options["player_options_override"] = json!({"shuffling_context": on});
        }
        json!({
            "endpoint": "play",
            "context": {"uri": context, "url": format!("context://{context}")},
            "play_origin": {"feature_identifier": "mystify"},
            "options": options,
        })
    }
}

/// Shows the effect of a command before Spotify confirms it.
fn expect(state: &mut State, command: &Value, now: i64) {
    let Some(p) = state.player.as_mut() else { return };
    let on = command["value"].as_bool().unwrap_or(false);
    let position = p.position_at(now);
    match command["endpoint"].as_str().unwrap_or_default() {
        end @ ("pause" | "resume") => {
            (p.position_ms, p.as_of_ms) = (position, now);
            p.playing = end == "resume";
        }
        "seek_to" => (p.position_ms, p.as_of_ms) = (command["value"].as_i64().unwrap_or(position).clamp(0, p.duration_ms), now),
        "set_shuffling_context" => p.shuffle = on,
        "set_repeating_context" => p.repeat_context = on,
        "set_repeating_track" => p.repeat_track = on,
        _ => return,
    }
    state.revision += 1;
}

struct Inner {
    session: AuthSession,
    id: String,
    name: String,
    state: watch::Sender<State>,
    client: Mutex<Option<Client>>,
    enabled: watch::Sender<bool>,
}

#[derive(Clone)]
pub struct Connect(Arc<Inner>);

impl Connect {
    /// Starts switched off. Needs a running tokio runtime.
    pub fn new(session: AuthSession, id: String, name: String) -> Self {
        let me = Self(Arc::new(Inner {
            session,
            id,
            name,
            state: watch::channel(State { status: "off", ..Default::default() }).0,
            client: Mutex::new(None),
            enabled: watch::channel(false).0,
        }));
        tokio::spawn(me.clone().run());
        me
    }

    pub fn enable(&self, on: bool) {
        self.0.enabled.send_if_modified(|e| std::mem::replace(e, on) != on);
    }

    pub fn state(&self) -> State {
        self.0.state.borrow().clone()
    }

    /// Waits until the state is no longer the one with `revision`.
    pub async fn changed(&self, revision: u64, patience: Duration) -> State {
        let mut rx = self.0.state.subscribe();
        let _ = timeout(patience, rx.wait_for(|s| s.revision != revision)).await;
        self.state()
    }

    fn set_status(&self, connected: bool, status: &'static str) {
        self.0.state.send_if_modified(|s| {
            if (s.connected, s.status) == (connected, status) {
                return false;
            }
            (s.connected, s.status) = (connected, status);
            s.revision += 1;
            true
        });
    }

    fn publish(&self, cluster: &Cluster) {
        self.0.state.send_if_modified(|s| apply(s, cluster, &self.0.id, now_ms()));
    }

    fn client(&self) -> Result<Client> {
        self.0.client.lock().unwrap_or_else(|e| e.into_inner()).clone().ok_or("connecting")
    }

    pub async fn refresh(&self) -> Result<()> {
        let cluster = self.client()?.cluster().await?;
        self.publish(&cluster);
        Ok(())
    }

    /// Sends a command to `target`, or to whatever is playing when that is empty.
    pub async fn command(&self, target: &str, command: Value) -> Result<()> {
        let client = self.client()?;
        let active = self.state().active_id;
        let target = if target.is_empty() { active.as_str() } else { target };
        if target.is_empty() {
            return Err("no_device");
        }
        if target == active {
            self.0.state.send_modify(|s| expect(s, &command, now_ms()));
        }
        let result = client.command(target, &command).await;
        if result.is_err() {
            // What was shown early did not happen.
            let _ = self.refresh().await;
        }
        result
    }

    pub async fn play(&self, target: &str, play: &Play) -> Result<()> {
        self.command(target, play.command()).await
    }

    /// Moves playback to `to`. It goes on as before unless `play` says to start or to stop.
    pub async fn transfer(&self, to: &str, play: Option<bool>) -> Result<()> {
        let client = self.client()?;
        let state = self.state();
        if state.active_id == to {
            return match play {
                Some(on) => self.command(to, json!({"endpoint": if on { "resume" } else { "pause" }})).await,
                None => Ok(()),
            };
        }
        let from = if state.active_id.is_empty() { client.id.as_str() } else { &state.active_id };
        client.transfer(from, to, !play.unwrap_or(state.player.is_some_and(|p| p.playing))).await
    }

    pub async fn volume(&self, target: &str, volume: f32) -> Result<()> {
        let client = self.client()?;
        let volume = volume.clamp(0., 1.);
        let body = json!({"volume": (volume * 65535.).round() as u32, "connection_type": "CONNECT"});
        self.0.state.send_modify(|s| {
            if let Some(v) = s.devices.iter_mut().find(|d| d.id == target).and_then(|d| d.volume.as_mut()) {
                *v = volume;
                s.revision += 1;
            }
        });
        let path = format!("connect/volume/from/{}/to/{target}", client.id);
        client.send(reqwest::Method::PUT, &path, Body::Json(&body)).await.map(|_| ())
    }

    async fn run(self) {
        let mut enabled = self.0.enabled.subscribe();
        let mut delay = 1;
        loop {
            if !*enabled.borrow_and_update() {
                self.set_status(false, "off");
                if enabled.wait_for(|on| *on).await.is_err() {
                    return;
                }
                delay = 1;
            }
            self.set_status(false, "connecting");
            let start = Instant::now();
            let error = tokio::select! {
                _ = enabled.wait_for(|on| !*on) => None,
                e = self.session() => Some(e),
            };
            let client = self.0.client.lock().unwrap_or_else(|e| e.into_inner()).take();
            let Some(error) = error else {
                if let Some(client) = client {
                    let path = format!("devices/{}", client.id);
                    let _ = timeout(Duration::from_secs(3), client.send(reqwest::Method::DELETE, &path, Body::Proto(vec![]))).await;
                }
                continue;
            };
            self.set_status(false, error);
            if start.elapsed() > Duration::from_secs(30) {
                delay = 1;
            }
            if matches!(error, "rate_limited" | "denied") {
                delay = 60;
            }
            tokio::select! {
                _ = enabled.wait_for(|on| !*on) => {}
                _ = tokio::time::sleep(Duration::from_secs(delay)) => delay = (delay * 2).min(15),
            }
        }
    }

    /// One connection, from sign-on until it breaks. Returns why it broke.
    async fn session(&self) -> &'static str {
        match self.connection().await {
            Err(e) => e,
            Ok(never) => match never {},
        }
    }

    async fn connection(&self) -> Result<std::convert::Infallible> {
        let builder = || mystify_core::proxy::client_builder().redirect(reqwest::redirect::Policy::none());
        let token = self.0.session.token().await.map_err(|e| if mystify_core::auth::login_rejected(&e) { "signed_out" } else { "offline" })?;
        let http = builder().http1_only().build().map_err(|_| "failed")?;
        let mut socket = timeout(Duration::from_secs(15), dealer(&http, &token)).await.map_err(|_| "offline")??;
        let hello = timeout(Duration::from_secs(10), receive(&mut socket)).await.map_err(|_| "offline")??;
        let connection = hello["headers"]["Spotify-Connection-Id"].as_str().filter(|s| !s.is_empty()).ok_or("failed")?;
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert("app-platform", reqwest::header::HeaderValue::from_static("Win32"));
        let http = builder().timeout(Duration::from_secs(8)).default_headers(headers).user_agent(SPOTIFY_USER_AGENT).build().map_err(|_| "failed")?;
        let client = Client { connection: connection.into(), id: self.0.id.clone(), session: self.0.session.clone(), http };
        let body = registration(&self.0.id, &self.0.name).write_to_bytes().map_err(|_| "failed")?;
        let data = client.send(reqwest::Method::PUT, &format!("devices/{}", self.0.id), Body::Proto(body)).await?;
        let cluster = Cluster::parse_from_bytes(&data).map_err(|_| "failed")?;
        *self.0.client.lock().unwrap_or_else(|e| e.into_inner()) = Some(client.clone());
        self.publish(&cluster);

        let mut heartbeat = tokio::time::interval(Duration::from_secs(15));
        let mut look = tokio::time::interval(Duration::from_secs(10));
        look.reset();
        let mut waiting = false;
        loop {
            tokio::select! {
                _ = heartbeat.tick() => {
                    if waiting {
                        return Err("offline");
                    }
                    waiting = true;
                    self.say(&mut socket, "ping").await?;
                }
                // Pushes can get lost, and a paused player sends none.
                _ = look.tick() => match client.cluster().await {
                    Ok(cluster) => self.publish(&cluster),
                    Err("signed_out") => return Err("signed_out"),
                    Err(_) => {}
                },
                message = receive(&mut socket) => {
                    let v = message?;
                    match v["type"].as_str() {
                        Some("pong") => waiting = false,
                        Some("ping") => self.say(&mut socket, "pong").await?,
                        _ => if let Some(cluster) = pushed(&v) {
                            self.publish(&cluster);
                        },
                    }
                }
            }
        }
    }

    async fn say(&self, socket: &mut Socket, kind: &str) -> Result<()> {
        let frame = Frame::text(json!({"type": kind}).to_string());
        timeout(Duration::from_secs(5), socket.send(frame)).await.map_err(|_| "offline")?.map_err(|_| "offline")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::tests::cluster;

    #[test]
    fn a_song_in_a_playlist_starts_there() {
        let play = Play { context: "spotify:playlist:p".into(), track: "spotify:track:a".into(), uid: "u".into(), shuffle: Some(false) };
        let c = play.command();
        assert_eq!(c["endpoint"], "play");
        assert_eq!(c["context"], json!({"uri": "spotify:playlist:p", "url": "context://spotify:playlist:p"}));
        assert_eq!(c["options"]["skip_to"], json!({"track_uri": "spotify:track:a", "track_uid": "u"}));
        assert_eq!(c["options"]["player_options_override"]["shuffling_context"], false);
    }

    #[test]
    fn a_song_alone_and_a_whole_album_skip_to_nothing() {
        let song = Play { track: "spotify:track:a".into(), ..Default::default() }.command();
        assert_eq!(song["context"]["uri"], "spotify:track:a");
        let album = Play { context: "spotify:album:b".into(), ..Default::default() }.command();
        for c in [song, album] {
            assert!(c["options"].get("skip_to").is_none() && c["options"].get("player_options_override").is_none());
        }
    }

    #[test]
    fn commands_show_at_once() {
        let mut s = State::default();
        apply(&mut s, &cluster(true), "me", 0);
        let revision = s.revision;
        expect(&mut s, &json!({"endpoint": "pause"}), 1_000);
        let p = s.player.as_ref().unwrap();
        assert!(!p.playing);
        assert_eq!(p.position_at(50_000), 5_000);
        expect(&mut s, &json!({"endpoint": "seek_to", "value": 999_999_999}), 0);
        assert_eq!(s.player.as_ref().unwrap().position_ms, 200_000);
        expect(&mut s, &json!({"endpoint": "set_shuffling_context", "value": true}), 0);
        assert!(s.player.as_ref().unwrap().shuffle);
        assert_eq!(s.revision, revision + 3);
    }

    #[test]
    fn reads_pushed_clusters_plain_and_compressed() {
        use std::io::Write;
        let update = ClusterUpdate { cluster: MessageField::some(cluster(true)), ..Default::default() }.write_to_bytes().unwrap();
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gz.write_all(&update).unwrap();
        for bytes in [update, gz.finish().unwrap()] {
            let v = json!({"type": "message", "uri": "hm://connect-state/v1/cluster", "payloads": [STANDARD.encode(bytes)]});
            assert_eq!(pushed(&v).unwrap().active_device_id, "phone");
        }
        assert!(pushed(&json!({"uri": "hm://playlist/x", "payloads": ["AA=="]})).is_none());
        assert!(pushed(&json!({"uri": "hm://connect-state/v1/cluster", "payloads": ["!"]})).is_none());
    }

    #[test]
    fn registers_as_a_hidden_device_that_cannot_play() {
        let r = registration("id", "Mystify");
        let info = &r.device.device_info;
        assert!(!info.can_play && !info.capabilities.can_be_player && info.capabilities.hidden);
        assert!(!r.is_active);
    }
}
