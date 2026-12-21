//! What was changed in Einstellungen lately ("Zuletzt geändert" on the start page: each change
//! with its old and new value and when, an arrow undoes exactly that one) and how often each
//! setting was changed ("Oft gebraucht"). The apps keep it as one text in their settings store
//! ([`Log::text`], [`Log::parse`]); a missing or broken one is simply empty.

use serde::{Deserialize, Serialize};

/// How many changes are kept.
pub const KEPT: usize = 30;
/// Changes of one setting this close together are one change (a slider dragged, a counter
/// tapped five times).
pub const MERGE_MS: u64 = 90_000;

/// One change: the setting, its value before and after (as the app stores it) and as people
/// read them ("Radieren", "Markieren"), and when (unix ms).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub key: String,
    pub old: String,
    pub new: String,
    pub was: String,
    pub now: String,
    pub at: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Log {
    /// Newest first, at most [`KEPT`].
    #[serde(default)]
    pub changes: Vec<Change>,
    /// How often each setting was changed.
    #[serde(default)]
    pub counts: Vec<(String, u32)>,
}

impl Log {
    pub fn parse(text: &str) -> Log {
        serde_json::from_str(text).unwrap_or_default()
    }

    pub fn text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// `key` went from `old` to `new` at `at`. Nothing when they are the same; the newest change
    /// of the same setting a moment ago takes it in (and goes when it is back where it began).
    pub fn record(&mut self, key: &str, old: &str, new: &str, was: &str, now: &str, at: u64) {
        if old == new {
            return;
        }
        if let Some(last) = self.changes.first_mut()
            && last.key == key
            && at.saturating_sub(last.at) < MERGE_MS
        {
            if last.old == new {
                self.changes.remove(0);
            } else {
                last.new = new.to_string();
                last.now = now.to_string();
                last.at = at;
            }
            return;
        }
        self.changes.insert(0, Change { key: key.into(), old: old.into(), new: new.into(), was: was.into(), now: now.into(), at });
        self.changes.truncate(KEPT);
        match self.counts.iter_mut().find(|(k, _)| k == key) {
            Some((_, n)) => *n += 1,
            None => self.counts.push((key.to_string(), 1)),
        }
    }

    /// Takes change `i` out (it was undone): the app sets its `old` value again.
    pub fn undo(&mut self, i: usize) -> Option<Change> {
        (i < self.changes.len()).then(|| self.changes.remove(i))
    }

    /// The settings changed most (then `defaults`), only those `has` keeps, at most `n`.
    pub fn often(&self, has: impl Fn(&str) -> bool, defaults: &[&str], n: usize) -> Vec<String> {
        let mut counted: Vec<&(String, u32)> = self.counts.iter().filter(|(k, c)| *c > 0 && has(k)).collect();
        counted.sort_by(|a, b| b.1.cmp(&a.1));
        let mut out: Vec<String> = counted.into_iter().map(|(k, _)| k.clone()).take(n).collect();
        for d in defaults {
            if out.len() >= n {
                break;
            }
            if has(d) && !out.iter().any(|k| k == d) {
                out.push(d.to_string());
            }
        }
        out
    }
}

/// When, as the start page says it: "gerade eben", "heute", "gestern", "am Montag" (this week),
/// "am 12. Dez." (`offset_min`: the device's time zone, minutes east of UTC).
pub fn when(at_ms: u64, now_ms: u64, offset_min: i32, en: bool) -> String {
    if now_ms.saturating_sub(at_ms) < 60_000 {
        return if en { "just now" } else { "gerade eben" }.into();
    }
    let day = |ms: u64| (ms as i64 / 1000 + offset_min as i64 * 60).div_euclid(86_400);
    let (d, today) = (day(at_ms), day(now_ms));
    match today - d {
        0 => if en { "today" } else { "heute" }.into(),
        1 => if en { "yesterday" } else { "gestern" }.into(),
        2..=6 => {
            // 1970-01-01 was a Thursday.
            let wd = (d + 3).rem_euclid(7) as usize;
            const DE: [&str; 7] = ["Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag", "Sonntag"];
            const EN: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
            if en { format!("on {}", EN[wd]) } else { format!("am {}", DE[wd]) }
        }
        _ => {
            let (_, m, dd) = civil(d);
            const DE: [&str; 12] = ["Jan.", "Feb.", "März", "Apr.", "Mai", "Juni", "Juli", "Aug.", "Sep.", "Okt.", "Nov.", "Dez."];
            const EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
            if en { format!("on {} {dd}", EN[m as usize - 1]) } else { format!("am {dd}. {}", DE[m as usize - 1]) }
        }
    }
}

/// Days since 1970-01-01 → (year, month, day) (H. Hinnant's algorithm).
fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: u64 = 60_000;
    const DAY: u64 = 86_400_000;

    #[test]
    fn changes_come_newest_first_and_thirty_at_most() {
        let mut log = Log::default();
        log.record("pen_button2", "erase", "mark", "Radieren", "Markieren", 1000 * MIN);
        log.record("page_numbers", "0", "1", "Aus", "An", 1010 * MIN);
        assert_eq!(log.changes[0].key, "page_numbers");
        assert_eq!((log.changes[1].was.as_str(), log.changes[1].now.as_str()), ("Radieren", "Markieren"));
        log.record("page_numbers", "1", "1", "An", "An", 1020 * MIN);
        assert_eq!(log.changes.len(), 2, "no change, nothing kept");
        for i in 0..40 {
            log.record(&format!("k{i}"), "0", "1", "Aus", "An", (2000 + i * 10) * MIN);
        }
        assert_eq!(log.changes.len(), KEPT);
        assert_eq!(log.changes[0].key, "k39");
        // Kept as text and read back; a broken one is empty.
        assert_eq!(Log::parse(&log.text()), log);
        assert_eq!(Log::parse("{not json"), Log::default());
        assert_eq!(Log::parse(""), Log::default());
    }

    #[test]
    fn a_slider_dragged_is_one_change_and_back_where_it_began_none() {
        let mut log = Log::default();
        log.record("palm_mm", "30", "31", "30 mm", "31 mm", 0);
        log.record("palm_mm", "31", "32", "31 mm", "32 mm", 2000);
        log.record("palm_mm", "32", "33", "32 mm", "33 mm", 4000);
        assert_eq!(log.changes.len(), 1);
        assert_eq!((log.changes[0].old.as_str(), log.changes[0].new.as_str(), log.changes[0].now.as_str()), ("30", "33", "33 mm"));
        assert_eq!(log.counts, vec![("palm_mm".to_string(), 1)], "one change counted");
        log.record("palm_mm", "33", "30", "33 mm", "30 mm", 6000);
        assert!(log.changes.is_empty(), "back to 30: nothing changed");
        // Much later it is a change of its own.
        log.record("palm_mm", "30", "35", "30 mm", "35 mm", 10 * MIN);
        log.record("palm_mm", "35", "40", "35 mm", "40 mm", 20 * MIN);
        assert_eq!(log.changes.len(), 2);
    }

    #[test]
    fn undo_takes_exactly_that_change_out() {
        let mut log = Log::default();
        log.record("a", "1", "2", "1", "2", 0);
        log.record("b", "x", "y", "x", "y", 5 * MIN);
        log.record("c", "0", "1", "Aus", "An", 10 * MIN);
        let c = log.undo(1).unwrap();
        assert_eq!((c.key.as_str(), c.old.as_str()), ("b", "x"));
        assert_eq!(log.changes.iter().map(|c| c.key.as_str()).collect::<Vec<_>>(), vec!["c", "a"]);
        assert!(log.undo(5).is_none());
    }

    #[test]
    fn often_used_counts_then_fills_from_the_defaults() {
        let mut log = Log::default();
        for i in 0..3 {
            log.record("web_dark", "0", "1", "", "", i * 10 * MIN);
            log.record("web_dark", "1", "0", "", "", i * 10 * MIN + 5 * MIN);
        }
        log.record("paper", "grid", "lines", "", "", 100 * MIN);
        log.record("secret", "a", "b", "", "", 200 * MIN);
        let has = |k: &str| k != "secret";
        assert_eq!(log.often(has, &["pen_only", "paper", "hold_menu"], 4), vec!["web_dark", "paper", "pen_only", "hold_menu"]);
        assert_eq!(Log::default().often(|_| true, &["pen_only", "paper"], 1), vec!["pen_only"]);
    }

    #[test]
    fn when_says_today_yesterday_the_weekday_or_the_date() {
        // Monday, 21 Dec 2026, 14:02 UTC.
        let now = 1_797_861_720_000;
        assert_eq!(when(now - 10_000, now, 0, false), "gerade eben");
        assert_eq!(when(now - 3 * 3_600_000, now, 0, false), "heute");
        assert_eq!(when(now - DAY, now, 0, false), "gestern");
        assert_eq!(when(now - DAY, now, 0, true), "yesterday");
        assert_eq!(when(now - 3 * DAY, now, 60, false), "am Freitag");
        assert_eq!(when(now - 10 * DAY, now, 60, false), "am 11. Dez.");
        assert_eq!(when(now - 10 * DAY, now, 60, true), "on Dec 11");
        // Just before midnight in Berlin it is still "today" there.
        let late = 1_797_893_940_000; // 22:59 UTC = 23:59 in Berlin
        assert_eq!(when(late - 23 * 3_600_000, late, 60, false), "heute");
    }
}
