//! `--write-out`: what a finished transfer reports about itself.

use super::fetch::Info;
use super::parse::read_input;
use super::{Fail, Say};
use std::io::Write;

const NAMES: &[&str] = &[
    "content_type",
    "conn_id",
    "errormsg",
    "exitcode",
    "filename_effective",
    "ftp_entry_path",
    "http_code",
    "http_connect",
    "http_version",
    "local_ip",
    "local_port",
    "method",
    "num_certs",
    "num_connects",
    "num_headers",
    "num_redirects",
    "num_retries",
    "proxy_ssl_verify_result",
    "proxy_used",
    "redirect_url",
    "referer",
    "remote_ip",
    "remote_port",
    "response_code",
    "scheme",
    "size_download",
    "size_header",
    "size_request",
    "size_upload",
    "speed_download",
    "speed_upload",
    "ssl_verify_result",
    "time_appconnect",
    "time_connect",
    "time_namelookup",
    "time_pretransfer",
    "time_redirect",
    "time_starttransfer",
    "time_total",
    "url",
    "url_effective",
    "urlnum",
    "xfer_id",
];

/// The names whose JSON form is a number.
fn numeric(name: &str) -> bool {
    ["num_", "size_", "speed_", "time_", "http_co"]
        .iter()
        .any(|p| name.starts_with(p))
        || matches!(
            name,
            "conn_id"
                | "exitcode"
                | "local_port"
                | "remote_port"
                | "response_code"
                | "urlnum"
                | "xfer_id"
                | "ssl_verify_result"
                | "proxy_ssl_verify_result"
                | "proxy_used"
        )
}

pub fn value(info: &Info, name: &str) -> Option<String> {
    let secs = |d: std::time::Duration| format!("{:.6}", d.as_secs_f64());
    let port = |a: Option<std::net::SocketAddr>| a.map_or(0, |a| a.port()).to_string();
    let ip = |a: Option<std::net::SocketAddr>| a.map_or(String::new(), |a| a.ip().to_string());
    let speed = |n: u64| (n as f64 / info.total.as_secs_f64().max(1e-6)) as u64;
    let head = info.head.as_ref();
    Some(match name {
        "content_type" => head
            .and_then(|h| h.get("content-type"))
            .unwrap_or("")
            .into(),
        "errormsg" => info.error.clone().unwrap_or_default(),
        "exitcode" => info.code.to_string(),
        "filename_effective" => info.file.clone().unwrap_or_default(),
        "ftp_entry_path" => String::new(),
        "http_code" | "response_code" => format!("{:03}", head.map_or(0, |h| h.status)),
        "http_connect" => format!("{:03}", info.connect_code),
        "http_version" => head.map_or("0", |h| h.version).into(),
        "local_ip" => ip(info.local),
        "local_port" => port(info.local),
        "remote_ip" => ip(info.remote),
        "remote_port" => port(info.remote),
        "method" => info.method.clone(),
        "num_certs" | "ssl_verify_result" | "proxy_ssl_verify_result" | "conn_id" => "0".into(),
        "num_connects" => info.connects.to_string(),
        "num_headers" => head.map_or(0, |h| h.fields.len()).to_string(),
        "num_redirects" => info.redirects.to_string(),
        "num_retries" => info.retries.to_string(),
        "proxy_used" => u8::from(info.proxied).to_string(),
        "redirect_url" => info.redirect_url.clone().unwrap_or_default(),
        "referer" => info.referer.clone().unwrap_or_default(),
        "scheme" => info.scheme.clone(),
        "size_download" => info.down.to_string(),
        "size_header" => info.head_bytes.to_string(),
        "size_request" => info.request_bytes.to_string(),
        "size_upload" => info.up.to_string(),
        "speed_download" => speed(info.down).to_string(),
        "speed_upload" => speed(info.up).to_string(),
        "time_appconnect" => secs(info.t_secured),
        "time_connect" => secs(info.t_connect),
        "time_namelookup" => secs(info.t_lookup),
        "time_pretransfer" => secs(info.t_ready),
        "time_redirect" => secs(info.t_redirect),
        "time_starttransfer" => secs(info.t_first),
        "time_total" => secs(info.total),
        "url" => info.url.clone(),
        "url_effective" => info.effective.clone(),
        "urlnum" | "xfer_id" => info.number.to_string(),
        _ => return url_part(info, name),
    })
}

/// `url.host`, `urle.path` and friends: a component of the URL as given, or of
/// the one finally fetched.
fn url_part(info: &Info, name: &str) -> Option<String> {
    let (which, part) = name.split_once('.')?;
    let text = match which {
        "url" => &info.url,
        "urle" => &info.effective,
        _ => return None,
    };
    let loc = super::loc::Loc::parse(text, None).ok()?;
    Some(match part {
        "scheme" => loc.scheme,
        "user" => loc.user.unwrap_or_default(),
        "password" => loc.pass.unwrap_or_default(),
        "host" => loc.host_text(),
        "port" => loc.port.to_string(),
        "path" => loc.path_only().into(),
        "query" => loc.query().unwrap_or("").into(),
        "fragment" => loc.fragment.unwrap_or_default(),
        "options" | "zoneid" => String::new(),
        _ => return None,
    })
}

fn json(info: &Info) -> String {
    let mut map = serde_json::Map::new();
    for name in NAMES {
        let v = value(info, name).unwrap_or_default();
        let v = if v.is_empty() {
            serde_json::Value::Null
        } else if numeric(name) {
            serde_json::from_str(v.trim_start_matches('0')).unwrap_or(0.into())
        } else {
            v.into()
        };
        map.insert((*name).into(), v);
    }
    // A time such as 0.012 lost its leading zero above; put the real numbers in.
    for name in NAMES.iter().filter(|n| n.starts_with("time_")) {
        if let Some(v) = value(info, name).and_then(|v| v.parse::<f64>().ok()) {
            map.insert((*name).into(), v.into());
        }
    }
    map.insert(
        "hydra_version".into(),
        concat!("hydra/", env!("CARGO_PKG_VERSION")).into(),
    );
    serde_json::Value::Object(map).to_string()
}

fn header_json(info: &Info) -> String {
    let mut map = serde_json::Map::new();
    for (name, _) in info.head.iter().flat_map(|h| &h.fields) {
        let name = name.to_ascii_lowercase();
        let values = info.head.as_ref().map(|h| h.all(&name)).unwrap_or_default();
        map.insert(name, values.into());
    }
    serde_json::to_string_pretty(&map).unwrap_or_default()
}

/// Print `format` for a finished transfer.
pub fn print(format: &str, info: &Info, say: &Say) -> Result<(), Fail> {
    let loaded;
    let mut rest = match format.strip_prefix('@') {
        Some(path) => {
            loaded = String::from_utf8_lossy(&read_input(path).map_err(|e| Fail::new(2, e))?)
                .into_owned();
            loaded.as_str()
        }
        None => format,
    };
    let mut out: Box<dyn Write> = Box::new(std::io::stdout());
    let mut text = String::new();
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        if c == '\\' {
            let next = rest.chars().next();
            let known = match next {
                Some('n') => '\n',
                Some('r') => '\r',
                Some('t') => '\t',
                _ => {
                    text.push('\\');
                    continue;
                }
            };
            text.push(known);
            rest = &rest[1..];
            continue;
        }
        if c != '%' {
            text.push(c);
            continue;
        }
        if let Some(r) = rest.strip_prefix('%') {
            text.push('%');
            rest = r;
        } else if let Some((name, r)) = rest.strip_prefix("header{").and_then(|r| r.split_once('}'))
        {
            text.push_str(info.head.as_ref().and_then(|h| h.get(name)).unwrap_or(""));
            rest = r;
        } else if let Some((path, r)) = rest.strip_prefix("output{").and_then(|r| r.split_once('}'))
        {
            let _ = out.write_all(std::mem::take(&mut text).as_bytes());
            let (path, append) = match path.strip_prefix(">>") {
                Some(p) => (p, true),
                None => (path, false),
            };
            let opened = std::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .append(append)
                .truncate(!append)
                .open(path);
            match opened {
                Ok(f) => out = Box::new(f),
                Err(e) => say.warn(&format!("Failed to open {path} for writing: {e}")),
            }
            rest = r;
        } else if let Some((name, r)) = rest.strip_prefix('{').and_then(|r| r.split_once('}')) {
            rest = r;
            match name {
                "stdout" | "stderr" => {
                    let _ = out.write_all(std::mem::take(&mut text).as_bytes());
                    out = if name == "stdout" {
                        Box::new(std::io::stdout())
                    } else {
                        Box::new(std::io::stderr())
                    };
                }
                "onerror" => {
                    if info.code == 0 {
                        break;
                    }
                }
                "json" => text.push_str(&json(info)),
                "header_json" => text.push_str(&header_json(info)),
                "certs" => {}
                name => match value(info, name) {
                    Some(v) => text.push_str(&v),
                    None => say.warn(&format!("unknown --write-out variable: '{name}'")),
                },
            }
        } else {
            text.push('%');
        }
    }
    let _ = out.write_all(text.as_bytes());
    let _ = out.flush();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_has_a_value_and_json_is_well_formed() {
        let mut info = Info {
            url: "http://u:p@h:81/a?b#c".into(),
            ..Info::default()
        };
        for n in NAMES {
            assert!(value(&info, n).is_some(), "{n}");
        }
        assert_eq!(value(&info, "url.port").unwrap(), "81");
        assert_eq!(value(&info, "url.query").unwrap(), "b");
        assert_eq!(value(&info, "no_such"), None);
        info.total = std::time::Duration::from_millis(1500);
        info.down = 3000;
        info.head = Some(super::super::http::Head {
            status: 404,
            version: "1.1",
            ..Default::default()
        });
        let v: serde_json::Value = serde_json::from_str(&json(&info)).unwrap();
        assert_eq!(v["http_code"], 404);
        assert_eq!(v["time_total"], 1.5);
        assert_eq!(v["speed_download"], 2000);
        assert_eq!(v["redirect_url"], serde_json::Value::Null);
    }

    #[test]
    fn an_output_target_receives_the_text_after_it() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("o");
        let info = Info {
            down: 7,
            ..Info::default()
        };
        let fmt = format!(
            "%output{{{0}}}%{{size_download}}\\t%%\\n%output{{>>{0}}}x%{{onerror}}hidden",
            f.display()
        );
        print(&fmt, &info, &Say::quiet()).unwrap();
        assert_eq!(std::fs::read_to_string(f).unwrap(), "7\t%\nx");
    }
}
