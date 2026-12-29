//! Dates for `--time-cond` and `If-Modified-Since`.

const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];
const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];

/// Days since 1970-01-01 of a proleptic Gregorian date (Hinnant's algorithm).
fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// An IMF-fixdate.
pub fn http(unix: u64) -> String {
    let total = (unix / 86_400) as i64;
    let z = total + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let month = MONTHS[(m - 1) as usize];
    let s = unix % 86_400;
    format!(
        "{}, {d:02} {}{} {y} {:02}:{:02}:{:02} GMT",
        DAYS[(total % 7) as usize],
        month[..1].to_uppercase(),
        &month[1..],
        s / 3600,
        s / 60 % 60,
        s % 60
    )
}

/// The moment `spec` means: a date expression, or an existing file's own time.
pub fn when(spec: &str) -> Option<u64> {
    parse(spec).or_else(|| {
        let modified = std::fs::metadata(spec).ok()?.modified().ok()?;
        Some(
            modified
                .duration_since(std::time::UNIX_EPOCH)
                .ok()?
                .as_secs(),
        )
    })
}

/// `12 Dec 2024 10:00:00 GMT`, `2024-12-12 10:00`, `20241212`, in any order.
fn parse(spec: &str) -> Option<u64> {
    let (mut y, mut m, mut d) = (None, None, None);
    let (mut clock, mut zone) = (0i64, 0i64);
    let spec: String = spec
        .char_indices()
        .map(|(i, c)| match c {
            ',' => ' ',
            'T' if i > 0 && spec.as_bytes()[i - 1].is_ascii_digit() => ' ',
            c => c,
        })
        .collect();
    for word in spec.split_whitespace() {
        let lower = word.trim_end_matches('Z').to_ascii_lowercase();
        let numbers: Option<Vec<i64>> = lower.split([':', '-']).map(|n| n.parse().ok()).collect();
        if let Some(i) = MONTHS
            .iter()
            .position(|n| lower.len() >= 3 && lower.starts_with(n))
        {
            m = Some(i as i64 + 1);
        } else if lower.contains(':') {
            let n = numbers?;
            if n.len() > 3 || n[0] > 23 || n[1] > 59 || n.get(2).is_some_and(|&s| s > 60) {
                return None;
            }
            clock = n[0] * 3600 + n[1] * 60 + n.get(2).unwrap_or(&0);
        } else if let Some(offset) = word.strip_prefix(['+', '-']).filter(|_| y.is_some()) {
            let n: i64 = offset.parse().ok().filter(|_| offset.len() == 4)?;
            let secs = (n / 100) * 3600 + (n % 100) * 60;
            zone = if word.starts_with('-') { -secs } else { secs };
        } else if let Some([a, b, c]) = numbers.as_deref() {
            (y, m, d) = (Some(*a), Some(*b), Some(*c));
        } else if let Some([n]) = numbers.as_deref() {
            match lower.len() {
                8 => (y, m, d) = (Some(n / 10_000), Some(n / 100 % 100), Some(n % 100)),
                4 => y = Some(*n),
                1 | 2 => d = Some(*n),
                _ => return None,
            }
        } else if !matches!(lower.as_str(), "gmt" | "utc" | "")
            && !DAYS
                .iter()
                .any(|n| lower.starts_with(&n.to_ascii_lowercase()))
        {
            return None;
        }
    }
    let (y, m, d) = (y?, m?, d?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    u64::try_from(days(y, m, d) * 86_400 + clock - zone).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_round_trip_in_every_spelling() {
        let t = 1_445_412_480;
        assert_eq!(http(t), "Wed, 21 Oct 2015 07:28:00 GMT");
        for s in [
            "Wed, 21 Oct 2015 07:28:00 GMT",
            "21 October 2015 07:28",
            "2015-10-21 07:28:00",
            "2015-10-21T07:28:00Z",
            "Oct 21 2015 09:28 +0200",
        ] {
            assert_eq!(parse(s), Some(t), "{s}");
        }
        assert_eq!(parse("20151021"), Some(1_445_385_600));
        assert_eq!(http(951_782_400), "Tue, 29 Feb 2000 00:00:00 GMT");
    }

    #[test]
    fn nonsense_is_not_a_date_but_a_file_is() {
        for s in ["", "soon", "99 Foo 2020", "2020-13-01", "1 Jan 2020 25:00"] {
            assert_eq!(parse(s), None, "{s}");
        }
        let f = tempfile::NamedTempFile::new().unwrap();
        assert!(when(f.path().to_str().unwrap()).is_some_and(|t| t > 1_600_000_000));
    }
}
