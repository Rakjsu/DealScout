//! The Steam rate-limit pause (item 85): a 429 with `Retry-After` stops every call to Steam until
//! the time it asked for. The pause lives in memory (checked before each request by the Steam
//! client) and is also saved in the `steam_pause_until` setting, so it survives a restart.

use crate::db::Db;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicI64, AtomicU32, Ordering};

/// Setting that holds the pause end (unix seconds).
pub const SETTING: &str = "steam_pause_until";
/// A pause never lasts longer than this from now, whatever the header (or a changed clock) says.
pub const MAX_PAUSE_SECS: i64 = 15 * 60;
/// Pause when `Retry-After` is missing or unreadable.
pub const DEFAULT_PAUSE_SECS: i64 = 60;

pub fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Days since 1970-01-01 of a civil date (proleptic Gregorian).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Unix seconds of an HTTP date in the IMF-fixdate form ("Wed, 21 Oct 2026 07:28:00 GMT"), the
/// one servers are required to send.
pub fn parse_http_date(s: &str) -> Option<i64> {
    let rest = s.trim().split_once(',')?.1.trim();
    let mut it = rest.split_whitespace();
    let day: i64 = it.next()?.parse().ok()?;
    let mon = it.next()?;
    let month = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]
    .iter()
    .position(|m| m.eq_ignore_ascii_case(mon))? as i64
        + 1;
    let year: i64 = it.next()?.parse().ok()?;
    let mut t = it.next()?.split(':');
    let (h, mi, se): (i64, i64, i64) = (
        t.next()?.parse().ok()?,
        t.next()?.parse().ok()?,
        t.next()?.parse().ok()?,
    );
    if !(1..=31).contains(&day) || h > 23 || mi > 59 || se > 60 || it.next() != Some("GMT") {
        return None;
    }
    Some(days_from_civil(year, month, day) * 86_400 + h * 3600 + mi * 60 + se)
}

/// How many seconds a `Retry-After` asks to wait: whole seconds or an HTTP date. Missing,
/// unreadable or a date already past gives `DEFAULT_PAUSE_SECS`; the result is at most
/// `MAX_PAUSE_SECS` and at least 1.
pub fn retry_after_secs(header: Option<&str>, now: i64) -> i64 {
    let asked = header.map(str::trim).and_then(|h| {
        h.parse::<u64>()
            .ok()
            .map(|s| i64::try_from(s).unwrap_or(i64::MAX))
            .or_else(|| parse_http_date(h).map(|t| t - now))
    });
    match asked {
        Some(s) if s >= 1 => s.min(MAX_PAUSE_SECS),
        _ => DEFAULT_PAUSE_SECS,
    }
}

/// "Pause Steam until T". Cheap to read (one atomic), so every request can check it.
#[derive(Default)]
pub struct SteamPause {
    until: AtomicI64,
    /// How many times a pause was started (a 429 seen), whatever its length.
    hits: AtomicU32,
    persist: OnceLock<Box<dyn Fn(i64) + Send + Sync>>,
}

impl SteamPause {
    /// Called with the new end each time a pause starts (the app saves it in the database).
    pub fn set_persist(&self, f: impl Fn(i64) + Send + Sync + 'static) {
        let _ = self.persist.set(Box::new(f));
    }

    /// Reads a saved pause (a past one is ignored, a far one is cut to `MAX_PAUSE_SECS`).
    pub fn load(&self, db: &Db, now: i64) {
        if let Ok(Some(v)) = db.get_setting(SETTING)
            && let Ok(t) = v.parse::<i64>()
        {
            self.until
                .store(t.min(now + MAX_PAUSE_SECS), Ordering::Release);
        }
    }

    /// How many 429s started or extended a pause so far; a scan compares it before and after a
    /// phase to know Steam throttled it, even when the pause end did not change.
    pub fn hits(&self) -> u32 {
        self.hits.load(Ordering::Acquire)
    }

    /// The end of the pause while it lasts, else None.
    pub fn active(&self, now: i64) -> Option<i64> {
        let t = self.until.load(Ordering::Acquire).min(now + MAX_PAUSE_SECS);
        (t > now).then_some(t)
    }

    /// Starts (or extends) the pause after a 429; returns its end.
    pub fn start(&self, retry_after: Option<&str>, now: i64) -> i64 {
        let until = now + retry_after_secs(retry_after, now);
        self.hits.fetch_add(1, Ordering::AcqRel);
        let prev = self.until.fetch_max(until, Ordering::AcqRel);
        let until = until.max(prev.min(now + MAX_PAUSE_SECS));
        if let Some(f) = self.persist.get() {
            f(until);
        }
        until
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    #[test]
    fn http_date_parses() {
        assert_eq!(parse_http_date("Thu, 01 Jan 1970 00:00:00 GMT"), Some(0));
        assert_eq!(
            parse_http_date("Wed, 21 Oct 2015 07:28:00 GMT"),
            Some(1_445_412_480)
        );
        assert_eq!(parse_http_date("garbage"), None);
        assert_eq!(parse_http_date("Wed, 21 Oct 2015 07:28:00 PST"), None);
    }

    #[test]
    fn retry_after_in_seconds_date_missing_and_huge() {
        assert_eq!(retry_after_secs(Some("120"), NOW), 120);
        assert_eq!(retry_after_secs(Some(" 90 "), NOW), 90);
        let date = "Tue, 15 Jan 2027 08:03:00 GMT"; // 1_800_000_000 + 180 s
        assert_eq!(parse_http_date(date), Some(NOW + 180));
        assert_eq!(retry_after_secs(Some(date), NOW), 180);
        assert_eq!(retry_after_secs(None, NOW), DEFAULT_PAUSE_SECS);
        assert_eq!(retry_after_secs(Some("soon"), NOW), DEFAULT_PAUSE_SECS);
        // A date already past is no use: the floor applies.
        assert_eq!(
            retry_after_secs(Some("Thu, 01 Jan 1970 00:00:00 GMT"), NOW),
            DEFAULT_PAUSE_SECS
        );
        assert_eq!(retry_after_secs(Some("99999999999"), NOW), MAX_PAUSE_SECS);
        assert_eq!(
            retry_after_secs(Some("99999999999999999999999"), NOW),
            DEFAULT_PAUSE_SECS
        );
    }

    #[test]
    fn pause_blocks_until_it_ends_and_never_beyond_the_cap() {
        let p = SteamPause::default();
        assert_eq!(p.active(NOW), None);
        let until = p.start(Some("100"), NOW);
        assert_eq!(until, NOW + 100);
        assert_eq!(p.active(NOW + 99), Some(NOW + 100));
        assert_eq!(p.active(NOW + 100), None);
        // A clock that jumped back must not turn 100 s into hours.
        let p = SteamPause::default();
        p.until.store(NOW + 10_000_000, Ordering::Release);
        assert_eq!(p.active(NOW), Some(NOW + MAX_PAUSE_SECS));
    }

    #[test]
    fn a_shorter_pause_does_not_shorten_a_running_one() {
        let p = SteamPause::default();
        p.start(Some("600"), NOW);
        assert_eq!(p.start(Some("60"), NOW + 10), NOW + 600);
        assert_eq!(p.hits(), 2);
    }

    #[test]
    fn saved_pause_survives_a_restart_but_a_past_one_is_ignored() {
        let db = Db::open_in_memory().unwrap();
        let p = SteamPause::default();
        let saved = std::sync::Arc::new(AtomicI64::new(0));
        let s2 = saved.clone();
        p.set_persist(move |t| s2.store(t, Ordering::Release));
        let until = p.start(Some("300"), NOW);
        assert_eq!(saved.load(Ordering::Acquire), until);
        db.set_setting(SETTING, &until.to_string()).unwrap();
        let q = SteamPause::default();
        q.load(&db, NOW + 5);
        assert_eq!(q.active(NOW + 5), Some(until));
        let r = SteamPause::default();
        r.load(&db, until + 1);
        assert_eq!(r.active(until + 1), None);
        // Absurdly far in the future: cut.
        db.set_setting(SETTING, &(NOW + 99_999_999).to_string())
            .unwrap();
        let t = SteamPause::default();
        t.load(&db, NOW);
        assert_eq!(t.active(NOW), Some(NOW + MAX_PAUSE_SECS));
    }
}
