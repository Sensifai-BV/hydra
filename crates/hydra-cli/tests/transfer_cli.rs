//! The `hydra` binary driven from its command line.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};

const BIG: usize = 3 * 1024 * 1024;

fn big() -> Vec<u8> {
    (0..BIG).map(|i| (i * 7 + i / 251) as u8).collect()
}

struct Request {
    method: String,
    path: String,
    head: String,
    fields: HashMap<String, String>,
    body: Vec<u8>,
}

fn read_request(s: &mut TcpStream) -> Option<Request> {
    let mut raw = Vec::new();
    let mut byte = [0];
    while !raw.ends_with(b"\r\n\r\n") {
        if s.read(&mut byte).ok()? == 0 {
            return None;
        }
        raw.push(byte[0]);
    }
    let head = String::from_utf8(raw).ok()?;
    let mut lines = head.lines();
    let mut first = lines.next()?.split(' ');
    let (method, path) = (first.next()?.to_string(), first.next()?.to_string());
    let fields: HashMap<String, String> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(n, v)| (n.to_ascii_lowercase(), v.trim().to_string()))
        .collect();
    if fields.contains_key("expect") {
        s.write_all(b"HTTP/1.1 100 Continue\r\n\r\n").ok()?;
    }
    let mut body = Vec::new();
    if fields.contains_key("transfer-encoding") {
        loop {
            let mut size = Vec::new();
            while !size.ends_with(b"\r\n") {
                s.read_exact(&mut byte).ok()?;
                size.push(byte[0]);
            }
            let n = usize::from_str_radix(std::str::from_utf8(&size).ok()?.trim(), 16).ok()?;
            let mut part = vec![0; n + 2];
            s.read_exact(&mut part).ok()?;
            body.extend(&part[..n]);
            if n == 0 {
                break;
            }
        }
    } else if let Some(n) = fields.get("content-length") {
        body = vec![0; n.parse().ok()?];
        s.read_exact(&mut body).ok()?;
    }
    Some(Request {
        method,
        path,
        head,
        fields,
        body,
    })
}

fn respond(s: &mut TcpStream, r: &Request, status: &str, extra: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\n{extra}\r\n",
        body.len()
    );
    let _ = s.write_all(head.as_bytes());
    if r.method != "HEAD" {
        let _ = s.write_all(body);
    }
}

/// What the origin saw, shared by its connections.
#[derive(Default)]
struct Seen {
    flaky: AtomicUsize,
    ranged: AtomicUsize,
    heads: Mutex<Vec<String>>,
    /// Whether the whole-file answer of `/single` is still being sent.
    whole_open: Mutex<bool>,
    whole_ended: Condvar,
    held_back: AtomicUsize,
}

fn metalink(mirror: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?><metalink xmlns=\"urn:ietf:params:xml:ns:metalink\">\
         <file name=\"listed.bin\"><size>{BIG}</size><url>{mirror}/big</url></file></metalink>"
    )
}

fn serve(mut s: TcpStream, seen: &Seen) {
    let (flaky, ranged) = (&seen.flaky, &seen.ranged);
    while let Some(r) = read_request(&mut s) {
        seen.heads.lock().unwrap().push(r.head.clone());
        let path = r.path.split('?').next().unwrap_or("");
        match path {
            "/echo" => {
                let mut out = r.head.clone().into_bytes();
                out.extend(&r.body);
                respond(&mut s, &r, "200 OK", "", &out);
            }
            "/small" => respond(
                &mut s,
                &r,
                "200 OK",
                "ETag: \"abc\"\r\nLast-Modified: Wed, 21 Oct 2015 07:28:00 GMT\r\n",
                b"hello\n",
            ),
            "/moved" => respond(&mut s, &r, "302 Found", "Location: /echo\r\n", b"moved\n"),
            "/loop" => respond(&mut s, &r, "302 Found", "Location: /loop\r\n", b""),
            "/cookie" => respond(
                &mut s,
                &r,
                "200 OK",
                "Set-Cookie: k=v; Path=/\r\n",
                b"set\n",
            ),
            "/named" => respond(
                &mut s,
                &r,
                "200 OK",
                "Content-Disposition: attachment; filename=\"../from server.txt\"\r\n",
                b"named\n",
            ),
            "/gz" => {
                let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
                z.write_all(b"squeezed\n").unwrap();
                let z = z.finish().unwrap();
                respond(&mut s, &r, "200 OK", "Content-Encoding: gzip\r\n", &z);
            }
            "/chunked" => {
                let _ = s.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4\r\none\n\r\n4\r\ntwo\n\r\n0\r\n\r\n");
            }
            "/cut" => {
                let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\npart");
                return;
            }
            "/hangup" => return,
            "/slow" => {
                std::thread::sleep(std::time::Duration::from_secs(3));
                respond(&mut s, &r, "200 OK", "", b"late\n");
            }
            "/digest" => {
                let sent = r.fields.get("authorization").cloned().unwrap_or_default();
                if sent.starts_with("Digest ") && sent.contains("username=\"u\"") {
                    respond(&mut s, &r, "200 OK", "", b"let in\n");
                } else {
                    respond(
                        &mut s,
                        &r,
                        "401 Unauthorized",
                        "WWW-Authenticate: Digest realm=\"r\", nonce=\"n\", qop=\"auth\"\r\n",
                        b"no\n",
                    );
                }
            }
            "/basic" => {
                let ok = r
                    .fields
                    .get("authorization")
                    .is_some_and(|a| a == "Basic dTpw");
                let (status, body) = if ok {
                    ("200 OK", "in\n")
                } else {
                    ("401 Unauthorized", "no\n")
                };
                respond(
                    &mut s,
                    &r,
                    status,
                    "WWW-Authenticate: Basic realm=\"r\"\r\n",
                    body.as_bytes(),
                );
            }
            "/flaky" => {
                let first = flaky.fetch_add(1, Ordering::SeqCst) == 0;
                let status = if first { "503 Busy" } else { "200 OK" };
                respond(
                    &mut s,
                    &r,
                    status,
                    "",
                    if first { b"busy\n" } else { b"fine\n" },
                );
            }
            "/list" => {
                let mirror = r.path.split_once('?').map_or("", |(_, m)| m);
                let kind = "Content-Type: application/metalink4+xml\r\n";
                respond(&mut s, &r, "200 OK", kind, metalink(mirror).as_bytes());
            }
            "/single" if r.method == "GET" && !r.fields.contains_key("range") => {
                *seen.whole_open.lock().unwrap() = true;
                let head = "Accept-Ranges: bytes\r\nETag: \"b\"\r\n";
                let body = [big(), vec![0; 64 * 1024 * 1024]].concat();
                respond(&mut s, &r, "200 OK", head, &body);
                *seen.whole_open.lock().unwrap() = false;
                seen.whole_ended.notify_all();
            }
            "/single" => {
                let size = BIG + 64 * 1024 * 1024;
                let span = r.fields.get("range").and_then(|v| {
                    let (a, b) = v.strip_prefix("bytes=")?.split_once('-')?;
                    Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?))
                });
                let Some((a, b)) = span else {
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {size}\r\nAccept-Ranges: bytes\r\nETag: \"b\"\r\n\r\n"
                    );
                    let _ = s.write_all(head.as_bytes());
                    continue;
                };
                let open = seen.whole_open.lock().unwrap();
                let limit = std::time::Duration::from_secs(3);
                let (_open, waited) = seen
                    .whole_ended
                    .wait_timeout_while(open, limit, |open| *open)
                    .unwrap();
                seen.held_back
                    .fetch_add(usize::from(waited.timed_out()), Ordering::SeqCst);
                let extra = format!(
                    "Accept-Ranges: bytes\r\nETag: \"b\"\r\nContent-Range: bytes {a}-{b}/{size}\r\n"
                );
                let body = [big(), vec![0; size - BIG]].concat();
                respond(&mut s, &r, "206 Partial", &extra, &body[a..=b]);
            }
            "/big" => {
                let all = big();
                let span = r.fields.get("range").and_then(|v| {
                    let (a, b) = v.strip_prefix("bytes=")?.split_once('-')?;
                    let a: usize = a.parse().ok()?;
                    Some((a, b.parse().map_or(BIG, |b: usize| (b + 1).min(BIG))))
                });
                match span {
                    Some((a, _)) if a >= BIG => {
                        let extra = format!("Content-Range: bytes */{BIG}\r\n");
                        respond(&mut s, &r, "416 No", &extra, b"");
                    }
                    Some((a, b)) => {
                        ranged.fetch_add(1, Ordering::SeqCst);
                        let extra = format!("Accept-Ranges: bytes\r\nETag: \"b\"\r\nContent-Range: bytes {a}-{}/{BIG}\r\n", b - 1);
                        respond(&mut s, &r, "206 Partial", &extra, &all[a..b]);
                    }
                    None => respond(
                        &mut s,
                        &r,
                        "200 OK",
                        "Accept-Ranges: bytes\r\nETag: \"b\"\r\n",
                        &all,
                    ),
                }
            }
            _ => respond(&mut s, &r, "404 Not Found", "", b"nope\n"),
        }
    }
}

struct Origin {
    base: String,
    seen: Arc<Seen>,
    dir: tempfile::TempDir,
}

impl Origin {
    fn new() -> Self {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let seen = Arc::new(Seen::default());
        let shared = seen.clone();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let seen = shared.clone();
                std::thread::spawn(move || serve(s, &seen));
            }
        });
        Origin {
            base,
            seen,
            // A random name ending in "U" would be read as the "U/" of `command`.
            dir: tempfile::Builder::new().suffix("-t").tempdir().unwrap(),
        }
    }

    fn command(&self, args: &str) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_hydra"));
        c.args(
            args.split_whitespace()
                .map(|a| a.replace("U/", &format!("{}/", self.base))),
        )
        .current_dir(self.dir.path())
        .env("HOME", self.dir.path())
        .env("USERPROFILE", self.dir.path());
        for v in [
            "http_proxy",
            "HTTP_PROXY",
            "https_proxy",
            "HTTPS_PROXY",
            "all_proxy",
            "ALL_PROXY",
            "HYDRA_HOME",
            "XDG_CONFIG_HOME",
        ] {
            c.env_remove(v);
        }
        c
    }

    fn run(&self, args: &str) -> Output {
        self.command(args).stdin(Stdio::null()).output().unwrap()
    }

    /// stdout of a run that must succeed.
    fn text(&self, args: &str) -> String {
        let o = self.run(args);
        assert!(o.status.success(), "{args}: {o:?}");
        String::from_utf8(o.stdout).unwrap()
    }

    fn code(&self, args: &str) -> i32 {
        self.run(args).status.code().unwrap()
    }

    fn file(&self, name: &str) -> Vec<u8> {
        std::fs::read(self.dir.path().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    fn put(&self, name: &str, body: &[u8]) {
        std::fs::write(self.dir.path().join(name), body).unwrap();
    }

    fn has(&self, name: &str) -> bool {
        Path::exists(&self.dir.path().join(name))
    }
}

#[test]
fn the_body_goes_to_stdout_and_everything_else_to_stderr() {
    let o = Origin::new();
    assert_eq!(o.text("U/small"), "hello\n");
    let r = o.run("-o f U/big");
    assert!(r.status.success() && r.stdout.is_empty(), "{:?}", r.stdout);
    let r = o.run("-sv U/small");
    let err = String::from_utf8(r.stderr).unwrap();
    assert_eq!(r.stdout, b"hello\n");
    assert!(
        err.contains("> GET /small HTTP/1.1\r\n") && err.contains("< HTTP/1.1 200 OK\r\n"),
        "{err}"
    );
}

#[test]
fn a_plain_get_sends_the_expected_request() {
    let o = Origin::new();
    let host = o.base.trim_start_matches("http://").to_string();
    assert_eq!(
        o.text("-s -A me U/echo"),
        format!("GET /echo HTTP/1.1\r\nHost: {host}\r\nUser-Agent: me\r\nAccept: */*\r\n\r\n")
    );
    let sent = o.text(
        "-s -H X-A:1 -H Accept: -H Host:other -e http://r/ -b a=b -r 0-4 --compressed U/echo",
    );
    for want in [
        "X-A:1\r\n",
        "Host:other\r\n",
        "Referer: http://r/\r\n",
        "Cookie: a=b\r\n",
        "Range: bytes=0-4\r\n",
        "Accept-Encoding: deflate, gzip\r\n",
    ] {
        assert!(sent.contains(want), "{want}: {sent}");
    }
    assert!(
        !sent.contains("Accept: ") && !sent.contains(&host),
        "{sent}"
    );
}

#[test]
fn bodies_are_sent_in_every_form() {
    let o = Origin::new();
    o.put("up.txt", b"file body");
    let sent = o.text("-s -d a=b -d c=d U/echo");
    assert!(
        sent.starts_with("POST ") && sent.ends_with("\r\n\r\na=b&c=d"),
        "{sent}"
    );
    let sent = o.text("-s --json {} U/echo");
    assert!(
        sent.contains("Content-Type: application/json") && sent.ends_with("{}"),
        "{sent}"
    );
    let sent = o.text("-s -G -d a=b U/echo");
    assert!(sent.starts_with("GET /echo?a=b "), "{sent}");
    let sent = o.text("-s -T up.txt U/echo");
    assert!(
        sent.starts_with("PUT ") && sent.ends_with("file body"),
        "{sent}"
    );
    let sent = o.text("-s -F f=@up.txt;type=text/x -F n=1 U/echo");
    assert!(
        sent.contains("filename=\"up.txt\"") && sent.contains("Content-Type: text/x"),
        "{sent}"
    );
    let mut piped = o
        .command("-s -T - U/echo")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    piped
        .stdin
        .take()
        .unwrap()
        .write_all(b"from a pipe")
        .unwrap();
    let sent = String::from_utf8(piped.wait_with_output().unwrap().stdout).unwrap();
    assert!(
        sent.contains("Transfer-Encoding: chunked") && sent.ends_with("from a pipe"),
        "{sent}"
    );
    o.put("large", &vec![b'x'; 2 << 20]);
    let sent = o.text("-s -T large U/echo");
    assert!(sent.contains("Expect: 100-continue") && sent.len() > 2 << 20);
}

#[test]
fn redirects_follow_only_when_asked_and_change_the_method() {
    let o = Origin::new();
    assert_eq!(o.text("-s U/moved"), "moved\n");
    assert!(o.text("-sL -d a=b U/moved").starts_with("GET /echo "));
    assert!(o
        .text("-sL -d a=b --post302 U/moved")
        .starts_with("POST /echo "));
    assert!(o
        .text("-sL -X PUT -d a=b U/moved")
        .starts_with("PUT /echo "));
    assert_eq!(o.code("-sL --max-redirs 3 U/loop"), 47);
    assert_eq!(
        o.text("-sL -o out -w %{http_code}/%{num_redirects}/%{url_effective} U/moved"),
        format!("200/1/{}/echo", o.base)
    );
}

#[test]
fn failures_have_their_own_exit_codes_and_wording() {
    let o = Origin::new();
    for (args, code, says) in [
        (
            "-sSf U/missing",
            22,
            "The requested URL returned error: 404",
        ),
        ("-sS --fail-with-body U/missing", 22, "404"),
        ("-sS U/cut", 18, "96 bytes remaining"),
        ("-sS U/hangup", 52, "Empty reply from server"),
        ("-sS -m 1 U/slow", 28, "timed out"),
        ("-sS http://127.0.0.1:1/", 7, "Failed to connect"),
        ("-sS --max-filesize 2 U/small", 63, "Maximum file size"),
        ("-sS gopher://h/", 1, "not supported"),
        ("-sS --proto =https U/small", 1, "disabled"),
        ("-sS -C 3 -o x U/small", 33, "Cannot resume"),
        ("-sS file:///no/such/file", 37, "Couldn't open file"),
        ("-sS --nonsense", 2, "is unknown"),
        ("-sS --ntlm U/small", 2, "doesn't support this"),
        ("-sS", 2, "no URL specified"),
        ("-sS --mirrors --next U/small", 2, ""),
    ] {
        let r = o.run(args);
        let err = String::from_utf8(r.stderr).unwrap();
        assert_eq!(r.status.code(), Some(code), "{args}: {err}");
        assert!(err.contains(says), "{args}: {err}");
    }
    assert_eq!(o.text("-s U/missing"), "nope\n");
    let r = o.run("-s -d x -I U/small");
    assert_eq!((r.status.code(), r.stderr.len()), (Some(2), 0));
}

#[test]
fn logins_answer_basic_and_digest_challenges() {
    let o = Origin::new();
    let with_login = o.base.replace("http://", "http://u:p@");
    assert_eq!(o.text("-s -u u:p U/basic"), "in\n");
    assert_eq!(o.text(&format!("-s {with_login}/basic")), "in\n");
    assert_eq!(o.text("-s --anyauth -u u:p U/basic"), "in\n");
    assert_eq!(o.text("-s --digest -u u:p U/digest"), "let in\n");
    assert_eq!(o.text("-s --digest -u u:p -d body U/digest"), "let in\n");
    o.put(".netrc", b"machine 127.0.0.1 login u password p\n");
    assert_eq!(o.text("-s -n U/basic"), "in\n");
    assert!(o
        .text("-s --oauth2-bearer tok U/echo")
        .contains("Authorization: Bearer tok"));
    let mut asked = o
        .command("-s -u u U/basic")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    asked.stdin.take().unwrap().write_all(b"p\n").unwrap();
    let r = asked.wait_with_output().unwrap();
    assert_eq!(r.stdout, b"in\n");
    assert!(String::from_utf8(r.stderr)
        .unwrap()
        .contains("Enter host password for user 'u':"));
}

#[test]
fn cookies_persist_through_a_jar_and_between_urls() {
    let o = Origin::new();
    assert!(o.text("-s -c jar U/cookie U/echo").contains("Cookie: k=v"));
    assert!(o.text("-s -b jar U/echo").contains("Cookie: k=v"));
    assert!(!o.text("-s -b jar -j U/echo").contains("Cookie:"));
}

#[test]
fn outputs_land_where_the_options_say() {
    let o = Origin::new();
    o.text("-s -O U/small -o second U/small");
    assert_eq!(
        (o.file("small"), o.file("second")),
        (b"hello\n".to_vec(), b"hello\n".to_vec())
    );
    o.text("-s -OJ U/named");
    assert_eq!(o.file("from server.txt"), b"named\n");
    assert_eq!(
        o.code("-s -OJ U/named"),
        23,
        "a server-chosen name never overwrites"
    );
    o.text("-s --create-dirs --output-dir a/b -O U/small");
    assert_eq!(o.file("a/b/small"), b"hello\n");
    o.text("-s --no-clobber -O U/small");
    assert!(o.has("small.1"));
    o.text("-s -o n_#1 U/{small,cookie}");
    assert!(o.has("n_small") && o.has("n_cookie"));
    o.text("-s -R -o dated U/small");
    let t = std::fs::metadata(o.dir.path().join("dated"))
        .unwrap()
        .modified()
        .unwrap();
    assert_eq!(
        t.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs(),
        1_445_412_480
    );
    o.text("-s --etag-save tag -D heads -o x U/small");
    assert_eq!(o.file("tag"), b"\"abc\"\n");
    assert!(o.file("heads").starts_with(b"HTTP/1.1 200 OK\r\n"));
    assert!(o
        .text("-s --etag-compare tag U/echo")
        .contains("If-None-Match: \"abc\""));
    assert_eq!(o.code("-s --remove-on-error -o half U/cut"), 18);
    assert!(!o.has("half"));
}

#[test]
fn encoded_and_chunked_bodies_are_decoded() {
    let o = Origin::new();
    assert_eq!(o.text("-s --compressed U/gz"), "squeezed\n");
    assert_eq!(o.text("-s U/chunked"), "one\ntwo\n");
    assert!(o.text("-s --raw U/chunked").contains("0\r\n\r\n"));
    let head = o.text("-sI U/small");
    assert!(head.starts_with("HTTP/1.1 200 OK\r\n") && !head.contains("hello"));
    assert!(o.text("-si U/small").ends_with("\r\n\r\nhello\n"));
}

#[test]
fn a_busy_server_is_retried_only_on_request() {
    let o = Origin::new();
    assert_eq!(
        o.text("-s --retry 2 --retry-delay 1 -w %{num_retries} U/flaky"),
        "busy\nfine\n1"
    );
}

#[test]
fn next_config_files_and_parallel_runs_combine_transfers() {
    let o = Origin::new();
    let both = o.text("-s -A one U/echo --next -s -d x U/echo");
    assert!(both.contains("User-Agent: one") && both.contains("POST /echo"));
    assert_eq!(both.matches("User-Agent: one").count(), 1);
    o.put(
        "cfg",
        format!("url = {}/echo\nuser-agent = conf\n", o.base).as_bytes(),
    );
    assert!(o.text("-s -K cfg").contains("User-Agent: conf"));
    assert_eq!(o.text("-sZ U/small U/small U/small"), "hello\n".repeat(3));
    o.put("list", format!("{0}/small\n{0}/small\n", o.base).as_bytes());
    assert_eq!(
        o.text("-s --rate 100/s --input-file list"),
        "hello\n".repeat(2)
    );
    assert_eq!(o.code("-s --fail-early -f U/missing U/small"), 22);
    assert_eq!(
        o.text("-s -f U/missing U/small -w %{http_code},"),
        "404,hello\n200,",
        "the last transfer decides the exit code"
    );
}

#[test]
fn a_large_file_arrives_over_several_connections_and_is_the_same_file() {
    let o = Origin::new();
    let run = o
        .command("-s -o big U/big")
        .env("SSL_CERT_FILE", "/no/such/file")
        .status();
    assert!(run.unwrap().success());
    assert!(o.file("big") == big());
    assert!(
        o.seen.ranged.load(Ordering::SeqCst) > 0,
        "the parallel engine was not used"
    );
    assert!(!o.has("big.hydra"));

    let before = o.seen.ranged.load(Ordering::SeqCst);
    o.text("-s --connections 1 -o one U/big");
    assert!(o.file("one") == big());
    assert_eq!(
        o.seen.ranged.load(Ordering::SeqCst),
        before,
        "one connection means one plain request"
    );
}

#[test]
fn the_first_response_does_not_hold_a_connection_during_the_download() {
    let o = Origin::new();
    o.text("-s --connections 2 -o single U/single");
    let got = o.file("single");
    assert!(got.len() == BIG + 64 * 1024 * 1024 && got[..BIG] == big());
    assert!(got[BIG..].iter().all(|&b| b == 0));
    assert_eq!(o.seen.held_back.load(Ordering::SeqCst), 0);
}

#[test]
fn mirrors_named_by_a_document_get_no_logins() {
    let (site, mirror) = (Origin::new(), Origin::new());
    let secrets = ["Authorization:", "Cookie:"];
    // Cookies ignore the port, so the mirror needs a host name of its own.
    let mirror_url = mirror.base.replace("127.0.0.1", "localhost");
    let doc = format!("U/list?{mirror_url}");
    std::fs::write(site.dir.path().join("local.meta4"), metalink(&mirror_url)).unwrap();
    for (line, asks_site) in [
        (format!("-s -u u:p -b sid=1 -o a --metalink {doc}"), true),
        (format!("-s --mirrors -u u:p -b sid=1 -o a {doc}"), true),
        (
            "-s -u u:p -b sid=1 -o a --metalink local.meta4".to_string(),
            false,
        ),
    ] {
        site.text(&line);
        assert!(site.file("a") == big(), "{line}");
        let asked = std::mem::take(&mut *site.seen.heads.lock().unwrap());
        assert_eq!(!asked.is_empty(), asks_site, "{line}");
        for head in &asked {
            assert!(secrets.iter().all(|s| head.contains(s)), "{line}: {head}");
        }
        let listed = std::mem::take(&mut *mirror.seen.heads.lock().unwrap());
        assert!(!listed.is_empty(), "{line}");
        for head in &listed {
            assert!(!secrets.iter().any(|s| head.contains(s)), "{line}: {head}");
        }
    }
}

#[test]
fn a_cookie_file_is_private_and_complete_on_both_paths() {
    let o = Origin::new();
    o.text("-s -c plain U/cookie");
    o.text("-s -c engine --print-checksum -o x U/cookie");
    for name in ["plain", "engine"] {
        let text = String::from_utf8(o.file(name)).unwrap();
        assert!(text.contains("\tk\tv"), "{name}: {text}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let meta = std::fs::metadata(o.dir.path().join(name)).unwrap();
            assert_eq!(meta.permissions().mode() & 0o777, 0o600, "{name}");
        }
    }
    assert_eq!(o.code("-s -c - --print-checksum -o x U/cookie"), 2);
}

#[test]
fn ftp_never_goes_around_a_proxy() {
    let b = Origin::new();
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let proxy = TcpListener::bind("127.0.0.1:0").unwrap();
    server.set_nonblocking(true).unwrap();
    proxy.set_nonblocking(true).unwrap();
    let (at, via) = (server.local_addr().unwrap(), proxy.local_addr().unwrap());
    b.put("mine", b"keep");

    for (args, scheme, code) in [
        ("-s", "http", 4),
        ("-s --print-checksum", "http", 1),
        ("-s", "socks5h", 7),
        ("-s --print-checksum", "socks5h", 1),
    ] {
        let mut child = b
            .command(&format!("{args} -x {scheme}://{via} -o mine ftp://{at}/f"))
            .stdin(Stdio::null())
            .spawn()
            .unwrap();
        let (mut direct, mut asked_proxy) = (false, false);
        let ended = loop {
            direct |= server.accept().is_ok();
            asked_proxy |= proxy.accept().is_ok();
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        assert!(!direct, "{scheme} {args}: the server saw a connection");
        assert_eq!(asked_proxy, scheme == "socks5h", "{scheme} {args}");
        assert_eq!(ended.code(), Some(code), "{scheme} {args}");
        assert_eq!(b.file("mine"), b"keep", "{scheme} {args}");
    }
}

#[test]
fn an_interrupted_file_is_continued_from_its_end() {
    let o = Origin::new();
    o.put("part", &big()[..1000]);
    o.text("-s -C - -o part U/big");
    assert!(o.file("part") == big());
    assert_eq!(
        o.code("-s -C - -o part U/big"),
        0,
        "a complete file is not an error"
    );
    assert!(o.file("part") == big());
}

#[test]
fn the_engines_own_options_work_beside_the_others() {
    let o = Origin::new();
    o.text("-s --mirrors -o m U/big U/big?again");
    assert!(o.file("m") == big());
    let bad = format!("-sS --checksum sha-256:{} -o c U/big", "0".repeat(64));
    let r = o.run(&bad);
    assert_eq!(r.status.code(), Some(1));
    assert!(String::from_utf8(r.stderr)
        .unwrap()
        .contains("checksum MISMATCH"));
    let report = o.text("-s --report -o r U/big");
    assert!(
        report.trim_start().starts_with('{') && report.contains("\"ok\": true"),
        "{report}"
    );
    assert_eq!(o.code("-s --mirrors -d x U/big"), 2);
    assert_eq!(o.text("--compat wget -qO- U/small"), "hello\n");
}

#[test]
fn information_options_print_and_stop() {
    let o = Origin::new();
    assert!(o.text("-V").contains("Protocols: file ftp http https"));
    assert!(o.text("--help").contains("--output") && o.text("-h all").contains("--connections"));
    assert!(o.text("--manual").contains("--write-out"));
    for shell in ["bash", "zsh", "fish"] {
        assert!(o
            .text(&format!("completions {shell}"))
            .contains("connect-timeout"));
    }
}

#[test]
fn traces_and_local_files_work_without_a_network() {
    let o = Origin::new();
    o.put("f", b"0123456789");
    let url = format!("file://{}/f", o.dir.path().display()).replace('\\', "/");
    assert_eq!(o.text(&format!("-s {url}")), "0123456789");
    assert_eq!(o.text(&format!("-s -r 2-4 {url}")), "234");
    assert_eq!(o.text(&format!("-s -r -3 {url}")), "789");
    assert!(o.text(&format!("-sI {url}")).contains("Content-Length: 10"));
    o.text("-s --trace-ascii t --trace-time -o x U/small");
    let t = String::from_utf8(o.file("t")).unwrap();
    assert!(
        t.contains("=> Send header") && t.contains("0000: hello."),
        "{t}"
    );
    o.text("-s --trace h -o x U/small");
    assert!(String::from_utf8(o.file("h"))
        .unwrap()
        .contains("68 65 6c 6c 6f 0a"));
}

#[test]
fn default_options_come_from_hydrarc_unless_q_is_first() {
    let o = Origin::new();
    o.put(".hydrarc", b"# defaults\nuser-agent = mine/1\n");
    assert!(o.text("-s U/echo").contains("User-Agent: mine/1"));
    assert!(!o.text("-q -s U/echo").contains("mine/1"));
}

#[test]
fn a_proxy_gets_absolute_requests_and_its_own_login() {
    let o = Origin::new();
    let host = o.base.trim_start_matches("http://").to_string();
    let r = o.run(&format!(
        "-sv -x {host} -U a:b -o x http://elsewhere.test/echo"
    ));
    let err = String::from_utf8(r.stderr).unwrap();
    assert!(
        err.contains("> GET http://elsewhere.test/echo HTTP/1.1"),
        "{err}"
    );
    assert!(err.contains("Proxy-Authorization: Basic YTpi"), "{err}");
    let port = host.rsplit(':').next().unwrap();
    assert!(o
        .text(&format!(
            "-s --resolve a.test:{port}:127.0.0.1 http://a.test:{port}/echo"
        ))
        .contains("Host: a.test"));
    assert!(o
        .text(&format!(
            "-s --connect-to a.test:80:{host} http://a.test/echo"
        ))
        .contains("Host: a.test\r\n"));
}

#[test]
fn the_man_page_names_every_option() {
    let page = include_str!("../../../docs/man/hydra.1").replace("\\-", "-");
    let help = Origin::new().text("--help all");
    let missing: Vec<&str> = help
        .lines()
        .filter_map(|l| l.get(5..)?.strip_prefix("--"))
        .filter_map(|l| l.split_whitespace().next())
        .filter(|name| !page.contains(&format!("\\fB--{name}\\fR")))
        .collect();
    assert!(missing.is_empty(), "not in docs/man/hydra.1: {missing:?}");
}

#[test]
fn the_man_pages_name_every_option_of_the_tools() {
    let main = include_str!("../../../docs/man/hydra.1");
    let completions = include_str!("../../../docs/man/hydra-completions.1");
    let parity = include_str!("../../../docs/man/hydra-parity.1");
    let tools: [(&str, &str); 10] = [
        (
            "interactive",
            include_str!("../../../docs/man/hydra-interactive.1"),
        ),
        (
            "checksum",
            include_str!("../../../docs/man/hydra-checksum.1"),
        ),
        ("parity make", parity),
        ("parity repair", parity),
        ("metalink", main),
        ("formats", include_str!("../../../docs/man/hydra-formats.1")),
        ("bench", include_str!("../../../docs/man/hydra-bench.1")),
        ("completions", completions),
        ("install-completions", completions),
        ("compat-link", main),
    ];
    let origin = Origin::new();
    let mut missing = Vec::new();
    for (tool, page) in tools {
        let page = page.replace("\\-", "-");
        let help = origin.text(&format!("{tool} --help"));
        for line in help.lines() {
            let line = line.trim_start();
            let Some(at) = line.find("--").filter(|_| line.starts_with('-')) else {
                continue;
            };
            let name = line[at..].split_whitespace().next().unwrap_or_default();
            if name != "--help" && !page.contains(name) {
                missing.push(format!("{tool} {name}"));
            }
        }
    }
    assert!(missing.is_empty(), "not in docs/man: {missing:?}");
}
