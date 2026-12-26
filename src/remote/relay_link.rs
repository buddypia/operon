//! The Mac's one connection to its relay: opened within a time limit, and
//! noticed when it dies (change 404).
//!
//! Cloudflare ends a WebSocket nobody speaks on after about five minutes, and
//! a network that changes says nothing at all, so the Mac waited for hours on
//! a connection the relay had already forgotten and every phone was refused.

use crate::*;

use std::io;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use tungstenite::{
    handshake::client::Request, stream::MaybeTlsStream, HandshakeError, Message, WebSocket,
};

pub(crate) type RelaySocket = WebSocket<MaybeTlsStream<RelayStream>>;

/// How long the relay may take over each thing before the Mac gives up on it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LinkTiming {
    /// Reaching the relay, TLS and the WebSocket handshake together.
    pub(crate) open_within: Duration,
    /// Taking one write.
    pub(crate) write_within: Duration,
    /// How long nothing has to come in before the Mac asks for an answer.
    pub(crate) ping_after: Duration,
    /// Answering that question.
    pub(crate) pong_within: Duration,
}

impl LinkTiming {
    pub(crate) const LIVE: Self = Self {
        open_within: Duration::from_secs(15),
        write_within: Duration::from_secs(10),
        ping_after: Duration::from_secs(25),
        pong_within: Duration::from_secs(15),
    };
}

/// The TCP connection under the relay's TLS. Running out of time is an error
/// of its own here, never `WouldBlock`: tungstenite panics on that one during
/// a TLS handshake, and a write cut short by it would leave half a frame.
pub(crate) struct RelayStream {
    tcp: TcpStream,
    /// Set until the connection is open: when to give up on opening it.
    open_by: Option<Instant>,
    /// A write ran out of time. Nothing after it can be trusted.
    stuck: bool,
}

impl RelayStream {
    pub(crate) fn new(tcp: TcpStream, open_by: Option<Instant>) -> Self {
        Self {
            tcp,
            open_by,
            stuck: false,
        }
    }
}

fn out_of_time() -> io::Error {
    io::Error::new(
        io::ErrorKind::TimedOut,
        tr("リレーからの応答がありません。"),
    )
}

impl io::Read for RelayStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.stuck {
            return Err(out_of_time());
        }
        let Some(open_by) = self.open_by else {
            return self.tcp.read(buf);
        };
        let left = open_by.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(out_of_time());
        }
        self.tcp.set_read_timeout(Some(left))?;
        self.tcp.read(buf).map_err(|err| match err.kind() {
            io::ErrorKind::WouldBlock => out_of_time(),
            _ => err,
        })
    }
}

impl io::Write for RelayStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.stuck {
            return Err(out_of_time());
        }
        self.tcp.write(buf).map_err(|err| match err.kind() {
            io::ErrorKind::WouldBlock => {
                self.stuck = true;
                out_of_time()
            }
            _ => err,
        })
    }

    fn flush(&mut self) -> io::Result<()> {
        self.tcp.flush()
    }
}

/// Opens the WebSocket `request` asks for. A read on it then waits at most
/// `poll` for something to come in.
///
/// The relay is the only place the request may go: `tungstenite::connect`
/// follows a redirect with every header, and these headers are the host's
/// token and the relay's own.
pub(crate) fn open_relay_link(
    request: Request,
    timing: &LinkTiming,
    poll: Duration,
) -> Result<RelaySocket> {
    let open_by = Instant::now() + timing.open_within;
    let uri = request.uri();
    let host = uri.host().unwrap_or_default();
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let port = uri.port_u16().unwrap_or(match uri.scheme_str() {
        Some("wss") => 443,
        _ => 80,
    });
    let addresses: Vec<SocketAddr> = (host, port).to_socket_addrs()?.collect();
    let tcp = connect_by(&addresses, open_by)?;
    tcp.set_nodelay(true)?;
    tcp.set_write_timeout(Some(timing.write_within))?;
    let stream = RelayStream::new(tcp, Some(open_by));
    let (mut ws, _) = tungstenite::client_tls(request, stream).map_err(|err| match err {
        HandshakeError::Failure(err) => anyhow::Error::from(err),
        HandshakeError::Interrupted(_) => out_of_time().into(),
    })?;
    let stream = match ws.get_mut() {
        MaybeTlsStream::Plain(stream) => stream,
        MaybeTlsStream::NativeTls(tls) => tls.get_mut(),
        _ => return Err(anyhow!("unexpected relay stream")),
    };
    stream.open_by = None;
    stream.tcp.set_read_timeout(Some(poll))?;
    Ok(ws)
}

/// The first address that answers. Each gets its share of the time left, so
/// one that swallows packets does not keep the others from being tried.
fn connect_by(addresses: &[SocketAddr], open_by: Instant) -> io::Result<TcpStream> {
    let mut last = out_of_time();
    for (index, address) in addresses.iter().enumerate() {
        let left = open_by.saturating_duration_since(Instant::now());
        let share = left / u32::try_from(addresses.len() - index).unwrap_or(1);
        if share.is_zero() {
            break;
        }
        match TcpStream::connect_timeout(address, share) {
            Ok(stream) => return Ok(stream),
            Err(err) => last = err,
        }
    }
    Err(last)
}

/// A moment on two clocks. `Instant` stands still while the Mac sleeps and the
/// wall clock can be set back; the longer of the two is how long it has been.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Moment {
    pub(crate) running: Instant,
    pub(crate) wall: SystemTime,
}

impl Moment {
    pub(crate) fn now() -> Self {
        Self {
            running: Instant::now(),
            wall: SystemTime::now(),
        }
    }

    pub(crate) fn elapsed(&self) -> Duration {
        self.running
            .elapsed()
            .max(self.wall.elapsed().unwrap_or_default())
    }
}

/// Whether the relay is still there. TCP does not say: a connection the other
/// side dropped looks open until something is written and never acknowledged.
pub(crate) struct Heartbeat {
    heard: Moment,
    asked: Option<Moment>,
}

impl Heartbeat {
    pub(crate) fn new() -> Self {
        Self {
            heard: Moment::now(),
            asked: None,
        }
    }

    /// Something came in, whatever it was.
    pub(crate) fn heard(&mut self) {
        *self = Self::new();
    }

    /// Nothing is waiting to be read: asks the relay for an answer when it has
    /// been quiet, and is false once it owes one for too long. The question is
    /// a WebSocket ping, which Cloudflare answers itself without waking or
    /// billing the relay, and which keeps the connection from being idle.
    pub(crate) fn still_there(&mut self, ws: &mut RelaySocket, timing: &LinkTiming) -> bool {
        match self.asked {
            Some(asked) => asked.elapsed() < timing.pong_within,
            None if self.heard.elapsed() < timing.ping_after => true,
            None => {
                self.asked = Some(Moment::now());
                ws.send(Message::Ping(Vec::new().into())).is_ok()
            }
        }
    }
}
