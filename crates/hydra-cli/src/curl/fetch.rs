//! One URL from request to finished file: redirects, logins, retries, output,
//! and the hand-over of large plain downloads to the parallel engine.

use super::auth::{self, Challenge};
use super::body::{self, Body, Piece};
use super::conn::{Conn, Pool, Route};
use super::http::{self, Decoder, Head, Reader, Sending};
use super::loc::{Expanded, Loc};
use super::meter::{Meter, Show};
use super::parse::{size, urlencode, Op, Out};
use super::{custom, date, engine, writeout, Custom, Fail, Say};
use hya_net::cookies::{browser, netscape, now_secs};
use hya_net::CookieJar;
use std::io::Write;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;

const DEFAULT_MAX_REDIRECTS: i64 = 50;
/// Bodies larger than this ask permission first, as curl's do.
const EXPECT_ABOVE: u64 = 1024 * 1024;
/// Below this a second connection costs more than it saves.
const ACCELERATE_FROM: u64 = 1024 * 1024;

/// What `--write-out` can report.
#[derive(Clone, Debug, Default)]
pub struct Info {
    pub url: String,
    pub effective: String,
    pub scheme: String,
    pub method: String,
    pub head: Option<Head>,
    pub file: Option<String>,
    pub referer: Option<String>,
    pub redirect_url: Option<String>,
    pub remote: Option<SocketAddr>,
    pub local: Option<SocketAddr>,
    pub number: usize,
    pub code: i32,
    pub error: Option<String>,
    pub connect_code: u16,
    pub connects: usize,
    pub redirects: usize,
    pub retries: u64,
    pub proxied: bool,
    pub down: u64,
    pub up: u64,
    pub head_bytes: u64,
    pub request_bytes: u64,
    pub t_lookup: Duration,
    pub t_connect: Duration,
    pub t_secured: Duration,
    pub t_ready: Duration,
    pub t_first: Duration,
    pub t_redirect: Duration,
    pub total: Duration,
}

struct Cookies {
    jar: CookieJar,
    /// `-b name=value` strings, sent as written to the host first asked.
    literal: Vec<String>,
    /// Whether answers' cookies are kept: a cookie file or jar was named.
    keep: bool,
    browser: Option<browser::Source>,
}

/// Everything the transfers of one option set share.
pub struct Shared {
    pub op: Op,
    pub say: Arc<Say>,
    pub cancel: Arc<AtomicBool>,
    /// The engine stops itself on Ctrl-C to write its resume record.
    pub engine_running: Arc<AtomicBool>,
    pub parallel: bool,
    pool: Pool,
    custom: Custom,
    cookies: Mutex<Cookies>,
}

pub struct Item {
    pub url: Expanded,
    pub out: Option<Out>,
    pub upload: Option<String>,
    pub number: usize,
}

impl Shared {
    pub fn new(
        op: Op,
        say: Arc<Say>,
        cancel: Arc<AtomicBool>,
        engine_running: Arc<AtomicBool>,
        parallel: bool,
    ) -> Result<Self, Fail> {
        let mut cookies = Cookies {
            jar: CookieJar::new(),
            literal: Vec::new(),
            keep: op.get("cookie-jar").is_some(),
            browser: None,
        };
        for spec in op.all("cookie") {
            if spec.contains('=') {
                cookies.literal.push(spec.clone());
                continue;
            }
            cookies.keep = true;
            let Ok(text) = super::parse::read_input(spec) else {
                continue;
            };
            let (mut jar, _) = netscape::parse(&String::from_utf8_lossy(&text));
            jar.purge(now_secs(), op.on("junk-session-cookies"));
            cookies.jar.extend(jar);
        }
        if let Some(name) = op.get("cookies-from-browser") {
            let source = name
                .parse()
                .map_err(|e| Fail::new(2, format!("--cookies-from-browser: {e}")))?;
            cookies.browser = Some(source);
        }
        Ok(Shared {
            custom: custom(op.all("header"))?,
            op,
            say,
            cancel,
            engine_running,
            parallel,
            pool: Pool::default(),
            cookies: Mutex::new(cookies),
        })
    }

    fn cookies(&self) -> std::sync::MutexGuard<'_, Cookies> {
        self.cookies.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The `Cookie` value for a request to `to`.
    fn cookie_for(&self, to: &Loc, first_host: bool) -> Result<Option<String>, Fail> {
        let mut c = self.cookies();
        if let Some(source) = c.browser.take() {
            let got = browser::load(&source, &to.host, now_secs())
                .map_err(|e| Fail::new(2, format!("--cookies-from-browser: {e}")))?;
            self.say.info(&format!(
                "read {} cookies for {} from {}",
                source.browser,
                to.host,
                got.store.display()
            ));
            if got.undecryptable > 0 {
                self.say.warn(&format!(
                    "{} cookie(s) for {} could not be decrypted and were skipped",
                    got.undecryptable, to.host
                ));
            }
            c.jar.extend(got.jar);
        }
        let mut parts: Vec<String> = c
            .jar
            .header_value(&to.host, &to.path, to.tls(), now_secs())
            .into_iter()
            .collect();
        if first_host {
            parts.extend(c.literal.iter().cloned());
        }
        Ok((!parts.is_empty()).then(|| parts.join("; ")))
    }

    pub fn save_cookies(&self) {
        let Some(path) = self.op.get("cookie-jar") else {
            return;
        };
        let (text, _) = netscape::render(&self.cookies().jar, true, now_secs());
        let done = if path == "-" {
            std::io::stdout().write_all(text.as_bytes())
        } else {
            crate::cookies::write_private(Path::new(path), &text)
        };
        if let Err(e) = done {
            self.say
                .warn(&format!("failed to save cookies in {path}: {e}"));
        }
    }

    /// Fetch one URL, retrying as asked; returns curl's exit code.
    pub async fn run(&self, item: &Item) -> i32 {
        let mut info = Info {
            url: item.url.url.clone(),
            effective: item.url.url.clone(),
            number: item.number,
            ..Info::default()
        };
        let retries = self.op.number("retry").unwrap_or(0);
        let began = Instant::now();
        let mut backoff = Duration::from_secs(1);
        loop {
            let started = Instant::now();
            let mut done = Transfer::new(self, item, &mut info, started).go().await;
            info.total = started.elapsed();
            let status = info.head.as_ref().map_or(0, |h| h.status);
            if let Some(why) = self
                .transient(&done, status)
                .filter(|_| info.retries < retries)
            {
                let asked = info
                    .head
                    .as_ref()
                    .filter(|_| matches!(status, 429 | 503))
                    .and_then(|h| h.get("retry-after"))
                    .and_then(|v| hya_net::polite::parse_retry_after(v, now_secs()));
                let fixed = self.op.seconds("retry-delay").filter(|&d| d > 0.0);
                let wait = match fixed {
                    Some(d) => Duration::from_secs_f64(d),
                    None => backoff.max(asked.unwrap_or_default()),
                };
                let window = self.op.seconds("retry-max-time").filter(|&d| d > 0.0);
                let in_time = window.is_none_or(|w| (began.elapsed() + wait).as_secs_f64() <= w);
                if in_time && !self.cancel.load(Ordering::Relaxed) {
                    self.say.warn(&format!(
                        "Problem: {why}. Will retry in {} seconds. {} retries left.",
                        wait.as_secs_f64(),
                        retries - info.retries
                    ));
                    tokio::time::sleep(wait).await;
                    backoff = (backoff * 2).min(Duration::from_secs(600));
                    info = Info {
                        url: info.url,
                        effective: item.url.url.clone(),
                        number: info.number,
                        retries: info.retries + 1,
                        ..Info::default()
                    };
                    continue;
                }
            }
            if let Err(f) = &mut done {
                info.code = f.code;
                info.error = Some(f.msg.clone());
                if f.connect_code != 0 {
                    info.connect_code = f.connect_code;
                }
                self.say.fail(f);
            }
            if let Some(format) = self.op.get("write-out") {
                if let Err(f) = writeout::print(format, &info, &self.say) {
                    self.say.fail(&f);
                }
            }
            if !self.parallel {
                self.save_cookies();
            }
            return info.code;
        }
    }

    fn transient(&self, done: &Result<(), Fail>, status: u16) -> Option<&'static str> {
        if let Err(f) = done {
            if f.code == 28 {
                return Some("timeout");
            }
            if f.refused && self.op.on("retry-connrefused") {
                return Some("connection refused");
            }
        }
        if matches!(status, 408 | 429 | 500 | 502 | 503 | 504) {
            return Some("HTTP error");
        }
        (done.is_err() && self.op.on("retry-all-errors")).then_some("(retrying all errors)")
    }
}

struct Transfer<'a> {
    s: &'a Shared,
    op: &'a Op,
    say: &'a Say,
    item: &'a Item,
    info: &'a mut Info,
    started: Instant,
    meter: Meter,
    dump: Option<Box<dyn Write + Send>>,
    sink: Sink,
}

/// What a request is asking for, which redirects and logins may change.
struct Ask {
    method: String,
    /// `-X`: survives every redirect.
    forced: bool,
    body: Option<Body>,
    login: Option<(String, String)>,
    challenge: Option<Challenge>,
    /// Digest answers sent for the current challenge.
    answered: std::cell::Cell<u32>,
    basic: bool,
    resume: u64,
    no_expect: bool,
}

impl<'a> Transfer<'a> {
    fn new(s: &'a Shared, item: &'a Item, info: &'a mut Info, started: Instant) -> Self {
        let op = &s.op;
        let mut meter = Meter::new(s.say.clone(), Show::Nothing);
        meter.rate = op.get("limit-rate").and_then(size).unwrap_or(0);
        let floor = op.number("speed-limit");
        let patience = op.number("speed-time");
        if floor.is_some() || patience.is_some() {
            meter.floor = Some((
                floor.unwrap_or(1),
                Duration::from_secs(patience.unwrap_or(30)),
            ));
        }
        Transfer {
            s,
            op,
            say: &s.say,
            item,
            info,
            started,
            meter,
            dump: None,
            sink: Sink::default(),
        }
    }

    async fn go(mut self) -> Result<(), Fail> {
        let limit = self.op.seconds("max-time").filter(|&m| m > 0.0);
        let result = match limit {
            Some(max) => {
                match tokio::time::timeout(Duration::from_secs_f64(max), self.fetch()).await {
                    Ok(r) => r,
                    Err(_) => Err(Fail::new(
                        28,
                        format!(
                            "Operation timed out after {} milliseconds with {} bytes received",
                            self.started.elapsed().as_millis(),
                            self.meter.down
                        ),
                    )),
                }
            }
            None => self.fetch().await,
        };
        self.meter.finish();
        self.info.down = self.info.down.max(self.meter.down);
        self.info.up = self.meter.up;
        self.info.file = self.sink.path.as_ref().map(|p| p.display().to_string());
        if result.is_err() && self.op.on("remove-on-error") {
            self.sink.discard();
        }
        result
    }

    async fn fetch(&mut self) -> Result<(), Fail> {
        let op = self.op;
        let bad_url = |m| Fail::new(3, m);
        let mut loc = Loc::parse(&self.item.url.url, op.get("proto-default")).map_err(bad_url)?;
        self.info.scheme = loc.scheme.to_uppercase();
        if !matches!(loc.scheme.as_str(), "http" | "https" | "ftp" | "file") {
            return Err(Fail::new(
                1,
                format!("Protocol \"{}\" not supported", loc.scheme),
            ));
        }
        if !allowed(op.get("proto"), &loc.scheme, true) {
            return Err(Fail::new(
                1,
                format!("Protocol \"{}\" disabled", loc.scheme),
            ));
        }
        if loc.user.is_some() && op.on("disallow-username-in-url") {
            return Err(Fail::new(
                67,
                "URL rejected: Credentials was passed in the URL when prohibited",
            ));
        }
        let get_data = op.data.as_ref().filter(|_| op.on("get"));
        let query = op
            .query
            .iter()
            .cloned()
            .chain(get_data.map(|d| String::from_utf8_lossy(d).into_owned()));
        for piece in query {
            loc.path
                .push(if loc.path.contains('?') { '&' } else { '?' });
            loc.path.push_str(&piece);
        }
        if !op.on("path-as-is") && loc.scheme != "file" {
            loc.squash_dots();
        }
        match loc.scheme.as_str() {
            "file" => self.local_file(&loc).await,
            "ftp" => self.ftp(&loc).await,
            _ => self.http(loc).await,
        }
    }

    fn first_ask(&self, loc: &mut Loc) -> Result<Ask, Fail> {
        let op = self.op;
        let resume = match op.get("continue-at") {
            None => 0,
            Some("-") if self.item.upload.is_some() => {
                return Err(Fail::new(
                    2,
                    "--continue-at - with --upload-file is not supported by this hydra version",
                ))
            }
            Some("-") => match self.named_output(loc)? {
                Some(p) if !crate::url::Sidecar::path_for(&p).exists() => {
                    std::fs::metadata(&p).map_or(0, |m| m.len())
                }
                _ => 0,
            },
            Some(n) => n
                .parse()
                .map_err(|_| Fail::new(2, "option -C: expected a proper numerical parameter"))?,
        };
        let body = if let Some(path) = &self.item.upload {
            if loc.path_only().ends_with('/') && path != "-" && path != "." {
                let name = Path::new(path).file_name().unwrap_or_default();
                let name = urlencode(name.to_string_lossy().as_bytes());
                let at = loc.path_only().len();
                loc.path.insert_str(at, &name);
            }
            Some(body::upload(path, resume)?)
        } else if !op.form.is_empty() {
            Some(body::form(op)?)
        } else if op.on("get") {
            None
        } else {
            let kind = if op.on("json") {
                "application/json"
            } else {
                "application/x-www-form-urlencoded"
            };
            op.data.as_ref().map(|d| Body::bytes(d.clone(), kind))
        };
        let natural = if op.on("head") {
            "HEAD"
        } else if self.item.upload.is_some() {
            "PUT"
        } else if body.is_some() {
            "POST"
        } else {
            "GET"
        };
        let mut login = op.get("user").map(|u| {
            let (user, pass) = u.split_once(':').unwrap_or((u, ""));
            (user.to_string(), pass.to_string())
        });
        if login.is_none() {
            login = loc.login();
        }
        if op.on("netrc") || op.on("netrc-optional") || op.get("netrc-file").is_some() {
            let user = login.as_ref().map(|(u, _)| u.clone());
            let wants = login.is_none() || (op.on("netrc") && op.get("user").is_none());
            if wants || login.as_ref().is_some_and(|(_, p)| p.is_empty()) {
                let text = auth::netrc_path(op.get("netrc-file"))
                    .and_then(|p| std::fs::read_to_string(p).ok());
                if text.is_none() && op.get("netrc-file").is_some() {
                    return Err(Fail::new(26, ".netrc error: no such file"));
                }
                if let Some(found) = text.and_then(|t| auth::netrc(&t, &loc.host, user.as_deref()))
                {
                    login = Some(found);
                }
            }
        }
        Ok(Ask {
            method: op.get("request").unwrap_or(natural).to_string(),
            forced: op.get("request").is_some(),
            body,
            basic: !op.on("digest") && !op.on("anyauth"),
            login,
            challenge: None,
            answered: Default::default(),
            resume,
            no_expect: false,
        })
    }

    async fn http(&mut self, first: Loc) -> Result<(), Fail> {
        let op = self.op;
        let mut loc = first.clone();
        let mut ask = self.first_ask(&mut loc)?;
        let first = loc.clone();
        let referer = op.get("referer").map(str::to_string);
        let auto_referer = referer.as_deref().is_some_and(|r| r.ends_with(";auto"));
        let mut referer = referer
            .map(|r| r.trim_end_matches(";auto").to_string())
            .filter(|r| !r.is_empty());
        let max_redirects = match op.get("max-redirs") {
            Some(n) => n.parse().unwrap_or(DEFAULT_MAX_REDIRECTS),
            None => DEFAULT_MAX_REDIRECTS,
        };
        if let Some(path) = op.get("dump-header") {
            self.dump = Some(open_dump(
                path,
                self.item.number > 0 || self.info.retries > 0,
            )?);
        }
        let follow = op.on("location") || op.on("location-trusted");
        loop {
            self.info.effective = loc.text();
            self.info.scheme = loc.scheme.to_uppercase();
            self.info.method = ask.method.clone();
            self.info.referer = referer.clone();
            let trusted = first.same_origin(&loc) || op.on("location-trusted");
            let route = Route::choose(op, &loc)?;
            let (mut conn, head) = self
                .exchange(&loc, &route, &mut ask, trusted, referer.as_deref())
                .await?;
            {
                let mut c = self.s.cookies();
                if c.keep {
                    let raw = String::from_utf8_lossy(&head.raw).into_owned();
                    c.jar.store_response(&raw, &loc.host, &loc.path, now_secs());
                }
            }
            let status = head.status;
            let mut reader = Reader::new(
                &head,
                &ask.method,
                op.on("raw"),
                op.on("ignore-content-length"),
            );
            self.info.head = Some(head.clone());

            if status == 401 && trusted && self.another_login(&head, &mut ask) {
                self.leave(conn, &mut reader).await?;
                continue;
            }
            let target = matches!(status, 300..=303 | 307 | 308)
                .then(|| head.get("location"))
                .flatten();
            self.info.redirect_url = None;
            if let Some(to) = target {
                let next = loc.join(to).map_err(|m| Fail::new(3, m))?;
                if !follow {
                    self.info.redirect_url = Some(next.text());
                } else {
                    if max_redirects >= 0 && self.info.redirects as i64 >= max_redirects {
                        return Err(Fail::new(
                            47,
                            format!("Maximum ({max_redirects}) redirects followed"),
                        ));
                    }
                    if !allowed(
                        op.get("proto-redir"),
                        &next.scheme,
                        matches!(next.scheme.as_str(), "http" | "https" | "ftp"),
                    ) || !matches!(next.scheme.as_str(), "http" | "https" | "ftp")
                    {
                        return Err(Fail::new(
                            1,
                            format!(
                                "Protocol \"{}\" not supported or disabled in redirect",
                                next.scheme
                            ),
                        ));
                    }
                    self.say.info(&format!(
                        "Issue another request to this URL: '{}'",
                        next.text()
                    ));
                    self.leave(conn, &mut reader).await?;
                    redirect_method(op, status, &mut ask);
                    if auto_referer {
                        referer = Some(loc.text());
                    }
                    ask.challenge = None;
                    ask.answered.set(0);
                    self.info.redirects += 1;
                    self.info.t_redirect = self.started.elapsed();
                    loc = next;
                    if loc.scheme == "ftp" {
                        return self.ftp(&loc).await;
                    }
                    continue;
                }
            }
            return self
                .deliver(
                    &loc,
                    &route,
                    &ask,
                    trusted,
                    referer.as_deref(),
                    &mut conn,
                    head,
                    reader,
                )
                .await
                .map(|keep| {
                    if keep {
                        self.say
                            .info(&format!("Connection #0 to host {} left intact", loc.host));
                        self.s.pool.put(conn);
                    }
                });
        }
    }

    /// Whether a 401 can be answered with a login not yet tried.
    fn another_login(&self, head: &Head, ask: &mut Ask) -> bool {
        if ask.login.is_none() || matches!(&ask.body, Some(b) if b.pieces.contains(&Piece::Stdin)) {
            return false;
        }
        let offers = head.all("www-authenticate");
        let digest = self.op.on("digest") || self.op.on("anyauth");
        if let Some(c) = auth::digest_challenge(&offers).filter(|_| digest) {
            if ask.answered.get() == 0 || c.stale {
                ask.challenge = Some(c);
                ask.answered.set(0);
                return true;
            }
            return false;
        }
        let basic = offers
            .iter()
            .any(|o| o.trim_start().to_ascii_lowercase().starts_with("basic"));
        if self.op.on("anyauth") && basic && !ask.basic {
            ask.basic = true;
            return true;
        }
        false
    }

    /// Finish a response nobody wants and keep its connection if that is cheap.
    async fn leave(&mut self, mut conn: Conn, reader: &mut Reader) -> Result<(), Fail> {
        if !reader.reusable {
            return Ok(());
        }
        if reader.drain(&mut conn, &mut self.meter).await.is_ok() {
            self.s.pool.put(conn);
        }
        Ok(())
    }

    /// Send one request and read its response head, dialling again when a kept
    /// connection turned out to be closed.
    async fn exchange(
        &mut self,
        loc: &Loc,
        route: &Route,
        ask: &mut Ask,
        trusted: bool,
        referer: Option<&str>,
    ) -> Result<(Conn, Head), Fail> {
        let mut reuse = true;
        loop {
            let begin = self.started.elapsed();
            let mut conn = self
                .s
                .pool
                .open(self.op, loc, route, self.say, reuse)
                .await?;
            if conn.fresh {
                self.info.connects += 1;
            }
            let at = |d: Duration| if d.is_zero() { begin } else { begin + d };
            self.info.t_lookup = at(conn.timing.lookup);
            self.info.t_connect = at(conn.timing.connect);
            self.info.t_secured = if loc.tls() {
                at(conn.timing.secured)
            } else {
                Duration::ZERO
            };
            self.info.remote = conn.remote;
            self.info.local = conn.local;
            self.info.proxied = route.proxy.is_some();
            if !conn.tunnel_head.is_empty() {
                self.info.connect_code = 200;
                if !self.op.on("suppress-connect-headers") {
                    let head = std::mem::take(&mut conn.tunnel_head);
                    self.show_head(&head, loc)?;
                }
            }
            let kept = !conn.fresh;
            match self
                .ask_once(&mut conn, loc, route, ask, trusted, referer)
                .await
            {
                Ok(Some(head)) => return Ok((conn, head)),
                Ok(None) => reuse = false,
                Err(f) if kept && matches!(f.code, 52 | 55 | 56) => {
                    self.say.info("Connection died, retrying a fresh connect");
                    reuse = false;
                }
                Err(f) => return Err(f),
            }
        }
    }

    /// `Ok(None)`: the server refused `Expect`, ask again without it.
    async fn ask_once(
        &mut self,
        conn: &mut Conn,
        loc: &Loc,
        route: &Route,
        ask: &mut Ask,
        trusted: bool,
        referer: Option<&str>,
    ) -> Result<Option<Head>, Fail> {
        let op = self.op;
        let waiting_for_challenge =
            ask.login.is_some() && !ask.basic && ask.challenge.is_none() && ask.body.is_some();
        let empty = Body::default();
        let body = if waiting_for_challenge {
            Some(&empty)
        } else {
            ask.body.as_ref()
        };
        let len = body.map(Body::len);
        let old = op.on("http1.0");
        let chunked =
            matches!(len, Some(None))
                || self.s.custom.lines.iter().any(|l| {
                    l.to_ascii_lowercase().replace(' ', "") == "transfer-encoding:chunked"
                });
        if chunked && old {
            return Err(Fail::new(25, "Chunky upload is not supported by HTTP 1.0"));
        }
        let expect = !old
            && !ask.no_expect
            && !self.s.custom.mentions("expect")
            && body.is_some()
            && len.flatten().is_none_or(|n| n > EXPECT_ABOVE);
        let head = self.request(loc, route, ask, trusted, referer, body, chunked, expect)?;
        self.info.request_bytes += head.len() as u64;
        self.info.t_ready = self.started.elapsed();
        self.say.sent(&head);
        conn.io.write_all(&head).await.map_err(Fail::send)?;
        conn.io.flush().await.map_err(Fail::send)?;
        if ask.body.is_none() {
            self.say.info("Request completely sent off");
        }
        let mut answered = false;
        if expect {
            let patience = op.seconds("expect100-timeout").unwrap_or(1.0);
            answered =
                http::peek_head(conn, &mut self.meter, Duration::from_secs_f64(patience)).await?;
            if answered && http::status_of(&conn.ahead).is_some_and(|(_, s)| s < 200) {
                answered = false;
            }
        }
        if let Some(body) = body.filter(|_| !answered) {
            self.meter.total_up = len.flatten();
            let how = Sending {
                chunked,
                crlf: op.on("crlf") && self.item.upload.is_some(),
            };
            let sent = http::send_body(conn, body, &how, &mut self.meter, self.say).await;
            // A server may answer and hang up before reading everything; its
            // answer is worth more than the broken pipe.
            if let Err(f) = sent {
                let answer = Duration::from_secs(1);
                let answered = f.code == 55
                    && http::peek_head(conn, &mut self.meter, answer)
                        .await
                        .unwrap_or(false)
                    && http::status_of(&conn.ahead).is_some();
                if !answered {
                    return Err(f);
                }
            }
        }
        loop {
            let got = http::read_head(conn, &mut self.meter, op.on("http0.9")).await?;
            self.info.t_first = self.started.elapsed();
            self.info.head_bytes += got.raw.len() as u64;
            self.say.received(&got.raw);
            if got.status == 417 && expect {
                ask.no_expect = true;
                return Ok(None);
            }
            self.show_head(&got.raw, loc)?;
            if got.status >= 200 || got.status == 101 {
                return Ok(Some(got));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn request(
        &self,
        loc: &Loc,
        route: &Route,
        ask: &Ask,
        trusted: bool,
        referer: Option<&str>,
        body: Option<&Body>,
        chunked: bool,
        expect: bool,
    ) -> Result<Vec<u8>, Fail> {
        let op = self.op;
        let target = match op.get("request-target") {
            Some(t) => t.to_string(),
            None if route.absolute => loc.text(),
            None => loc.path.clone(),
        };
        let version = if op.on("http1.0") { "1.0" } else { "1.1" };
        let mut lines: Vec<String> = vec![format!("{} {target} HTTP/{version}", ask.method)];
        let same_host = trusted || op.on("location-trusted");
        let mine = |name: &str| {
            let private = ["authorization", "cookie", "host"].contains(&name);
            self.s.custom.mentions(name) && (same_host || !private)
        };
        let mut add = |name: &str, value: String| {
            if name == "Host" && same_host {
                if let Some(own) = self.s.custom.line("host") {
                    lines.push(own.into());
                }
            }
            if !mine(&name.to_ascii_lowercase()) {
                lines.push(format!("{name}: {value}"));
            }
        };
        add("Host", loc.authority());
        if route.absolute {
            if let Some(login) = route.proxy_login() {
                add("Proxy-Authorization", login);
            }
        }
        if let Some(value) = self.authorization(ask, &target, trusted) {
            add("Authorization", value);
        }
        if ask.resume > 0 && self.item.upload.is_none() {
            add("Range", format!("bytes={}-", ask.resume));
        } else if let Some(r) = op.get("range") {
            let dash = if r.contains('-') { "" } else { "-" };
            add("Range", format!("bytes={r}{dash}"));
        }
        if let (true, Some(total)) = (
            ask.resume > 0 && self.item.upload.is_some(),
            body.and_then(Body::len).map(|n| n + ask.resume),
        ) {
            let last = total.saturating_sub(1);
            add(
                "Content-Range",
                format!("bytes {}-{last}/{total}", ask.resume),
            );
        }
        let agent = op.get("user-agent").unwrap_or(hya_net::DEFAULT_USER_AGENT);
        if !agent.is_empty() {
            add("User-Agent", agent.into());
        }
        let json = op.on("json") && op.data.is_some();
        if json {
            add("Content-Type", "application/json".into());
        }
        add(
            "Accept",
            if json { "application/json" } else { "*/*" }.into(),
        );
        if op.on("compressed") {
            add("Accept-Encoding", "deflate, gzip".into());
        }
        if let Some(r) = referer {
            add("Referer", r.into());
        }
        if let Some(c) = self.s.cookie_for(loc, trusted)? {
            add("Cookie", c);
        }
        if route.absolute {
            add("Proxy-Connection", "Keep-Alive".into());
        }
        if let Some(spec) = op.get("time-cond") {
            let (name, spec) = match spec.strip_prefix('-') {
                Some(s) => ("If-Unmodified-Since", s),
                None => ("If-Modified-Since", spec),
            };
            match date::when(spec) {
                Some(t) => add(name, date::http(t)),
                None => self.say.warn(&format!("Illegal date format for -z, --time-cond (and not a file name). Disabling time condition: {spec}")),
            }
        }
        if let Some(path) = op.get("etag-compare") {
            let tag = std::fs::read_to_string(path).unwrap_or_default();
            let tag = tag.lines().next().unwrap_or("").trim();
            add(
                "If-None-Match",
                if tag.is_empty() { "\"\"" } else { tag }.into(),
            );
        }
        if route.absolute {
            lines.extend(custom(op.all("proxy-header"))?.lines);
        }
        lines.extend(
            self.s
                .custom
                .lines
                .iter()
                .filter(|l| {
                    let name = l.split(':').next().unwrap_or("").to_ascii_lowercase();
                    name != "host"
                        && (same_host || !["authorization", "cookie"].contains(&name.as_str()))
                })
                .cloned(),
        );
        if let Some(body) = body {
            let custom = &self.s.custom;
            match body.len().filter(|_| !chunked) {
                Some(n) if !custom.mentions("content-length") => {
                    lines.push(format!("Content-Length: {n}"))
                }
                None if !custom.mentions("transfer-encoding") => {
                    lines.push("Transfer-Encoding: chunked".into())
                }
                _ => {}
            }
            if let Some(t) = body
                .content_type
                .as_ref()
                .filter(|_| !json && !custom.mentions("content-type"))
            {
                lines.push(format!("Content-Type: {t}"));
            }
            if expect {
                lines.push("Expect: 100-continue".into());
            }
        }
        let mut out = lines.join("\r\n").into_bytes();
        out.extend(b"\r\n\r\n");
        Ok(out)
    }

    fn authorization(&self, ask: &Ask, target: &str, trusted: bool) -> Option<String> {
        if !trusted {
            return None;
        }
        if let Some(token) = self.op.get("oauth2-bearer") {
            return Some(format!("Bearer {token}"));
        }
        let (user, pass) = ask.login.as_ref()?;
        if let Some(c) = &ask.challenge {
            ask.answered.set(ask.answered.get() + 1);
            let cnonce = body::nonce();
            return Some(c.answer(
                (user, pass),
                &ask.method,
                target,
                ask.answered.get(),
                &cnonce,
            ));
        }
        ask.basic
            .then(|| format!("Basic {}", hya_net::basic_auth(user, pass)))
    }

    /// Where `-D`, `-i` and `-I` want a response head.
    fn show_head(&mut self, raw: &[u8], loc: &Loc) -> Result<(), Fail> {
        if let Some(d) = &mut self.dump {
            d.write_all(raw).and_then(|()| d.flush()).map_err(|e| {
                Fail::new(
                    23,
                    format!("Failed writing received data to disk/application: {e}"),
                )
            })?;
        }
        if self.op.on("include") || self.op.on("head") {
            if self.sink.path.is_none() {
                self.sink.path = self.named_output(loc)?;
            }
            self.sink.write(raw, self.op, false)?;
        }
        Ok(())
    }

    /// The file `-o` / `-O` names, or `None` for stdout.
    fn named_output(&self, loc: &Loc) -> Result<Option<PathBuf>, Fail> {
        let name = match &self.item.out {
            None => return Ok(None),
            Some(Out::File(f)) if f == "-" => return Ok(None),
            Some(Out::File(f)) => self.item.url.fill(f),
            // The name comes from the URL as typed, not from where it led.
            Some(Out::Remote) => Loc::parse(&self.item.url.url, self.op.get("proto-default"))
                .ok()
                .and_then(|l| l.file_name().map(str::to_string))
                .or_else(|| loc.file_name().map(str::to_string))
                .ok_or_else(|| Fail::new(23, "Remote file name has no length"))?,
        };
        if matches!(self.item.out, Some(Out::Remote)) && (name.contains('\\') || name == "..") {
            return Err(Fail::new(23, "Remote file name is not usable"));
        }
        Ok(Some(match self.op.get("output-dir") {
            Some(dir) => Path::new(dir).join(name),
            None => name.into(),
        }))
    }

    fn header_named_output(
        &self,
        head: &Head,
        fallback: Option<PathBuf>,
    ) -> Result<Option<PathBuf>, Fail> {
        let wants = self.op.on("remote-header-name") && matches!(self.item.out, Some(Out::Remote));
        let named = head
            .get("content-disposition")
            .filter(|_| wants)
            .and_then(disposition_name)
            .and_then(|n| hya_net::filename::portable(&n));
        let Some(name) = named else {
            return Ok(fallback);
        };
        let path = match self.op.get("output-dir") {
            Some(dir) => Path::new(dir).join(name),
            None => name.into(),
        };
        if path.exists() {
            return Err(Fail::new(
                23,
                format!(
                    "Refusing to overwrite {}: the name came from the server",
                    path.display()
                ),
            ));
        }
        Ok(Some(path))
    }

    /// The final response: status rules, then the body to its destination.
    /// Returns whether the connection can be kept.
    #[allow(clippy::too_many_arguments)]
    async fn deliver(
        &mut self,
        loc: &Loc,
        route: &Route,
        ask: &Ask,
        trusted: bool,
        referer: Option<&str>,
        conn: &mut Conn,
        head: Head,
        mut reader: Reader,
    ) -> Result<bool, Fail> {
        let op = self.op;
        let status = head.status;
        let failed = status >= 400 && (op.on("fail") || op.on("fail-with-body"));
        let error = || Fail::new(22, format!("The requested URL returned error: {status}"));
        if ask.resume > 0 && self.item.upload.is_none() {
            let complete = head
                .get("content-range")
                .and_then(|r| r.rsplit('/').next())
                .is_some_and(|total| total.parse() == Ok(ask.resume));
            if status == 416 && complete {
                self.say.info("The entire document is already downloaded");
                return Ok(false);
            }
            if status == 200 {
                return Err(Fail::new(
                    33,
                    "HTTP server does not seem to support byte ranges. Cannot resume.",
                ));
            }
        }
        if failed && !op.on("fail-with-body") {
            return Err(error());
        }
        if let Some(cap) = op.get("max-filesize").and_then(size).filter(|&c| c > 0) {
            if head.length().is_some_and(|n| n > cap) {
                return Err(Fail::new(63, "Maximum file size exceeded"));
            }
            self.sink.cap = Some(cap);
        }
        if let Some(path) = op.get("etag-save") {
            if let Some(tag) = head.get("etag") {
                std::fs::write(path, format!("{tag}\n"))
                    .map_err(|e| Fail::new(23, format!("cannot write {path}: {e}")))?;
            }
        }
        let named = self.named_output(loc)?;
        if self.sink.path.is_none() {
            let path = self.header_named_output(&head, named)?;
            self.sink.path = path;
        }
        self.sink.append = op.get("continue-at").is_some() && status == 206;
        let encoding = head
            .get("content-encoding")
            .filter(|_| op.on("compressed") && !op.on("raw"));
        let mut decoder = Decoder::for_encoding(encoding)?;
        let to_terminal = self.sink.path.is_none() && super::stdout_is_terminal();
        if !op.on("silent") && !op.on("no-progress-meter") && !to_terminal && !self.s.parallel {
            self.meter.show = if op.on("progress-bar") {
                Show::Bar
            } else {
                Show::Table
            };
        }

        if let Some(length) = self.can_accelerate(&head, loc, ask) {
            let extra = self.engine_headers(loc, ask, trusted, referer)?;
            let path = self.sink.path.clone().unwrap_or_default();
            self.sink.prepare(op)?;
            let job = engine::Download {
                url: loc.text(),
                path: &path,
                headers: extra,
                proxy: route.proxy.as_ref(),
                show: self.meter.show != Show::Nothing,
            };
            let described = Arc::new(tokio::sync::Notify::new());
            // The first response is kept in case the server answers no second
            // request, as single-use links do. Kept longer it would take one of
            // the connections that a server allows each client.
            let mut kept = true;
            let fetched = {
                let run = engine::download(
                    op,
                    job,
                    &self.s.cancel,
                    &self.s.engine_running,
                    described.clone(),
                );
                tokio::pin!(run);
                loop {
                    tokio::select! {
                        done = &mut run => break done,
                        () = described.notified(), if kept => {
                            conn.close();
                            kept = false;
                        }
                    }
                }
            };
            match fetched {
                Ok(done) => {
                    self.meter.show = Show::Nothing;
                    self.info.down = length;
                    self.info.connects += done.connections;
                    self.sink.adopt(op);
                    self.stamp(&head);
                    return Ok(false);
                }
                Err(why) if self.s.cancel.load(Ordering::Relaxed) => {
                    return Err(Fail::new(42, why))
                }
                Err(why) if !kept => return Err(Fail::new(18, why)),
                Err(why) => self.say.info(&format!(
                    "parallel download failed ({why}); reading one stream"
                )),
            }
        }

        self.meter.total_down = reader.expected();
        while let Some(part) = reader.next(conn, &mut self.meter).await? {
            self.meter.received(part.len() as u64).await?;
            self.say.data("<= Recv data", &part);
            let part = decoder.push(part)?;
            self.sink.write(&part, op, to_terminal)?;
        }
        self.sink.write(&decoder.finish()?, op, to_terminal)?;
        self.sink.close(op)?;
        self.stamp(&head);
        if failed {
            return Err(error());
        }
        Ok(reader.reusable && reader.is_done())
    }

    fn stamp(&self, head: &Head) {
        if !self.op.on("remote-time") {
            return;
        }
        let when = head
            .get("last-modified")
            .and_then(hya_net::polite::parse_http_date);
        if let (Some(t), Some(path)) = (when, &self.sink.path) {
            set_time(path, t);
        }
    }

    /// The object's size, when fetching it over several connections gives the
    /// same file the single stream would.
    fn can_accelerate(&self, head: &Head, loc: &Loc, ask: &Ask) -> Option<u64> {
        const CHANGES_THE_REQUEST: &[&str] = &[
            "resolve",
            "connect-to",
            "unix-socket",
            "interface",
            "local-port",
            "cert",
            "cacert",
            "capath",
            "pinnedpubkey",
            "tls-max",
            "tlsv1.3",
            "no-alpn",
            "request",
            "request-target",
            "http1.0",
            "haproxy-protocol",
            "haproxy-clientip",
            "raw",
            "ignore-content-length",
            "range",
            "time-cond",
            "speed-limit",
            "speed-time",
            "proxy-header",
            "proxytunnel",
            "include",
            "trace",
            "trace-ascii",
            "max-time",
        ];
        let op = self.op;
        let plain = head.status == 200
            && ask.method == "GET"
            && ask.body.is_none()
            && ask.challenge.is_none()
            && ask.resume == 0
            && !head.chunked()
            && head.get("content-encoding").is_none()
            && head
                .get("accept-ranges")
                .is_some_and(|v| v.trim().eq_ignore_ascii_case("bytes"))
            && op.number("connections") != Some(1)
            && op.get("user-agent") != Some("")
            && self.s.custom.gone.is_empty()
            && !self.s.custom.mentions("host")
            && !op.given().any(|o| CHANGES_THE_REQUEST.contains(&o));
        let own_roots = loc.scheme == "https"
            && ["CURL_CA_BUNDLE", "SSL_CERT_FILE"]
                .iter()
                .any(|v| std::env::var_os(v).is_some_and(|v| !v.is_empty()));
        let replaceable =
            self.sink
                .path
                .as_ref()
                .is_some_and(|p| match std::fs::symlink_metadata(p) {
                    Ok(m) => m.is_file() && single_link(&m),
                    Err(_) => true,
                });
        head.length()
            .filter(|&n| plain && !own_roots && replaceable && n >= ACCELERATE_FROM)
    }

    fn engine_headers(
        &self,
        loc: &Loc,
        ask: &Ask,
        trusted: bool,
        referer: Option<&str>,
    ) -> Result<Vec<String>, Fail> {
        let private = |l: &str| {
            let name = l.split(':').next().unwrap_or("").to_ascii_lowercase();
            ["authorization", "cookie"].contains(&name.as_str())
        };
        let mut out: Vec<String> = self
            .s
            .custom
            .lines
            .iter()
            .filter(|l| trusted || !private(l))
            .cloned()
            .collect();
        let custom = &self.s.custom;
        if trusted && !custom.mentions("authorization") {
            let bearer = self.op.get("oauth2-bearer").map(|t| format!("Bearer {t}"));
            let basic = ask
                .login
                .as_ref()
                .filter(|_| ask.basic)
                .map(|(u, p)| format!("Basic {}", hya_net::basic_auth(u, p)));
            out.extend(bearer.or(basic).map(|v| format!("Authorization: {v}")));
        }
        if !custom.mentions("cookie") {
            out.extend(
                self.s
                    .cookie_for(loc, trusted)?
                    .map(|c| format!("Cookie: {c}")),
            );
        }
        if !custom.mentions("referer") {
            out.extend(referer.map(|r| format!("Referer: {r}")));
        }
        Ok(out)
    }

    async fn local_file(&mut self, loc: &Loc) -> Result<(), Fail> {
        use std::io::{Read, Seek};
        let op = self.op;
        if self.item.upload.is_some() {
            return Err(Fail::new(
                4,
                "uploading to file:// is not supported by this hydra version",
            ));
        }
        let path = hya_net::url::percent_decode(loc.path_only());
        let missing = || Fail::new(37, format!("Couldn't open file {path}"));
        let mut file = std::fs::File::open(&path).map_err(|_| missing())?;
        let meta = file.metadata().map_err(|_| missing())?;
        if meta.is_dir() {
            return Err(missing());
        }
        self.sink.path = self.named_output(loc)?;
        if op.on("head") || op.on("include") {
            let modified = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs());
            let head = format!(
                "Content-Length: {}\r\nAccept-ranges: bytes\r\nLast-Modified: {}\r\n{}",
                meta.len(),
                date::http(modified),
                if op.on("head") { "" } else { "\r\n" }
            );
            self.sink.write(head.as_bytes(), op, false)?;
            if op.on("head") {
                return self.sink.close(op);
            }
        }
        let (mut from, mut to) = (0, meta.len());
        if let Some(r) = op.get("range") {
            match r.split_once('-') {
                Some(("", n)) => from = to.saturating_sub(n.parse().unwrap_or(0)),
                Some((a, b)) => {
                    from = a.parse().unwrap_or(0);
                    to = b.parse::<u64>().map_or(to, |b| (b + 1).min(to));
                }
                None => from = r.parse().unwrap_or(0),
            }
        } else if let Some(n) = op.number("continue-at") {
            from = n;
            self.sink.append = true;
        }
        file.seek(std::io::SeekFrom::Start(from))
            .map_err(|_| missing())?;
        let mut file = file.take(to.saturating_sub(from));
        let mut buf = vec![0; 64 * 1024];
        let terminal = self.sink.path.is_none() && super::stdout_is_terminal();
        loop {
            let n = file
                .read(&mut buf)
                .map_err(|e| Fail::new(26, e.to_string()))?;
            if n == 0 {
                break;
            }
            self.meter.received(n as u64).await?;
            self.sink.write(&buf[..n], op, terminal)?;
        }
        self.sink.close(op)
    }

    async fn ftp(&mut self, loc: &Loc) -> Result<(), Fail> {
        let op = self.op;
        if self.item.upload.is_some() {
            return Err(Fail::new(
                4,
                "FTP uploads are not supported by this hydra version",
            ));
        }
        if let Some(o) = op.given().find(|n| engine::refused_with_ftp(n)) {
            return Err(Fail::new(
                4,
                format!("--{o} is not supported with ftp:// by this hydra version"),
            ));
        }
        if loc.path_only().ends_with('/') {
            return Err(Fail::new(
                4,
                "FTP directory listings are not supported by this hydra version",
            ));
        }
        let route = Route::choose(op, loc)?;
        if route.proxy.as_ref().is_some_and(|p| !p.kind.is_socks()) {
            return Err(Fail::new(
                4,
                "FTP cannot go through an HTTP proxy; use a SOCKS proxy",
            ));
        }
        let path = self.named_output(loc)?;
        self.sink.path = path.clone();
        if path.is_some() {
            self.sink.prepare(op)?;
        }
        let login = op.get("user").map(|u| u.split_once(':').unwrap_or((u, "")));
        let url = match login {
            Some((u, p)) => {
                let (u, p) = (urlencode(u.as_bytes()), urlencode(p.as_bytes()));
                format!("ftp://{u}:{p}@{}{}", loc.authority(), loc.path)
            }
            None => {
                let user = loc
                    .user
                    .as_deref()
                    .map(|u| format!("{u}:{}@", loc.pass.as_deref().unwrap_or("")));
                format!(
                    "ftp://{}{}{}",
                    user.unwrap_or_default(),
                    loc.authority(),
                    loc.path
                )
            }
        };
        let show =
            !op.on("silent") && !op.on("no-progress-meter") && path.is_some() && !self.s.parallel;
        let job = engine::Download {
            url,
            path: path.as_deref().unwrap_or(Path::new("-")),
            headers: Vec::new(),
            proxy: route.proxy.as_ref(),
            show,
        };
        let done = engine::download(
            op,
            job,
            &self.s.cancel,
            &self.s.engine_running,
            Arc::default(),
        )
        .await
        .map_err(|why| Fail::new(ftp_code(&why), why))?;
        self.info.down = done.size;
        self.info.connects += done.connections;
        self.sink.adopt(op);
        Ok(())
    }
}

fn ftp_code(why: &str) -> i32 {
    let has = |s: &str| why.contains(s);
    if has("530") || has("login") {
        67
    } else if has("550") {
        78
    } else if has("resolve") || has("nodename") {
        6
    } else {
        7
    }
}

/// What a followed redirect does to the request (RFC 9110 §15.4 as curl reads it).
fn redirect_method(op: &Op, status: u16, ask: &mut Ask) {
    let posts = ask.method == "POST" || (ask.forced && ask.body.is_some());
    let to_get = match status {
        301 => posts && !op.on("post301"),
        302 => posts && !op.on("post302"),
        303 => ask.method != "HEAD" && !(posts && op.on("post303")),
        _ => false,
    };
    if to_get {
        ask.body = None;
        if !ask.forced {
            ask.method = "GET".into();
        }
    }
}

/// `--proto` / `--proto-redir`: `=https`, `http,https`, `-all,https`.
fn allowed(spec: Option<&str>, scheme: &str, default: bool) -> bool {
    let mut on = default;
    for word in spec
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|w| !w.is_empty())
    {
        let (mode, name) = match word.chars().next() {
            Some(c @ ('=' | '-' | '+')) => (c, &word[1..]),
            _ => ('+', word),
        };
        let hit = name.eq_ignore_ascii_case("all") || name.eq_ignore_ascii_case(scheme);
        on = match mode {
            '=' => hit,
            '-' => on && !hit,
            _ => on || hit,
        };
    }
    on
}

fn open_dump(path: &str, again: bool) -> Result<Box<dyn Write + Send>, Fail> {
    if path == "-" {
        return Ok(Box::new(std::io::stdout()));
    }
    std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(again)
        .truncate(!again)
        .open(path)
        .map(|f| Box::new(f) as Box<dyn Write + Send>)
        .map_err(|e| Fail::new(23, format!("Failed to open {path}: {e}")))
}

/// `filename="…"` or `filename=…`, without any directory.
fn disposition_name(value: &str) -> Option<String> {
    let lower = value.to_ascii_lowercase();
    let at = lower.find("filename=")? + "filename=".len();
    let rest = value[at..].trim_start();
    let name = match rest.strip_prefix('"') {
        Some(q) => q.split('"').next()?,
        None => rest.split(';').next()?.trim(),
    };
    let name = name.rsplit(['/', '\\']).next()?;
    (!name.is_empty()).then(|| name.to_string())
}

fn set_time(path: &Path, unix: u64) {
    if let Ok(f) = std::fs::OpenOptions::new().write(true).open(path) {
        let _ = f.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(unix));
    }
}

#[cfg(unix)]
fn single_link(m: &std::fs::Metadata) -> bool {
    std::os::unix::fs::MetadataExt::nlink(m) == 1
}

#[cfg(not(unix))]
fn single_link(_: &std::fs::Metadata) -> bool {
    true
}

/// Where the body goes. The file is created by its first byte, or at the end
/// of an empty body.
#[derive(Default)]
struct Sink {
    path: Option<PathBuf>,
    file: Option<std::fs::File>,
    append: bool,
    cap: Option<u64>,
    written: u64,
    prepared: bool,
    mode: Option<std::fs::Permissions>,
}

impl Sink {
    fn failed(e: std::io::Error) -> Fail {
        Fail::new(23, format!("Failure writing output to destination: {e}"))
    }

    /// Settle the name and its directory before anything is written.
    fn prepare(&mut self, op: &Op) -> Result<(), Fail> {
        let Some(path) = self.path.clone().filter(|_| !self.prepared) else {
            return Ok(());
        };
        self.prepared = true;
        if op.on("create-dirs") {
            if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
                std::fs::create_dir_all(dir)
                    .map_err(|e| Fail::new(23, format!("cannot create {}: {e}", dir.display())))?;
            }
        }
        if op.on("no-clobber") && path.exists() {
            let free = (1..=100)
                .map(|n| PathBuf::from(format!("{}.{n}", path.display())))
                .find(|p| !p.exists())
                .ok_or_else(|| {
                    Fail::new(
                        23,
                        format!("Failed to open the file {}: File exists", path.display()),
                    )
                })?;
            self.path = Some(free);
        }
        self.mode = std::fs::metadata(&path).ok().map(|m| m.permissions());
        Ok(())
    }

    fn open(&mut self, op: &Op) -> Result<(), Fail> {
        self.prepare(op)?;
        let Some(path) = self.path.as_ref().filter(|_| self.file.is_none()) else {
            return Ok(());
        };
        let created = !path.exists();
        let file = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .append(self.append)
            .truncate(!self.append)
            .open(path)
            .map_err(|e| {
                Fail::new(
                    23,
                    format!("Failed to open the file {}: {e}", path.display()),
                )
            })?;
        crate::url::Sidecar::remove(path);
        if created {
            chmod(path, op);
        }
        self.file = Some(file);
        Ok(())
    }

    fn write(&mut self, part: &[u8], op: &Op, to_terminal: bool) -> Result<(), Fail> {
        if part.is_empty() {
            return Ok(());
        }
        self.written += part.len() as u64;
        if self.cap.is_some_and(|c| self.written > c) {
            return Err(Fail::new(63, "Exceeded the maximum allowed file size"));
        }
        if self.path.is_none() {
            if to_terminal && op.outs.is_empty() && part.contains(&0) {
                return Err(Fail::new(
                    23,
                    "Binary output can mess up your terminal. Use \"--output -\" to tell hydra to \
                     output it to your terminal anyway, or consider \"--output <FILE>\" to save to a file.",
                ));
            }
            let mut out = std::io::stdout().lock();
            return out
                .write_all(part)
                .and_then(|()| out.flush())
                .map_err(Self::failed);
        }
        self.open(op)?;
        match &mut self.file {
            Some(f) => f.write_all(part).map_err(Self::failed),
            None => Ok(()),
        }
    }

    fn close(&mut self, op: &Op) -> Result<(), Fail> {
        self.open(op)?;
        self.file = None;
        Ok(())
    }

    /// The engine wrote the file: give it the permissions this run owes it.
    fn adopt(&mut self, op: &Op) {
        let Some(path) = &self.path else { return };
        match self.mode.take() {
            Some(mode) => {
                let _ = std::fs::set_permissions(path, mode);
            }
            None => chmod(path, op),
        }
    }

    fn discard(&mut self) {
        self.file = None;
        if let Some(p) = self.path.as_ref().filter(|p| p.is_file()) {
            let _ = std::fs::remove_file(p);
            crate::url::Sidecar::remove(p);
        }
    }
}

#[cfg(unix)]
fn chmod(path: &Path, op: &Op) {
    use std::os::unix::fs::PermissionsExt;
    if let Some(mode) = op
        .get("create-file-mode")
        .and_then(|m| u32::from_str_radix(m, 8).ok())
    {
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode & 0o777));
    }
}

#[cfg(not(unix))]
fn chmod(_: &Path, _: &Op) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_lists_apply_left_to_right() {
        for (spec, scheme, want) in [
            (None, "http", true),
            (Some("=https"), "http", false),
            (Some("=https"), "https", true),
            (Some("-all,https"), "https", true),
            (Some("-http"), "https", true),
            (Some("-http"), "http", false),
        ] {
            assert_eq!(allowed(spec, scheme, true), want, "{spec:?} {scheme}");
        }
    }

    #[test]
    fn a_server_chosen_name_loses_its_directories() {
        assert_eq!(
            disposition_name("attachment; filename=\"a b.zip\"; x=1").unwrap(),
            "a b.zip"
        );
        assert_eq!(
            disposition_name("attachment; FileName=../../etc/x").unwrap(),
            "x"
        );
        assert_eq!(disposition_name("inline"), None);
        assert_eq!(disposition_name("attachment; filename=\"dir/\""), None);
    }

    #[test]
    fn ftp_failures_map_to_curls_codes() {
        assert_eq!(ftp_code("530 Login incorrect"), 67);
        assert_eq!(ftp_code("550 No such file"), 78);
        assert_eq!(ftp_code("could not resolve host"), 6);
        assert_eq!(ftp_code("refused"), 7);
    }
}
