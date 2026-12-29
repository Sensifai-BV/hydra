//! The bridge to hydra's parallel engine: which curl options it understands,
//! and how one download is handed to it.

use super::parse::{Op, Out};
use super::table::{self, Class};
use crate::{cli, download};
use clap::Parser;
use hya_net::Proxy;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Options that ask for something only the engine does, so the whole command
/// goes to it.
const ENGINE_ONLY: &[&str] = &[
    "mirrors",
    "adaptive",
    "checksum",
    "print-checksum",
    "report",
    "preview",
    "no-save",
    "sort-by-type",
    "emit-manifest",
    "chunk-digests",
    "chunk-size",
    "logfile",
    "metalink",
    "metalink-file",
    "metalink-location",
    "metalink-language",
    "metalink-os",
    "metalink-version",
    "metalink-preferred-protocol",
];

/// Options that only describe the terminal or the choice of HTTP version, and
/// so ask nothing of the engine.
const NOTHING_TO_DO: &[&str] = &[
    "location",
    "location-trusted",
    "fail",
    "fail-with-body",
    "basic",
    "anyauth",
    "proxy-basic",
    "proxy-anyauth",
    "http1.1",
    "globoff",
    "progress-bar",
    "remote-name-all",
    "compressed",
    "tlsv1",
    "tlsv1.0",
    "tlsv1.1",
    "tlsv1.2",
    "tls-max",
    "fail-early",
    "disable",
    "input-file",
    "remove-on-error",
    "retry-all-errors",
    "retry-connrefused",
    "retry-delay",
    "retry-max-time",
    "path-as-is",
    "proxy-user",
    "compat",
];

/// Options whose engine spelling is the same word with the same value.
const SAME: &[&str] = &[
    "mirrors",
    "adaptive",
    "polite",
    "checksum",
    "print-checksum",
    "preview",
    "no-save",
    "sort-by-type",
    "emit-manifest",
    "chunk-digests",
    "chunk-size",
    "logfile",
    "metalink-file",
    "metalink-location",
    "metalink-language",
    "metalink-os",
    "metalink-version",
    "metalink-preferred-protocol",
    "no-follow-metalink",
    "max-total-connections",
    "cookies-from-browser",
    "header",
    "user-agent",
    "user",
    "cookie",
    "junk-session-cookies",
    "limit-rate",
    "connect-timeout",
    "max-filesize",
    "max-redirs",
    "insecure",
    "ipv4",
    "ipv6",
    "create-dirs",
    "output-dir",
    "no-clobber",
    "remote-time",
    "range",
    "etag-save",
    "etag-compare",
    "show-error",
    "parallel",
    "parallel-max",
];

pub fn refused_with_ftp(name: &str) -> bool {
    table::by_name(name).is_some_and(|o| o.class == Class::Ftp)
}

pub fn wanted(op: &Op) -> bool {
    op.given().any(|n| ENGINE_ONLY.contains(&n))
}

/// The engine's own command line for these options, without the URLs.
pub fn argv(op: &Op) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let body = op.data.is_some() || !op.form.is_empty() || !op.uploads.is_empty();
    if body {
        return Err("request bodies cannot be combined with parallel-download options".into());
    }
    let mut given: Vec<&'static str> = op.given().collect();
    given.sort_unstable();
    for name in given {
        let opt = table::by_name(name).ok_or_else(|| format!("--{name}: unknown"))?;
        if SAME.contains(&name) {
            for v in values(op, opt) {
                out.push(format!("--{name}"));
                out.extend(v);
            }
            continue;
        }
        let last = op.get(name).unwrap_or("").to_string();
        match name {
            "connections" => out.extend(["--max-connection-per-server".into(), last]),
            "report" => out.push("--json".into()),
            "silent" => out.push("--quiet".into()),
            "no-progress-meter" => out.push("--no-progress".into()),
            "verbose" => out.push("--verbose".into()),
            "include" => out.push("--server-response".into()),
            "head" => out.push("--spider".into()),
            "remote-header-name" => out.push("--content-disposition".into()),
            "referer" => {
                let r = last.trim_end_matches(";auto");
                out.extend(["--header".into(), format!("Referer: {r}")]);
            }
            "continue-at" if last == "-" => out.push("--continue".into()),
            "continue-at" => out.extend(["--continue".into(), "--start-pos".into(), last]),
            "retry" => {
                let tries = last.parse::<u32>().unwrap_or(0).saturating_add(1);
                out.extend(["--tries".into(), tries.to_string()]);
            }
            "cookie-jar" if last == "-" => {
                return Err("-c - cannot be combined with parallel-download options".into())
            }
            "cookie-jar" => out.extend([
                "--save-cookies".into(),
                last,
                "--keep-session-cookies".into(),
            ]),
            "metalink" => {}
            n if NOTHING_TO_DO.contains(&n) || matches!(opt.class, Class::Inert | Class::Ftp) => {}
            n => {
                return Err(format!(
                    "--{n} cannot be combined with parallel-download options"
                ))
            }
        }
    }
    match op.proxy.as_deref() {
        Some("") => out.push("--no-proxy".into()),
        Some(p) => out.extend(["--proxy".into(), p.into()]),
        None => {}
    }
    Ok(out)
}

fn values(op: &Op, opt: &table::Opt) -> Vec<Option<String>> {
    if !opt.kind.takes_value() {
        return vec![None];
    }
    let all = op.all(opt.name);
    let repeats = matches!(opt.name, "header");
    let from = if repeats {
        0
    } else {
        all.len().saturating_sub(1)
    };
    all[from..].iter().cloned().map(Some).collect()
}

/// The full command line when the engine takes the whole job.
pub fn whole_command(op: &Op, urls: &[String]) -> Result<Vec<String>, String> {
    let mut out = argv(op)?;
    if let Some(Out::File(f)) = op.outs.first() {
        if f == "-" {
            out.push("--stdout".into());
        } else {
            out.extend(["--output".into(), f.clone()]);
        }
    }
    let replaces = !op.outs.is_empty() && !op.on("no-clobber") && op.get("continue-at").is_none();
    if replaces {
        out.push("--force".into());
    }
    if op.outs.len() > 1 && op.outs.iter().any(|o| *o != Out::Remote) {
        return Err("name one output, or use -O, with parallel-download options".into());
    }
    if op.on("metalink") {
        let [doc] = urls else {
            return Err("--metalink takes one document".into());
        };
        out.extend(["--metalink".into(), doc.clone()]);
    } else {
        out.push("--".into());
        out.extend(urls.iter().cloned());
    }
    Ok(out)
}

pub struct Download<'a> {
    pub url: String,
    /// `-` for stdout.
    pub path: &'a Path,
    pub headers: Vec<String>,
    pub proxy: Option<&'a Proxy>,
    pub show: bool,
}

pub struct Done {
    pub size: u64,
    pub connections: usize,
}

/// Fetch one object with as many connections as pay for themselves.
pub async fn download(
    op: &Op,
    d: Download<'_>,
    cancel: &AtomicBool,
    running: &AtomicBool,
    described: Arc<tokio::sync::Notify>,
) -> Result<Done, String> {
    let mut args = vec!["hydra".to_string()];
    let mut keep = |name: &str, engine: &str| {
        if let Some(v) = op.get(name) {
            args.extend([engine.to_string(), v.to_string()]);
        }
    };
    keep("connections", "--max-connection-per-server");
    keep("max-total-connections", "--max-total-connections");
    keep("limit-rate", "--limit-rate");
    keep("connect-timeout", "--connect-timeout");
    keep("user-agent", "--user-agent");
    for flag in ["polite", "insecure", "ipv4", "ipv6"] {
        if op.on(flag) {
            args.push(format!("--{flag}"));
        }
    }
    let args = cli::Cli::try_parse_from(args).map_err(|e| e.to_string())?;
    let stop = Arc::new(AtomicBool::new(false));
    let mut job = download::Job::from_cli(&args, vec![d.url], &stop)?;
    job.headers = d.headers;
    job.to_stdout = d.path == Path::new("-");
    job.output = (!job.to_stdout).then(|| d.path.to_path_buf());
    job.force = true;
    job.quiet = !d.show;
    job.no_progress = !d.show;
    job.follow_metalink = false;
    job.described = Some(described);
    job.proxy = d.proxy.map(proxy_text);
    job.no_proxy = d.proxy.is_none();
    if op.get("continue-at") == Some("-") {
        job.resume = true;
        job.force = false;
    }
    running.store(true, Ordering::Relaxed);
    let run = download::run_file(job);
    tokio::pin!(run);
    let done = loop {
        tokio::select! {
            o = &mut run => break o,
            () = tokio::time::sleep(Duration::from_millis(100)) => {
                if cancel.load(Ordering::Relaxed) {
                    stop.store(true, Ordering::Relaxed);
                }
            }
        }
    };
    running.store(false, Ordering::Relaxed);
    if done.ok {
        Ok(Done {
            size: done.size,
            connections: done.connections,
        })
    } else {
        Err(done
            .note
            .unwrap_or_else(|| "the download did not finish".into()))
    }
}

fn proxy_text(p: &Proxy) -> String {
    let host = if p.host.contains(':') {
        format!("[{}]", p.host)
    } else {
        p.host.clone()
    };
    let login = match (&p.username, &p.password) {
        (Some(u), Some(w)) => format!("{u}:{w}@"),
        (Some(u), None) => format!("{u}@"),
        _ => String::new(),
    };
    format!("{}://{login}{host}:{}", p.kind.as_str(), p.port)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn op(line: &str) -> Op {
        let args: Vec<String> = ["-q"]
            .into_iter()
            .chain(line.split(' '))
            .map(str::to_string)
            .collect();
        super::super::parse::parse(&args).unwrap().ops.remove(0)
    }

    #[test]
    fn curl_spellings_reach_the_engine_and_its_parser_accepts_them() {
        let o = op("--mirrors -sSfL -A me -H a:1 -H b:2 -x p:1 --connections 6 --retry 2 -o f http://a/f http://b/f");
        let args = whole_command(&o, &o.urls).unwrap();
        let c = cli::Cli::try_parse_from(["hydra".to_string()].into_iter().chain(args)).unwrap();
        assert!(c.mirrors && c.quiet && c.show_error);
        assert_eq!(c.connections, Some(6));
        assert_eq!(c.tries, 3);
        assert_eq!(c.headers, ["a:1", "b:2"]);
        assert_eq!(c.output.as_deref(), Some(Path::new("f")));
        assert_eq!(c.proxy.as_deref(), Some("p:1"));
        assert_eq!(c.urls.len(), 2);
    }

    #[test]
    fn a_named_output_is_replaced_the_way_curl_replaces_it() {
        let line = |l: &str| whole_command(&op(l), &[]).unwrap();
        let forces = |l: &str| line(l).contains(&"--force".to_string());
        assert!(forces("--print-checksum -o f http://a"));
        assert!(!forces("--print-checksum http://a"));
        assert!(!forces("--print-checksum --no-clobber -o f http://a"));
        let resumed = line("--print-checksum -C 50 -o f http://a");
        assert_eq!(resumed[..3], ["--continue", "--start-pos", "50"]);
        assert!(!resumed.contains(&"--force".to_string()));
    }

    #[test]
    fn every_shared_spelling_exists_on_both_sides() {
        use clap::CommandFactory;
        let cmd = cli::Cli::command();
        for name in SAME {
            let ours = table::by_name(name).unwrap_or_else(|| panic!("{name} is not in the table"));
            let theirs = cmd
                .get_arguments()
                .find(|a| a.get_long() == Some(name))
                .unwrap_or_else(|| panic!("{name} is not an engine option"));
            let takes = theirs.get_action().takes_values();
            assert_eq!(takes, ours.kind.takes_value(), "{name}");
        }
        for name in ENGINE_ONLY.iter().chain(NOTHING_TO_DO) {
            assert!(table::by_name(name).is_some(), "{name}");
        }
    }

    #[test]
    fn what_the_engine_cannot_do_is_said_not_dropped() {
        for line in [
            "--mirrors -d x http://a",
            "--mirrors --resolve a:80:1.1.1.1 http://a",
            "--checksum md5:0 -X PUT http://a",
        ] {
            assert!(argv(&op(line)).is_err(), "{line}");
        }
        assert!(whole_command(&op("--mirrors -o a -o b http://a http://b"), &[]).is_err());
        assert!(refused_with_ftp("quote") && !refused_with_ftp("silent"));
        assert!(wanted(&op("--checksum md5:0 http://a")) && !wanted(&op("-O http://a")));
    }

    #[test]
    fn a_proxy_survives_being_written_out() {
        for text in ["socks5://u:p@h:1", "http://h:3128", "http://[::1]:8080"] {
            assert_eq!(proxy_text(&Proxy::parse(text).unwrap()), text);
        }
    }
}
