//! Files encrypted with a key that the app hands over at start. On Android the key itself is
//! wrapped by the Android Keystore, which only Java code can reach.

use super::SpotifyError;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM, NONCE_LEN};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{de::DeserializeOwned, Serialize};
use std::io;

const AAD: &[u8] = b"mystify-session-v1";

#[cfg(target_os = "android")]
static KEY: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();

/// Sets the key of this run. Later calls change nothing.
#[cfg(target_os = "android")]
pub fn set_storage_key(key: [u8; 32]) {
    let _ = KEY.set(key);
}

/// Without a key nothing is written, rather than written in the clear.
#[cfg(target_os = "android")]
pub(super) fn key() -> Result<&'static [u8; 32], SpotifyError> {
    KEY.get().ok_or_else(|| io::Error::other("no storage key").into())
}

fn cipher(key: &[u8; 32]) -> LessSafeKey {
    LessSafeKey::new(UnboundKey::new(&AES_256_GCM, key).expect("a key of 32 bytes"))
}

pub(super) fn encode(key: &[u8; 32], value: &impl Serialize) -> Result<Vec<u8>, SpotifyError> {
    let mut nonce = [0u8; NONCE_LEN];
    SystemRandom::new().fill(&mut nonce).map_err(|_| io::Error::other("no random numbers"))?;
    let mut body = serde_json::to_vec(value)?;
    cipher(key)
        .seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::from(AAD), &mut body)
        .map_err(|_| io::Error::other("could not encrypt"))?;
    Ok([&nonce[..], &body].concat())
}

pub(super) fn decode<T: DeserializeOwned>(key: &[u8; 32], mut bytes: Vec<u8>) -> Result<T, SpotifyError> {
    let invalid = || io::Error::from(io::ErrorKind::InvalidData);
    let (nonce, body) = bytes.split_at_mut_checked(NONCE_LEN).ok_or_else(invalid)?;
    let nonce = Nonce::try_assume_unique_for_key(nonce).map_err(|_| invalid())?;
    let plain = cipher(key).open_in_place(nonce, Aad::from(AAD), body).map_err(|_| invalid())?;
    Ok(serde_json::from_slice(plain)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sealed_value_comes_back_and_hides_its_text() {
        let sealed = encode(&[7; 32], &"SECRET_REFRESH").unwrap();
        assert!(!sealed.windows(6).any(|w| w == b"SECRET"));
        assert_eq!(decode::<String>(&[7; 32], sealed).unwrap(), "SECRET_REFRESH");
    }

    #[test]
    fn every_write_uses_a_new_nonce() {
        assert_ne!(encode(&[7; 32], &1).unwrap(), encode(&[7; 32], &1).unwrap());
    }

    #[test]
    fn a_wrong_key_or_a_damaged_file_is_refused() {
        let sealed = encode(&[7; 32], &"x").unwrap();
        assert!(decode::<String>(&[8; 32], sealed.clone()).is_err());
        assert!(decode::<String>(&[7; 32], sealed[..5].to_vec()).is_err());
        let mut damaged = sealed;
        *damaged.last_mut().unwrap() ^= 1;
        assert!(decode::<String>(&[7; 32], damaged).is_err());
    }
}
