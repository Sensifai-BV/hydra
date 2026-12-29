//! Logins: `.netrc` lookup and HTTP Digest answers.

use std::path::{Path, PathBuf};

/// The login a netrc file gives for `host`, `user` narrowing which entry.
pub fn netrc(text: &str, host: &str, user: Option<&str>) -> Option<(String, String)> {
    let mut words = Vec::new();
    let mut in_macro = false;
    for line in text.lines() {
        if in_macro {
            in_macro = !line.trim().is_empty();
            continue;
        }
        let mut rest = line.trim();
        while !rest.is_empty() && !rest.starts_with('#') {
            let (word, tail) = match rest.strip_prefix('"') {
                Some(q) => {
                    let end = q.find('"').unwrap_or(q.len());
                    (&q[..end], q.get(end + 1..).unwrap_or(""))
                }
                None => rest.split_once(char::is_whitespace).unwrap_or((rest, "")),
            };
            if word == "macdef" {
                in_macro = true;
                break;
            }
            words.push(word);
            rest = tail.trim_start();
        }
    }
    let mut it = words.into_iter();
    let mut active = false;
    let (mut login, mut password): (Option<&str>, Option<&str>) = (None, None);
    let settle = |login: Option<&str>, password: Option<&str>| {
        let name = login.or(user)?;
        (user.is_none() || user == Some(name))
            .then(|| (name.to_string(), password.unwrap_or("").to_string()))
    };
    while let Some(w) = it.next() {
        match w {
            "machine" | "default" => {
                if active && (login.is_some() || password.is_some()) {
                    if let Some(hit) = settle(login, password) {
                        return Some(hit);
                    }
                }
                (login, password) = (None, None);
                active = w == "default" || it.next().is_some_and(|m| m.eq_ignore_ascii_case(host));
            }
            "login" => login = it.next(),
            "password" => password = it.next(),
            "account" => {
                it.next();
            }
            _ => {}
        }
    }
    if active && (login.is_some() || password.is_some()) {
        return settle(login, password);
    }
    None
}

pub fn netrc_path(named: Option<&str>) -> Option<PathBuf> {
    if let Some(p) = named {
        return Some(p.into());
    }
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    [".netrc", "_netrc"]
        .into_iter()
        .map(|n| Path::new(&home).join(n))
        .find(|p| p.is_file())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Challenge {
    realm: String,
    nonce: String,
    opaque: Option<String>,
    algorithm: Option<String>,
    qop_auth: bool,
    legacy: bool,
    pub stale: bool,
}

/// The strongest Digest challenge answerable here among `WWW-Authenticate`
/// values.
pub fn digest_challenge(values: &[String]) -> Option<Challenge> {
    let mut found: Vec<Challenge> = values.iter().filter_map(|v| parse_digest(v)).collect();
    found.sort_by_key(|c| {
        !c.algorithm
            .as_deref()
            .is_some_and(|a| a.to_ascii_uppercase().starts_with("SHA-256"))
    });
    found.into_iter().next()
}

fn parse_digest(value: &str) -> Option<Challenge> {
    let at = value.to_ascii_lowercase().find("digest ")?;
    let mut fields = std::collections::HashMap::new();
    let mut rest = value[at + 7..].trim_start();
    while let Some((key, tail)) = rest.split_once('=') {
        let key = key
            .trim()
            .trim_start_matches(',')
            .trim()
            .to_ascii_lowercase();
        if key.contains(' ') {
            break;
        }
        let tail = tail.trim_start();
        let (val, after) = match tail.strip_prefix('"') {
            Some(q) => {
                let mut val = String::new();
                let mut end = q.len();
                let mut chars = q.char_indices();
                while let Some((i, c)) = chars.next() {
                    match c {
                        '\\' => val.extend(chars.next().map(|(_, c)| c)),
                        '"' => {
                            end = i + 1;
                            break;
                        }
                        c => val.push(c),
                    }
                }
                (val, &q[end..])
            }
            None => {
                let end = tail.find(',').unwrap_or(tail.len());
                (tail[..end].trim().to_string(), &tail[end..])
            }
        };
        fields.insert(key, val);
        rest = after.trim_start().trim_start_matches(',').trim_start();
    }
    let algorithm = fields.remove("algorithm");
    let known = algorithm.as_deref().is_none_or(|a| {
        ["MD5", "MD5-SESS", "SHA-256", "SHA-256-SESS"].contains(&a.to_ascii_uppercase().as_str())
    });
    let qop = fields.remove("qop");
    let qop_auth = qop
        .as_deref()
        .is_some_and(|q| q.split(',').any(|q| q.trim().eq_ignore_ascii_case("auth")));
    let legacy = qop.is_none();
    (known && (qop_auth || legacy)).then(|| Challenge {
        realm: fields.remove("realm").unwrap_or_default(),
        nonce: fields.remove("nonce").unwrap_or_default(),
        opaque: fields.remove("opaque"),
        algorithm,
        qop_auth,
        legacy,
        stale: fields
            .remove("stale")
            .is_some_and(|s| s.eq_ignore_ascii_case("true")),
    })
}

impl Challenge {
    /// The `Authorization` value answering this challenge (RFC 7616).
    pub fn answer(
        &self,
        (user, pass): (&str, &str),
        method: &str,
        uri: &str,
        count: u32,
        cnonce: &str,
    ) -> String {
        let name = self
            .algorithm
            .as_deref()
            .unwrap_or("MD5")
            .to_ascii_uppercase();
        let sha = name.starts_with("SHA-256");
        let h = |s: String| -> String {
            use sha2::Digest;
            if sha {
                hya_net::digest::to_lower_hex(&sha2::Sha256::digest(s))
            } else {
                hya_net::digest::to_lower_hex(&md5::Md5::digest(s))
            }
        };
        let (realm, nonce) = (&self.realm, &self.nonce);
        let mut ha1 = h(format!("{user}:{realm}:{pass}"));
        if name.ends_with("-SESS") {
            ha1 = h(format!("{ha1}:{nonce}:{cnonce}"));
        }
        let ha2 = h(format!("{method}:{uri}"));
        let nc = format!("{count:08x}");
        let response = if self.legacy {
            h(format!("{ha1}:{nonce}:{ha2}"))
        } else {
            h(format!("{ha1}:{nonce}:{nc}:{cnonce}:auth:{ha2}"))
        };
        let quoted = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
        let mut out = format!(
            "Digest username=\"{}\", realm=\"{}\", nonce=\"{}\", uri=\"{uri}\"",
            quoted(user),
            quoted(realm),
            quoted(nonce)
        );
        if self.qop_auth {
            out.push_str(&format!(", cnonce=\"{cnonce}\", nc={nc}, qop=auth"));
        }
        out.push_str(&format!(", response=\"{response}\""));
        if let Some(o) = &self.opaque {
            out.push_str(&format!(", opaque=\"{}\"", quoted(o)));
        }
        if let Some(a) = &self.algorithm {
            out.push_str(&format!(", algorithm={a}"));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn netrc_picks_the_machine_the_user_and_the_default() {
        let text = "machine a login u1 password p1\n# note\nmachine a\n login u2\n password \"p 2\"\n\
                    macdef init\nmachine evil login x password y\n\ndefault login anon password me\n";
        let got = |h, u| netrc(text, h, u);
        assert_eq!(got("a", None), Some(("u1".into(), "p1".into())));
        assert_eq!(got("a", Some("u2")), Some(("u2".into(), "p 2".into())));
        assert_eq!(got("evil", None), Some(("anon".into(), "me".into())));
        assert_eq!(netrc("machine a login u password p", "b", None), None);
    }

    #[test]
    fn digest_answers_match_the_rfc_7616_example() {
        let base = "realm=\"http-auth@example.org\", qop=\"auth, auth-int\", \
                    nonce=\"7ypf/xlj9XXwfDPEoM4URrv/xwf94BcCAzFZH4GiTo0v\", \
                    opaque=\"FQhe/qaU925kfnzjCev0ciny7QMkPqMAFRtzCUYo5tdS\"";
        let md5 = format!("Digest {base}, algorithm=MD5");
        let sha = format!("Digest {base}, algorithm=SHA-256");
        let cnonce = "f2/wE4q74E6zIJEtWaHKaf5wv/H5QzzpXusqGemxURZJ";
        let answer = |c: Challenge| {
            c.answer(
                ("Mufasa", "Circle of Life"),
                "GET",
                "/dir/index.html",
                1,
                cnonce,
            )
        };
        let a = answer(digest_challenge(std::slice::from_ref(&md5)).unwrap());
        assert!(
            a.contains("response=\"8ca523f5e9506fed4657c9700eebdbec\""),
            "{a}"
        );
        let a = answer(digest_challenge(&[md5, sha]).unwrap());
        assert!(
            a.contains(
                "response=\"753927fa0e85d155564e2e272a28d1802ca10daf4496794697cf8db5856cb6c1\""
            ),
            "SHA-256 is preferred: {a}"
        );
    }

    #[test]
    fn unanswerable_challenges_are_skipped() {
        for v in [
            "Basic realm=\"x\"",
            "Digest realm=\"x\", algorithm=SHA-512-256",
            "Digest nonce=\"n\", qop=\"auth-int\"",
        ] {
            assert_eq!(digest_challenge(&[v.to_string()]), None, "{v}");
        }
        let c =
            digest_challenge(&["Digest realm=\"a\\\"b\", nonce=\"n\", stale=TRUE".into()]).unwrap();
        assert!(c.stale && c.legacy && c.realm == "a\"b");
    }
}
