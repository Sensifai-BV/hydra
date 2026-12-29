//! Request bodies: posted data, multipart forms and uploads.

use super::parse::{read_input, Op};
use super::Fail;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    Mem(Vec<u8>),
    /// A file, from an offset, sent for this many bytes.
    File(PathBuf, u64, u64),
    Stdin,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Body {
    pub pieces: Vec<Piece>,
    pub content_type: Option<String>,
}

impl Body {
    pub fn bytes(data: Vec<u8>, content_type: &str) -> Body {
        Body {
            pieces: vec![Piece::Mem(data)],
            content_type: Some(content_type.into()),
        }
    }

    /// `None` when the size is only known once stdin ends.
    pub fn len(&self) -> Option<u64> {
        self.pieces.iter().try_fold(0, |sum, p| match p {
            Piece::Mem(m) => Some(sum + m.len() as u64),
            Piece::File(_, _, n) => Some(sum + n),
            Piece::Stdin => None,
        })
    }
}

fn unreadable(path: &str) -> Fail {
    Fail::new(
        26,
        format!("Failed to open/read local data from file/application: {path}"),
    )
}

pub fn upload(path: &str, from: u64) -> Result<Body, Fail> {
    if path == "-" || path == "." {
        return Ok(Body {
            pieces: vec![Piece::Stdin],
            content_type: None,
        });
    }
    let len = std::fs::metadata(path)
        .ok()
        .filter(|m| m.is_file())
        .ok_or_else(|| Fail::new(26, format!("cannot open '{path}'")))?
        .len();
    Ok(Body {
        pieces: vec![Piece::File(
            path.into(),
            from.min(len),
            len.saturating_sub(from),
        )],
        content_type: None,
    })
}

pub fn form(op: &Op) -> Result<Body, Fail> {
    let boundary = boundary();
    let mut pieces = Vec::new();
    let mut mem = Vec::new();
    for (spec, literal) in &op.form {
        let (name, content) = spec
            .split_once('=')
            .ok_or_else(|| Fail::new(2, format!("Illegally formatted input field: {spec}")))?;
        let name = escape(name, op.on("form-escape"));
        for part in parts(content, *literal)? {
            mem.extend(
                format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"").bytes(),
            );
            if let Some(f) = &part.filename {
                mem.extend(format!("; filename=\"{}\"", escape(f, op.on("form-escape"))).bytes());
            }
            if let Some(t) = &part.content_type {
                mem.extend(format!("\r\nContent-Type: {t}").bytes());
            }
            for h in &part.headers {
                mem.extend(format!("\r\n{h}").bytes());
            }
            mem.extend(b"\r\n\r\n");
            match part.source {
                Source::Mem(m) => mem.extend(m),
                Source::File(path, len) => {
                    pieces.push(Piece::Mem(std::mem::take(&mut mem)));
                    pieces.push(Piece::File(path, 0, len));
                }
            }
            mem.extend(b"\r\n");
        }
    }
    mem.extend(format!("--{boundary}--\r\n").bytes());
    pieces.push(Piece::Mem(mem));
    Ok(Body {
        pieces,
        content_type: Some(format!("multipart/form-data; boundary={boundary}")),
    })
}

enum Source {
    Mem(Vec<u8>),
    File(PathBuf, u64),
}

struct Part {
    source: Source,
    filename: Option<String>,
    content_type: Option<String>,
    headers: Vec<String>,
}

fn parts(content: &str, literal: bool) -> Result<Vec<Part>, Fail> {
    let plain = |source| Part {
        source,
        filename: None,
        content_type: None,
        headers: Vec::new(),
    };
    if literal {
        return Ok(vec![plain(Source::Mem(content.as_bytes().to_vec()))]);
    }
    let sigil = content.chars().next().filter(|c| matches!(c, '@' | '<'));
    let mut fields = split_fields(
        &content[sigil.map_or(0, |_| 1)..],
        if sigil == Some('@') { ",;" } else { ";" },
    );
    let mut out: Vec<Part> = Vec::new();
    let mut separator = ',';
    for (text, next) in fields.drain(..) {
        if separator == ';' {
            let (key, value) = text.split_once('=').unwrap_or((&text, ""));
            if let Some(last) = out.last_mut() {
                match key.trim().to_ascii_lowercase().as_str() {
                    "type" => last.content_type = Some(value.into()),
                    "filename" => last.filename = Some(value.into()),
                    "headers" => last.headers.push(value.into()),
                    _ => {
                        return Err(Fail::new(
                            2,
                            format!("unsupported form field option: {text}"),
                        ))
                    }
                }
            }
        } else {
            out.push(match sigil {
                None => plain(Source::Mem(text.into_bytes())),
                Some('<') => plain(Source::Mem(
                    read_input(&text).map_err(|_| unreadable(&text))?,
                )),
                _ => file_part(&text)?,
            });
        }
        separator = next;
    }
    Ok(out)
}

fn file_part(path: &str) -> Result<Part, Fail> {
    let source = if path == "-" {
        Source::Mem(read_input("-").map_err(|_| unreadable("-"))?)
    } else {
        let meta = std::fs::metadata(path).map_err(|_| unreadable(path))?;
        if !meta.is_file() {
            return Err(unreadable(path));
        }
        Source::File(path.into(), meta.len())
    };
    let name = Path::new(path)
        .file_name()
        .map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned());
    Ok(Part {
        source,
        content_type: Some(content_type(&name).into()),
        filename: Some(name),
        headers: Vec::new(),
    })
}

/// Split on any of `separators`, reading `"…"` as one field with `\` escapes.
/// Each field comes with the separator that ended it.
fn split_fields(s: &str, separators: &str) -> Vec<(String, char)> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted => quoted = false,
            '"' if cur.is_empty() || cur.ends_with('=') => quoted = true,
            '\\' if quoted => cur.extend(chars.next()),
            c if !quoted && separators.contains(c) => out.push((std::mem::take(&mut cur), c)),
            c => cur.push(c),
        }
    }
    out.push((cur, '\0'));
    out
}

fn escape(s: &str, backslash: bool) -> String {
    if backslash {
        s.replace('\\', "\\\\").replace('"', "\\\"")
    } else {
        s.replace('"', "%22")
            .replace('\r', "%0D")
            .replace('\n', "%0A")
    }
}

/// The types curl guesses for a file part; anything else is opaque.
fn content_type(name: &str) -> &'static str {
    let ext = name
        .rsplit_once('.')
        .map_or("", |(_, e)| e)
        .to_ascii_lowercase();
    match ext.as_str() {
        "gif" => "image/gif",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "txt" => "text/plain",
        "htm" | "html" => "text/html",
        "pdf" => "application/pdf",
        "xml" => "application/xml",
        _ => "application/octet-stream",
    }
}

/// Unpredictable hex, from the hasher seed the standard library randomises.
pub fn nonce() -> String {
    use std::hash::{BuildHasher, Hasher};
    let word = || {
        std::collections::hash_map::RandomState::new()
            .build_hasher()
            .finish()
    };
    format!("{:016x}{:016x}", word(), word())
}

fn boundary() -> String {
    format!("------------------------{}", &nonce()[..22])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn op(args: &[&str]) -> Op {
        let args: Vec<String> = ["-q"].iter().chain(args).map(|s| s.to_string()).collect();
        super::super::parse::parse(&args).unwrap().ops.remove(0)
    }

    fn text(b: &Body) -> String {
        b.pieces
            .iter()
            .map(|p| match p {
                Piece::Mem(m) => String::from_utf8_lossy(m).into_owned(),
                Piece::File(path, ..) => std::fs::read_to_string(path).unwrap(),
                Piece::Stdin => String::new(),
            })
            .collect()
    }

    #[test]
    fn a_form_carries_fields_files_and_their_options() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("a.txt");
        std::fs::write(&f, "file body").unwrap();
        let file = format!("up=@{};type=text/csv;filename=\"b;c.csv\"", f.display());
        let b = form(&op(&[
            "-F",
            "k=v;type=text/x",
            "-F",
            &file,
            "--form-string",
            "l=@x;y",
            "u",
        ]))
        .unwrap();
        let t = text(&b);
        assert!(
            t.contains("name=\"k\"\r\nContent-Type: text/x\r\n\r\nv\r\n"),
            "{t}"
        );
        assert!(
            t.contains(
                "name=\"up\"; filename=\"b;c.csv\"\r\nContent-Type: text/csv\r\n\r\nfile body\r\n"
            ),
            "{t}"
        );
        assert!(t.contains("name=\"l\"\r\n\r\n@x;y\r\n"), "{t}");
        assert_eq!(b.len(), Some(t.len() as u64));
        let mark = b.content_type.unwrap();
        let mark = mark.rsplit('=').next().unwrap();
        assert!(t.ends_with(&format!("--{mark}--\r\n")));
    }

    #[test]
    fn a_file_read_with_an_angle_bracket_is_a_plain_field() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("v");
        std::fs::write(&f, "inner").unwrap();
        let t = text(&form(&op(&["-F", &format!("k=<{}", f.display()), "u"])).unwrap());
        assert!(t.contains("name=\"k\"\r\n\r\ninner\r\n"), "{t}");
        assert_eq!(form(&op(&["-F", "k=@/no/such", "u"])).unwrap_err().code, 26);
        assert_eq!(form(&op(&["-F", "novalue", "u"])).unwrap_err().code, 2);
    }

    #[test]
    fn an_upload_can_start_partway() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("v");
        std::fs::write(&f, "0123456789").unwrap();
        assert_eq!(upload(f.to_str().unwrap(), 4).unwrap().len(), Some(6));
        assert_eq!(upload("-", 0).unwrap().len(), None);
        assert_eq!(upload("/no/such", 0).unwrap_err().code, 26);
    }
}
