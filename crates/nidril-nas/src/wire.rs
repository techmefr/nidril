//! What is needed to ask a NAS over the network: TLS with a certificate that can
//! be the very one the NAS made for itself, HTTP, and the messages of a WebSocket.

use crate::Outcome;
use rustls::{
    client::{
        danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
        WebPkiServerVerifier,
    },
    crypto::{aws_lc_rs, verify_tls12_signature, verify_tls13_signature, CryptoProvider},
    pki_types::{pem::PemObject, CertificateDer, ServerName, UnixTime},
    CertificateError, ClientConfig, ClientConnection, DigitallySignedStruct, Error, RootCertStore,
    SignatureScheme, StreamOwned,
};
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream, ToSocketAddrs},
    path::Path,
    sync::Arc,
    time::Duration,
};

const TIMEOUT: Duration = Duration::from_secs(20);
const MOST_BYTES: usize = 16 * 1024 * 1024;
const MOST_HEAD: usize = 16 * 1024;
const TEXT: u8 = 0x1;
const CLOSE: u8 = 0x8;
const PING: u8 = 0x9;
const PONG: u8 = 0xa;
const LAST: u8 = 0x80;
const MASKED: u8 = 0x80;

pub type Line = StreamOwned<ClientConnection, TcpStream>;

/// A NAS has the certificate it made for itself, for no name in particular: the
/// one that was written down is accepted, and nothing else.
#[derive(Debug)]
struct Pinned {
    known: CertificateDer<'static>,
    provider: Arc<CryptoProvider>,
}

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self,
        given: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        if given.as_ref() == self.known.as_ref() {
            return Ok(ServerCertVerified::assertion());
        }
        Err(CertificateError::ApplicationVerificationFailure.into())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        given: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        let known = &self.provider.signature_verification_algorithms;
        verify_tls12_signature(message, given, signed, known)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        given: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        let known = &self.provider.signature_verification_algorithms;
        verify_tls13_signature(message, given, signed, known)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        let known = &self.provider.signature_verification_algorithms;
        known.supported_schemes()
    }
}

/// The first address that answers: a name may have several, and not all are listened to.
fn reach(addresses: impl Iterator<Item = SocketAddr>) -> Outcome<TcpStream> {
    let mut refusal = "no address for this name".into();
    for address in addresses {
        match TcpStream::connect_timeout(&address, TIMEOUT) {
            Ok(stream) => return Ok(stream),
            Err(error) => refusal = error.into(),
        }
    }
    Err(refusal)
}

/// # Errors
/// When the NAS does not answer, or is not the one that is known.
pub fn connect(
    host: &str,
    port: u16,
    certificate: Option<&Path>,
    authorities: &Path,
) -> Outcome<Line> {
    let provider = Arc::new(aws_lc_rs::default_provider());
    let verifier: Arc<dyn ServerCertVerifier> = match certificate {
        Some(file) => Arc::new(Pinned {
            known: CertificateDer::from_pem_file(file)?,
            provider: provider.clone(),
        }),
        None => {
            let mut roots = RootCertStore::empty();
            for one in CertificateDer::pem_file_iter(authorities)? {
                roots.add(one?)?;
            }
            WebPkiServerVerifier::builder_with_provider(Arc::new(roots), provider.clone())
                .build()?
        }
    };
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    let stream = reach((host, port).to_socket_addrs()?)?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    let name = ServerName::try_from(host.to_string())?;
    Ok(StreamOwned::new(
        ClientConnection::new(Arc::new(config), name)?,
        stream,
    ))
}

fn head(line: &mut Line) -> Outcome<String> {
    let mut read = Vec::new();
    let mut byte = [0];
    while !read.ends_with(b"\r\n\r\n") {
        line.read_exact(&mut byte)?;
        read.push(byte[0]);
        if read.len() > MOST_HEAD {
            return Err("the answer starts with too much".into());
        }
    }
    Ok(String::from_utf8_lossy(&read).into_owned())
}

fn status(head: &str) -> Option<u16> {
    head.split(' ').nth(1)?.parse().ok()
}

/// One question over HTTP, and the whole of its answer.
///
/// # Errors
/// When there is none, or not with a 200.
pub fn post(mut line: Line, host: &str, path: &str, key: &str, body: &str) -> Outcome<Vec<u8>> {
    // The older version: the answer then ends with the line, and comes in one piece.
    write!(
        line,
        "POST {path} HTTP/1.0\r\nHost: {host}\r\nx-api-key: {key}\r\nContent-Type: application/json\r\nAccept: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )?;
    line.flush()?;
    let head = head(&mut line)?;
    match status(&head) {
        Some(200) => {}
        Some(401 | 403) => return Err(crate::REFUSED.into()),
        _ => return Err("the answer is not a 200".into()),
    }
    let length = head.lines().find_map(|one| {
        let (name, value) = one.split_once(':')?;
        name.eq_ignore_ascii_case("content-length")
            .then(|| value.trim().parse::<usize>().ok())?
    });
    let mut answer = Vec::new();
    match length {
        Some(length) if length > MOST_BYTES => return Err("the answer is too long".into()),
        Some(length) => {
            answer.resize(length, 0);
            line.read_exact(&mut answer)?;
        }
        None => {
            line.take(MOST_BYTES as u64 + 1).read_to_end(&mut answer)?;
            if answer.len() > MOST_BYTES {
                return Err("the answer is too long".into());
            }
        }
    }
    Ok(answer)
}

fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for group in bytes.chunks(3) {
        let mut all = 0_u32;
        for at in 0..3 {
            all = all << 8 | u32::from(group.get(at).copied().unwrap_or(0));
        }
        for at in 0..4 {
            let digit = DIGITS[(all >> (18 - 6 * at) & 63) as usize];
            text.push(if at > group.len() {
                '='
            } else {
                char::from(digit)
            });
        }
    }
    text
}

/// A conversation by whole messages, over a WebSocket.
pub struct Messages(Line);

impl Messages {
    /// # Errors
    /// When the NAS does not take it.
    pub fn open(mut line: Line, host: &str, path: &str) -> Outcome<Self> {
        let mut nonce = [0; 16];
        ::aws_lc_rs::rand::fill(&mut nonce)?;
        write!(
            line,
            "GET {path} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {}\r\nSec-WebSocket-Version: 13\r\n\r\n",
            base64(&nonce)
        )?;
        line.flush()?;
        if status(&head(&mut line)?) != Some(101) {
            return Err("this NAS does not speak this language".into());
        }
        Ok(Self(line))
    }

    fn send(&mut self, kind: u8, text: &[u8]) -> Outcome<()> {
        let mut mask = [0; 4];
        ::aws_lc_rs::rand::fill(&mut mask)?;
        let mut frame = vec![LAST | kind];
        match text.len() {
            length @ 0..=125 => frame.push(MASKED | u8::try_from(length)?),
            length @ 126..=65535 => {
                frame.push(MASKED | 126);
                frame.extend(u16::try_from(length)?.to_be_bytes());
            }
            length => {
                frame.push(MASKED | 127);
                frame.extend((length as u64).to_be_bytes());
            }
        }
        frame.extend(mask);
        frame.extend(text.iter().zip(mask.iter().cycle()).map(|(a, b)| a ^ b));
        self.0.write_all(&frame)?;
        Ok(self.0.flush()?)
    }

    fn exact<const N: usize>(&mut self) -> Outcome<[u8; N]> {
        let mut bytes = [0; N];
        self.0.read_exact(&mut bytes)?;
        Ok(bytes)
    }

    /// # Errors
    /// When the line is cut.
    pub fn say(&mut self, text: &str) -> Outcome<()> {
        self.send(TEXT, text.as_bytes())
    }

    /// The next message, however many pieces it comes in.
    ///
    /// # Errors
    /// When the line is cut, or the message too long.
    pub fn hear(&mut self) -> Outcome<Vec<u8>> {
        let mut message = Vec::new();
        loop {
            let [first, second] = self.exact()?;
            if second & MASKED != 0 {
                return Err("a NAS does not hide what it says".into());
            }
            let length = match second {
                126 => u64::from(u16::from_be_bytes(self.exact()?)),
                127 => u64::from_be_bytes(self.exact()?),
                short => u64::from(short),
            };
            let length = usize::try_from(length)?;
            if message.len().saturating_add(length) > MOST_BYTES {
                return Err("the answer is too long".into());
            }
            let mut piece = vec![0; length];
            self.0.read_exact(&mut piece)?;
            match first & 0x0f {
                CLOSE => return Err("the NAS hung up".into()),
                PING => self.send(PONG, &piece)?,
                PONG => {}
                _ => {
                    message.append(&mut piece);
                    if first & LAST != 0 {
                        return Ok(message);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::net::{SocketAddr, TcpListener};

    #[test]
    fn an_address_nobody_listens_to_gives_way_to_the_next() {
        let free = || TcpListener::bind("127.0.0.1:0").unwrap();
        let closed: SocketAddr = free().local_addr().unwrap();
        let listener = free();
        let open = listener.local_addr().unwrap();
        let stream = super::reach([closed, open].into_iter()).unwrap();
        assert_eq!(stream.peer_addr().unwrap(), open);
        assert!(super::reach([closed].into_iter()).is_err());
        assert!(super::reach(std::iter::empty()).is_err());
    }

    #[test]
    fn the_word_of_the_handshake_is_in_base64() {
        for (bytes, text) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(super::base64(bytes.as_bytes()), text);
        }
    }
}
