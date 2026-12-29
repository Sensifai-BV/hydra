//! The `hydra` command line: curl's options, curl's output, curl's exit codes.
//!
//! Requests go out over one connection exactly as curl would send them. When
//! the answer turns out to be a large plain file, the download moves to the
//! parallel engine and produces the same bytes sooner.

mod auth;
mod body;
mod conn;
mod date;
mod engine;
mod fetch;
mod http;
mod loc;
mod meter;
mod parse;
pub mod table;
mod writeout;

use parse::{Op, Out, Parsed};
use std::io::{IsTerminal, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Why a transfer failed, with curl's exit code for it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fail {
    pub code: i32,
    pub msg: String,
    pub refused: bool,
    /// The status a proxy answered CONNECT with.
    pub connect_code: u16,
}

impl Fail {
    pub fn new(code: i32, msg: impl Into<String>) -> Fail {
        Fail {
            code,
            msg: msg.into(),
            ..Fail::default()
        }
    }

    pub fn send(e: std::io::Error) -> Fail {
        Fail::new(55, format!("Send failure: {e}"))
    }
}

/// A `--trace` file, and whether it wants hex.
type Trace = (Mutex<Box<dyn Write + Send>>, bool);

/// Everything said to the user that is not the payload.
pub struct Say {
    name: String,
    err: Mutex<Box<dyn Write + Send>>,
    verbose: bool,
    silent: bool,
    show_error: bool,
    trace: Option<Trace>,
    trace_time: bool,
}

impl Say {
    fn new(name: &str, op: &Op) -> Result<Say, Fail> {
        let open = |path: &str| -> Result<Box<dyn Write + Send>, Fail> {
            match path {
                "-" => Ok(Box::new(std::io::stdout())),
                "%" => Ok(Box::new(std::io::stderr())),
                p => std::fs::File::create(p)
                    .map(|f| Box::new(f) as Box<dyn Write + Send>)
                    .map_err(|e| Fail::new(23, format!("Failed to open {p}: {e}"))),
            }
        };
        let err: Box<dyn Write + Send> = match op.get("stderr") {
            Some(path) => open(path)?,
            None => Box::new(std::io::stderr()),
        };
        let trace = match (op.get("trace"), op.get("trace-ascii")) {
            (Some(p), _) => Some((Mutex::new(open(p)?), true)),
            (None, Some(p)) => Some((Mutex::new(open(p)?), false)),
            _ => None,
        };
        Ok(Say {
            name: name.into(),
            err: Mutex::new(err),
            verbose: op.on("verbose") && trace.is_none(),
            silent: op.on("silent"),
            show_error: op.on("show-error"),
            trace,
            trace_time: op.on("trace-time"),
        })
    }

    #[cfg(test)]
    pub fn quiet() -> Say {
        Say {
            name: "hydra".into(),
            err: Mutex::new(Box::new(std::io::sink())),
            verbose: false,
            silent: true,
            show_error: false,
            trace: None,
            trace_time: false,
        }
    }

    pub fn err(&self, text: &str) {
        let mut out = self.err.lock().unwrap_or_else(|e| e.into_inner());
        let _ = out.write_all(text.as_bytes());
        let _ = out.flush();
    }

    pub fn warn(&self, text: &str) {
        if !self.silent {
            self.err(&format!("Warning: {text}\n"));
        }
    }

    pub fn fail(&self, f: &Fail) {
        if !self.silent || self.show_error {
            self.err(&format!("{}: ({}) {}\n", self.name, f.code, f.msg));
        }
    }

    fn stamp(&self) -> String {
        if !self.trace_time {
            return String::new();
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let s = now.as_secs() % 86_400;
        format!(
            "{:02}:{:02}:{:02}.{:06} ",
            s / 3600,
            s / 60 % 60,
            s % 60,
            now.subsec_micros()
        )
    }

    pub fn info(&self, text: &str) {
        if let Some((out, _)) = &self.trace {
            let mut out = out.lock().unwrap_or_else(|e| e.into_inner());
            let _ = writeln!(out, "{}== Info: {text}", self.stamp());
        } else if self.verbose {
            self.err(&format!("{}* {text}\n", self.stamp()));
        }
    }

    pub fn sent(&self, head: &[u8]) {
        self.head('>', "=> Send header", head);
    }

    pub fn received(&self, head: &[u8]) {
        self.head('<', "<= Recv header", head);
    }

    fn head(&self, mark: char, title: &str, head: &[u8]) {
        if self.trace.is_some() {
            self.data(title, head);
        } else if self.verbose {
            let text = String::from_utf8_lossy(head);
            let stamp = self.stamp();
            let lines: String = text
                .split_inclusive('\n')
                .map(|l| format!("{stamp}{mark} {l}"))
                .collect();
            self.err(&lines);
        }
    }

    /// A block of payload: dumped by `--trace`, counted by `-v`.
    pub fn data(&self, title: &str, bytes: &[u8]) {
        let Some((out, hex)) = &self.trace else {
            if self.verbose && !stdout_is_terminal() {
                let mark = if title.starts_with('=') { '}' } else { '{' };
                self.err(&format!("{mark} [{} bytes data]\n", bytes.len()));
            }
            return;
        };
        let mut text = format!(
            "{}{title}, {} bytes (0x{:x})\n",
            self.stamp(),
            bytes.len(),
            bytes.len()
        );
        let printable = |b: &u8| {
            if (32..127).contains(b) {
                *b as char
            } else {
                '.'
            }
        };
        for (i, row) in bytes.chunks(if *hex { 16 } else { 64 }).enumerate() {
            if *hex {
                let digits: String = row.iter().map(|b| format!("{b:02x} ")).collect();
                let plain: String = row.iter().map(printable).collect();
                text.push_str(&format!("{:04x}: {digits:<48}{plain}\n", i * 16));
            } else {
                let plain: String = row.iter().map(printable).collect();
                text.push_str(&format!("{:04x}: {plain}\n", i * 64));
            }
        }
        let mut out = out.lock().unwrap_or_else(|e| e.into_inner());
        let _ = out.write_all(text.as_bytes());
    }
}

/// `-H` lines to send, and the built-in fields they replace or remove.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Custom {
    pub lines: Vec<String>,
    /// Lower-case names given as `Name:`, which removes the field.
    pub gone: Vec<String>,
}

impl Custom {
    /// The user's own line for a field.
    pub fn line(&self, name: &str) -> Option<&str> {
        self.lines
            .iter()
            .find(|l| {
                l.split(':')
                    .next()
                    .is_some_and(|n| n.eq_ignore_ascii_case(name))
            })
            .map(String::as_str)
    }

    /// Whether the user decided this field; `name` is lower case.
    pub fn mentions(&self, name: &str) -> bool {
        self.gone.iter().any(|g| g == name) || self.line(name).is_some()
    }
}

pub fn custom(specs: &[String]) -> Result<Custom, Fail> {
    let mut out = Custom::default();
    for spec in specs {
        let lines = match spec.strip_prefix('@') {
            Some(path) => {
                String::from_utf8_lossy(&parse::read_input(path).map_err(|e| Fail::new(26, e))?)
                    .into_owned()
            }
            None => spec.clone(),
        };
        for line in lines.lines().map(str::trim_end).filter(|l| !l.is_empty()) {
            match line.split_once(':') {
                Some((name, v)) if v.trim().is_empty() => {
                    out.gone.push(name.trim().to_ascii_lowercase())
                }
                Some(_) => out.lines.push(line.into()),
                None => {
                    if let Some(name) = line.strip_suffix(';') {
                        out.lines.push(format!("{name}:"));
                    }
                }
            }
        }
    }
    Ok(out)
}

pub fn headers(specs: &[String]) -> Result<Vec<String>, Fail> {
    custom(specs).map(|c| c.lines)
}

pub fn stdout_is_terminal() -> bool {
    std::io::stdout().is_terminal()
}

/// What `main` does next.
#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    Exit(i32),
    /// Run hydra's own engine or tools with this command line.
    Engine(Vec<String>),
}

/// Run a command line written for curl.
pub async fn run(
    name: &str,
    args: &[String],
    cancel: &Arc<AtomicBool>,
    engine_running: &Arc<AtomicBool>,
) -> Next {
    let usage = |e: &str| {
        eprintln!(
            "{name}: {e}\n{name}: try '{name} --help' or '{name} --manual' for more information"
        );
        Next::Exit(parse::USAGE)
    };
    let parsed = match parse::parse(args) {
        Ok(p) => p,
        Err(e) => return usage(&e),
    };
    if parsed.version {
        println!("{}", version());
        return Next::Exit(0);
    }
    if let Some(category) = &parsed.help {
        print!("{}", help(name, category));
        return Next::Exit(0);
    }
    if parsed.manual {
        print!("{}", help(name, "all"));
        return Next::Exit(0);
    }
    if let Some(tool) = parsed.tool {
        return match engine::argv(&parsed.ops[0]) {
            Ok(mut argv) => {
                argv.extend(tool);
                Next::Engine(argv)
            }
            Err(e) => usage(&e),
        };
    }
    if !parsed.ops.iter().any(Op::wants_transfer) {
        return usage("(2) no URL specified");
    }
    match transfers(name, parsed, cancel, engine_running).await {
        Ok(next) => next,
        Err(e) => {
            eprintln!("{name}: ({}) {}", e.code, e.msg);
            Next::Exit(e.code)
        }
    }
}

async fn transfers(
    name: &str,
    parsed: Parsed,
    cancel: &Arc<AtomicBool>,
    engine_running: &Arc<AtomicBool>,
) -> Result<Next, Fail> {
    if let [op] = parsed.ops.as_slice() {
        if engine::wanted(op) {
            let urls = all_urls(op)?;
            return engine::whole_command(op, &urls)
                .map(Next::Engine)
                .map_err(|e| Fail::new(parse::USAGE, e));
        }
    } else if parsed.ops.iter().any(engine::wanted) {
        return Err(Fail::new(
            parse::USAGE,
            "parallel-download options cannot be used with --next",
        ));
    }
    let first = &parsed.ops[0];
    let say = Arc::new(Say::new(name, first)?);
    for w in &parsed.warnings {
        say.warn(w);
    }
    let parallel = first.on("parallel");
    let at_once = first
        .number("parallel-max")
        .filter(|&n| n > 0)
        .unwrap_or(50)
        .min(300) as usize;
    let fail_early = first.on("fail-early");
    let gap = first.get("rate").map(rate_gap).transpose()?;

    let mut work = Vec::new();
    let mut number = 0;
    for mut op in parsed.ops {
        if !check(&op, &say)? {
            return Ok(Next::Exit(parse::USAGE));
        }
        ask_password(&mut op, "user", "host")?;
        ask_password(&mut op, "proxy-user", "proxy")?;
        for note in inert_notes(&op) {
            say.info(&note);
        }
        let items = items(&op, &mut number)?;
        let shared = Arc::new(fetch::Shared::new(
            op,
            say.clone(),
            cancel.clone(),
            engine_running.clone(),
            parallel,
        )?);
        work.extend(items.into_iter().map(|i| (shared.clone(), i)));
    }
    let mut all: Vec<Arc<fetch::Shared>> = Vec::new();
    for (s, _) in &work {
        if !all.iter().any(|a| Arc::ptr_eq(a, s)) {
            all.push(s.clone());
        }
    }

    let mut code = 0;
    if parallel {
        let local = tokio::task::LocalSet::new();
        code = local
            .run_until(together(work, at_once, fail_early, cancel))
            .await;
    } else {
        let mut last_start: Option<tokio::time::Instant> = None;
        for (shared, item) in work {
            if let (Some(gap), Some(at)) = (gap, last_start) {
                tokio::time::sleep_until(at + gap).await;
            }
            last_start = Some(tokio::time::Instant::now());
            code = shared.run(&item).await;
            if cancel.load(Ordering::Relaxed) || (code != 0 && fail_early) {
                break;
            }
        }
    }
    for shared in all.iter().filter(|_| parallel) {
        shared.save_cookies();
    }
    Ok(Next::Exit(code))
}

async fn together(
    work: Vec<(Arc<fetch::Shared>, fetch::Item)>,
    at_once: usize,
    fail_early: bool,
    cancel: &AtomicBool,
) -> i32 {
    let mut code = 0;
    let mut queue = work.into_iter();
    let mut running = tokio::task::JoinSet::new();
    loop {
        while running.len() < at_once {
            let Some((shared, item)) = queue.next() else {
                break;
            };
            running.spawn_local(async move { shared.run(&item).await });
        }
        let Some(done) = running.join_next().await else {
            return code;
        };
        let one = done.unwrap_or(2);
        if one != 0 {
            code = one;
        }
        if cancel.load(Ordering::Relaxed) || (code != 0 && fail_early) {
            return code;
        }
    }
}

fn all_urls(op: &Op) -> Result<Vec<String>, Fail> {
    let mut urls = op.urls.clone();
    if let Some(path) = op.get("input-file") {
        let text = parse::read_input(path).map_err(|e| Fail::new(26, e))?;
        urls.extend(crate::url::parse_url_list(&String::from_utf8_lossy(&text)));
    }
    if op.on("globoff") {
        return Ok(urls);
    }
    let mut out = Vec::new();
    for u in urls {
        out.extend(
            loc::glob(&u)
                .map_err(|e| Fail::new(3, e))?
                .into_iter()
                .map(|e| e.url),
        );
    }
    Ok(out)
}

/// Pair each URL with its own `-o` / `-O` and `-T`, then expand its patterns.
fn items(op: &Op, number: &mut usize) -> Result<Vec<fetch::Item>, Fail> {
    let mut urls: Vec<(String, bool)> = op
        .urls
        .iter()
        .map(|u| (u.clone(), !op.on("globoff")))
        .collect();
    if let Some(path) = op.get("input-file") {
        let text = parse::read_input(path).map_err(|e| Fail::new(26, e))?;
        let listed = crate::url::parse_url_list(&String::from_utf8_lossy(&text));
        urls.extend(listed.into_iter().map(|u| (u, false)));
    }
    let mut out = Vec::new();
    for (i, (url, patterns)) in urls.into_iter().enumerate() {
        let expanded = if patterns {
            loc::glob(&url).map_err(|e| Fail::new(3, e))?
        } else {
            vec![loc::Expanded {
                url,
                parts: Vec::new(),
            }]
        };
        let target = op
            .outs
            .get(i)
            .cloned()
            .or_else(|| op.on("remote-name-all").then_some(Out::Remote));
        for url in expanded {
            out.push(fetch::Item {
                url,
                out: target.clone(),
                upload: op.uploads.get(i).cloned(),
                number: *number,
            });
            *number += 1;
        }
    }
    Ok(out)
}

/// `-u name` without a password: ask for it, without echo on a terminal.
fn ask_password(op: &mut Op, option: &'static str, whose: &str) -> Result<(), Fail> {
    let bare = |u: &&str| !u.is_empty() && !u.contains(':');
    let Some(user) = op.get(option).filter(bare).map(str::to_string) else {
        return Ok(());
    };
    if op.get("oauth2-bearer").is_some() {
        return Ok(());
    }
    eprint!("Enter {whose} password for user '{user}':");
    let typed = read_password().map_err(|e| Fail::new(26, format!("cannot read a password: {e}")));
    eprintln!();
    op.replace(option, format!("{user}:{}", typed?));
    Ok(())
}

fn read_password() -> std::io::Result<String> {
    use crossterm::event::{read, Event, KeyCode, KeyEventKind, KeyModifiers};
    use crossterm::terminal::{disable_raw_mode, enable_raw_mode};
    if !std::io::stdin().is_terminal() {
        let mut line = String::new();
        std::io::stdin().read_line(&mut line)?;
        return Ok(line.trim_end_matches(['\r', '\n']).into());
    }
    enable_raw_mode()?;
    let mut typed = String::new();
    let done = loop {
        let key = match read() {
            Ok(Event::Key(k)) if k.kind != KeyEventKind::Release => k,
            Ok(_) => continue,
            Err(e) => break Err(e),
        };
        match key.code {
            KeyCode::Enter => break Ok(()),
            KeyCode::Char('c' | 'd') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                break Err(std::io::ErrorKind::Interrupted.into())
            }
            KeyCode::Char(c) => typed.push(c),
            KeyCode::Backspace => {
                typed.pop();
            }
            _ => {}
        }
    };
    disable_raw_mode()?;
    done.map(|()| typed)
}

/// Combinations curl refuses before sending anything.
fn check(op: &Op, say: &Say) -> Result<bool, Fail> {
    let mut methods = Vec::new();
    if op.on("head") {
        methods.push("HEAD (-I, --head)");
    }
    if op.data.is_some() && !op.on("get") {
        methods.push("POST (-d, --data)");
    }
    if !op.form.is_empty() {
        methods.push("multipart formpost (-F, --form)");
    }
    if !op.uploads.is_empty() {
        methods.push("PUT (-T, --upload-file)");
    }
    if let [a, b, ..] = methods.as_slice() {
        say.warn(&format!(
            "You can only select one HTTP request method! You asked for both {b} \nWarning: and {a}."
        ));
        return Ok(false);
    }
    if op.get("continue-at").is_some() && op.get("range").is_some() {
        return Err(Fail::new(
            parse::USAGE,
            "--continue-at and --range are mutually exclusive",
        ));
    }
    Ok(true)
}

/// Accepted options that change nothing here, named under `-v`.
fn inert_notes(op: &Op) -> Vec<String> {
    op.given()
        .filter(|n| table::by_name(n).is_some_and(|o| o.class == table::Class::Inert))
        .map(|n| match n {
            "http2" | "http3" => format!("--{n}: not available, using HTTP/1.1"),
            n => format!("--{n}: accepted, no effect in this client"),
        })
        .collect()
}

/// `--rate 10/m`: the pause that keeps to it.
fn rate_gap(spec: &str) -> Result<Duration, Fail> {
    let bad = || Fail::new(parse::USAGE, format!("option --rate: bad rate '{spec}'"));
    let (count, unit) = spec.split_once('/').unwrap_or((spec, "h"));
    let count: f64 = count.parse().map_err(|_| bad())?;
    let at = unit
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(unit.len());
    let many: f64 = if at == 0 {
        1.0
    } else {
        unit[..at].parse().map_err(|_| bad())?
    };
    let secs = match &unit[at..] {
        "s" => 1.0,
        "m" => 60.0,
        "h" | "" => 3600.0,
        "d" => 86_400.0,
        _ => return Err(bad()),
    };
    let gap = secs * many / count;
    if !gap.is_finite() || gap <= 0.0 {
        return Err(bad());
    }
    Ok(Duration::from_secs_f64(gap))
}

pub fn version() -> String {
    let v = env!("CARGO_PKG_VERSION");
    format!(
        "hydra {v} ({}-{}) curl-compatible, rustls\nProtocols: file ftp http https\n\
         Features: AsynchDNS IPv6 Largefile libz parallel-ranges SSL threadsafe UnixSockets",
        std::env::consts::ARCH,
        std::env::consts::OS
    )
}

/// curl's `--help` listing: the common options, or every one.
pub fn help(name: &str, category: &str) -> String {
    const COMMON: &[&str] = &[
        "data",
        "fail",
        "help",
        "include",
        "output",
        "remote-name",
        "silent",
        "upload-file",
        "user",
        "user-agent",
        "verbose",
        "version",
    ];
    let everything = category == "all";
    let row = |o: &table::Opt| {
        let short = o.short.map_or("    ".into(), |c| format!("-{c}, "));
        let left = format!(" {short}--{} {}", o.name, o.arg);
        let refused = match o.class {
            table::Class::Refused => " (not supported)",
            table::Class::Ftp => " (not supported with ftp://)",
            _ => "",
        };
        format!("{:<37} {}{refused}\n", left.trim_end(), o.help)
    };
    let mut out = format!("Usage: {name} [options...] <url>\n");
    if category != "hydra" {
        for o in table::CURL
            .iter()
            .filter(|o| everything || COMMON.contains(&o.name))
        {
            out.push_str(&row(o));
        }
    }
    out.push_str("\nParallel downloads (hydra only):\n");
    let few = ["connections", "mirrors", "checksum", "report"];
    for o in table::HYDRA {
        if everything || category == "hydra" || few.contains(&o.name) {
            out.push_str(&row(o));
        }
    }
    out.push_str(&format!(
        "\nTools: {name} <tool> --help\n  {}\n",
        parse::TOOLS.join(", ")
    ));
    if !everything {
        out.push_str(
            "\nThis is not the full help. Use \"--help all\" for every option, \
             \"--help hydra\" for the ones curl does not have.\n",
        );
    }
    out
}

/// The option table as a clap command, for shell completions.
pub fn command() -> clap::Command {
    let mut cmd = clap::Command::new("hydra")
        .version(env!("CARGO_PKG_VERSION"))
        .about("Transfer URLs with curl's options, large files over several connections")
        .disable_help_flag(true)
        .disable_version_flag(true)
        .arg(
            clap::Arg::new("URL")
                .num_args(0..)
                .value_hint(clap::ValueHint::Url),
        );
    for o in table::all().filter(|o| o.class != table::Class::Refused) {
        let mut arg = clap::Arg::new(o.name).long(o.name).help(o.help);
        if let Some(c) = o.short {
            arg = arg.short(c);
        }
        arg = if o.kind.takes_value() {
            arg.action(clap::ArgAction::Append)
                .value_name(o.arg.trim_matches(['<', '>']))
        } else {
            arg.action(clap::ArgAction::Count)
        };
        cmd = cmd.arg(arg);
    }
    cmd
}
