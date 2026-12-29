//! URLs as typed on a command line, and the `{a,b}` / `[1-9]` patterns it expands.

use hya_net::url::percent_decode;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loc {
    pub scheme: String,
    /// Still percent-encoded, as written.
    pub user: Option<String>,
    pub pass: Option<String>,
    /// Without the brackets of an IPv6 literal.
    pub host: String,
    pub port: u16,
    /// Path and query, always starting with `/`.
    pub path: String,
    pub fragment: Option<String>,
}

pub fn default_port(scheme: &str) -> u16 {
    match scheme {
        "https" => 443,
        "ftp" => 21,
        "http" => 80,
        _ => 0,
    }
}

impl Loc {
    /// Parse `raw`; a missing scheme is `fallback`, or guessed from the host.
    pub fn parse(raw: &str, fallback: Option<&str>) -> Result<Loc, String> {
        if raw.chars().any(|c| c.is_control() || c == ' ') {
            return Err("URL rejected: Malformed input to a URL function".into());
        }
        let (scheme, rest) = match raw.split_once("://") {
            Some((s, r))
                if !s.is_empty()
                    && s.chars()
                        .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)) =>
            {
                (s.to_ascii_lowercase(), r)
            }
            _ => {
                let guess = if raw.to_ascii_lowercase().starts_with("ftp.") {
                    "ftp"
                } else {
                    "http"
                };
                (fallback.unwrap_or(guess).to_ascii_lowercase(), raw)
            }
        };
        let (rest, fragment) = match rest.split_once('#') {
            Some((r, f)) => (r, Some(f.to_string())),
            None => (rest, None),
        };
        let cut = rest.find(['/', '?']).unwrap_or(rest.len());
        let (authority, tail) = rest.split_at(cut);
        let path = if tail.starts_with('/') {
            tail.to_string()
        } else {
            format!("/{tail}")
        };
        if scheme == "file" {
            return Ok(Loc {
                scheme,
                user: None,
                pass: None,
                host: authority.into(),
                port: 0,
                path,
                fragment,
            });
        }
        let (login, hostport) = match authority.rsplit_once('@') {
            Some((l, h)) => (Some(l), h),
            None => (None, authority),
        };
        let (user, pass) =
            match login.map(|l| l.split_once(':').map_or((l, None), |(u, p)| (u, Some(p)))) {
                Some((u, p)) => (Some(u.to_string()), p.map(str::to_string)),
                None => (None, None),
            };
        let (host, port) = split_host_port(hostport)?;
        if host.is_empty() {
            return Err("URL rejected: No host part in the URL".into());
        }
        Ok(Loc {
            port: port.unwrap_or_else(|| default_port(&scheme)),
            scheme,
            user,
            pass,
            host,
            path,
            fragment,
        })
    }

    pub fn tls(&self) -> bool {
        self.scheme == "https"
    }

    pub fn host_text(&self) -> String {
        if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        }
    }

    /// `host[:port]`, the port left out when it is the scheme's own.
    pub fn authority(&self) -> String {
        if self.port == default_port(&self.scheme) {
            self.host_text()
        } else {
            format!("{}:{}", self.host_text(), self.port)
        }
    }

    pub fn same_origin(&self, other: &Loc) -> bool {
        self.scheme == other.scheme
            && self.port == other.port
            && self.host.eq_ignore_ascii_case(&other.host)
    }

    /// The URL without its login and fragment.
    pub fn text(&self) -> String {
        format!("{}://{}{}", self.scheme, self.authority(), self.path)
    }

    pub fn login(&self) -> Option<(String, String)> {
        let user = self.user.as_deref()?;
        let pass = self.pass.as_deref().unwrap_or("");
        Some((percent_decode(user), percent_decode(pass)))
    }

    pub fn path_only(&self) -> &str {
        self.path.split('?').next().unwrap_or("/")
    }

    pub fn query(&self) -> Option<&str> {
        self.path.split_once('?').map(|(_, q)| q)
    }

    /// The last path segment as written, which is what `-O` names a file.
    pub fn file_name(&self) -> Option<&str> {
        self.path_only()
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
    }

    pub fn squash_dots(&mut self) {
        let (path, query) = match self.path.split_once('?') {
            Some((p, q)) => (p, Some(q)),
            None => (self.path.as_str(), None),
        };
        let mut out: Vec<&str> = Vec::new();
        let segments: Vec<&str> = path[1..].split('/').collect();
        for (i, seg) in segments.iter().enumerate() {
            let last = i + 1 == segments.len();
            match seg.to_ascii_lowercase().replace("%2e", ".").as_str() {
                "." => {
                    if last {
                        out.push("")
                    }
                }
                ".." => {
                    out.pop();
                    if last {
                        out.push("")
                    }
                }
                _ => out.push(seg),
            }
        }
        let mut joined = format!("/{}", out.join("/"));
        if let Some(q) = query {
            joined.push('?');
            joined.push_str(q);
        }
        self.path = joined;
    }

    /// Where a `Location` of `to` leads from here.
    pub fn join(&self, to: &str) -> Result<Loc, String> {
        let to = to.trim().replace(' ', "%20");
        let absolute = to
            .split_once("://")
            .is_some_and(|(s, _)| !s.contains(['/', '?', '#']));
        if absolute {
            return Loc::parse(&to, None);
        }
        let base = format!("{}://{}", self.scheme, self.authority());
        let next = if to.starts_with("//") {
            format!("{}:{to}", self.scheme)
        } else if to.starts_with('/') {
            format!("{base}{to}")
        } else if to.starts_with('?') {
            format!("{base}{}{to}", self.path_only())
        } else if to.is_empty() || to.starts_with('#') {
            format!("{base}{}{to}", self.path)
        } else {
            let dir = &self.path_only()[..=self.path_only().rfind('/').unwrap_or(0)];
            format!("{base}{dir}{to}")
        };
        let mut next = Loc::parse(&next, None)?;
        next.squash_dots();
        Ok(next)
    }
}

/// `host`, `host:port`, `[v6]` or `[v6]:port`.
pub fn split_host_port(s: &str) -> Result<(String, Option<u16>), String> {
    let port = |p: &str| -> Result<Option<u16>, String> {
        if p.is_empty() {
            return Ok(None);
        }
        p.parse().map(Some).map_err(|_| {
            "URL rejected: Port number was not a decimal number between 0 and 65535".into()
        })
    };
    if let Some(rest) = s.strip_prefix('[') {
        let (host, after) = rest
            .split_once(']')
            .ok_or("URL rejected: Bad IPv6 address")?;
        return match after.strip_prefix(':') {
            Some(p) => Ok((host.into(), port(p)?)),
            None if after.is_empty() => Ok((host.into(), None)),
            None => Err("URL rejected: Bad IPv6 address".into()),
        };
    }
    match s.split_once(':') {
        Some((h, p)) => Ok((h.into(), port(p)?)),
        None => Ok((s.into(), None)),
    }
}

/// One expansion of a globbed URL and what each pattern stood for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expanded {
    pub url: String,
    pub parts: Vec<String>,
}

impl Expanded {
    /// `#1` in an output name is what the first pattern stood for.
    pub fn fill(&self, name: &str) -> String {
        let mut out = String::new();
        let mut rest = name;
        while let Some(at) = rest.find('#') {
            out.push_str(&rest[..at]);
            let digits: String = rest[at + 1..]
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            let part = digits
                .parse::<usize>()
                .ok()
                .and_then(|n| self.parts.get(n.checked_sub(1)?));
            match part {
                Some(p) => out.push_str(p),
                None => out.push_str(&rest[at..=at + digits.len()]),
            }
            rest = &rest[at + 1 + digits.len()..];
        }
        out.push_str(rest);
        out
    }
}

const MAX_URLS: usize = 1_000_000;

pub fn glob(raw: &str) -> Result<Vec<Expanded>, String> {
    let mut done = vec![Expanded {
        url: String::new(),
        parts: Vec::new(),
    }];
    let bad = |at: usize, why: &str| {
        format!(
            "{why} in URL position {}:\n{raw}\n{}^",
            at + 1,
            " ".repeat(at)
        )
    };
    let literal = |done: &mut Vec<Expanded>, text: &str| {
        for d in done.iter_mut() {
            d.url.push_str(text);
        }
    };
    let mut at = 0;
    while at < raw.len() {
        let rest = &raw[at..];
        let c = rest.chars().next().unwrap_or(' ');
        let choices: Vec<String> = match c {
            '\\' if rest[1..].starts_with(['{', '}', '[', ']']) => {
                literal(&mut done, &rest[1..2]);
                at += 2;
                continue;
            }
            '{' => {
                let end = rest.find('}').ok_or_else(|| bad(at, "unmatched brace"))?;
                let inner = &rest[1..end];
                if inner.is_empty() {
                    return Err(bad(at, "empty string within braces"));
                }
                if inner.contains(['{', '[']) {
                    return Err(bad(at, "nested brace"));
                }
                at += end + 1;
                inner.split(',').map(str::to_string).collect()
            }
            '[' => {
                let end = rest.find(']').ok_or_else(|| bad(at, "bad range"))?;
                let inner = &rest[1..end];
                if inner.contains(':') && inner.parse::<std::net::Ipv6Addr>().is_ok() {
                    literal(&mut done, &rest[..=end]);
                    at += end + 1;
                    continue;
                }
                let list = range(inner).ok_or_else(|| bad(at, "bad range"))?;
                at += end + 1;
                list
            }
            '}' | ']' => return Err(bad(at, "unmatched close brace/bracket")),
            _ => {
                literal(&mut done, &rest[..c.len_utf8()]);
                at += c.len_utf8();
                continue;
            }
        };
        if done.len().saturating_mul(choices.len()) > MAX_URLS {
            return Err("range overflow: too many URLs".into());
        }
        done = done
            .iter()
            .flat_map(|d| {
                choices.iter().map(|c| {
                    let mut next = d.clone();
                    next.url.push_str(c);
                    next.parts.push(c.clone());
                    next
                })
            })
            .collect();
    }
    Ok(done)
}

/// `1-10`, `001-100:5` or `a-z:2`.
fn range(spec: &str) -> Option<Vec<String>> {
    let (span, step) = match spec.split_once(':') {
        Some((s, n)) => (s, n.parse::<u64>().ok().filter(|&n| n > 0)?),
        None => (spec, 1),
    };
    let (lo, hi) = span.split_once('-')?;
    if let (Ok(a), Ok(b)) = (lo.parse::<u64>(), hi.parse::<u64>()) {
        let count = b.checked_sub(a)? / step + 1;
        if count > MAX_URLS as u64 {
            return None;
        }
        let width = if lo.starts_with('0') { lo.len() } else { 0 };
        return Some(
            (0..count)
                .map(|i| format!("{:0width$}", a + i * step))
                .collect(),
        );
    }
    let one = |s: &str| {
        (s.len() == 1)
            .then(|| s.as_bytes()[0])
            .filter(u8::is_ascii_alphabetic)
    };
    let (a, b) = (one(lo)?, one(hi)?);
    if a > b || a.is_ascii_lowercase() != b.is_ascii_lowercase() {
        return None;
    }
    let step = usize::try_from(step).ok()?;
    Some(
        (a..=b)
            .step_by(step)
            .map(|c| (c as char).to_string())
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loc(s: &str) -> Loc {
        Loc::parse(s, None).unwrap_or_else(|e| panic!("{s}: {e}"))
    }

    #[test]
    fn urls_split_into_their_parts() {
        let l = loc("https://me:p%40ss@h.example:8443/a/b.txt?q=/x#frag");
        assert_eq!((l.host.as_str(), l.port), ("h.example", 8443));
        assert_eq!(l.login().unwrap(), ("me".into(), "p@ss".into()));
        assert_eq!(l.path, "/a/b.txt?q=/x");
        assert_eq!(l.file_name(), Some("b.txt"));
        assert_eq!(l.text(), "https://h.example:8443/a/b.txt?q=/x");
        assert_eq!(loc("example.com?x=1").text(), "http://example.com/?x=1");
        assert_eq!(loc("ftp.example.com/f").scheme, "ftp");
        assert_eq!(loc("http://[::1]:81/").authority(), "[::1]:81");
        assert_eq!(Loc::parse("h/", Some("https")).unwrap().port, 443);
    }

    #[test]
    fn broken_urls_are_refused() {
        for bad in [
            "http://",
            "http://a b/",
            "http://h:99999/",
            "http://h:x/",
            "http://[::1/",
        ] {
            assert!(Loc::parse(bad, None).is_err(), "{bad}");
        }
    }

    #[test]
    fn redirects_resolve_every_reference_form() {
        let base = loc("http://h/a/b/c?q=1");
        for (to, want) in [
            ("https://o/x", "https://o/x"),
            ("//o/x", "http://o/x"),
            ("/x?y=http://z/", "http://h/x?y=http://z/"),
            ("d", "http://h/a/b/d"),
            ("../d", "http://h/a/d"),
            ("../../../../d", "http://h/d"),
            ("?z", "http://h/a/b/c?z"),
            ("a b", "http://h/a/b/a%20b"),
        ] {
            assert_eq!(base.join(to).unwrap().text(), want, "{to}");
        }
    }

    #[test]
    fn globs_expand_in_order_and_name_outputs() {
        let g = glob("http://h/{a,b}/[08-10]").unwrap();
        assert_eq!(g.len(), 6);
        assert_eq!(g[0].url, "http://h/a/08");
        assert_eq!(g[5].url, "http://h/b/10");
        assert_eq!(g[5].fill("f_#2-#1-#9#.bin"), "f_10-b-#9#.bin");
        let letters: Vec<_> = glob("[a-e:2]")
            .unwrap()
            .into_iter()
            .map(|e| e.url)
            .collect();
        assert_eq!(letters, ["a", "c", "e"]);
        assert_eq!(glob("http://[::1]/").unwrap()[0].url, "http://[::1]/");
        assert_eq!(glob("\\{x\\}").unwrap()[0].url, "{x}");
    }

    #[test]
    fn malformed_globs_are_refused() {
        for bad in [
            "{a",
            "{}",
            "[5-1]",
            "[a-Z]",
            "x]",
            "[1-9:0]",
            "[0-99999999999]",
        ] {
            assert!(glob(bad).is_err(), "{bad}");
        }
    }
}
