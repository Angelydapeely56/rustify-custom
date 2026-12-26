//! Friend Activity (`presence-view/v1/buddylist`) client and parser.

use crate::client::ApiClient;
use crate::error::SpotifyError;
use serde_json::Value;

pub const BUDDYLIST_URL: &str = "https://spclient.wg.spotify.com/presence-view/v1/buddylist";
const LISTENING_NOW_MS: u64 = 5 * 60 * 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FriendContextKind {
    Playlist,
    Album,
    Artist,
    Other,
}

impl FriendContextKind {
    pub fn from_uri(uri: &str) -> Self {
        if uri.starts_with("spotify:playlist:") || uri.starts_with("spotify:collection:") {
            Self::Playlist
        } else if uri.starts_with("spotify:album:") {
            Self::Album
        } else if uri.starts_with("spotify:artist:") {
            Self::Artist
        } else {
            Self::Other
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FriendUser {
    pub uri: String,
    pub name: String,
    pub image_url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FriendTrack {
    pub uri: String,
    pub name: String,
    pub artist_name: String,
    pub artist_uri: String,
    pub album_name: String,
    pub album_uri: String,
    pub image_url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FriendContext {
    pub uri: String,
    pub name: String,
    pub kind: FriendContextKind,
}

impl Default for FriendContext {
    fn default() -> Self {
        Self {
            uri: String::new(),
            name: String::new(),
            kind: FriendContextKind::Other,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FriendActivity {
    pub timestamp: u64,
    pub user: FriendUser,
    pub track: FriendTrack,
    pub context: FriendContext,
}

fn normalize_image_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(id) = trimmed.strip_prefix("spotify:image:") {
        format!("https://i.scdn.co/image/{id}")
    } else if trimmed.starts_with("https://") {
        trimmed.to_owned()
    } else {
        String::new()
    }
}

fn str_field(obj: &Value, key: &str) -> String {
    obj.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_owned()
}

/// Parses Spotify's `presence-view/v1/buddylist` JSON payload into sorted entries.
pub fn parse_buddylist_json(value: &Value) -> Vec<FriendActivity> {
    let Some(items) = value.get("friends").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut friends: Vec<FriendActivity> = items
        .iter()
        .filter_map(|item| {
            if !item.is_object() {
                return None;
            }
            let timestamp = item.get("timestamp").and_then(Value::as_u64).unwrap_or(0);
            let user_val = item.get("user").unwrap_or(&Value::Null);
            let track_val = item.get("track").unwrap_or(&Value::Null);
            let artist_val = track_val.get("artist").unwrap_or(&Value::Null);
            let album_val = track_val.get("album").unwrap_or(&Value::Null);
            let context_val = item.get("context").unwrap_or(&Value::Null);

            let user_name = {
                let name = str_field(user_val, "name");
                if name.is_empty() {
                    "Unknown".to_owned()
                } else {
                    name
                }
            };
            let track_name = str_field(track_val, "name");
            let context_uri = str_field(context_val, "uri");
            let context_name = str_field(context_val, "name");

            Some(FriendActivity {
                timestamp,
                user: FriendUser {
                    uri: str_field(user_val, "uri"),
                    name: user_name,
                    image_url: normalize_image_url(&str_field(user_val, "imageUrl")),
                },
                track: FriendTrack {
                    uri: str_field(track_val, "uri"),
                    name: track_name,
                    artist_name: str_field(artist_val, "name"),
                    artist_uri: str_field(artist_val, "uri"),
                    album_name: str_field(album_val, "name"),
                    album_uri: str_field(album_val, "uri"),
                    image_url: normalize_image_url(&str_field(track_val, "imageUrl")),
                },
                context: FriendContext {
                    kind: FriendContextKind::from_uri(&context_uri),
                    uri: context_uri,
                    name: context_name,
                },
            })
        })
        .collect();
    friends.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
    friends
}

/// Loads the authenticated listener's Friend Activity feed from Spotify spclient.
pub async fn load_friend_activity(api: &ApiClient) -> Result<Vec<FriendActivity>, SpotifyError> {
    let json = api.get_json(BUDDYLIST_URL).await?;
    Ok(parse_buddylist_json(&json))
}

/// Returns true when the friend's last play timestamp is within the last 5 minutes.
pub fn is_listening_now(timestamp_ms: u64, now_ms: u64) -> bool {
    timestamp_ms > 0 && now_ms.saturating_sub(timestamp_ms) <= LISTENING_NOW_MS
}

/// Formats a compact relative age label matching Spotify's Friend Activity sidebar.
pub fn format_activity_age(timestamp_ms: u64, now_ms: u64) -> String {
    if timestamp_ms == 0 {
        return String::new();
    }
    let elapsed_min = now_ms.saturating_sub(timestamp_ms) / 60_000;
    if elapsed_min < 1 {
        "now".to_owned()
    } else if elapsed_min < 60 {
        format!("{elapsed_min} min")
    } else {
        let elapsed_hr = elapsed_min / 60;
        if elapsed_hr < 24 {
            format!("{elapsed_hr} hr")
        } else {
            format!("{} d", elapsed_hr / 24)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_and_sorts_buddylist_entries() {
        let payload = json!({
            "friends": [
                {
                    "timestamp": 1000,
                    "user": {
                        "uri": "spotify:user:alice",
                        "name": "Alice",
                        "imageUrl": "spotify:image:abc123"
                    },
                    "track": {
                        "uri": "spotify:track:t1",
                        "name": "Song One",
                        "artist": { "uri": "spotify:artist:a1", "name": "Artist One" },
                        "album": { "uri": "spotify:album:al1", "name": "Album One" }
                    },
                    "context": {
                        "uri": "spotify:playlist:p1",
                        "name": "My Playlist"
                    }
                },
                {
                    "timestamp": 2000,
                    "user": {
                        "uri": "spotify:user:bob",
                        "name": "Bob",
                        "imageUrl": "https://i.scdn.co/image/def456"
                    },
                    "track": {
                        "uri": "spotify:track:t2",
                        "name": "Song Two",
                        "artist": { "uri": "spotify:artist:a2", "name": "Artist Two" }
                    },
                    "context": {
                        "uri": "spotify:album:al2",
                        "name": "Album Two"
                    }
                }
            ]
        });
        let parsed = parse_buddylist_json(&payload);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].user.name, "Bob");
        assert_eq!(parsed[0].user.image_url, "https://i.scdn.co/image/def456");
        assert_eq!(parsed[0].context.kind, FriendContextKind::Album);
        assert_eq!(parsed[1].user.name, "Alice");
        assert_eq!(parsed[1].user.image_url, "https://i.scdn.co/image/abc123");
        assert_eq!(parsed[1].context.kind, FriendContextKind::Playlist);
    }

    #[test]
    fn formats_listening_now_and_age() {
        let now = 10 * 86_400_000;
        assert!(is_listening_now(now - 2 * 60_000, now));
        assert!(!is_listening_now(now - 10 * 60_000, now));
        assert_eq!(format_activity_age(now - 20_000, now), "now");
        assert_eq!(format_activity_age(now - 45 * 60_000, now), "45 min");
        assert_eq!(format_activity_age(now - 3 * 3_600_000, now), "3 hr");
        assert_eq!(format_activity_age(now - 2 * 86_400_000, now), "2 d");
    }
}
