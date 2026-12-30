//! The bounded subset of HTTP/1.1 both sides speak: one request per
//! connection, a declared length, no chunking.

use std::io::{self, BufRead, BufReader, Read, Write};

const MAX_HEAD: u64 = 4 * 1024;
pub const MAX_BODY: usize = 8 * 1024;

pub struct Message {
    pub start: String,
    headers: Vec<(String, String)>,
    pub body: String,
}

impl Message {
    /// The value of a header, by its lowercase name.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find_map(|(key, value)| (key == name).then_some(value.as_str()))
    }
}

fn invalid(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_string())
}

fn line(reader: &mut impl BufRead) -> io::Result<String> {
    let mut line = String::new();
    reader.read_line(&mut line)?;
    match line.strip_suffix("\r\n") {
        Some(text) => Ok(text.to_string()),
        None => Err(invalid("truncated or oversized message")),
    }
}

pub fn read(stream: &mut impl Read) -> io::Result<Message> {
    read_at_most(stream, MAX_BODY)
}

pub fn read_at_most(stream: &mut impl Read, max: usize) -> io::Result<Message> {
    let mut reader = BufReader::new(stream.take(MAX_HEAD + max as u64));
    let start = line(&mut reader)?;
    let mut length = 0;
    let mut headers = Vec::new();
    loop {
        let header = line(&mut reader)?;
        if header.is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse().map_err(|_| invalid("bad length"))?;
            }
            headers.push((name.to_ascii_lowercase(), value.trim().to_string()));
        }
    }
    if length > max {
        return Err(invalid("body too large"));
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let body = String::from_utf8(body).map_err(|_| invalid("body is not text"))?;
    Ok(Message {
        start,
        headers,
        body,
    })
}

pub fn write(stream: &mut impl Write, start: &str, body: &str) -> io::Result<()> {
    let message = format!(
        "{start}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(message.as_bytes())?;
    stream.flush()
}

pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn from_hex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}
