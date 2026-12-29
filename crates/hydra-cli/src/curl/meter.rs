//! Progress, speed limits and stall detection for one transfer.

use super::{Fail, Say};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Show {
    Nothing,
    Table,
    Bar,
}

pub struct Meter {
    say: Arc<Say>,
    pub show: Show,
    started: Instant,
    pub down: u64,
    pub up: u64,
    pub total_down: Option<u64>,
    pub total_up: Option<u64>,
    /// Bytes per second, 0 for unlimited.
    pub rate: u64,
    /// `--speed-limit` and `--speed-time`.
    pub floor: Option<(u64, Duration)>,
    slow_since: Option<Instant>,
    window: VecDeque<(Instant, u64)>,
    drawn: Option<Instant>,
}

const HEADER: &str = "  % Total    % Received % Xferd  Average Speed   Time    Time     Time  Current\n\
                      \u{20}                                Dload  Upload   Total   Spent    Left  Speed\n";

impl Meter {
    pub fn new(say: Arc<Say>, show: Show) -> Meter {
        Meter {
            say,
            show,
            started: Instant::now(),
            down: 0,
            up: 0,
            total_down: None,
            total_up: None,
            rate: 0,
            floor: None,
            slow_since: None,
            window: VecDeque::new(),
            drawn: None,
        }
    }

    pub async fn sent(&mut self, n: u64) -> Result<(), Fail> {
        self.up += n;
        self.pace(self.up).await;
        self.tick()
    }

    pub async fn received(&mut self, n: u64) -> Result<(), Fail> {
        self.down += n;
        self.pace(self.down).await;
        self.tick()
    }

    async fn pace(&self, moved: u64) {
        if self.rate == 0 {
            return;
        }
        let due = Duration::from_secs_f64(moved as f64 / self.rate as f64);
        if let Some(early) = due.checked_sub(self.started.elapsed()) {
            tokio::time::sleep(early).await;
        }
    }

    /// Called at least once a second while a transfer runs.
    pub fn tick(&mut self) -> Result<(), Fail> {
        let now = Instant::now();
        if self
            .window
            .back()
            .is_none_or(|(at, _)| now - *at >= Duration::from_millis(500))
        {
            let before = self.window.back().map_or(now, |s| s.0);
            self.window.push_back((now, self.down + self.up));
            if self.window.len() > 10 {
                self.window.pop_front();
            }
            self.check_floor(before, now)?;
        }
        if self.show != Show::Nothing
            && self
                .drawn
                .is_none_or(|at| now - at >= Duration::from_secs(1))
        {
            self.draw(now);
        }
        Ok(())
    }

    fn current(&self) -> u64 {
        match (self.window.front(), self.window.back()) {
            (Some((a, x)), Some((b, y))) if b > a => {
                ((y - x) as f64 / (*b - *a).as_secs_f64()) as u64
            }
            _ => self.average(self.down + self.up),
        }
    }

    fn average(&self, moved: u64) -> u64 {
        (moved as f64 / self.started.elapsed().as_secs_f64().max(1e-6)) as u64
    }

    /// `before` is when the previous sample was taken: a window found slow now
    /// has been slow since then.
    fn check_floor(&mut self, before: Instant, now: Instant) -> Result<(), Fail> {
        let Some((floor, patience)) = self.floor else {
            return Ok(());
        };
        if self.window.len() < 2 || self.current() >= floor {
            self.slow_since = None;
            return Ok(());
        }
        let since = *self.slow_since.get_or_insert(before);
        if now - since >= patience {
            return Err(Fail::new(
                28,
                format!(
                    "Operation too slow. Less than {floor} bytes/sec transferred the last {} seconds",
                    patience.as_secs()
                ),
            ));
        }
        Ok(())
    }

    fn draw(&mut self, now: Instant) {
        let first = self.drawn.replace(now).is_none();
        if self.show == Show::Bar {
            if let Some(total) = self.total_down.or(self.total_up).filter(|&t| t > 0) {
                let part = ((self.down.max(self.up)) as f64 / total as f64).min(1.0);
                let line = format!(
                    "\r{:<72} {:5.1}%",
                    "#".repeat((part * 72.0) as usize),
                    part * 100.0
                );
                self.say.err(&line);
            }
            return;
        }
        let head = if first { HEADER } else { "" };
        self.say.err(&format!("{head}\r{}", self.row()));
    }

    fn row(&self) -> String {
        let total = self.total_down.unwrap_or(self.down) + self.total_up.unwrap_or(self.up);
        let moved = self.down + self.up;
        let share = |a: u64, b: u64| (a * 100).checked_div(b).unwrap_or(0).min(100);
        let spent = self.started.elapsed().as_secs();
        let speed = self.average(moved);
        let known = self.total_down.is_some() || self.total_up.is_some();
        let whole = known.then(|| total.checked_div(speed)).flatten();
        format!(
            "{:3} {:>5}  {:3} {:>5}  {:3} {:>5}  {:>6} {:>6} {} {} {} {:>5}",
            share(moved, total),
            short(total),
            share(self.down, self.total_down.unwrap_or(self.down)),
            short(self.down),
            share(self.up, self.total_up.unwrap_or(self.up)),
            short(self.up),
            short(self.average(self.down)),
            short(self.average(self.up)),
            clock(whole),
            clock(Some(spent).filter(|&s| s > 0)),
            clock(whole.map(|w| w.saturating_sub(spent)).filter(|&s| s > 0)),
            short(self.current()),
        )
    }

    pub fn finish(&mut self) {
        if self.show != Show::Nothing && (self.drawn.is_some() || self.down + self.up > 0) {
            self.draw(Instant::now());
            self.say.err("\n");
        }
        self.show = Show::Nothing;
    }
}

/// curl's five-column byte count.
fn short(n: u64) -> String {
    const K: u64 = 1024;
    if n < 100_000 {
        return n.to_string();
    }
    for (unit, suffix, bigger) in [
        (K, 'k', K * K),
        (K * K, 'M', K * K * K),
        (K * K * K, 'G', u64::MAX),
    ] {
        if n < 10_000 * unit && n < 100 * bigger.min(u64::MAX / 100) {
            if unit > K && n < 100 * unit {
                return format!("{}.{}{suffix}", n / unit, n % unit * 10 / unit);
            }
            return format!("{}{suffix}", n / unit);
        }
    }
    format!("{}T", n >> 40)
}

fn clock(seconds: Option<u64>) -> String {
    match seconds {
        None => "--:--:--".into(),
        Some(s) if s < 100 * 3600 => format!("{:2}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60),
        Some(s) => format!("{:3}d {:02}h", s / 86400, s / 3600 % 24),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_and_clocks_keep_their_columns() {
        for (n, want) in [
            (99_999, "99999"),
            (100_000, "97k"),
            (5 << 20, "5120k"),
            (15 << 20, "15.0M"),
            (150 << 20, "150M"),
            (15 << 30, "15.0G"),
        ] {
            assert_eq!(short(n), want);
        }
        assert_eq!(clock(Some(3725)), " 1:02:05");
        assert_eq!(clock(None), "--:--:--");
        assert_eq!(clock(Some(200 * 3600)), "  8d 08h");
    }

    #[tokio::test]
    async fn a_stalled_transfer_fails_after_the_speed_time() {
        let mut m = Meter::new(Arc::new(Say::quiet()), Show::Nothing);
        m.floor = Some((1000, Duration::from_millis(600)));
        let began = Instant::now();
        let e = loop {
            if let Err(e) = m.tick() {
                break e;
            }
            assert!(began.elapsed() < Duration::from_secs(5));
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        assert_eq!(e.code, 28);
    }

    #[test]
    fn silence_is_counted_from_when_it_began() {
        let mut m = Meter::new(Arc::new(Say::quiet()), Show::Nothing);
        m.floor = Some((1000, Duration::from_millis(600)));
        m.tick().unwrap();
        std::thread::sleep(Duration::from_millis(700));
        assert_eq!(m.tick().unwrap_err().code, 28);
    }

    #[tokio::test]
    async fn a_rate_limit_paces_the_bytes() {
        let mut m = Meter::new(Arc::new(Say::quiet()), Show::Nothing);
        m.rate = 100_000;
        let began = Instant::now();
        m.received(20_000).await.unwrap();
        assert!(began.elapsed() >= Duration::from_millis(190));
    }
}
