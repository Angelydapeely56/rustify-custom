//! What the interface sees of Spotify Connect.

use crate::wire::*;
use serde::Serialize;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct State {
    pub revision: u64,
    pub connected: bool,
    /// A fixed label such as `connecting`, never the text of a transport error.
    pub status: &'static str,
    pub active_id: String,
    pub devices: Vec<Device>,
    pub player: Option<Player>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub kind: &'static str,
    pub model: String,
    pub active: bool,
    /// From 0 to 1, or nothing when the device keeps its volume to itself.
    pub volume: Option<f32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Song {
    pub uri: String,
    pub uid: String,
    pub title: String,
    pub artist: String,
    pub image: String,
    /// Whether the listener put it into the queue by hand.
    pub queued: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Player {
    pub context_uri: String,
    pub context_title: String,
    pub song: Song,
    pub album_uri: String,
    pub artist_uri: String,
    pub next: Vec<Song>,
    pub playing: bool,
    pub buffering: bool,
    /// The position at `as_of_ms` on the clock of this phone.
    pub position_ms: i64,
    pub as_of_ms: i64,
    pub duration_ms: i64,
    pub speed: f64,
    pub shuffle: bool,
    pub repeat_context: bool,
    pub repeat_track: bool,
    pub can_seek: bool,
    pub can_skip_next: bool,
    pub can_skip_prev: bool,
}

impl Player {
    pub fn position_at(&self, now: i64) -> i64 {
        let passed = if self.playing { ((now - self.as_of_ms).max(0) as f64 * self.speed) as i64 } else { 0 };
        (self.position_ms + passed).clamp(0, self.duration_ms.max(0))
    }
}

fn kind(d: &DeviceInfo) -> &'static str {
    match d.device_type.enum_value_or_default() {
        DeviceType::COMPUTER | DeviceType::CHROMEBOOK => "computer",
        DeviceType::TABLET => "tablet",
        DeviceType::SMARTPHONE => "phone",
        DeviceType::SPEAKER | DeviceType::AVR | DeviceType::AUDIO_DONGLE | DeviceType::CAST_AUDIO | DeviceType::HOME_THING => "speaker",
        DeviceType::TV | DeviceType::STB | DeviceType::CAST_VIDEO => "tv",
        DeviceType::AUTOMOBILE | DeviceType::CAR_THING => "car",
        DeviceType::GAME_CONSOLE => "console",
        DeviceType::SMARTWATCH => "watch",
        _ => "other",
    }
}

fn song(t: &ProvidedTrack) -> Song {
    let get = |keys: &[&str]| keys.iter().find_map(|k| t.metadata.get(*k).filter(|v| !v.is_empty()).cloned()).unwrap_or_default();
    Song {
        uri: t.uri.clone(),
        uid: t.uid.clone(),
        title: get(&["title"]),
        artist: get(&["artist_name"]),
        image: mystify_core::catalog::image_url(&get(&["image_large_url", "image_url", "image_xlarge_url"])),
        queued: t.provider == "queue",
    }
}

fn player(c: &Cluster, now: i64) -> Option<Player> {
    let p = c.player_state.as_ref()?;
    if p.track.uri.is_empty() {
        return None;
    }
    let playing = p.is_playing && !p.is_paused;
    let speed = if p.playback_speed > 0. { p.playback_speed } else { 1. };
    // Measured between two times of Spotify's clock, so a wrong clock on the phone does not matter.
    let since = c.server_timestamp_ms - p.timestamp;
    let passed = if playing && p.timestamp > 0 && (0..86_400_000).contains(&since) { (since as f64 * speed) as i64 } else { 0 };
    let r = &p.restrictions;
    let first = |uri: &str, key: &str| if uri.is_empty() { p.track.metadata.get(key).cloned().unwrap_or_default() } else { uri.to_owned() };
    Some(Player {
        context_uri: p.context_uri.clone(),
        context_title: p.context_metadata.get("context_description").cloned().unwrap_or_default(),
        song: song(&p.track),
        album_uri: first(&p.track.album_uri, "album_uri"),
        artist_uri: first(&p.track.artist_uri, "artist_uri"),
        next: p.next_tracks.iter().filter(|t| t.uri.starts_with("spotify:track:") || t.uri.starts_with("spotify:episode:"))
            .filter(|t| t.metadata.get("hidden").is_none_or(|h| h != "true")).take(50).map(song).collect(),
        playing,
        buffering: p.is_buffering,
        position_ms: (p.position_as_of_timestamp.max(0) + passed).min(p.duration.max(0)),
        as_of_ms: now,
        duration_ms: p.duration.max(0),
        speed,
        shuffle: p.options.shuffling_context,
        repeat_context: p.options.repeating_context,
        repeat_track: p.options.repeating_track,
        can_seek: r.disallow_seeking_reasons.is_empty(),
        can_skip_next: r.disallow_skipping_next_reasons.is_empty(),
        can_skip_prev: r.disallow_skipping_prev_reasons.is_empty(),
    })
}

/// Devices that can play, without this app itself. The active one comes first.
fn devices(c: &Cluster, own: &str) -> Vec<Device> {
    let mut all: Vec<Device> = c
        .device
        .iter()
        .filter(|(id, d)| *id != own && d.can_play && !d.is_offline && !d.capabilities.hidden && !d.capabilities.connect_disabled)
        .map(|(id, d)| Device {
            id: id.clone(),
            name: d.name.clone(),
            kind: kind(d),
            model: d.model.clone(),
            active: *id == c.active_device_id,
            volume: (!d.capabilities.disable_volume).then_some(d.volume.min(65535) as f32 / 65535.),
        })
        .collect();
    all.sort_by_key(|d| (!d.active, d.name.to_lowercase(), d.id.clone()));
    all
}

/// Applies a cluster to `state`. Returns whether anything changed besides the clock.
pub fn apply(state: &mut State, c: &Cluster, own: &str, now: i64) -> bool {
    let mut new = State {
        revision: state.revision,
        connected: true,
        status: "ready",
        active_id: if c.active_device_id == own { String::new() } else { c.active_device_id.clone() },
        devices: devices(c, own),
        player: player(c, now),
    };
    if let (Some(old), Some(new)) = (&state.player, &mut new.player) {
        // The same moment read a little later. Keeping it avoids a jump of the progress bar.
        if old.playing == new.playing && old.song.uri == new.song.uri && (old.position_at(now) - new.position_ms).abs() < 700 {
            (new.position_ms, new.as_of_ms) = (old.position_ms, old.as_of_ms);
        }
    }
    if new == *state {
        return false;
    }
    new.revision += 1;
    *state = new;
    true
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use protobuf::MessageField;

    pub fn device(name: &str, kind: DeviceType) -> DeviceInfo {
        DeviceInfo { can_play: true, name: name.into(), volume: 65535, device_type: kind.into(), model: "Pixel 9".into(), ..Default::default() }
    }

    pub fn cluster(playing: bool) -> Cluster {
        let mut track = ProvidedTrack { uri: "spotify:track:a".into(), uid: "u".into(), provider: "context".into(), ..Default::default() };
        track.metadata.insert("title".into(), "Low Sun".into());
        track.metadata.insert("image_url".into(), "spotify:image:abc".into());
        track.metadata.insert("album_uri".into(), "spotify:album:b".into());
        let queued = ProvidedTrack { uri: "spotify:track:q".into(), provider: "queue".into(), ..Default::default() };
        let delimiter = ProvidedTrack { uri: "spotify:delimiter".into(), ..Default::default() };
        let mut c = Cluster {
            active_device_id: "phone".into(),
            server_timestamp_ms: 10_000,
            player_state: MessageField::some(RemoteState {
                track: MessageField::some(track),
                next_tracks: vec![queued, delimiter],
                timestamp: 7_000,
                position_as_of_timestamp: 1_000,
                duration: 200_000,
                is_playing: true,
                is_paused: !playing,
                ..Default::default()
            }),
            ..Default::default()
        };
        c.device.insert("phone".into(), device("Pixel 9", DeviceType::SMARTPHONE));
        c.device.insert("pc".into(), device("Desk", DeviceType::COMPUTER));
        c.device.insert("me".into(), device("Mystify", DeviceType::SMARTPHONE));
        c
    }

    #[test]
    fn shows_what_plays_and_where() {
        let mut s = State::default();
        // The clock of the phone is far off. The song still stands at four seconds.
        assert!(apply(&mut s, &cluster(true), "me", 999_000));
        let p = s.player.as_ref().unwrap();
        assert_eq!((p.position_ms, p.as_of_ms, p.playing), (4_000, 999_000, true));
        assert_eq!(p.position_at(1_000_000), 5_000);
        assert_eq!((p.song.title.as_str(), p.song.image.as_str()), ("Low Sun", "https://i.scdn.co/image/abc"));
        assert_eq!(p.album_uri, "spotify:album:b");
        assert_eq!(p.next.len(), 1);
        assert!(p.next[0].queued);
        let names: Vec<_> = s.devices.iter().map(|d| (d.name.as_str(), d.active)).collect();
        assert_eq!(names, [("Pixel 9", true), ("Desk", false)]);
    }

    #[test]
    fn a_paused_song_stands_still() {
        let mut s = State::default();
        apply(&mut s, &cluster(false), "me", 0);
        assert_eq!(s.player.unwrap().position_at(60_000), 1_000);
    }

    #[test]
    fn the_same_state_again_wakes_nobody() {
        let mut s = State::default();
        apply(&mut s, &cluster(true), "me", 0);
        let mut later = cluster(true);
        later.server_timestamp_ms += 3_000;
        assert!(!apply(&mut s, &later, "me", 3_100));
        later.server_timestamp_ms += 30_000;
        assert!(apply(&mut s, &later, "me", 3_200), "a seek has to show");
    }

    #[test]
    fn nothing_playing_and_hidden_devices() {
        let mut c = cluster(true);
        c.player_state = MessageField::none();
        c.device.get_mut("pc").unwrap().is_offline = true;
        c.device.get_mut("phone").unwrap().can_play = false;
        let mut s = State::default();
        apply(&mut s, &c, "me", 0);
        assert!(s.player.is_none() && s.devices.is_empty());
    }
}
