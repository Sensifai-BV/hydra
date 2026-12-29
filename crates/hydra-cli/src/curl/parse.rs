//! curl's command-line grammar.
//!
//! Short letters cluster (`-sSLo file`), a value may be glued to its letter
//! (`-ofile`), long names are exact, `--no-NAME` turns a switch off, a repeated
//! single-valued option takes its last value, and `--next` starts a fresh set
//! of options. `--NAME=value` is accepted as well, which curl refuses.

use super::table::{self, Class, Kind, Opt};
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;

/// What a usage error exits with.
pub const USAGE: i32 = 2;
const MAX_CONFIG_DEPTH: usize = 8;

/// Options that apply to every `--next` set wherever they appear.
const GLOBAL: &[&str] = &[
    "silent",
    "show-error",
    "verbose",
    "fail-early",
    "parallel",
    "parallel-max",
    "progress-bar",
    "progress-meter",
    "stderr",
    "trace",
    "trace-ascii",
    "trace-time",
    "rate",
];

/// The first word that turns the command line into one of hydra's own tools.
pub const TOOLS: &[&str] = &[
    "interactive",
    "parity",
    "checksum",
    "metalink",
    "formats",
    "bench",
    "completions",
    "compat-link",
    "install-completions",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Out {
    File(String),
    Remote,
}

/// One set of options and the URLs it applies to.
#[derive(Clone, Debug, Default)]
pub struct Op {
    flags: HashMap<&'static str, bool>,
    values: HashMap<&'static str, Vec<String>>,
    pub urls: Vec<String>,
    pub outs: Vec<Out>,
    pub uploads: Vec<String>,
    /// `-d` and its relatives, already joined.
    pub data: Option<Vec<u8>>,
    /// `-F` / `--form-string`: the spec, and whether it is literal.
    pub form: Vec<(String, bool)>,
    /// Pieces for the URL's query.
    pub query: Vec<String>,
    /// SOCKS and HTTP proxy options all set one proxy; the last one wins.
    pub proxy: Option<String>,
}

impl Op {
    /// A switch, by its positive name.
    pub fn on(&self, name: &str) -> bool {
        self.set(name).unwrap_or(false)
    }

    /// A switch the command line mentioned, either way.
    pub fn set(&self, name: &str) -> Option<bool> {
        self.flags.get(name).copied()
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.values
            .get(name)
            .and_then(|v| v.last())
            .map(String::as_str)
    }

    pub fn replace(&mut self, name: &'static str, value: String) {
        self.values.insert(name, vec![value]);
    }

    pub fn all(&self, name: &str) -> &[String] {
        self.values.get(name).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn number(&self, name: &str) -> Option<u64> {
        self.get(name).and_then(|v| v.parse().ok())
    }

    pub fn seconds(&self, name: &str) -> Option<f64> {
        self.get(name).and_then(|v| v.parse().ok())
    }

    /// Every option the command line set, by its table name.
    pub fn given(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.flags
            .iter()
            .filter(|(_, on)| **on)
            .map(|(n, _)| *n)
            .chain(self.values.keys().copied())
    }

    pub fn wants_transfer(&self) -> bool {
        !self.urls.is_empty() || self.get("input-file").is_some()
    }
}

#[derive(Debug, Default)]
pub struct Parsed {
    pub ops: Vec<Op>,
    /// `-h`, with its category.
    pub help: Option<String>,
    pub version: bool,
    pub manual: bool,
    /// `hydra [options] TOOL ...`: the tool and everything after it.
    pub tool: Option<Vec<String>>,
    pub warnings: Vec<String>,
}

struct Parser {
    done: Parsed,
    cur: Op,
    global: Op,
    variables: HashMap<String, Vec<u8>>,
    config_depth: usize,
}

/// Parse a command line without its program name.
pub fn parse(args: &[String]) -> Result<Parsed, String> {
    let rc = if matches!(
        args.first().map(String::as_str),
        Some("-q") | Some("--disable")
    ) {
        None
    } else {
        default_config()
    };
    parse_with(args, rc)
}

fn parse_with(args: &[String], rc: Option<PathBuf>) -> Result<Parsed, String> {
    let mut p = Parser {
        done: Parsed::default(),
        cur: Op::default(),
        global: Op::default(),
        variables: HashMap::new(),
        config_depth: 0,
    };
    if let Some(rc) = rc {
        p.config(&rc.to_string_lossy())?;
    }
    p.words(args)?;
    p.done.ops.push(p.cur);
    for op in &mut p.done.ops {
        op.flags.extend(p.global.flags.clone());
        op.values.extend(p.global.values.clone());
    }
    Ok(p.done)
}

fn default_config() -> Option<PathBuf> {
    let var = |n: &str| {
        std::env::var_os(n)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let mut tries = Vec::new();
    if let Some(d) = var("CURL_HOME") {
        tries.push(d.join(".curlrc"));
    }
    if let Some(d) = var("XDG_CONFIG_HOME") {
        tries.push(d.join("curlrc"));
        tries.push(d.join(".curlrc"));
    }
    if let Some(d) = var("HOME").or_else(|| var("USERPROFILE")) {
        tries.push(d.join(".curlrc"));
        tries.push(d.join("_curlrc"));
    }
    tries.into_iter().find(|p| p.is_file())
}

fn bad(shown: &str, why: &str) -> String {
    format!("option {shown}: {why}")
}

impl Parsed {
    /// Whether this run only prints something; curl reads no further then.
    fn informs(&self) -> bool {
        self.help.is_some() || self.version || self.manual
    }
}

impl Parser {
    fn words(&mut self, args: &[String]) -> Result<(), String> {
        let mut i = 0;
        let mut options = true;
        while i < args.len() && !self.done.informs() {
            let a = &args[i];
            i += 1;
            if options && a == "--" {
                options = false;
            } else if options && a.starts_with("--") {
                i += self.long(&a[2..], args.get(i))?;
            } else if options && a.len() > 1 && a.starts_with('-') {
                i += self.cluster(&a[1..], args.get(i))?;
            } else if options
                && self.cur.urls.is_empty()
                && self.done.ops.is_empty()
                && TOOLS.contains(&a.as_str())
            {
                self.done.tool = Some(args[i - 1..].to_vec());
                return Ok(());
            } else {
                self.cur.urls.push(a.clone());
            }
        }
        Ok(())
    }

    /// One long option; returns how many further words it consumed.
    fn long(&mut self, word: &str, next: Option<&String>) -> Result<usize, String> {
        let shown = format!("--{word}");
        let (name, glued) = match word.split_once('=') {
            Some((n, v)) => (n, Some(v.to_string())),
            None => (word, None),
        };
        if let Some(target) = name.strip_prefix("expand-") {
            let opt = table::by_name(target)
                .filter(|o| o.kind.takes_value())
                .ok_or_else(|| bad(&shown, "is unknown"))?;
            let raw = glued
                .clone()
                .or_else(|| next.cloned())
                .ok_or_else(|| bad(&shown, "requires parameter"))?;
            let value = self.expand(&raw).map_err(|e| bad(&shown, &e))?;
            self.apply(opt, &shown, true, Some(value))?;
            return Ok(usize::from(glued.is_none()));
        }
        if let Some(opt) = table::by_name(name) {
            if opt.kind.takes_value() {
                let value = glued
                    .clone()
                    .or_else(|| next.cloned())
                    .ok_or_else(|| bad(&shown, "requires parameter"))?;
                self.apply(opt, &shown, true, Some(value))?;
                return Ok(usize::from(glued.is_none()));
            }
            if glued.is_some() {
                return Err(bad(&shown, "is unknown"));
            }
            if name == "help" {
                self.done.help = Some(next.cloned().unwrap_or_default());
                return Ok(usize::from(next.is_some()));
            }
            self.apply(opt, &shown, true, None)?;
            return Ok(0);
        }
        if glued.is_none() {
            // The documented name of a default-on switch is its `no-` form, so
            // `--buffer` negates `no-buffer`.
            if let Some(opt) = table::by_name(&format!("no-{name}")) {
                if opt.kind == Kind::Flag {
                    self.apply(opt, &shown, false, None)?;
                    return Ok(0);
                }
            }
            if let Some(opt) = name.strip_prefix("no-").and_then(table::by_name) {
                if opt.kind != Kind::Flag {
                    return Err(bad(&shown, "used '--no-' for option that isn't a boolean"));
                }
                self.apply(opt, &shown, false, None)?;
                return Ok(0);
            }
        }
        Err(bad(&shown, "is unknown"))
    }

    /// A run of short letters; returns how many further words it consumed.
    fn cluster(&mut self, letters: &str, next: Option<&String>) -> Result<usize, String> {
        for (at, c) in letters.char_indices() {
            let shown = format!("-{letters}");
            let opt = table::by_short(c).ok_or_else(|| bad(&shown, "is unknown"))?;
            let rest = &letters[at + c.len_utf8()..];
            if opt.kind.takes_value() {
                let (value, used) = if rest.is_empty() {
                    let v = next.ok_or_else(|| bad(&shown, "requires parameter"))?;
                    (v.clone(), 1)
                } else {
                    (rest.to_string(), 0)
                };
                self.apply(opt, &format!("-{c}"), true, Some(value))?;
                return Ok(used);
            }
            if opt.name == "help" {
                self.done.help = Some(next.cloned().unwrap_or_default());
                return Ok(usize::from(next.is_some()));
            }
            self.apply(opt, &format!("-{c}"), true, None)?;
        }
        Ok(0)
    }

    fn apply(
        &mut self,
        opt: &'static Opt,
        shown: &str,
        on: bool,
        value: Option<String>,
    ) -> Result<(), String> {
        if opt.class == Class::Refused && on {
            return Err(bad(shown, "this hydra version doesn't support this"));
        }
        let Some(value) = value else {
            return self.switch(opt, on);
        };
        check_number(opt, &value).map_err(|e| bad(shown, &e))?;
        let cur = &mut self.cur;
        match opt.name {
            "url" => cur.urls.push(value),
            "output" => cur.outs.push(Out::File(value)),
            "upload-file" => cur.uploads.push(value),
            "form" => cur.form.push((value, false)),
            "form-string" => cur.form.push((value, true)),
            "url-query" => {
                let piece = match value.strip_prefix('+') {
                    Some(raw) => raw.to_string(),
                    None => urlencode_arg(&value).map_err(|e| bad(shown, &e))?,
                };
                cur.query.push(piece);
            }
            "data" | "data-ascii" | "data-binary" | "data-raw" | "data-urlencode" | "json" => {
                self.data(opt.name, &value).map_err(|e| bad(shown, &e))?
            }
            "config" => self.config(&value)?,
            "variable" => self.variable(&value).map_err(|e| bad(shown, &e))?,
            "proxy" | "socks4" | "socks4a" | "socks5" | "socks5-hostname" | "proxy1.0" => {
                let scheme = match opt.name {
                    "socks4" => "socks4://",
                    "socks4a" => "socks4a://",
                    "socks5" => "socks5://",
                    "socks5-hostname" => "socks5h://",
                    _ => "",
                };
                cur.proxy = Some(format!("{scheme}{value}"));
            }
            name if GLOBAL.contains(&name) => {
                self.global.values.insert(opt.name, vec![value]);
            }
            _ => cur.values.entry(opt.name).or_default().push(value),
        }
        Ok(())
    }

    fn switch(&mut self, opt: &'static Opt, on: bool) -> Result<(), String> {
        match opt.name {
            "next" => {
                if self.cur.urls.is_empty() {
                    return Err("option --next: is badly used here".into());
                }
                self.done.ops.push(std::mem::take(&mut self.cur));
            }
            "version" => self.done.version = true,
            "manual" => self.done.manual = true,
            "disable" => {}
            "remote-name" => {
                if on {
                    self.cur.outs.push(Out::Remote)
                }
            }
            name => {
                let bare = name.strip_prefix("no-").unwrap_or(name);
                let set = if GLOBAL.contains(&bare) {
                    &mut self.global
                } else {
                    &mut self.cur
                };
                for rival in rivals(name) {
                    set.flags.remove(rival);
                }
                set.flags.insert(opt.name, on);
            }
        }
        Ok(())
    }

    fn data(&mut self, kind: &str, value: &str) -> Result<(), String> {
        let piece = match kind {
            "data-raw" => value.as_bytes().to_vec(),
            "data-urlencode" => urlencode_arg(value)?.into_bytes(),
            _ => match value.strip_prefix('@') {
                Some(path) => {
                    let mut body = read_input(path)?;
                    if kind == "data" || kind == "data-ascii" {
                        body.retain(|b| !matches!(b, b'\r' | b'\n' | 0));
                    }
                    body
                }
                None => value.as_bytes().to_vec(),
            },
        };
        match &mut self.cur.data {
            Some(have) => {
                if kind != "json" && !have.is_empty() {
                    have.push(b'&');
                }
                have.extend(piece);
            }
            None => self.cur.data = Some(piece),
        }
        if kind == "json" {
            self.cur.flags.insert("json", true);
        }
        Ok(())
    }

    fn config(&mut self, path: &str) -> Result<(), String> {
        if self.config_depth >= MAX_CONFIG_DEPTH {
            return Err("option --config: files include each other too deeply".into());
        }
        let text = read_input(path)
            .map_err(|_| format!("cannot read config from '{path}'"))
            .map(|b| String::from_utf8_lossy(&b).into_owned())?;
        self.config_depth += 1;
        for (n, line) in text.lines().enumerate() {
            if let Some((name, value)) = config_line(line) {
                let word = if name.starts_with('-') {
                    name
                } else {
                    format!("--{name}")
                };
                let mut words = vec![word];
                words.extend(value.filter(|v| !v.is_empty()));
                self.words(&words)
                    .map_err(|e| format!("{path}:{}: {e}", n + 1))?;
            }
        }
        self.config_depth -= 1;
        Ok(())
    }

    /// `--variable [%]name[=text|@file]`.
    fn variable(&mut self, spec: &str) -> Result<(), String> {
        let (from_env, rest) = match spec.strip_prefix('%') {
            Some(r) => (true, r),
            None => (false, spec),
        };
        let end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(rest.len());
        let (name, tail) = rest.split_at(end);
        if name.is_empty() {
            return Err("bad variable name".into());
        }
        if from_env {
            if let Ok(v) = std::env::var(name) {
                self.variables.insert(name.into(), v.into_bytes());
                return Ok(());
            }
        }
        let value = if let Some(text) = tail.strip_prefix('=') {
            text.as_bytes().to_vec()
        } else if let Some(path) = tail.strip_prefix('@') {
            read_input(path)?
        } else if from_env && tail.is_empty() {
            return Err(format!("variable '{name}' is not set in the environment"));
        } else {
            return Err("bad variable syntax".into());
        };
        self.variables.insert(name.into(), value);
        Ok(())
    }

    /// Replace `{{name:function}}` with a variable's content.
    fn expand(&self, text: &str) -> Result<String, String> {
        let mut out = String::new();
        let mut rest = text;
        while let Some(at) = rest.find("{{") {
            if let Some(kept) = rest[..at].strip_suffix('\\') {
                out.push_str(kept);
                out.push_str("{{");
                rest = &rest[at + 2..];
                continue;
            }
            out.push_str(&rest[..at]);
            let inner = &rest[at + 2..];
            let end = inner.find("}}").ok_or("missing close of a variable")?;
            let mut parts = inner[..end].split(':');
            let name = parts.next().unwrap_or("");
            let mut value = self.variables.get(name).cloned().unwrap_or_default();
            for f in parts {
                value = match f {
                    "trim" => String::from_utf8_lossy(&value).trim().as_bytes().to_vec(),
                    "json" => {
                        let s = serde_json::to_string(&String::from_utf8_lossy(&value))
                            .map_err(|e| e.to_string())?;
                        s.as_bytes()[1..s.len() - 1].to_vec()
                    }
                    "url" => urlencode(&value).into_bytes(),
                    "b64" => hya_net::base64::encode(&value).into_bytes(),
                    other => return Err(format!("unknown variable function '{other}'")),
                };
            }
            out.push_str(&String::from_utf8(value).map_err(|_| "variable is not text")?);
            rest = &inner[end + 2..];
        }
        out.push_str(rest);
        Ok(out)
    }
}

/// Switches that pick one of several alternatives: setting one clears the rest.
fn rivals(name: &str) -> &'static [&'static str] {
    const FAMILY: &[&str] = &["ipv4", "ipv6"];
    const VERSION: &[&str] = &["http1.0", "http1.1", "http2", "http3"];
    const FLOOR: &[&str] = &["tlsv1", "tlsv1.0", "tlsv1.1", "tlsv1.2", "tlsv1.3"];
    const FAIL: &[&str] = &["fail", "fail-with-body"];
    const AUTH: &[&str] = &["basic", "digest", "anyauth"];
    [FAMILY, VERSION, FLOOR, FAIL, AUTH]
        .into_iter()
        .find(|set| set.contains(&name))
        .unwrap_or(&[])
}

fn check_number(opt: &Opt, value: &str) -> Result<(), String> {
    let negative = value.starts_with('-');
    match opt.kind {
        Kind::Int => {
            if opt.name == "max-redirs" && value == "-1" {
                return Ok(());
            }
            if value.parse::<i64>().is_err() {
                return Err("expected a proper numerical parameter".into());
            }
            if negative {
                return Err("expected a positive numerical parameter".into());
            }
            if value == "0"
                && matches!(
                    opt.name,
                    "connections" | "max-total-connections" | "chunk-size"
                )
            {
                return Err("must be at least 1".into());
            }
        }
        Kind::Secs => match value.parse::<f64>() {
            Ok(v) if v.is_finite() && (0.0..1e15).contains(&v) => {}
            Ok(_) => return Err("expected a positive numerical parameter".into()),
            Err(_) => return Err("expected a proper numerical parameter".into()),
        },
        Kind::Size if size(value).is_none() => {
            return Err("expected a proper numerical parameter".into());
        }
        _ => {}
    }
    Ok(())
}

/// `500k`, `2M`, `1G`; a trailing `b` is allowed as curl allows it.
pub fn size(value: &str) -> Option<u64> {
    let v = value.strip_suffix(['b', 'B']).unwrap_or(value);
    v.starts_with(|c: char| c.is_ascii_digit())
        .then(|| hya_net::polite::parse_rate(v))
        .flatten()
}

pub fn read_input(path: &str) -> Result<Vec<u8>, String> {
    if path == "-" {
        let mut body = Vec::new();
        return std::io::stdin()
            .read_to_end(&mut body)
            .map(|_| body)
            .map_err(|e| format!("cannot read stdin: {e}"));
    }
    std::fs::read(path).map_err(|_| format!("error encountered when reading a file: {path}"))
}

pub fn urlencode(raw: &[u8]) -> String {
    let mut out = String::with_capacity(raw.len());
    for &b in raw {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// curl's `content`, `=content`, `name=content`, `@file` and `name@file` forms.
fn urlencode_arg(spec: &str) -> Result<String, String> {
    let (name, body) = match spec.find(['=', '@']) {
        Some(i) if spec.as_bytes()[i] == b'=' => (&spec[..i], spec.as_bytes()[i + 1..].to_vec()),
        Some(i) => (&spec[..i], read_input(&spec[i + 1..])?),
        None => ("", spec.as_bytes().to_vec()),
    };
    // curl writes a space the way forms do here, and only here.
    let body = urlencode(&body).replace("%20", "+");
    Ok(if name.is_empty() {
        body
    } else {
        format!("{name}={body}")
    })
}

/// One line of a config file: a name and, perhaps, a value.
fn config_line(line: &str) -> Option<(String, Option<String>)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with(['#', '/', '*']) {
        return None;
    }
    let end = line
        .find(|c: char| c.is_whitespace() || c == '=' || c == ':')
        .filter(|&i| line != "-:" && i > 0)
        .unwrap_or(line.len());
    let name = line[..end].to_string();
    let rest = line[end..].trim_start();
    let rest = rest.strip_prefix(['=', ':']).unwrap_or(rest).trim_start();
    if rest.is_empty() {
        return Some((name, None));
    }
    let Some(quoted) = rest.strip_prefix('"') else {
        let value = rest.split_whitespace().next().unwrap_or("");
        return Some((name, Some(value.to_string())));
    };
    let mut value = String::new();
    let mut chars = quoted.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => break,
            '\\' => match chars.next() {
                Some('n') => value.push('\n'),
                Some('t') => value.push('\t'),
                Some('r') => value.push('\r'),
                Some('v') => value.push('\x0b'),
                Some(other) => value.push(other),
                None => break,
            },
            c => value.push(c),
        }
    }
    Some((name, Some(value)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_string).collect()
    }

    fn parsed(line: &str) -> Parsed {
        parse_with(&words(line), None).unwrap_or_else(|e| panic!("{line}: {e}"))
    }

    fn op(line: &str) -> Op {
        parsed(line).ops.remove(0)
    }

    fn refusal(line: &str) -> String {
        parse_with(&words(line), None).expect_err(line)
    }

    #[test]
    fn every_option_is_read_with_its_own_arity() {
        for o in table::all() {
            if matches!(
                o.name,
                "help" | "manual" | "version" | "next" | "config" | "variable" | "etag-compare"
            ) {
                continue;
            }
            let value = match o.kind {
                Kind::Int | Kind::Secs | Kind::Size => "7",
                _ => "x",
            };
            for spelling in [
                Some(format!("--{}", o.name)),
                o.short.map(|c| format!("-{c}")),
            ]
            .into_iter()
            .flatten()
            {
                let mut line = vec![spelling.clone()];
                if o.kind.takes_value() {
                    line.push(value.into());
                }
                line.push("http://h/".into());
                let got = parse_with(&line, None);
                if o.class == Class::Refused {
                    assert!(got.unwrap_err().contains("doesn't support"), "{spelling}");
                    continue;
                }
                let op = got
                    .unwrap_or_else(|e| panic!("{spelling}: {e}"))
                    .ops
                    .remove(0);
                assert_eq!(
                    op.urls.last().map(String::as_str),
                    Some("http://h/"),
                    "{spelling} took the wrong number of words"
                );
            }
        }
    }

    #[test]
    fn names_and_letters_are_unique() {
        let mut names = std::collections::HashSet::new();
        let mut letters = std::collections::HashSet::new();
        for o in table::all() {
            assert!(names.insert(o.name), "{}", o.name);
            if let Some(c) = o.short {
                assert!(letters.insert(c), "-{c}");
            }
        }
    }

    #[test]
    fn short_letters_cluster_and_take_glued_values() {
        let o = op("-sSfLo out.bin -XPUT -HA:1 http://h/f");
        assert!(o.on("silent") && o.on("show-error") && o.on("fail") && o.on("location"));
        assert_eq!(o.outs, [Out::File("out.bin".into())]);
        assert_eq!(o.get("request"), Some("PUT"));
        assert_eq!(o.all("header"), ["A:1"]);
        assert_eq!(o.urls, ["http://h/f"]);
    }

    #[test]
    fn negation_and_last_value_win() {
        let o = op("-L --no-location -m 3 -m 9 --no-progress-meter --no-buffer --buffer http://h");
        assert_eq!(o.set("location"), Some(false));
        assert_eq!(o.get("max-time"), Some("9"));
        assert!(o.on("no-progress-meter"));
        assert_eq!(o.set("no-buffer"), Some(false));
        assert!(op("--fail --fail-with-body http://h").on("fail-with-body"));
        assert!(!op("--fail --fail-with-body http://h").on("fail"));
    }

    #[test]
    fn usage_errors_read_like_curls() {
        assert_eq!(refusal("--bogus"), "option --bogus: is unknown");
        assert_eq!(refusal("--silen"), "option --silen: is unknown");
        assert_eq!(refusal("-?"), "option -?: is unknown");
        assert_eq!(refusal("-o"), "option -o: requires parameter");
        assert_eq!(
            refusal("--retry abc x"),
            "option --retry: expected a proper numerical parameter"
        );
        assert_eq!(
            refusal("--max-time -3 x"),
            "option --max-time: expected a positive numerical parameter"
        );
        assert_eq!(
            refusal("--no-output x"),
            "option --no-output: used '--no-' for option that isn't a boolean"
        );
    }

    #[test]
    fn next_starts_over_but_global_options_carry() {
        let p = parsed("-s -d a=1 http://h/1 --next -I http://h/2");
        assert_eq!(p.ops.len(), 2);
        assert!(p.ops[0].data.is_some() && p.ops[1].data.is_none());
        assert!(p.ops[1].on("head") && p.ops[1].on("silent"));
        assert!(parse_with(&words("--next http://h"), None).is_err());
    }

    #[test]
    fn data_pieces_join_the_way_each_spelling_joins() {
        let body = |l: &str| String::from_utf8(op(l).data.unwrap()).unwrap();
        assert_eq!(body("-d a=1 -d b=2 http://h"), "a=1&b=2");
        assert_eq!(
            body("--data-raw @x --data-urlencode q=a/b http://h"),
            "@x&q=a%2Fb"
        );
        assert_eq!(
            body("--json {\"a\":1, --json \"b\":2} http://h"),
            "{\"a\":1,\"b\":2}"
        );
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("body");
        std::fs::write(&f, "one\r\ntwo\n").unwrap();
        assert_eq!(body(&format!("-d @{} http://h", f.display())), "onetwo");
        assert_eq!(
            body(&format!("--data-binary @{} http://h", f.display())),
            "one\r\ntwo\n"
        );
    }

    #[test]
    fn a_config_file_reads_every_line_form() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("rc");
        std::fs::write(
            &f,
            "# comment\nurl = \"http://h/a b\"\n-L\nuser-agent \"x\\ty\"\nmax-time: 5\n\nsilent\n",
        )
        .unwrap();
        let o = op(&format!("-K {}", f.display()));
        assert_eq!(o.urls, ["http://h/a b"]);
        assert_eq!(o.get("user-agent"), Some("x\ty"));
        assert_eq!(o.get("max-time"), Some("5"));
        assert!(o.on("location") && o.on("silent"));

        std::fs::write(&f, "silent\nbogus\n").unwrap();
        let e = refusal(&format!("-K {}", f.display()));
        assert!(e.contains(":2: option --bogus"), "{e}");
        std::fs::write(&f, format!("config = {}\n", f.display())).unwrap();
        assert!(refusal(&format!("-K {}", f.display())).contains("too deeply"));
        assert!(refusal("-K /nonexistent/rc").contains("cannot read config"));
    }

    #[test]
    fn variables_expand_through_their_functions() {
        let line = [
            "--variable",
            "v= a\"b ",
            "--expand-url",
            "http://h/{{v:trim:url}}",
        ];
        let line: Vec<String> = line.map(str::to_string).into();
        assert_eq!(
            parse_with(&line, None).unwrap().ops[0].urls,
            ["http://h/a%22b"]
        );
        let o = op("--variable n=hi --expand-data {{n:b64}}-\\{{n}} http://h");
        assert_eq!(o.data.unwrap(), b"aGk=-{{n}}");
        assert!(refusal("--variable n=hi --expand-data {{n:up}} http://h").contains("unknown"));
        assert!(refusal("--variable %NO_SUCH_VAR_HERE http://h").contains("not set"));
        assert!(refusal("--expand-silent x").contains("is unknown"));
    }

    #[test]
    fn a_tool_name_is_only_a_tool_in_first_position() {
        let p = parsed("-s formats --json");
        assert_eq!(p.tool.unwrap(), ["formats", "--json"]);
        assert!(parsed("http://h formats").tool.is_none());
        assert!(parsed("-- formats").tool.is_none());
    }

    #[test]
    fn proxies_share_one_slot_and_sizes_take_suffixes() {
        assert_eq!(
            op("-x http://p:1 --socks5-hostname q:2 http://h")
                .proxy
                .unwrap(),
            "socks5h://q:2"
        );
        assert_eq!(size("2M"), Some(2 << 20));
        assert_eq!(size("500kB"), Some(500 << 10));
        assert_eq!(size("-1"), None);
    }

    #[test]
    fn query_pieces_are_encoded_unless_marked_raw() {
        assert_eq!(
            op("--url-query a=b/c --url-query +d=/ http://h").query,
            ["a=b%2Fc", "d=/"]
        );
    }
}
