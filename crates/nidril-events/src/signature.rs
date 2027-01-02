//! Signed the way of Standard Webhooks: whoever receives checks who sent it,
//! and when, with a library that already exists.

use aws_lc_rs::hmac;

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const PREFIX: &str = "whsec_";
const SHORTEST_KEY: usize = 24;

pub fn encode(bytes: &[u8]) -> String {
    let mut text = String::new();
    for group in bytes.chunks(3) {
        let whole = group
            .iter()
            .chain([0, 0].iter())
            .take(3)
            .fold(0u32, |all, byte| (all << 8) | u32::from(*byte));
        for place in 0..4 {
            if place > group.len() {
                text.push('=');
            } else {
                text.push(char::from(
                    ALPHABET[(whole >> (18 - 6 * place) & 63) as usize],
                ));
            }
        }
    }
    text
}

pub fn decode(text: &str) -> Option<Vec<u8>> {
    let text = text.trim_end_matches('=');
    let (mut bytes, mut held, mut bits) = (Vec::new(), 0u32, 0);
    for letter in text.bytes() {
        let value = ALPHABET.iter().position(|one| *one == letter)?;
        held = (held << 6) | u32::try_from(value).ok()?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((held >> bits) as u8);
            held &= (1 << bits) - 1;
        }
    }
    Some(bytes)
}

/// The key a secret holds, when it is one that protects something.
pub fn key(secret: &str) -> Option<Vec<u8>> {
    let bytes = decode(secret.trim().strip_prefix(PREFIX)?)?;
    (bytes.len() >= SHORTEST_KEY).then_some(bytes)
}

pub fn sign(key: &[u8], id: &str, at: u64, body: &str) -> String {
    let key = hmac::Key::new(hmac::HMAC_SHA256, key);
    let tag = hmac::sign(&key, format!("{id}.{at}.{body}").as_bytes());
    format!("v1,{}", encode(tag.as_ref()))
}
