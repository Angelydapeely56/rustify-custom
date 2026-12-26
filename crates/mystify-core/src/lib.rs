//! Core transport/client layer for the Rust Spotify engine.
//! Phase 0: token loading, spclient REST, pathfinder persisted GraphQL.

pub mod actions;
pub mod auth;
#[cfg(feature = "playback")]
pub mod cache;
pub mod canvas;
pub mod catalog;
pub mod client;
#[cfg(feature = "playback")]
pub mod dj;
#[cfg(feature = "playback")]
pub mod downloads;
pub mod error;
pub mod friends;
#[cfg(feature = "playback")]
pub mod local_files;
pub mod login;
pub mod lyrics;
#[cfg(feature = "playback")]
pub mod mix;
pub mod pathfinder;
#[cfg(feature = "playback")]
pub mod playplay;
pub mod podcast;
pub mod proxy;
pub mod readings;
pub mod releases;
pub mod spclient;
pub mod time_zone;
pub mod user_data;
pub mod util;
mod proto;

pub use auth::{AccessToken, AuthSession, Dbrts};
pub use login::{await_device_login, load_stored_session, refresh_stored_session, save_stored_session, start_device_login, StoredSession};
#[cfg(feature = "playback")]
pub use cache::AudioCache;
pub use client::ApiClient;
pub use error::SpotifyError;
pub use pathfinder::Pathfinder;
pub use spclient::{AutoplayContext, SpClient};
