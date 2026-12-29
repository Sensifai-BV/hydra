//! wget command-line compatibility, and choosing between it and curl's.
//!
//! # Why wget needs a layer
//!
//! wget and curl assign *incompatible* meanings to the same short flags. Of 19
//! commonly-used short options, 15 conflict:
//!
//! | flag | wget | curl |
//! |---|---|---|
//! | `-O` | output document to FILE | remote-name (no argument) |
//! | `-o` | log file | output file |
//! | `-c` | continue | cookie-jar |
//! | `-q` | quiet | disable `.curlrc` |
//! | `-H` | span-hosts | custom header |
//! | `-U` | user-agent | proxy-user |
//! | `-t` | tries | telnet-option |
//! | `-T` | timeout | upload-file |
//! | `-r` | recursive | byte range |
//! | `-A` | accept list | user-agent |
//! | `-L` | relative-only | follow redirects |
//! | `-i` | input file | include headers |
//! | `-N` | timestamping | no-buffer |
//! | `-P` | directory-prefix | ftp-port |
//! | `-x` | force-directories | proxy |
//!
//! `-O out.bin` therefore cannot mean one thing. A single namespace claiming to
//! be "wget and curl compatible" would silently do the wrong thing for half its
//! users, which is worse than not claiming compatibility at all.
//!
//! # The solution: personalities
//!
//! The active dialect is chosen by, in order of precedence:
//!
//! 1. `--compat=wget|curl|native` on the command line;
//! 2. the name the binary was invoked as: symlink or copy `hydra` to `wget`
//!    (or `hydra-wget`) and it adopts that dialect;
//! 3. otherwise curl's own command line, which is hydra's native one and is
//!    implemented in [`crate::curl`].
//!
//! This module rewrites wget's `argv` into the engine's long options, so the
//! engine has one parser and one set of semantics.
//!
//! # Unsupported flags are errors, not no-ops
//!
//! A silently-ignored `--limit-rate` can saturate a metered link; a
//! silently-ignored `--post-data` sends a request the user did not ask for. Every
//! recognised flag is either honoured, translated, or **rejected with a message
//! naming the reason**. Only flags that are genuinely inert for a downloader
//! (`--no-dns-cache`, `--tcp-nodelay`) are accepted and dropped, and they are
//! listed explicitly rather than matched by a catch-all.

use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Personality {
    #[default]
    Native,
    Wget,
    Curl,
}

impl Personality {
    pub fn name(self) -> &'static str {
        match self {
            Personality::Native => "native",
            Personality::Wget => "wget",
            Personality::Curl => "curl",
        }
    }
}

/// Decide the dialect from the invoked name and the arguments.
///
/// A `--compat` value that names no dialect is an error: silently falling back
/// to native would parse `-O` with the wrong meaning and look like it worked.
pub fn detect(argv0: &str, args: &[String]) -> Result<Personality, String> {
    // An explicit --compat wins over everything.
    for (i, a) in args.iter().enumerate() {
        if let Some(v) = a.strip_prefix("--compat=") {
            return parse_name(v);
        }
        if a == "--compat" {
            if let Some(v) = args.get(i + 1) {
                return parse_name(v);
            }
        }
    }
    Ok(detect_from_name(argv0))
}

fn detect_from_name(argv0: &str) -> Personality {
    let stem = std::path::Path::new(argv0)
        .file_stem()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    // Accept `wget`, `hydra-wget`, `wget.exe`, and the same for curl.
    if stem == "wget" || stem.ends_with("-wget") || stem.ends_with("_wget") {
        Personality::Wget
    } else if stem == "curl" || stem.ends_with("-curl") || stem.ends_with("_curl") {
        Personality::Curl
    } else {
        Personality::Native
    }
}

fn parse_name(v: &str) -> Result<Personality, String> {
    match v.to_ascii_lowercase().as_str() {
        "wget" => Ok(Personality::Wget),
        "curl" => Ok(Personality::Curl),
        "native" | "hydra" => Ok(Personality::Native),
        other => Err(format!(
            "--compat {other:?}: not a dialect (want native, wget or curl)"
        )),
    }
}

/// A translation outcome for one input token.
enum Map {
    /// Emit these canonical tokens.
    Emit(Vec<String>),
    /// Accepted for compatibility but has no effect here; explain at -v.
    Inert(&'static str),
    /// Refuse, with a reason the user can act on.
    Reject(String),
}

/// Flags that take a value in wget's dialect (short forms).
const WGET_SHORT_WITH_VALUE: &[char] = &[
    'O', 'o', 'a', 'e', 't', 'T', 'w', 'Q', 'P', 'l', 'A', 'R', 'D', 'I', 'X', 'B', 'U', 'i',
];
/// Rewrite wget's `args` into the engine's long options.
///
/// Returns the canonical argv (excluding argv0) plus notes to print at `-v`.
pub fn canonicalize(args: &[String]) -> Result<(Vec<String>, Vec<String>), String> {
    let mut out: Vec<String> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    let mut it = args.iter().peekable();
    let mut seen_dashdash = false;
    // Canonical boolean flags already emitted, so a repeat can be dropped. See
    // [`push_canonical`].
    let mut emitted_bools: HashSet<String> = HashSet::new();

    while let Some(raw) = it.next() {
        if seen_dashdash {
            out.push(raw.clone());
            continue;
        }
        if raw == "--" {
            seen_dashdash = true;
            out.push(raw.clone());
            continue;
        }
        // --compat itself is consumed here; it has already been read by detect().
        if raw == "--compat" {
            let _ = it.next();
            continue;
        }
        if raw.starts_with("--compat=") {
            continue;
        }

        // Long option, possibly --name=value.
        if let Some(body) = raw.strip_prefix("--") {
            let (name, inline) = match body.split_once('=') {
                Some((n, v)) => (n, Some(v.to_string())),
                None => (body, None),
            };
            let mut take_value = |need: bool| -> Option<String> {
                if !need {
                    return None;
                }
                match inline.clone() {
                    Some(v) => Some(v),
                    None => it.next().cloned(),
                }
            };
            match map_long(name, &mut take_value) {
                Map::Emit(v) => push_canonical(&mut out, &mut emitted_bools, v),
                Map::Inert(why) => notes.push(format!("--{name}: accepted, no effect ({why})")),
                Map::Reject(msg) => return Err(msg),
            }
            continue;
        }

        // wget has multi-character "short" options that are NOT clusters: -nv,
        // -nc, -nd, -nH, -np. Treating them as clusters would read -nc as
        // "-n -c" and silently enable resume, so they are matched first.
        {
            match raw.as_str() {
                "-nv" => {
                    out.push("--no-verbose".into());
                    continue;
                }
                "-nc" => {
                    out.push("--no-clobber".into());
                    continue;
                }
                "-nd" | "-nH" => {
                    notes.push(format!(
                        "{raw}: accepted, no effect (no directory tree is created)"
                    ));
                    continue;
                }
                "-np" => {
                    return Err("-np: hydra downloads named objects and does not crawl".to_string())
                }
                _ => {}
            }
        }

        // Short option cluster, e.g. -qO- or -x4.
        if raw.len() > 1 && raw.starts_with('-') {
            let chars: Vec<char> = raw.chars().skip(1).collect();
            let mut idx = 0usize;
            while idx < chars.len() {
                let ch = chars[idx];
                let with_value = WGET_SHORT_WITH_VALUE.contains(&ch);
                // A value may be glued to the flag (-x4) or be the next argv item.
                let glued: Option<String> = if with_value && idx + 1 < chars.len() {
                    Some(chars[idx + 1..].iter().collect())
                } else {
                    None
                };
                let mut fetched = false;
                let mut take_value = |need: bool| -> Option<String> {
                    if !need {
                        return None;
                    }
                    fetched = true;
                    match glued.clone() {
                        Some(g) => Some(g),
                        None => it.next().cloned(),
                    }
                };
                match map_short(ch, &mut take_value) {
                    Map::Emit(v) => push_canonical(&mut out, &mut emitted_bools, v),
                    Map::Inert(why) => notes.push(format!("-{ch}: accepted, no effect ({why})")),
                    Map::Reject(msg) => return Err(msg),
                }
                if fetched && glued.is_some() {
                    break; // the rest of the cluster was the value
                }
                idx += 1;
            }
            continue;
        }

        out.push(raw.clone());
    }
    Ok((out, notes))
}

/// Append canonical tokens, dropping a boolean flag already emitted.
///
/// wget and curl both accept a repeated flag — `curl -s -s`, `wget -q -q` — and
/// so does anything that wraps them by prepending its own flags to a command the
/// user already wrote. clap rejects a repeated `SetTrue` argument outright
/// ("the argument '--quiet' cannot be used multiple times", exit 2), so without
/// this a faithful dialect would fail on input the real tool runs. Under a
/// dialect the source tool's behaviour wins, which here means the second `-s` is
/// redundant rather than an error.
///
/// Only a lone `--flag` is deduplicated. A flag with a value is left alone
/// because repeating it is meaningful (`--header` accumulates) or because the
/// parser's own last-wins rule should decide, and `--verbose` is exempt because
/// it counts occurrences: `-vv` is a level, not a repeat.
fn push_canonical(out: &mut Vec<String>, seen: &mut HashSet<String>, tokens: Vec<String>) {
    if tokens.len() == 1 {
        let tok = &tokens[0];
        if tok.starts_with("--") && tok != "--verbose" && !seen.insert(tok.clone()) {
            return;
        }
    }
    out.extend(tokens);
}

/// `--canonical <value>`: emit the canonical long flag and the value taken
/// from the dialect argv. Shared by [`map_long`] and [`map_short`]; the `val!`
/// it expands is each function's own, so the error message keeps the spelling
/// (`--flag` vs `-f`) the user actually typed.
macro_rules! kv {
    ($canon:expr, $f:expr) => {
        Map::Emit(vec![format!("--{}", $canon), val!($f)])
    };
}
/// `--canonical` with no value.
macro_rules! bare {
    ($canon:expr) => {
        Map::Emit(vec![format!("--{}", $canon)])
    };
}

/// wget's `-t 0` means retry forever; the engine takes a count of at least one.
fn tries_value(v: String) -> String {
    match v.trim() {
        "0" | "inf" => u32::MAX.to_string(),
        _ => v,
    }
}

/// Long options, with the engine's own spellings accepted beside wget's.
fn map_long(name: &str, take: &mut dyn FnMut(bool) -> Option<String>) -> Map {
    let need = |t: &mut dyn FnMut(bool) -> Option<String>, flag: &str| -> Result<String, Map> {
        t(true).ok_or_else(|| Map::Reject(format!("--{flag} requires a value")))
    };
    macro_rules! val {
        ($f:expr) => {
            match need(take, $f) {
                Ok(v) => v,
                Err(m) => return m,
            }
        };
    }

    match name {
        // ---- agreed between both tools -------------------------------------
        "limit-rate" => kv!("limit-rate", "limit-rate"),
        "header" => kv!("header", "header"),
        "user-agent" => kv!("user-agent", "user-agent"),
        "output" => {
            let v = val!("output");
            if v == "-" {
                bare!("stdout")
            } else {
                Map::Emit(vec!["--output".into(), v])
            }
        }
        "continue" => bare!("continue"),
        "quiet" => bare!("quiet"),
        "verbose" => bare!("verbose"),
        "version" => bare!("version"),
        "help" => bare!("help"),
        "referer" | "referrer" => Map::Emit(vec![
            "--header".into(),
            format!("Referer: {}", val!("referer")),
        ]),
        "no-clobber" => bare!("no-clobber"),
        "no-verbose" => bare!("no-verbose"),
        "create-dirs" => bare!("create-dirs"),
        "output-dir" | "directory-prefix" => kv!("output-dir", name),
        "max-redirect" | "max-redirs" => kv!("max-redirs", name),
        "max-filesize" => kv!("max-filesize", "max-filesize"),
        "insecure" | "no-check-certificate" => bare!("insecure"),
        "location" => bare!("location"),
        "remote-name" => bare!("remote-name"),
        "remote-time" | "use-server-timestamps" => bare!("remote-time"),
        "checksum" => kv!("checksum", "checksum"),
        "json" => bare!("json"),
        "silent" => bare!("quiet"),
        "no-progress-meter" | "no-progress" => bare!("no-progress"),
        "show-progress" => bare!("show-progress"),
        "spider" | "head" => bare!("spider"),
        "range" => kv!("range", "range"),
        "continue-at" => {
            let v = val!("continue-at");
            if v == "-" {
                bare!("continue")
            } else {
                Map::Emit(vec!["--continue".into(), "--start-pos".into(), v])
            }
        }
        "start-pos" => kv!("start-pos", "start-pos"),
        "proxy" => kv!("proxy", "proxy"),
        // curl's `--noproxy HOSTS` takes a list; only "*" maps onto a flag that
        // disables proxying altogether.
        "noproxy" => {
            let v = val!("noproxy");
            if v.trim() == "*" {
                bare!("no-proxy")
            } else {
                Map::Reject(format!(
                    "--noproxy {v:?}: a per-host exemption list is read from the no_proxy \
                     environment variable; --noproxy '*' disables the proxy for every host"
                ))
            }
        }
        "no-proxy" => bare!("no-proxy"),
        "ipv4" | "inet4-only" => bare!("ipv4"),
        "ipv6" | "inet6-only" => bare!("ipv6"),
        "compat" => Map::Emit(vec![]),
        "tries" | "retry" => Map::Emit(vec!["--tries".into(), tries_value(val!(name))]),
        "retry-delay" | "waitretry" => {
            let _ = take(true);
            Map::Reject(format!(
                "--{name}: the pause between retries is fixed in this client and cannot be set"
            ))
        }
        "wait" => kv!("wait", "wait"),
        "timeout" | "max-time" => kv!("timeout", name),
        "connect-timeout" => kv!("connect-timeout", "connect-timeout"),
        "read-timeout" => kv!("timeout", "read-timeout"),
        "input-file" => kv!("input-file", "input-file"),
        "etag-compare" => kv!("etag-compare", "etag-compare"),
        "etag-save" => kv!("etag-save", "etag-save"),
        "fail" | "fail-with-body" | "fail-early" => bare!("fail"),
        "show-error" => bare!("show-error"),
        "parallel" => bare!("parallel"),
        "parallel-max" => kv!("parallel-max", "parallel-max"),
        "split" | "max-connection-per-server" => kv!("max-connection-per-server", name),

        // ---- accepted, genuinely inert for this client ----------------------
        "no-dns-cache" | "dns-timeout" | "tcp-nodelay" | "tcp-fastopen" | "no-keepalive"
        | "keepalive-time" | "no-http-keep-alive" | "no-buffer" | "no-sessionid" | "no-alpn"
        | "no-npn" | "styled-output" | "no-iri" | "trust-server-names" | "no-hsts" | "no-netrc"
        | "netrc-optional" | "path-as-is" | "globoff" | "disable" => {
            // Consume a value for the ones that carry one.
            if matches!(name, "dns-timeout" | "keepalive-time") {
                let _ = take(true);
            }
            Map::Inert("this client does not expose the corresponding behaviour")
        }
        "progress" | "report-speed" => {
            let _ = take(true);
            Map::Inert("progress style is fixed; use --no-progress to disable")
        }

        // ---- refused, with the reason --------------------------------------
        "recursive"
        | "mirror"
        | "page-requisites"
        | "convert-links"
        | "level"
        | "accept"
        | "reject"
        | "accept-regex"
        | "reject-regex"
        | "domains"
        | "exclude-domains"
        | "include-directories"
        | "exclude-directories"
        | "no-parent"
        | "span-hosts"
        | "follow-tags"
        | "ignore-tags"
        | "force-html"
        | "base" => Map::Reject(format!(
            "--{name}: hydra downloads named objects and does not crawl. \
             Use wget -r for recursive mirroring, then hydra for the large files."
        )),
        "request" | "method" => match val!(name).to_ascii_uppercase().as_str() {
            "GET" => Map::Emit(vec![]),
            "HEAD" => bare!("spider"),
            other => Map::Reject(format!(
                "--{name} {other}: hydra is a downloader; it only issues GET and HEAD."
            )),
        },
        "post-data" | "post-file" | "body-data" | "body-file" | "data" | "data-ascii"
        | "data-binary" | "data-raw" | "data-urlencode" | "form" | "form-string"
        | "upload-file" | "get" => Map::Reject(format!(
            "--{name}: hydra is a downloader; it only issues GET and HEAD. \
             Use curl for request bodies and other methods."
        )),
        // Cookies: the six flags are native, and both dialects spell them the
        // same way. curl's `--cookie-jar` is write-only where hydra's also
        // reads; that is a widening, so a script written against curl still
        // gets the file it asked for.
        "cookie" => kv!("cookie", "cookie"),
        "cookie-jar" => kv!("cookie-jar", "cookie-jar"),
        "load-cookies" => kv!("load-cookies", "load-cookies"),
        "save-cookies" => kv!("save-cookies", "save-cookies"),
        "keep-session-cookies" => bare!("keep-session-cookies"),
        "junk-session-cookies" => bare!("junk-session-cookies"),
        // HTTP Basic is the one scheme both tools share a spelling for.
        "user" | "http-user" => kv!("user", name),
        "password" | "http-password" => kv!("password", name),
        "basic" => Map::Emit(vec![]),
        "ftp-user" | "ftp-password" | "proxy-user" | "proxy-password" | "ask-password"
        | "netrc" | "digest" | "ntlm" | "negotiate" | "anyauth" | "oauth2-bearer" | "aws-sigv4" => {
            let _ = take(!matches!(
                name,
                "ask-password" | "netrc" | "digest" | "ntlm" | "negotiate" | "anyauth"
            ));
            Map::Reject(format!(
                "--{name}: only HTTP Basic is implemented (--user, --password, or \
                 user:pass@ in the URL); use --header 'Authorization: ...' for anything else, \
                 and --proxy http://user:pass@host:port for a proxy login"
            ))
        }
        "compressed" | "compression" | "tr-encoding" => Map::Reject(format!(
            "--{name}: content encoding is refused deliberately. A compressed body \
             cannot be assembled from byte ranges fetched in parallel, because the \
             ranges are of the COMPRESSED stream and the client cannot know where \
             they fall in the decoded object."
        )),
        "warc-file" | "warc-header" | "warc-max-size" | "warc-cdx" | "warc-dedup" => {
            let _ = take(true);
            Map::Reject(format!("--{name}: WARC archiving is not implemented."))
        }
        other => Map::Reject(format!(
            "--{other}: not recognised in wget mode (try --help)"
        )),
    }
}

/// wget's short options.
fn map_short(ch: char, take: &mut dyn FnMut(bool) -> Option<String>) -> Map {
    macro_rules! val {
        ($f:expr) => {
            match take(true) {
                Some(v) => v,
                None => return Map::Reject(format!("-{} requires a value", $f)),
            }
        };
    }

    // Flags both tools agree on.
    match ch {
        'v' => return bare!("verbose"),
        'V' => return bare!("version"),
        'h' => return bare!("help"),
        '4' => return bare!("ipv4"),
        '6' => return bare!("ipv6"),
        _ => {}
    }

    match ch {
        'O' => {
            let v = val!('O');
            // wget -O- means stdout.
            if v == "-" {
                bare!("stdout")
            } else {
                Map::Emit(vec!["--output".into(), v])
            }
        }
        'o' => kv!("logfile", 'o'),
        'a' => kv!("logfile-append", 'a'),
        'c' => bare!("continue"),
        'q' => bare!("quiet"),
        't' => Map::Emit(vec!["--tries".into(), tries_value(val!('t'))]),
        'T' => kv!("timeout", 'T'),
        'w' => kv!("wait", 'w'),
        'U' => kv!("user-agent", 'U'),
        'P' => kv!("output-dir", 'P'),
        'N' => bare!("remote-time"),
        'S' => bare!("server-response"),
        'd' => Map::Emit(vec!["--verbose".into(), "--verbose".into()]),
        'e' => {
            let _ = val!('e');
            Map::Inert("wgetrc commands are not interpreted")
        }
        'Q' => {
            let _ = val!('Q');
            Map::Reject("-Q (quota) is not implemented".into())
        }
        'b' => {
            Map::Reject("-b (background) is not implemented; use your shell's job control".into())
        }
        'i' => kv!("input-file", 'i'),
        'r' | 'm' | 'p' | 'k' | 'K' | 'l' | 'A' | 'R' | 'D' | 'I' | 'X' | 'H' | 'L' | 'F' | 'B'
        | 'E' => Map::Reject(format!(
            "-{ch}: hydra downloads named objects and does not crawl or rewrite HTML"
        )),
        'x' => Map::Inert("directory forcing is not applicable"),
        other => Map::Reject(format!("-{other}: not a wget option hydra recognises")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser as _;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    fn canon(args: &[&str]) -> Vec<String> {
        canonicalize(&s(args)).unwrap().0
    }

    #[test]
    fn the_dialect_comes_from_the_name_unless_compat_says_otherwise() {
        for (name, want) in [
            ("/usr/local/bin/hydra", Personality::Native),
            ("/usr/bin/wget", Personality::Wget),
            ("hydra-wget", Personality::Wget),
            ("wget.exe", Personality::Wget),
            ("/opt/bin/curl", Personality::Curl),
            ("hydra-curl.exe", Personality::Curl),
        ] {
            assert_eq!(detect(name, &[]), Ok(want), "{name}");
        }
        assert_eq!(
            detect("wget", &s(&["--compat=curl"])),
            Ok(Personality::Curl)
        );
        assert_eq!(
            detect("hydra", &s(&["--compat", "wget"])),
            Ok(Personality::Wget)
        );
        assert!(detect("hydra", &s(&["--compat=aria"])).is_err());
    }

    #[test]
    fn a_repeated_boolean_is_one_flag_but_counted_and_valued_ones_repeat() {
        assert_eq!(canon(&["-q", "-q", "u"]), ["--quiet", "u"]);
        assert_eq!(canon(&["-v", "-v", "u"]), ["--verbose", "--verbose", "u"]);
        assert_eq!(
            canon(&["--header", "a: 1", "--header=b: 2"]),
            ["--header", "a: 1", "--header", "b: 2"]
        );
    }

    #[test]
    fn output_spellings_keep_wgets_meaning() {
        assert_eq!(canon(&["-O", "out.bin", "u"]), ["--output", "out.bin", "u"]);
        assert_eq!(canon(&["-qO-", "u"]), ["--quiet", "--stdout", "u"]);
        assert_eq!(canon(&["-o", "log", "u"]), ["--logfile", "log", "u"]);
        assert_eq!(canon(&["-nc", "u"]), ["--no-clobber", "u"]);
        assert_eq!(canon(&["-c", "u"]), ["--continue", "u"]);
    }

    #[test]
    fn everyday_commands_reach_a_parser_that_accepts_them() {
        let line = [
            "-q",
            "-t",
            "0",
            "-T5",
            "-U",
            "me",
            "-P",
            "dir",
            "-i",
            "list",
            "--referer=http://r/",
            "--no-check-certificate",
            "--user",
            "bob",
            "--password",
            "pw",
            "--limit-rate=1m",
        ];
        let args = std::iter::once("hydra".to_string()).chain(canon(&line));
        let c = crate::cli::Cli::try_parse_from(args).unwrap();
        assert_eq!(c.tries, u32::MAX);
        assert_eq!(c.headers, ["Referer: http://r/"]);
        assert!(c.quiet && c.insecure);
    }

    #[test]
    fn what_it_does_not_do_is_refused_with_a_reason() {
        for (args, why) in [
            (&["-r", "u"][..], "crawl"),
            (&["-np", "u"], "crawl"),
            (&["--post-data", "a=b", "u"], "GET"),
            (&["--method=PUT", "u"], "GET"),
            (&["--compression=gzip", "u"], "encoding"),
            (&["--warc-file=x", "u"], "WARC"),
            (&["--frobnicate", "u"], "not recognised"),
            (&["-O"], "requires a value"),
        ] {
            let e = canonicalize(&s(args)).unwrap_err();
            assert!(e.contains(why), "{args:?}: {e}");
        }
    }

    #[test]
    fn inert_flags_take_their_value_and_leave_a_note() {
        let (out, notes) = canonicalize(&s(&["--dns-timeout", "5", "-nd", "u"])).unwrap();
        assert_eq!(out, ["u"]);
        assert_eq!(notes.len(), 2);
    }

    #[test]
    fn nothing_after_a_double_dash_is_an_option() {
        assert_eq!(canon(&["--compat", "wget", "--", "-O"]), ["--", "-O"]);
    }
}
