//! Base64 for addresses, without padding: a sealed value is one word.

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

pub fn encode(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let word = (0..3).fold(0_u32, |word, at| {
            word << 8 | u32::from(chunk.get(at).copied().unwrap_or(0))
        });
        for at in 0..=chunk.len() {
            let letter = word >> (18 - 6 * at) & 63;
            text.push(char::from(LETTERS[letter as usize]));
        }
    }
    text
}

pub fn decode(text: &str) -> Option<Vec<u8>> {
    let letters = text
        .bytes()
        .map(|b| LETTERS.iter().position(|letter| *letter == b))
        .collect::<Option<Vec<_>>>()?;
    let mut bytes = Vec::with_capacity(letters.len() * 3 / 4);
    for chunk in letters.chunks(4) {
        if chunk.len() == 1 {
            return None;
        }
        let word = (0..4).fold(0, |word, at| {
            word << 6 | chunk.get(at).copied().unwrap_or(0)
        });
        let [_, .., a, b, c] = word.to_be_bytes();
        bytes.extend(&[a, b, c][..chunk.len() - 1]);
    }
    // One value has one text.
    (encode(&bytes) == text).then_some(bytes)
}
