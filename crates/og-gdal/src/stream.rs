//! Streams of messages that keep coming: a websocket, as aisstream.io sends AIS on, and a TCP
//! connection with a line for each message, as receivers of AIS send NMEA.

use og_engine::io::MessageStream;
use og_engine::model::{GbError, Result};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

/// A connection, with TLS or without.
enum Conn {
    Plain(TcpStream),
    Tls(Box<rustls::StreamOwned<rustls::ClientConnection, TcpStream>>),
}

impl Conn {
    fn tcp(&self) -> &TcpStream {
        match self {
            Conn::Plain(s) => s,
            Conn::Tls(s) => s.get_ref(),
        }
    }
}

impl Read for Conn {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Conn::Plain(s) => s.read(buf),
            Conn::Tls(s) => s.read(buf),
        }
    }
}

impl Write for Conn {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self {
            Conn::Plain(s) => s.write(buf),
            Conn::Tls(s) => s.write(buf),
        }
    }
    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            Conn::Plain(s) => s.flush(),
            Conn::Tls(s) => s.flush(),
        }
    }
}

fn failed(what: &str, e: impl std::fmt::Display) -> GbError {
    GbError(format!("{}: {}", what, e))
}

/// Host, port and path of an address such as wss://stream.aisstream.io/v0/stream.
fn parts(url: &str) -> Result<(bool, String, u16, String)> {
    let (scheme, rest) =
        url.split_once("://").ok_or_else(|| GbError(format!("{} is not an address of a stream: it should start with wss://, ws:// or tcp://.", url)))?;
    let tls = matches!(scheme, "wss" | "https");
    let (hostport, path) = match rest.find('/') {
        Some(k) => (&rest[..k], rest[k..].to_string()),
        None => (rest, "/".to_string()),
    };
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) if !h.contains(']') || h.ends_with(']') => {
            (h.to_string(), p.parse().map_err(|_| GbError(format!("The port of {} is not a number.", url)))?)
        }
        _ => (hostport.to_string(), if tls { 443 } else { 80 }),
    };
    Ok((tls, host, port, path))
}

fn connect(host: &str, port: u16, tls: bool) -> Result<Conn> {
    use std::net::ToSocketAddrs;
    let addrs: Vec<_> = (host, port).to_socket_addrs().map_err(|e| failed(&format!("Cannot find {}", host), e))?.collect();
    let mut last = None;
    for a in addrs {
        match TcpStream::connect_timeout(&a, Duration::from_secs(15)) {
            Ok(s) => {
                let _ = s.set_nodelay(true);
                if !tls {
                    return Ok(Conn::Plain(s));
                }
                use rustls_platform_verifier::ConfigVerifierExt;
                let config = rustls::ClientConfig::with_platform_verifier().map_err(|e| failed("Cannot set up TLS", e))?;
                let name = rustls::pki_types::ServerName::try_from(host.to_string()).map_err(|e| failed("Not a name of a server", e))?;
                let conn = rustls::ClientConnection::new(std::sync::Arc::new(config), name).map_err(|e| failed("Cannot start TLS", e))?;
                return Ok(Conn::Tls(Box::new(rustls::StreamOwned::new(conn, s))));
            }
            Err(e) => last = Some(e),
        }
    }
    Err(GbError(format!("Cannot connect to {}:{}: {}", host, port, last.map_or("no address".to_string(), |e| e.to_string()))))
}

fn base64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            if k <= c.len() {
                out.push(A[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Bytes that differ each time, for the key of a websocket and the masks of what is sent.
fn noise(n: usize, seed: &mut u64) -> Vec<u8> {
    (0..n)
        .map(|_| {
            *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (*seed >> 33) as u8
        })
        .collect()
}

pub struct Stream {
    conn: Conn,
    buf: Vec<u8>,
    websocket: bool,
    seed: u64,
    /// A message in several frames, as it comes, and whether one has begun.
    pieces: Vec<u8>,
    begun: bool,
    /// How much of buf is known to have no end of line, so that each new piece of a long line
    /// is searched once.
    scanned: usize,
}

/// The largest message, a frame of a websocket or a line of a TCP stream, that is taken. AIS
/// lines are some 80 bytes and the messages of aisstream.io and the like a few kilobytes; a
/// larger one means a broken or ill-meaning server, which would otherwise fill the memory.
const MAX_MESSAGE: usize = 16 << 20;

/// Where the payload of a frame starts, how long it is, and its mask.
type FrameAt = (usize, usize, Option<[u8; 4]>);

fn too_large() -> GbError {
    GbError(format!("The server sent a message of more than {} MB, which is not taken.", MAX_MESSAGE >> 20))
}

/// Opens a websocket or a TCP stream.
pub fn open(url: &str, headers: &[(String, String)]) -> Result<Box<dyn MessageStream>> {
    let (tls, host, port, path) = parts(url)?;
    let websocket = url.starts_with("ws");
    let mut conn = connect(&host, port, tls)?;
    let mut seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(7, |d| d.as_nanos() as u64) ^ (std::process::id() as u64) << 20;
    let mut buf = Vec::new();
    if websocket {
        let key = base64(&noise(16, &mut seed));
        let mut req = format!(
            "GET {} HTTP/1.1\r\nHost: {}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {}\r\nSec-WebSocket-Version: 13\r\nUser-Agent: Ographis\r\n",
            path, host, key
        );
        for (k, v) in headers {
            req.push_str(&format!("{}: {}\r\n", k, v));
        }
        req.push_str("\r\n");
        conn.write_all(req.as_bytes()).map_err(|e| failed(&format!("Cannot talk to {}", host), e))?;
        conn.tcp().set_read_timeout(Some(Duration::from_secs(20))).ok();
        let mut chunk = [0u8; 4096];
        let end = loop {
            if let Some(k) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break k + 4;
            }
            let n = conn.read(&mut chunk).map_err(|e| failed(&format!("{} did not answer", host), e))?;
            if n == 0 {
                return Err(GbError(format!("{} closed the connection before it answered.", host)));
            }
            buf.extend_from_slice(&chunk[..n]);
            if buf.len() > 65536 {
                return Err(GbError(format!("{} does not answer as a websocket.", host)));
            }
        };
        let head = String::from_utf8_lossy(&buf[..end]).to_string();
        let status = head.lines().next().unwrap_or("").to_string();
        if !status.contains(" 101") {
            return Err(GbError(format!("{} does not open a websocket: {}", url, status.trim())));
        }
        buf.drain(..end);
    }
    Ok(Box::new(Stream { conn, buf, websocket, seed, pieces: Vec::new(), begun: false, scanned: 0 }))
}

impl Stream {
    /// A whole frame at the start of what has come: (fin, opcode, payload).
    /// A frame from what has come, if a whole one has; an error for one larger than is
    /// taken, told by its length before it comes.
    fn frame(&mut self) -> Result<Option<(bool, u8, Vec<u8>)>> {
        Ok(match self.frame_len()? {
            None => None,
            Some((at, len, mask)) => {
                let (fin, op) = (self.buf[0] & 0x80 != 0, self.buf[0] & 0x0F);
                let mut payload = self.buf[at..at + len].to_vec();
                if let Some(m) = mask {
                    for (k, c) in payload.iter_mut().enumerate() {
                        *c ^= m[k % 4];
                    }
                }
                self.buf.drain(..at + len);
                Some((fin, op, payload))
            }
        })
    }

    /// Where the payload of the next frame starts, how long it is and its mask, once all of it
    /// has come.
    fn frame_len(&self) -> Result<Option<FrameAt>> {
        let b = &self.buf;
        if b.len() < 2 {
            return Ok(None);
        }
        let masked = b[1] & 0x80 != 0;
        let mut at = 2;
        let len: u64 = match b[1] & 0x7F {
            126 => {
                at += 2;
                let Some(n) = b.get(2..4) else { return Ok(None) };
                u16::from_be_bytes([n[0], n[1]]) as u64
            }
            127 => {
                at += 8;
                let Some(n) = b.get(2..10) else { return Ok(None) };
                u64::from_be_bytes(n.try_into().expect("eight bytes"))
            }
            n => n as u64,
        };
        if len > MAX_MESSAGE as u64 {
            return Err(too_large());
        }
        let len = len as usize;
        let mask = if masked {
            let Some(m) = b.get(at..at + 4) else { return Ok(None) };
            at += 4;
            Some([m[0], m[1], m[2], m[3]])
        } else {
            None
        };
        Ok((b.len() >= at + len).then_some((at, len, mask)))
    }

    fn write_frame(&mut self, op: u8, payload: &[u8]) -> Result<()> {
        let mut f = vec![0x80 | op];
        match payload.len() {
            n if n < 126 => f.push(0x80 | n as u8),
            n if n < 65536 => {
                f.push(0x80 | 126);
                f.extend_from_slice(&(n as u16).to_be_bytes());
            }
            n => {
                f.push(0x80 | 127);
                f.extend_from_slice(&(n as u64).to_be_bytes());
            }
        }
        let mask = noise(4, &mut self.seed);
        f.extend_from_slice(&mask);
        f.extend(payload.iter().enumerate().map(|(k, c)| c ^ mask[k % 4]));
        self.conn.write_all(&f).map_err(|e| failed("Cannot send to the stream", e))?;
        self.conn.flush().map_err(|e| failed("Cannot send to the stream", e))
    }

    /// A message from what has come, if a whole one has.
    fn message(&mut self) -> Result<Option<Vec<u8>>> {
        if !self.websocket {
            return match self.buf[self.scanned..].iter().position(|c| *c == b'\n') {
                Some(k) => {
                    let line: Vec<u8> = self.buf.drain(..=self.scanned + k).collect();
                    self.scanned = 0;
                    Ok(Some(line.strip_suffix(b"\r\n").or(line.strip_suffix(b"\n")).unwrap_or(&line).to_vec()))
                }
                None if self.buf.len() > MAX_MESSAGE => Err(too_large()),
                None => {
                    self.scanned = self.buf.len();
                    Ok(None)
                }
            };
        }
        while let Some((fin, op, payload)) = self.frame()? {
            match op {
                0..=2 => {
                    // A new message begins with text (1) or bytes (2) and goes on with
                    // continuations (0): another order breaks the protocol, and what has come
                    // of the message cannot be trusted. The stream is then opened again.
                    if (op == 0) != self.begun {
                        return Err(GbError(if op == 0 {
                            "The server broke the websocket protocol: a message went on that had not begun.".into()
                        } else {
                            "The server broke the websocket protocol: a message began before the one before it had ended.".into()
                        }));
                    }
                    if self.pieces.len() + payload.len() > MAX_MESSAGE {
                        return Err(too_large());
                    }
                    self.pieces.extend_from_slice(&payload);
                    self.begun = !fin;
                    if fin {
                        return Ok(Some(std::mem::take(&mut self.pieces)));
                    }
                }
                8 => {
                    let why = if payload.len() > 2 { String::from_utf8_lossy(&payload[2..]).to_string() } else { String::new() };
                    let _ = self.write_frame(8, &payload[..payload.len().min(2)]);
                    return Err(GbError(if why.is_empty() {
                        "The server closed the stream.".into()
                    } else {
                        format!("The server closed the stream: {}", why)
                    }));
                }
                9 => self.write_frame(10, &payload)?,
                _ => {}
            }
        }
        Ok(None)
    }
}

impl MessageStream for Stream {
    fn next(&mut self, wait: Duration) -> Result<Option<Vec<u8>>> {
        let until = Instant::now() + wait;
        let mut chunk = [0u8; 16384];
        loop {
            if let Some(m) = self.message()? {
                return Ok(Some(m));
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(None);
            }
            self.conn.tcp().set_read_timeout(Some(left.max(Duration::from_millis(10)))).ok();
            match self.conn.read(&mut chunk) {
                Ok(0) => return Err(GbError("The stream was closed.".into())),
                Ok(n) => self.buf.extend_from_slice(&chunk[..n]),
                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                Err(e) => return Err(failed("The stream broke", e)),
            }
        }
    }

    fn send(&mut self, text: &str) -> Result<()> {
        if self.websocket {
            self.write_frame(1, text.as_bytes())
        } else {
            self.conn.write_all(text.as_bytes()).map_err(|e| failed("Cannot send to the stream", e))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A websocket server of a few lines, on this computer: it answers the handshake, takes
    /// the subscription, pings, and sends two messages, the second in two frames.
    #[test]
    fn a_websocket_is_listened_to() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        let t = std::thread::spawn(move || {
            let (mut s, _) = server.accept().unwrap();
            let mut req = Vec::new();
            let mut c = [0u8; 1024];
            while !req.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = s.read(&mut c).unwrap();
                req.extend_from_slice(&c[..n]);
            }
            assert!(String::from_utf8_lossy(&req).contains("Sec-WebSocket-Key"));
            s.write_all(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n").unwrap();
            // The subscription, masked as a client must.
            let mut head = [0u8; 2];
            s.read_exact(&mut head).unwrap();
            let n = (head[1] & 0x7F) as usize;
            assert!(head[1] & 0x80 != 0);
            let mut rest = vec![0u8; 4 + n];
            s.read_exact(&mut rest).unwrap();
            let text: Vec<u8> = rest[4..].iter().enumerate().map(|(k, b)| b ^ rest[k % 4]).collect();
            assert_eq!(text, b"{\"APIKey\":\"x\"}");
            s.write_all(&[0x89, 0]).unwrap();
            s.write_all(&[0x81, 5]).unwrap();
            s.write_all(b"hello").unwrap();
            s.write_all(&[0x01, 3]).unwrap();
            s.write_all(b"wor").unwrap();
            s.write_all(&[0x80, 2]).unwrap();
            s.write_all(b"ld").unwrap();
            // The answer to the ping.
            let mut pong = [0u8; 6];
            s.read_exact(&mut pong).unwrap();
            assert_eq!(pong[0], 0x8A);
            s.write_all(&[0x88, 0]).unwrap();
        });
        let mut st = open(&format!("ws://127.0.0.1:{}/v0/stream", port), &[]).unwrap();
        st.send("{\"APIKey\":\"x\"}").unwrap();
        assert_eq!(st.next(Duration::from_secs(5)).unwrap().unwrap(), b"hello");
        assert_eq!(st.next(Duration::from_secs(5)).unwrap().unwrap(), b"world");
        assert!(st.next(Duration::from_secs(5)).is_err(), "closed");
        t.join().unwrap();
        assert_eq!(base64(b"Ographis"), "T2dyYXBoaXM=");
    }

    #[test]
    fn lines_of_a_tcp_stream_are_messages() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        let t = std::thread::spawn(move || {
            let (mut s, _) = server.accept().unwrap();
            s.write_all(b"!AIVDM,1,1,,B,15M67FC000G?ufbE`FepT@3n00Sa,0*5C\r\n!AIVDM,1").unwrap();
            std::thread::sleep(Duration::from_millis(200));
            s.write_all(b",1,,A,x,0*00\r\n").unwrap();
        });
        let mut st = open(&format!("tcp://127.0.0.1:{}", port), &[]).unwrap();
        assert!(st.next(Duration::from_secs(5)).unwrap().unwrap().starts_with(b"!AIVDM,1,1,,B"));
        assert_eq!(st.next(Duration::from_secs(5)).unwrap().unwrap(), b"!AIVDM,1,1,,A,x,0*00");
        t.join().unwrap();
        assert!(st.next(Duration::from_secs(1)).is_err());
    }

    /// A server on this computer that answers the handshake of a websocket and then sends
    /// what it is given.
    fn sends(what: Vec<u8>) -> (Box<dyn MessageStream>, std::thread::JoinHandle<()>) {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        let t = std::thread::spawn(move || {
            let (mut s, _) = server.accept().unwrap();
            let mut req = Vec::new();
            let mut c = [0u8; 1024];
            while !req.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = s.read(&mut c).unwrap();
                req.extend_from_slice(&c[..n]);
            }
            s.write_all(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n").unwrap();
            let _ = s.write_all(&what);
            std::thread::sleep(Duration::from_millis(300));
        });
        (open(&format!("ws://127.0.0.1:{}/", port), &[]).unwrap(), t)
    }

    /// A frame that says it is larger than is taken, also as large as 2^64 bytes, is refused
    /// as soon as its length has come, before the memory is filled with it.
    #[test]
    fn a_frame_too_large_is_refused() {
        for len in [u64::MAX, (MAX_MESSAGE + 1) as u64] {
            let mut f = vec![0x82, 127];
            f.extend_from_slice(&len.to_be_bytes());
            f.extend_from_slice(b"abc");
            let (mut st, t) = sends(f);
            let e = st.next(Duration::from_secs(5)).unwrap_err();
            assert!(e.0.contains("more than 16 MB"), "{}", e.0);
            t.join().unwrap();
        }
    }

    /// Pieces of a message that together are too large, and pieces out of order.
    #[test]
    fn a_message_in_pieces_is_checked() {
        let mut f = Vec::new();
        let piece = vec![b'x'; 65535];
        for k in 0..(MAX_MESSAGE / piece.len() + 2) {
            f.extend_from_slice(&[if k == 0 { 0x02 } else { 0x00 }, 126, 0xFF, 0xFF]);
            f.extend_from_slice(&piece);
        }
        let (mut st, t) = sends(f);
        let e = st.next(Duration::from_secs(20)).unwrap_err();
        assert!(e.0.contains("more than 16 MB"), "{}", e.0);
        t.join().unwrap();
        // A new message while one is in pieces.
        let (mut st, t) = sends(vec![0x01, 2, b'a', b'b', 0x81, 2, b'c', b'd']);
        assert!(st.next(Duration::from_secs(5)).unwrap_err().0.contains("began before"));
        t.join().unwrap();
        // A continuation of nothing.
        let (mut st, t) = sends(vec![0x80, 2, b'a', b'b']);
        assert!(st.next(Duration::from_secs(5)).unwrap_err().0.contains("had not begun"));
        t.join().unwrap();
        // A message whose first piece is empty is still one message.
        let (mut st, t) = sends(vec![0x01, 0, 0x80, 2, b'o', b'k']);
        assert_eq!(st.next(Duration::from_secs(5)).unwrap().unwrap(), b"ok");
        t.join().unwrap();
    }

    /// A TCP stream that sends no end of line is refused once the line is too long, and a long
    /// line that ends is read whole.
    #[test]
    fn a_line_too_long_is_refused() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        let t = std::thread::spawn(move || {
            let (mut s, _) = server.accept().unwrap();
            let long = vec![b'a'; 1 << 20];
            s.write_all(&long).unwrap();
            s.write_all(b"\n").unwrap();
            for _ in 0..17 {
                if s.write_all(&long).is_err() {
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(300));
        });
        let mut st = open(&format!("tcp://127.0.0.1:{}", port), &[]).unwrap();
        assert_eq!(st.next(Duration::from_secs(10)).unwrap().unwrap().len(), 1 << 20);
        let e = loop {
            match st.next(Duration::from_secs(10)) {
                Ok(_) => continue,
                Err(e) => break e,
            }
        };
        assert!(e.0.contains("more than 16 MB"), "{}", e.0);
        drop(st);
        t.join().unwrap();
    }
}
