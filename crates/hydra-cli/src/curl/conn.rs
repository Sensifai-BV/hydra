//! Opening the socket a request goes out on: name pinning, proxies, tunnels,
//! TLS and the timings `--write-out` reports.

use super::loc::Loc;
use super::parse::Op;
use super::{Fail, Say};
use hya_net::{Proxy, ProxyKind, Target, TlsCapableConnector, TlsSettings};
use std::cell::Cell;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpSocket, TcpStream};

pub trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}

const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(300);
/// The largest response head or proxy answer accepted, curl's own limit.
pub const MAX_HEAD: usize = 300 * 1024;

pub struct Conn {
    pub io: Box<dyn Io>,
    /// Read past what the last response needed.
    pub ahead: Vec<u8>,
    pub key: String,
    pub remote: Option<SocketAddr>,
    pub local: Option<SocketAddr>,
    pub timing: Timing,
    /// The proxy's answers to CONNECT, for `--include`.
    pub tunnel_head: Vec<u8>,
    pub fresh: bool,
}

impl Conn {
    pub fn close(&mut self) {
        self.io = Box::new(tokio::io::empty());
        self.ahead.clear();
    }
}

/// Offsets from the start of the connection attempt.
#[derive(Clone, Copy, Debug, Default)]
pub struct Timing {
    pub lookup: Duration,
    pub connect: Duration,
    pub secured: Duration,
}

/// Where a request for one origin is sent.
#[derive(Clone, Debug)]
pub struct Route {
    pub proxy: Option<Proxy>,
    /// The request must name the whole URL because an HTTP proxy reads it.
    pub absolute: bool,
    tunnel: bool,
    /// `socks5://` resolves here, `socks5h://` at the proxy.
    resolve_here: bool,
}

impl Route {
    pub fn choose(op: &Op, to: &Loc) -> Result<Route, Fail> {
        let direct = Route {
            proxy: None,
            absolute: false,
            tunnel: false,
            resolve_here: false,
        };
        let spec = match &op.proxy {
            Some(s) => Some(s.clone()),
            None => proxy_from_env(&to.scheme),
        };
        let Some(spec) = spec.filter(|s| !s.is_empty()) else {
            return Ok(direct);
        };
        let exempt = match op.get("noproxy") {
            Some(list) => list.to_string(),
            None => env(&["no_proxy", "NO_PROXY"]).unwrap_or_default(),
        };
        if no_proxy(&exempt, &to.host) {
            return Ok(direct);
        }
        if spec.to_ascii_lowercase().starts_with("https://") {
            return Err(Fail::new(
                4,
                "HTTPS proxies are not supported by this hydra version",
            ));
        }
        // curl's default proxy port is 1080 for every kind.
        let after_scheme = spec.split_once("://").map_or(spec.as_str(), |(_, r)| r);
        let host_part = after_scheme
            .rsplit_once('@')
            .map_or(after_scheme, |(_, h)| h);
        let (_, port) = super::loc::split_host_port(host_part.trim_end_matches('/'))
            .map_err(|_| Fail::new(5, format!("Unsupported proxy syntax in '{spec}'")))?;
        let mut proxy = Proxy::parse(&spec)
            .map_err(|_| Fail::new(5, format!("Unsupported proxy syntax in '{spec}'")))?;
        proxy.port = port.unwrap_or(1080);
        let decode = |s: Option<String>| s.map(|s| hya_net::url::percent_decode(&s));
        proxy.username = decode(proxy.username);
        proxy.password = decode(proxy.password);
        if let Some(login) = op.get("proxy-user") {
            let (user, pass) = login.split_once(':').unwrap_or((login, ""));
            proxy.username = Some(user.into());
            proxy.password = Some(pass.into());
        }
        let http = proxy.kind == ProxyKind::Http;
        let tunnel = http && (to.tls() || op.on("proxytunnel"));
        let scheme = spec.to_ascii_lowercase();
        Ok(Route {
            absolute: http && !tunnel,
            tunnel,
            resolve_here: scheme.starts_with("socks5://") || scheme.starts_with("socks4://"),
            proxy: Some(proxy),
        })
    }

    pub fn proxy_login(&self) -> Option<String> {
        let p = self.proxy.as_ref().filter(|p| !p.kind.is_socks())?;
        let user = p.username.as_deref()?;
        let login = hya_net::basic_auth(user, p.password.as_deref().unwrap_or(""));
        Some(format!("Basic {login}"))
    }
}

fn env(names: &[&str]) -> Option<String> {
    names
        .iter()
        .find_map(|n| std::env::var(n).ok().filter(|v| !v.is_empty()))
}

fn proxy_from_env(scheme: &str) -> Option<String> {
    // Upper-case HTTP_PROXY is ignored, as curl ignores it: a CGI server sets it
    // from a request's `Proxy:` header.
    match scheme {
        "https" => env(&["https_proxy", "HTTPS_PROXY"]),
        "ftp" => env(&["ftp_proxy", "FTP_PROXY"]),
        _ => env(&["http_proxy"]),
    }
    .or_else(|| env(&["all_proxy", "ALL_PROXY"]))
}

fn no_proxy(list: &str, host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let ip = host.parse::<std::net::IpAddr>().ok();
    list.split([',', ' '])
        .filter(|e| !e.is_empty())
        .any(|entry| {
            if entry == "*" {
                return true;
            }
            let entry = entry
                .trim_start_matches('.')
                .trim_end_matches('.')
                .trim_matches(['[', ']'])
                .to_ascii_lowercase();
            if let Some(ip) = ip {
                return match entry.split_once('/') {
                    Some((net, bits)) => in_network(ip, net, bits),
                    None => entry.parse() == Ok(ip),
                };
            }
            host == entry
                || host
                    .strip_suffix(&entry)
                    .is_some_and(|rest| !entry.is_empty() && rest.ends_with('.'))
        })
}

fn in_network(ip: std::net::IpAddr, net: &str, bits: &str) -> bool {
    use std::net::IpAddr::{V4, V6};
    let Ok(bits) = bits.parse::<u32>() else {
        return false;
    };
    match (ip, net.parse()) {
        (V4(a), Ok(V4(b))) if bits <= 32 => {
            let mask = u32::MAX.checked_shl(32 - bits).unwrap_or(0);
            u32::from(a) & mask == u32::from(b) & mask
        }
        (V6(a), Ok(V6(b))) if bits <= 128 => {
            let mask = u128::MAX.checked_shl(128 - bits).unwrap_or(0);
            u128::from(a) & mask == u128::from(b) & mask
        }
        _ => false,
    }
}

/// Connections kept for the next request, and the TLS client they share.
#[derive(Default)]
pub struct Pool {
    idle: std::sync::Mutex<Vec<Conn>>,
    tls: std::sync::Mutex<Option<Arc<TlsCapableConnector>>>,
}

impl Pool {
    pub fn put(&self, conn: Conn) {
        self.idle
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(conn);
    }

    fn take(&self, key: &str) -> Option<Conn> {
        let mut idle = self.idle.lock().unwrap_or_else(|e| e.into_inner());
        let at = idle.iter().position(|c| c.key == key)?;
        let mut conn = idle.swap_remove(at);
        conn.fresh = false;
        conn.timing = Timing::default();
        conn.tunnel_head.clear();
        Some(conn)
    }

    fn tls(&self, op: &Op) -> Result<Arc<TlsCapableConnector>, Fail> {
        let mut slot = self.tls.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(t) = &*slot {
            return Ok(t.clone());
        }
        let made = Arc::new(tls_client(op)?);
        *slot = Some(made.clone());
        Ok(made)
    }

    /// A connection ready for a request to `to`. `reuse` is false for a retry
    /// after a kept connection turned out to be closed.
    pub async fn open(
        &self,
        op: &Op,
        to: &Loc,
        route: &Route,
        say: &Say,
        reuse: bool,
    ) -> Result<Conn, Fail> {
        let key = format!("{}://{}:{} {:?}", to.scheme, to.host, to.port, route.proxy);
        if reuse {
            if let Some(conn) = self.take(&key) {
                say.info(&format!(
                    "Re-using existing connection with host {}",
                    to.host
                ));
                return Ok(conn);
            }
        }
        let limit = op
            .seconds("connect-timeout")
            .filter(|&s| s > 0.0)
            .map_or(DEFAULT_CONNECT_TIMEOUT, Duration::from_secs_f64);
        let started = Instant::now();
        match tokio::time::timeout(limit, self.dial(op, to, route, say, started)).await {
            Ok(done) => done.map(|mut c| {
                c.key = key;
                c
            }),
            Err(_) => Err(Fail::new(
                28,
                format!(
                    "Failed to connect to {} port {} after {} ms: Timeout was reached",
                    to.host,
                    to.port,
                    started.elapsed().as_millis()
                ),
            )),
        }
    }

    async fn dial(
        &self,
        op: &Op,
        to: &Loc,
        route: &Route,
        say: &Say,
        started: Instant,
    ) -> Result<Conn, Fail> {
        if let Some(path) = op.get("unix-socket") {
            return unix(path, to, started).await;
        }
        let lookup = Cell::new(Duration::ZERO);
        let connected = Cell::new(Duration::ZERO);
        let ends = Cell::new((None, None));
        let failure = Cell::new(None);
        let head = std::cell::RefCell::new(Vec::new());
        let dial = || async {
            let mut sock = match tcp(op, to, route, say, started, &lookup).await {
                Ok(s) => s,
                Err(f) => {
                    failure.set(Some(f));
                    return Err(std::io::Error::other("connect"));
                }
            };
            connected.set(started.elapsed());
            ends.set((sock.peer_addr().ok(), sock.local_addr().ok()));
            if let Err(f) = join_origin(&mut sock, op, to, route, say, &head).await {
                failure.set(Some(f));
                return Err(std::io::Error::other("proxy"));
            }
            Ok(sock)
        };
        let dialled = if to.tls() {
            let mut target = Target::direct(&to.host, to.port, "/");
            target.tls = true;
            self.tls(op)?.connect_over(&target, dial).await
        } else {
            dial().await.map(hya_net::MaybeTls::Plain)
        };
        let stream = match dialled {
            Ok(s) => s,
            Err(e) => return Err(failure.take().unwrap_or_else(|| tls_failure(&e, to))),
        };
        if let (hya_net::MaybeTls::Tls(s), Some(pin)) = (&stream, op.get("pinnedpubkey")) {
            let cert = s.get_ref().1.peer_certificates().and_then(|c| c.first());
            if !cert.is_some_and(|c| pinned(pin, c.as_ref())) {
                return Err(Fail::new(
                    90,
                    "SSL: public key does not match pinned public key",
                ));
            }
        }
        let secured = if to.tls() {
            started.elapsed()
        } else {
            Duration::ZERO
        };
        let (remote, local) = ends.get();
        if let Some(r) = remote {
            say.info(&format!(
                "Connected to {} ({}) port {}",
                to.host,
                r.ip(),
                r.port()
            ));
        }
        Ok(Conn {
            io: Box::new(stream),
            ahead: Vec::new(),
            key: String::new(),
            remote,
            local,
            timing: Timing {
                lookup: lookup.get(),
                connect: connected.get(),
                secured,
            },
            tunnel_head: head.into_inner(),
            fresh: true,
        })
    }
}

#[cfg(unix)]
async fn unix(path: &str, to: &Loc, started: Instant) -> Result<Conn, Fail> {
    if to.tls() {
        return Err(Fail::new(
            4,
            "TLS over --unix-socket is not supported by this hydra version",
        ));
    }
    let sock = tokio::net::UnixStream::connect(path)
        .await
        .map_err(|e| Fail::new(7, format!("Failed to connect to {path}: {e}")))?;
    Ok(Conn {
        io: Box::new(sock),
        ahead: Vec::new(),
        key: String::new(),
        remote: None,
        local: None,
        timing: Timing {
            connect: started.elapsed(),
            ..Timing::default()
        },
        tunnel_head: Vec::new(),
        fresh: true,
    })
}

#[cfg(not(unix))]
async fn unix(_: &str, _: &Loc, _: Instant) -> Result<Conn, Fail> {
    Err(Fail::new(4, "--unix-socket needs a Unix system"))
}

/// The TCP connection this process opens: to the origin, or to its proxy.
async fn tcp(
    op: &Op,
    to: &Loc,
    route: &Route,
    say: &Say,
    started: Instant,
    lookup: &Cell<Duration>,
) -> Result<TcpStream, Fail> {
    let (host, port, unresolved) = match &route.proxy {
        Some(p) => (p.host.clone(), p.port, 5),
        None => {
            let (h, p) = redirected(op, &to.host, to.port);
            (h, p, 6)
        }
    };
    let addrs = resolve(op, &host, port).await.map_err(|_| {
        let what = if unresolved == 5 { "proxy" } else { "host" };
        Fail::new(unresolved, format!("Could not resolve {what}: {host}"))
    })?;
    lookup.set(started.elapsed());
    let mut last = None;
    for addr in &addrs {
        say.info(&format!("  Trying {addr}..."));
        match open_socket(op, *addr).await {
            Ok(s) => {
                let _ = s.set_nodelay(true);
                return Ok(s);
            }
            Err(e) if e.code != 7 => return Err(e),
            Err(e) => last = Some(e),
        }
    }
    let refused = last.is_some_and(|e| e.refused);
    let mut fail = Fail::new(
        7,
        format!(
            "Failed to connect to {host} port {port} after {} ms: Couldn't connect to server",
            started.elapsed().as_millis()
        ),
    );
    fail.refused = refused;
    Err(fail)
}

async fn open_socket(op: &Op, addr: SocketAddr) -> Result<TcpStream, Fail> {
    let failed = |e: std::io::Error| Fail {
        refused: e.kind() == std::io::ErrorKind::ConnectionRefused,
        ..Fail::new(7, e.to_string())
    };
    let interface = op.get("interface");
    let ports = op.get("local-port");
    if interface.is_none() && ports.is_none() {
        return TcpStream::connect(addr).await.map_err(failed);
    }
    let no_bind = |what: &str| Fail::new(45, format!("Couldn't bind to '{what}'"));
    let (lo, hi) = match ports {
        Some(spec) => {
            let (lo, hi) = spec.split_once('-').unwrap_or((spec, spec));
            let parsed = lo
                .trim()
                .parse::<u16>()
                .ok()
                .zip(hi.trim().parse::<u16>().ok());
            parsed
                .filter(|(a, b)| a <= b)
                .ok_or_else(|| no_bind(spec))?
        }
        None => (0, 0),
    };
    let any: std::net::IpAddr = if addr.is_ipv4() {
        std::net::Ipv4Addr::UNSPECIFIED.into()
    } else {
        std::net::Ipv6Addr::UNSPECIFIED.into()
    };
    let mut device = None;
    let ip = match interface {
        Some(name) => {
            let name = name.strip_prefix("host!").unwrap_or(name);
            match name.parse() {
                Ok(ip) => ip,
                Err(_) => {
                    device = Some(name.strip_prefix("if!").unwrap_or(name));
                    any
                }
            }
        }
        None => any,
    };
    for port in lo..=hi {
        let sock = if addr.is_ipv4() {
            TcpSocket::new_v4()
        } else {
            TcpSocket::new_v6()
        }
        .map_err(failed)?;
        if let Some(d) = device {
            bind_device(&sock, d).map_err(|_| no_bind(d))?;
        }
        if sock.bind(SocketAddr::new(ip, port)).is_ok() {
            return sock.connect(addr).await.map_err(failed);
        }
    }
    Err(no_bind(interface.or(ports).unwrap_or("")))
}

#[cfg(target_os = "linux")]
fn bind_device(sock: &TcpSocket, name: &str) -> std::io::Result<()> {
    sock.bind_device(Some(name.as_bytes()))
}

#[cfg(not(target_os = "linux"))]
fn bind_device(_: &TcpSocket, _: &str) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

/// Apply `--connect-to HOST1:PORT1:HOST2:PORT2`.
fn redirected(op: &Op, host: &str, port: u16) -> (String, u16) {
    for rule in op.all("connect-to") {
        let f = fields(rule);
        let [from_host, from_port, to_host, to_port] = f.as_slice() else {
            continue;
        };
        let host_ok = from_host.is_empty() || from_host.eq_ignore_ascii_case(host);
        let port_ok = from_port.is_empty() || from_port.parse() == Ok(port);
        if host_ok && port_ok {
            let h = if to_host.is_empty() { host } else { to_host };
            return (h.to_string(), to_port.parse().unwrap_or(port));
        }
    }
    (host.to_string(), port)
}

/// Split on `:`, keeping a bracketed IPv6 literal whole and unbracketed.
fn fields(s: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut bracketed = false;
    for c in s.chars() {
        match c {
            '[' => bracketed = true,
            ']' => bracketed = false,
            ':' if !bracketed => out.push(String::new()),
            c => {
                if let Some(last) = out.last_mut() {
                    last.push(c)
                }
            }
        }
    }
    out
}

async fn resolve(op: &Op, host: &str, port: u16) -> std::io::Result<Vec<SocketAddr>> {
    let family = hya_net::IpFamily::from_flags(op.on("ipv4"), op.on("ipv6"));
    let mut addrs = Vec::new();
    for rule in op.all("resolve") {
        let rule = rule.strip_prefix('+').unwrap_or(rule);
        let mut parts = rule.splitn(3, ':');
        let (Some(h), Some(p), Some(list)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        if (h == "*" || h.eq_ignore_ascii_case(host)) && p.parse() == Ok(port) {
            addrs = list
                .split(',')
                .filter_map(|a| a.trim_matches(['[', ']']).parse().ok())
                .map(|ip| SocketAddr::new(ip, port))
                .collect();
        }
    }
    if addrs.is_empty() {
        let local = host.eq_ignore_ascii_case("localhost") || host.ends_with(".localhost");
        addrs = if local {
            vec![
                (std::net::Ipv4Addr::LOCALHOST, port).into(),
                (std::net::Ipv6Addr::LOCALHOST, port).into(),
            ]
        } else {
            tokio::net::lookup_host((host, port)).await?.collect()
        };
    }
    addrs.retain(|a| family.matches(a));
    if addrs.is_empty() {
        return Err(std::io::ErrorKind::AddrNotAvailable.into());
    }
    Ok(addrs)
}

/// Turn a connection to a proxy into one that reaches the origin.
async fn join_origin(
    sock: &mut TcpStream,
    op: &Op,
    to: &Loc,
    route: &Route,
    say: &Say,
    head: &std::cell::RefCell<Vec<u8>>,
) -> Result<(), Fail> {
    if let Some(line) = haproxy_line(op, sock) {
        sock.write_all(line.as_bytes()).await.map_err(Fail::send)?;
    }
    let Some(proxy) = &route.proxy else {
        return Ok(());
    };
    let (host, port) = redirected(op, &to.host, to.port);
    if proxy.kind.is_socks() {
        let mut name = host;
        if route.resolve_here {
            let addrs = resolve(op, &name, port)
                .await
                .map_err(|_| Fail::new(6, format!("Could not resolve host: {name}")))?;
            let pick = addrs.iter().find(|a| a.is_ipv4()).unwrap_or(&addrs[0]);
            name = pick.ip().to_string();
        }
        return hya_net::socks::handshake(sock, proxy, &name, port)
            .await
            .map_err(|e| {
                Fail::new(
                    97,
                    format!("cannot complete SOCKS connection to {name}:{port}. {e}"),
                )
            });
    }
    if !route.tunnel {
        return Ok(());
    }
    let host = if host.contains(':') {
        format!("[{host}]")
    } else {
        host
    };
    let version = if op.on("proxy1.0") { "1.0" } else { "1.1" };
    let mut req = format!("CONNECT {host}:{port} HTTP/{version}\r\nHost: {host}:{port}\r\n");
    if let Some(login) = route.proxy_login() {
        req.push_str(&format!("Proxy-Authorization: {login}\r\n"));
    }
    let agent = op.get("user-agent").unwrap_or(hya_net::DEFAULT_USER_AGENT);
    if !agent.is_empty() {
        req.push_str(&format!("User-Agent: {agent}\r\n"));
    }
    req.push_str("Proxy-Connection: Keep-Alive\r\n");
    for h in super::headers(op.all("proxy-header"))? {
        req.push_str(&h);
        req.push_str("\r\n");
    }
    req.push_str("\r\n");
    say.sent(req.as_bytes());
    sock.write_all(req.as_bytes()).await.map_err(Fail::send)?;
    // One byte at a time: whatever follows the blank line belongs to TLS.
    let mut answer = Vec::new();
    while !answer.ends_with(b"\r\n\r\n") {
        let b = sock
            .read_u8()
            .await
            .map_err(|_| Fail::new(56, "Proxy CONNECT aborted"))?;
        answer.push(b);
        if answer.len() > MAX_HEAD {
            return Err(Fail::new(56, "Too large response headers from the proxy"));
        }
    }
    say.received(&answer);
    let status = super::http::status_of(&answer).map_or(0, |s| s.1);
    head.borrow_mut().extend(&answer);
    if (200..300).contains(&status) {
        Ok(())
    } else {
        let mut fail = Fail::new(56, format!("CONNECT tunnel failed, response {status}"));
        fail.connect_code = status;
        Err(fail)
    }
}

fn haproxy_line(op: &Op, sock: &TcpStream) -> Option<String> {
    let given = op.get("haproxy-clientip");
    if !op.on("haproxy-protocol") && given.is_none() {
        return None;
    }
    let (local, peer) = (sock.local_addr().ok()?, sock.peer_addr().ok()?);
    let family = if local.is_ipv4() { "TCP4" } else { "TCP6" };
    let client = given.map_or_else(|| local.ip().to_string(), str::to_string);
    Some(format!(
        "PROXY {family} {client} {} {} {}\r\n",
        peer.ip(),
        local.port(),
        peer.port()
    ))
}

fn tls_failure(e: &std::io::Error, to: &Loc) -> Fail {
    let inner = e.get_ref().and_then(|e| e.downcast_ref::<rustls::Error>());
    match inner {
        Some(rustls::Error::InvalidCertificate(why)) => Fail::new(
            60,
            format!(
                "SSL certificate problem with {}: {why:?}\nMore details here: \
                 https://curl.se/docs/sslcerts.html\n-k, --insecure turns certificate \
                 verification off",
                to.host
            ),
        ),
        _ => Fail::new(35, format!("TLS connect error: {e}")),
    }
}

fn tls_client(op: &Op) -> Result<TlsCapableConnector, Fail> {
    use rustls_pki_types::pem::PemObject;
    use rustls_pki_types::{CertificateDer, PrivateKeyDer};
    let bad_ca = |p: &str| {
        Fail::new(
            77,
            format!("error setting certificate verify locations: {p}"),
        )
    };
    let from_env = |n: &str| std::env::var(n).ok().filter(|v| !v.is_empty());
    let mut roots = Vec::new();
    let named = op.get("cacert").map(str::to_string);
    let file = named.or_else(|| {
        op.get("capath")
            .is_none()
            .then(|| from_env("CURL_CA_BUNDLE").or_else(|| from_env("SSL_CERT_FILE")))
            .flatten()
    });
    let mut custom = false;
    if !op.on("insecure") {
        if let Some(path) = &file {
            custom = true;
            let certs = CertificateDer::pem_file_iter(path).map_err(|_| bad_ca(path))?;
            roots.extend(certs.filter_map(Result::ok));
            if roots.is_empty() {
                return Err(bad_ca(path));
            }
        }
        if let Some(dir) = op.get("capath") {
            custom = true;
            for entry in std::fs::read_dir(dir).map_err(|_| bad_ca(dir))?.flatten() {
                if let Ok(certs) = CertificateDer::pem_file_iter(entry.path()) {
                    roots.extend(certs.filter_map(Result::ok));
                }
            }
        }
    }
    let identity = match op.get("cert") {
        None => None,
        Some(spec) => {
            // `file:password`, unless the whole thing is a file.
            let path = match spec.rsplit_once(':') {
                Some((p, _)) if !Path::new(spec).exists() && p.len() > 1 => p,
                _ => spec,
            };
            let fail = |p: &str| {
                Fail::new(
                    58,
                    format!("could not load PEM client certificate from {p}"),
                )
            };
            let der = |n: &str| op.get(n).is_some_and(|t| t.eq_ignore_ascii_case("der"));
            for kind in ["cert-type", "key-type"] {
                if let Some(t) = op.get(kind) {
                    if !["pem", "der"].contains(&t.to_ascii_lowercase().as_str()) {
                        return Err(Fail::new(
                            58,
                            format!("--{kind} {t} is not supported by this hydra version"),
                        ));
                    }
                }
            }
            let chain: Vec<_> = if der("cert-type") {
                vec![std::fs::read(path).map_err(|_| fail(path))?.into()]
            } else {
                CertificateDer::pem_file_iter(path)
                    .map_err(|_| fail(path))?
                    .filter_map(Result::ok)
                    .collect()
            };
            if chain.is_empty() {
                return Err(fail(path));
            }
            let key_path = op.get("key").unwrap_or(path);
            let no_key = || {
                Fail::new(
                    58,
                    format!("unable to use private key {key_path}: it must be an unencrypted PEM or DER key"),
                )
            };
            let key = if der("key-type") {
                let raw = std::fs::read(key_path).map_err(|_| no_key())?;
                PrivateKeyDer::try_from(raw).map_err(|_| no_key())?
            } else {
                PrivateKeyDer::from_pem_file(key_path).map_err(|_| no_key())?
            };
            Some((chain, key))
        }
    };
    let floor = if op.on("tlsv1.3") { 13 } else { 12 };
    let ceiling = match op.get("tls-max") {
        None | Some("default" | "1.3") => 13,
        Some("1.2") => 12,
        Some(v) => {
            return Err(Fail::new(
                35,
                format!("TLS {v} is not supported by this hydra version"),
            ))
        }
    };
    if floor > ceiling {
        return Err(Fail::new(
            35,
            "--tls-max is lower than the minimum TLS version",
        ));
    }
    let mut versions = Vec::new();
    if ceiling >= 13 {
        versions.push(&rustls::version::TLS13);
    }
    if floor <= 12 {
        versions.push(&rustls::version::TLS12);
    }
    TlsCapableConnector::with_settings(TlsSettings {
        insecure: op.on("insecure"),
        roots: custom.then_some(roots),
        identity,
        versions,
        no_alpn: op.on("no-alpn"),
    })
    .map_err(|e| Fail::new(35, e.to_string()))
}

/// Whether a certificate's public key is one `spec` allows: `sha256//HASH`
/// entries separated by `;`, or a PEM or DER public key file.
fn pinned(spec: &str, cert: &[u8]) -> bool {
    use sha2::Digest;
    let Some(key) = public_key(cert) else {
        return false;
    };
    if spec.starts_with("sha256//") {
        let have = hya_net::base64::encode(&sha2::Sha256::digest(key));
        return spec
            .split(';')
            .any(|s| s.strip_prefix("sha256//") == Some(have.as_str()));
    }
    let Ok(file) = std::fs::read(spec) else {
        return false;
    };
    if file == key {
        return true;
    }
    let text: String = String::from_utf8_lossy(&file)
        .lines()
        .filter(|l| !l.starts_with("-----"))
        .collect();
    hya_net::base64::decode(text.trim()).is_some_and(|der| der == key)
}

/// The SubjectPublicKeyInfo inside a DER certificate.
fn public_key(cert: &[u8]) -> Option<&[u8]> {
    /// A DER element: its tag, content, and total length.
    fn element(b: &[u8]) -> Option<(u8, &[u8], usize)> {
        let first = *b.get(1)? as usize;
        let (len, head) = if first < 0x80 {
            (first, 2)
        } else {
            let n = first & 0x7f;
            if n == 0 || n > 4 {
                return None;
            }
            let len = b
                .get(2..2 + n)?
                .iter()
                .fold(0usize, |a, &x| a << 8 | x as usize);
            (len, 2 + n)
        };
        let end = head.checked_add(len)?;
        Some((b[0], b.get(head..end)?, end))
    }
    let (_, body, _) = element(cert)?;
    let (_, mut tbs, _) = element(body)?;
    if tbs.first() == Some(&0xa0) {
        tbs = &tbs[element(tbs)?.2..];
    }
    // serialNumber, signature, issuer, validity, subject.
    for _ in 0..5 {
        tbs = &tbs[element(tbs)?.2..];
    }
    let (tag, _, len) = element(tbs)?;
    (tag == 0x30).then(|| &tbs[..len])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn op(args: &[&str]) -> Op {
        let args: Vec<String> = ["-q"].iter().chain(args).map(|s| s.to_string()).collect();
        super::super::parse::parse(&args).unwrap().ops.remove(0)
    }

    fn at(url: &str) -> Loc {
        Loc::parse(url, None).unwrap()
    }

    #[test]
    fn the_noproxy_list_matches_names_addresses_and_networks() {
        for (list, host, hit) in [
            ("*", "x", true),
            ("example.com", "www.example.com", true),
            (".example.com", "example.com", true),
            ("example.com", "notexample.com", false),
            ("10.0.0.0/8", "10.1.2.3", true),
            ("10.0.0.0/8", "11.1.2.3", false),
            ("[::1]", "::1", true),
            ("a, b", "b", true),
            ("", "b", false),
        ] {
            assert_eq!(no_proxy(list, host), hit, "{list} {host}");
        }
    }

    #[test]
    fn a_proxy_is_routed_by_its_kind_and_the_scheme() {
        let r = Route::choose(&op(&["-x", "p", "-U", "u:w", "http://h"]), &at("http://h")).unwrap();
        let p = r.proxy.as_ref().unwrap();
        assert_eq!((p.port, r.absolute, r.tunnel), (1080, true, false));
        assert_eq!(r.proxy_login().unwrap(), "Basic dTp3");
        let r = Route::choose(&op(&["-x", "p:3128", "http://h"]), &at("https://h")).unwrap();
        assert!(r.tunnel && !r.absolute);
        let r = Route::choose(&op(&["-p", "-x", "p:3128", "http://h"]), &at("http://h")).unwrap();
        assert!(r.tunnel);
        let r = Route::choose(&op(&["-x", "p", "--noproxy", "h", "x"]), &at("http://h")).unwrap();
        assert!(r.proxy.is_none());
        let r = Route::choose(&op(&["-x", "", "http://h"]), &at("http://h")).unwrap();
        assert!(r.proxy.is_none());
        let e = Route::choose(&op(&["-x", "https://p", "x"]), &at("http://h")).unwrap_err();
        assert_eq!(e.code, 4);
        for (flag, here) in [
            ("--socks5", true),
            ("--socks5-hostname", false),
            ("--socks4a", false),
        ] {
            let r = Route::choose(&op(&[flag, "p", "x"]), &at("http://h")).unwrap();
            assert_eq!(r.resolve_here, here, "{flag}");
        }
    }

    #[test]
    fn connect_to_rewrites_only_what_it_names() {
        let o = op(&["--connect-to", "a:80:b:81", "--connect-to", "::[::1]:", "x"]);
        assert_eq!(redirected(&o, "a", 80), ("b".into(), 81));
        assert_eq!(redirected(&o, "c", 443), ("::1".into(), 443));
    }

    #[tokio::test]
    async fn resolve_pins_a_name_to_an_address() {
        let o = op(&["--resolve", "h.test:80:192.0.2.7,[2001:db8::1]", "-4", "x"]);
        let got = resolve(&o, "H.test", 80).await.unwrap();
        assert_eq!(got, ["192.0.2.7:80".parse().unwrap()]);
        assert!(resolve(&op(&["-6", "x"]), "127.0.0.1", 80).await.is_err());
    }
}
