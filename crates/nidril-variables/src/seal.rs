//! A value sealed for one host, one application and one name. Whoever carries it
//! learns nothing, and cannot use it elsewhere.
//!
//! P-256 key agreement with a key made for this value, HKDF-SHA256, AES-256-GCM.
//! The sealed value is that public key, then the ciphertext and its tag.

use aws_lc_rs::{
    aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM, NONCE_LEN},
    agreement::{agree, PrivateKey, UnparsedPublicKey, ECDH_P256},
    encoding::{AsDer, Pkcs8V1Der},
    error::Unspecified,
    hkdf::{KeyType, Salt, HKDF_SHA256},
};

const POINT: usize = 65;
const TAG: usize = 16;
const KEY: usize = 32;
const LABEL: &str = "nidril variable v1";

pub struct HostKey {
    key: PrivateKey,
    public: Vec<u8>,
}

struct Length;

impl KeyType for Length {
    fn len(&self) -> usize {
        KEY + NONCE_LEN
    }
}

fn context(app: &str, name: &str, once: &[u8], host: &[u8]) -> Vec<u8> {
    let mut text = format!("{LABEL}\n{app}\n{name}\n").into_bytes();
    text.extend(once);
    text.extend(host);
    text
}

/// The key and nonce serve once: they come from a key made for this value.
fn cipher(
    own: &PrivateKey,
    other: &[u8],
    context: &[u8],
) -> Result<(LessSafeKey, Nonce), Unspecified> {
    agree(
        own,
        UnparsedPublicKey::new(&ECDH_P256, other),
        Unspecified,
        |secret| {
            let mut out = [0; KEY + NONCE_LEN];
            Salt::new(HKDF_SHA256, &[])
                .extract(secret)
                .expand(&[context], Length)?
                .fill(&mut out)?;
            let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &out[..KEY])?);
            Ok((key, Nonce::try_assume_unique_for_key(&out[KEY..])?))
        },
    )
}

impl HostKey {
    pub fn generate() -> Result<Self, Unspecified> {
        Self::of(PrivateKey::generate(&ECDH_P256)?)
    }

    pub fn from_der(der: &[u8]) -> Result<Self, Unspecified> {
        Self::of(PrivateKey::from_private_key_der(&ECDH_P256, der).map_err(|_| Unspecified)?)
    }

    fn of(key: PrivateKey) -> Result<Self, Unspecified> {
        let public = key.compute_public_key()?.as_ref().to_vec();
        Ok(Self { key, public })
    }

    pub fn to_der(&self) -> Result<Vec<u8>, Unspecified> {
        let der: Pkcs8V1Der<'_> = self.key.as_der()?;
        Ok(der.as_ref().to_vec())
    }

    pub fn public(&self) -> &[u8] {
        &self.public
    }

    pub fn open(&self, app: &str, name: &str, sealed: &[u8]) -> Result<Vec<u8>, Unspecified> {
        if sealed.len() < POINT + TAG {
            return Err(Unspecified);
        }
        let (once, body) = sealed.split_at(POINT);
        let (key, nonce) = cipher(&self.key, once, &context(app, name, once, &self.public))?;
        let mut body = body.to_vec();
        let length = key.open_in_place(nonce, Aad::empty(), &mut body)?.len();
        body.truncate(length);
        Ok(body)
    }
}

pub fn seal(host: &[u8], app: &str, name: &str, value: &[u8]) -> Result<Vec<u8>, Unspecified> {
    let own = PrivateKey::generate(&ECDH_P256)?;
    let once = own.compute_public_key()?.as_ref().to_vec();
    let (key, nonce) = cipher(&own, host, &context(app, name, &once, host))?;
    let mut body = value.to_vec();
    key.seal_in_place_append_tag(nonce, Aad::empty(), &mut body)?;
    Ok([once, body].concat())
}
