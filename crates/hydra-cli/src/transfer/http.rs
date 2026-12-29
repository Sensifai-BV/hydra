//! One HTTP/1 exchange on an open connection: writing the request, reading the
//! response head, and unframing the body.

use super::body::{Body, Piece};
use super::conn::{Conn, MAX_HEAD};
use super::meter::Meter;
use super::{Fail, Say};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const BUF: usize = 64 * 1024;

#[derive(Clone, Debug, Default)]
pub struct Head {
    pub raw: Vec<u8>,
    /// `1.1`, `1.0` or `0.9`.
    pub version: &'static str,
    pub status: u16,
    pub fields: Vec<(String, String)>,
}

impl Head {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn all(&self, name: &str) -> Vec<String> {
        self.fields
            .iter()
            .filter(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
            .collect()
    }

    fn has_token(&self, name: &str, token: &str) -> bool {
        self.all(name)
            .iter()
            .any(|v| v.split(',').any(|t| t.trim().eq_ignore_ascii_case(token)))
    }

    pub fn chunked(&self) -> bool {
        self.has_token("transfer-encoding", "chunked")
    }

    pub fn length(&self) -> Option<u64> {
        self.get("content-length")
            .and_then(|v| v.trim().parse().ok())
    }

    fn keeps_alive(&self) -> bool {
        match self.version {
            "1.1" => !self.has_token("connection", "close"),
            _ => self.has_token("connection", "keep-alive"),
        }
    }
}

/// The version and status of a response head.
pub fn status_of(raw: &[u8]) -> Option<(&'static str, u16)> {
    let line = raw.split(|&b| b == b'\n').next()?;
    let line = String::from_utf8_lossy(line);
    let mut words = line.split_whitespace();
    let version = match words.next()? {
        "HTTP/1.1" => "1.1",
        "HTTP/1.0" => "1.0",
        v if v.starts_with("HTTP/") => "1.1",
        _ => return None,
    };
    Some((version, words.next()?.parse().ok()?))
}

/// More bytes from the peer; `false` when it has closed.
async fn fill(conn: &mut Conn, meter: &mut Meter) -> Result<bool, Fail> {
    let mut buf = vec![0; BUF];
    meter.tick()?;
    loop {
        match tokio::time::timeout(Duration::from_secs(1), conn.io.read(&mut buf)).await {
            Err(_) => meter.tick()?,
            Ok(Ok(0)) => return Ok(false),
            Ok(Ok(n)) => {
                conn.ahead.extend_from_slice(&buf[..n]);
                return Ok(true);
            }
            // A peer that drops TLS without close_notify has still closed.
            Ok(Err(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(false),
            Ok(Err(e)) => return Err(Fail::new(56, format!("Recv failure: {e}"))),
        }
    }
}

/// Wait for a whole response head without consuming it; `false` when none came
/// in time.
pub async fn peek_head(conn: &mut Conn, meter: &mut Meter, wait: Duration) -> Result<bool, Fail> {
    let until = tokio::time::Instant::now() + wait;
    while !conn.ahead.windows(4).any(|w| w == b"\r\n\r\n") {
        match tokio::time::timeout_at(until, fill(conn, meter)).await {
            Err(_) => return Ok(false),
            Ok(more) => {
                if !more? {
                    return Ok(true);
                }
            }
        }
    }
    Ok(true)
}

/// One line, its terminator included.
async fn line(conn: &mut Conn, meter: &mut Meter) -> Result<Option<Vec<u8>>, Fail> {
    let mut seen = 0;
    loop {
        if let Some(i) = conn.ahead[seen..].iter().position(|&b| b == b'\n') {
            return Ok(Some(conn.ahead.drain(..=seen + i).collect()));
        }
        seen = conn.ahead.len();
        if seen > MAX_HEAD {
            return Err(Fail::new(56, "Too large response headers"));
        }
        if !fill(conn, meter).await? {
            return Ok(None);
        }
    }
}

/// The next response head. `Err` with code 52 when the peer closed first.
pub async fn read_head(conn: &mut Conn, meter: &mut Meter, allow_09: bool) -> Result<Head, Fail> {
    while conn.ahead.len() < 5 && b"HTTP/".starts_with(&conn.ahead) {
        if !fill(conn, meter).await? {
            return Err(if conn.ahead.is_empty() {
                Fail::new(52, "Empty reply from server")
            } else {
                Fail::new(1, "Received HTTP/0.9 when not allowed")
            });
        }
    }
    if !conn.ahead.starts_with(b"HTTP/") {
        if !allow_09 {
            return Err(Fail::new(1, "Received HTTP/0.9 when not allowed"));
        }
        return Ok(Head {
            version: "0.9",
            status: 200,
            ..Head::default()
        });
    }
    let mut head = Head::default();
    loop {
        let l = line(conn, meter)
            .await?
            .ok_or_else(|| Fail::new(56, "Recv failure: Connection reset by peer"))?;
        head.raw.extend_from_slice(&l);
        if head.raw.len() > MAX_HEAD {
            return Err(Fail::new(56, "Too large response headers"));
        }
        let text = String::from_utf8_lossy(&l);
        let text = text.trim_end_matches(['\r', '\n']);
        if text.is_empty() {
            break;
        }
        if text.starts_with([' ', '\t']) {
            if let Some((_, v)) = head.fields.last_mut() {
                v.push(' ');
                v.push_str(text.trim());
            }
        } else if let Some((n, v)) = text.split_once(':') {
            head.fields.push((n.trim().into(), v.trim().into()));
        }
    }
    let (version, status) =
        status_of(&head.raw).ok_or_else(|| Fail::new(1, "Unsupported HTTP version in response"))?;
    head.version = version;
    head.status = status;
    Ok(head)
}

pub struct Sending {
    pub chunked: bool,
    pub crlf: bool,
}

pub async fn send_body(
    conn: &mut Conn,
    body: &Body,
    how: &Sending,
    meter: &mut Meter,
    say: &Say,
) -> Result<(), Fail> {
    let unread = |e: std::io::Error| Fail::new(26, format!("read function returned an error: {e}"));
    for piece in &body.pieces {
        match piece {
            Piece::Mem(m) => {
                for part in m.chunks(BUF) {
                    put(conn, part, how, meter, say).await?;
                }
            }
            Piece::File(path, from, len) => {
                use tokio::io::AsyncSeekExt;
                let mut f = tokio::fs::File::open(path).await.map_err(unread)?;
                f.seek(std::io::SeekFrom::Start(*from))
                    .await
                    .map_err(unread)?;
                let mut f = f.take(*len);
                copy(conn, &mut f, how, meter, say).await?;
            }
            Piece::Stdin => copy(conn, &mut tokio::io::stdin(), how, meter, say).await?,
        }
    }
    if how.chunked {
        conn.io.write_all(b"0\r\n\r\n").await.map_err(Fail::send)?;
    }
    conn.io.flush().await.map_err(Fail::send)
}

async fn copy<R: tokio::io::AsyncRead + Unpin>(
    conn: &mut Conn,
    from: &mut R,
    how: &Sending,
    meter: &mut Meter,
    say: &Say,
) -> Result<(), Fail> {
    let mut buf = vec![0; BUF];
    loop {
        let n = from
            .read(&mut buf)
            .await
            .map_err(|e| Fail::new(26, format!("read function returned an error: {e}")))?;
        if n == 0 {
            return Ok(());
        }
        put(conn, &buf[..n], how, meter, say).await?;
    }
}

async fn put(
    conn: &mut Conn,
    part: &[u8],
    how: &Sending,
    meter: &mut Meter,
    say: &Say,
) -> Result<(), Fail> {
    let converted;
    let part = if how.crlf {
        let mut out = Vec::with_capacity(part.len() + part.len() / 32);
        for (i, &b) in part.iter().enumerate() {
            if b == b'\n' && (i == 0 || part[i - 1] != b'\r') {
                out.push(b'\r');
            }
            out.push(b);
        }
        converted = out;
        &converted
    } else {
        part
    };
    if part.is_empty() {
        return Ok(());
    }
    if how.chunked {
        let size = format!("{:x}\r\n", part.len());
        conn.io
            .write_all(size.as_bytes())
            .await
            .map_err(Fail::send)?;
    }
    conn.io.write_all(part).await.map_err(Fail::send)?;
    if how.chunked {
        conn.io.write_all(b"\r\n").await.map_err(Fail::send)?;
    }
    say.data("=> Send data", part);
    meter.sent(part.len() as u64).await
}

/// How the end of a response body is found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Framing {
    Done,
    Length(u64),
    Chunked,
    Close,
}

pub struct Reader {
    framing: Framing,
    /// Pass chunk framing through instead of removing it.
    raw: bool,
    left_in_chunk: u64,
    pub reusable: bool,
}

impl Reader {
    pub fn new(head: &Head, method: &str, raw: bool, ignore_length: bool) -> Reader {
        let length = head.length().filter(|_| !ignore_length);
        let framing = if method == "HEAD" || matches!(head.status, 100..=199 | 204 | 304) {
            Framing::Done
        } else if head.chunked() {
            Framing::Chunked
        } else {
            match length {
                Some(0) => Framing::Done,
                Some(n) => Framing::Length(n),
                None => Framing::Close,
            }
        };
        Reader {
            framing,
            raw,
            left_in_chunk: 0,
            reusable: framing != Framing::Close && head.keeps_alive(),
        }
    }

    /// Bytes the head promised, when it did.
    pub fn expected(&self) -> Option<u64> {
        match self.framing {
            Framing::Length(n) => Some(n),
            _ => None,
        }
    }

    pub fn is_done(&self) -> bool {
        self.framing == Framing::Done
    }

    /// The next bytes of the body, or `None` at its end.
    pub async fn next(
        &mut self,
        conn: &mut Conn,
        meter: &mut Meter,
    ) -> Result<Option<Vec<u8>>, Fail> {
        match self.framing {
            Framing::Done => Ok(None),
            Framing::Close => {
                if conn.ahead.is_empty() && !fill(conn, meter).await? {
                    self.framing = Framing::Done;
                    return Ok(None);
                }
                let part = std::mem::take(&mut conn.ahead);
                Ok(Some(part))
            }
            Framing::Length(left) => {
                if conn.ahead.is_empty() && !fill(conn, meter).await? {
                    return Err(Fail::new(
                        18,
                        format!("transfer closed with {left} bytes remaining to read"),
                    ));
                }
                let part = take(&mut conn.ahead, left);
                let left = left - part.len() as u64;
                self.framing = if left == 0 {
                    Framing::Done
                } else {
                    Framing::Length(left)
                };
                Ok(Some(part))
            }
            Framing::Chunked => self.chunk(conn, meter).await,
        }
    }

    async fn chunk(&mut self, conn: &mut Conn, meter: &mut Meter) -> Result<Option<Vec<u8>>, Fail> {
        let cut = || Fail::new(18, "transfer closed with outstanding read data remaining");
        let mut framing = Vec::new();
        if self.left_in_chunk == 0 {
            let l = line(conn, meter).await?.ok_or_else(cut)?;
            let text = String::from_utf8_lossy(&l);
            let digits = text.split(';').next().unwrap_or("").trim();
            self.left_in_chunk = u64::from_str_radix(digits, 16).map_err(|_| {
                Fail::new(
                    56,
                    "Illegal or missing hexadecimal sequence in chunked-encoding",
                )
            })?;
            framing.extend(&l);
            if self.left_in_chunk == 0 {
                loop {
                    let l = line(conn, meter).await?.ok_or_else(cut)?;
                    framing.extend(&l);
                    if l == b"\r\n" || l == b"\n" {
                        break;
                    }
                }
                self.framing = Framing::Done;
                return Ok(self.raw.then_some(framing));
            }
        }
        if conn.ahead.is_empty() && !fill(conn, meter).await? {
            return Err(cut());
        }
        let part = take(&mut conn.ahead, self.left_in_chunk);
        self.left_in_chunk -= part.len() as u64;
        framing.extend(&part);
        if self.left_in_chunk == 0 {
            let end = line(conn, meter).await?.ok_or_else(cut)?;
            if end.len() > 2 {
                return Err(Fail::new(
                    56,
                    "Malformed encoding found in chunked-encoding",
                ));
            }
            framing.extend(end);
        }
        Ok(Some(if self.raw { framing } else { part }))
    }

    /// Read and drop what is left, so the connection can carry another request.
    pub async fn drain(&mut self, conn: &mut Conn, meter: &mut Meter) -> Result<(), Fail> {
        while self.next(conn, meter).await?.is_some() {}
        Ok(())
    }
}

fn take(ahead: &mut Vec<u8>, up_to: u64) -> Vec<u8> {
    if ahead.len() as u64 <= up_to {
        std::mem::take(ahead)
    } else {
        ahead.drain(..up_to as usize).collect()
    }
}

/// Undoes a `Content-Encoding` as the body streams through.
pub enum Decoder {
    Identity,
    Gzip(Box<flate2::write::MultiGzDecoder<Vec<u8>>>),
    /// `deflate` is zlib by the standard and raw deflate from some servers; the
    /// first byte tells.
    Deflate(Option<Inflate>),
}

pub enum Inflate {
    Zlib(Box<flate2::write::ZlibDecoder<Vec<u8>>>),
    Raw(Box<flate2::write::DeflateDecoder<Vec<u8>>>),
}

impl Decoder {
    pub fn for_encoding(name: Option<&str>) -> Result<Decoder, Fail> {
        match name.unwrap_or("identity").trim().to_ascii_lowercase().as_str() {
            "" | "identity" | "none" => Ok(Decoder::Identity),
            "gzip" | "x-gzip" => Ok(Decoder::Gzip(Box::new(flate2::write::MultiGzDecoder::new(
                Vec::new(),
            )))),
            "deflate" => Ok(Decoder::Deflate(None)),
            other => Err(Fail::new(
                61,
                format!("Unrecognized content encoding type. hydra understands deflate, gzip content encodings, not {other}"),
            )),
        }
    }

    pub fn push(&mut self, part: Vec<u8>) -> Result<Vec<u8>, Fail> {
        use std::io::Write;
        let bad = |_| {
            Fail::new(
                23,
                "Failed to decode the response: the compressed data is broken",
            )
        };
        if part.is_empty() {
            return Ok(part);
        }
        match self {
            Decoder::Identity => Ok(part),
            Decoder::Gzip(d) => {
                d.write_all(&part).map_err(bad)?;
                Ok(std::mem::take(d.get_mut()))
            }
            Decoder::Deflate(slot) => match slot.get_or_insert_with(|| {
                if part[0] & 0x0f == 8 {
                    Inflate::Zlib(Box::new(flate2::write::ZlibDecoder::new(Vec::new())))
                } else {
                    Inflate::Raw(Box::new(flate2::write::DeflateDecoder::new(Vec::new())))
                }
            }) {
                Inflate::Zlib(d) => {
                    d.write_all(&part).map_err(bad)?;
                    Ok(std::mem::take(d.get_mut()))
                }
                Inflate::Raw(d) => {
                    d.write_all(&part).map_err(bad)?;
                    Ok(std::mem::take(d.get_mut()))
                }
            },
        }
    }

    pub fn finish(self) -> Result<Vec<u8>, Fail> {
        let bad = |_| {
            Fail::new(
                23,
                "Failed to decode the response: the compressed data ends early",
            )
        };
        match self {
            Decoder::Identity | Decoder::Deflate(None) => Ok(Vec::new()),
            Decoder::Gzip(d) => d.finish().map_err(bad),
            Decoder::Deflate(Some(Inflate::Zlib(d))) => d.finish().map_err(bad),
            Decoder::Deflate(Some(Inflate::Raw(d))) => d.finish().map_err(bad),
        }
    }
}
