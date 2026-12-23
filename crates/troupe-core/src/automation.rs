//! Automation mode: the production team keeps a project moving on a clock.
//!
//! A project can be put on automation. Every tick, the director looks at what
//! the project already has (episodes planned, rendered, missing), works out the
//! next piece of work, and either queues it for the person's approval or lets
//! it run, depending on the mode chosen when automation was turned on.
//!
//! Three rules keep automation from becoming a runaway bill:
//!
//! * A run never starts while the previous run automation started is still going.
//! * At most `max_runs_per_day` runs start per day (default 3), and the
//!   project's budget is checked before each one; when the budget is spent, or
//!   a run fails `max_consecutive_failures` times, automation pauses itself and
//!   says why.
//! * `plan_first` mode (the default) never spends on media without a person:
//!   each run stops at a plan and waits for an approval token. Only `go`
//!   mode lets the director proceed on its own, and then only up to the limits.

use chrono::{DateTime, Datelike, Duration, Local, NaiveTime, TimeZone, Timelike, Utc, Weekday};

/// How a person writes a schedule. Same compact grammar as devd:
/// `every 30m`, `every 6h`, `daily 09:30`, `weekdays 09:00`, `mon,wed 18:00`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Spec {
    Every(Duration),
    At { days: Vec<Weekday>, time: NaiveTime },
}

pub const MIN_INTERVAL_MINUTES: i64 = 5;

pub fn parse_spec(text: &str) -> std::result::Result<Spec, String> {
    let bad = |why: &str| format!("`{text}` is not a schedule: {why}. Use `every 30m`, `every 6h`, `daily 09:30`, `weekdays 09:30` or `mon,wed 18:00`");
    let lower = text.trim().to_ascii_lowercase();
    let words: Vec<&str> = lower.split_whitespace().collect();
    if words.len() != 2 {
        return Err(bad("it needs two words"));
    }
    let (first, second) = (words[0], words[1]);
    if first == "every" {
        let split = second.char_indices().last().map(|(i, _)| i).ok_or_else(|| bad("the interval needs a number and a unit, like 30m"))?;
        let (digits, unit) = second.split_at(split);
        let n: i64 = digits.parse().map_err(|_| bad("the interval needs a number, like 30m"))?;
        if n <= 0 {
            return Err(bad("the interval must be more than zero"));
        }
        let interval = match unit {
            "m" => Duration::minutes(n),
            "h" => Duration::hours(n),
            "d" => Duration::days(n),
            _ => return Err(bad("the interval ends in m, h or d")),
        };
        if interval < Duration::minutes(MIN_INTERVAL_MINUTES) {
            return Err(bad(&format!("the shortest interval is {MIN_INTERVAL_MINUTES} minutes")));
        }
        return Ok(Spec::Every(interval));
    }
    let days: Vec<Weekday> = match first {
        "daily" => vec![Weekday::Mon, Weekday::Tue, Weekday::Wed, Weekday::Thu, Weekday::Fri, Weekday::Sat, Weekday::Sun],
        "weekdays" => vec![Weekday::Mon, Weekday::Tue, Weekday::Wed, Weekday::Thu, Weekday::Fri],
        "weekends" => vec![Weekday::Sat, Weekday::Sun],
        other => {
            let mut out = Vec::new();
            for part in other.split(',') {
                let d = match part {
                    "mon" => Weekday::Mon,
                    "tue" => Weekday::Tue,
                    "wed" => Weekday::Wed,
                    "thu" => Weekday::Thu,
                    "fri" => Weekday::Fri,
                    "sat" => Weekday::Sat,
                    "sun" => Weekday::Sun,
                    _ => return Err(bad(&format!("`{part}` is not a day (mon, tue, wed, thu, fri, sat, sun)"))),
                };
                if !out.contains(&d) {
                    out.push(d);
                }
            }
            out
        }
    };
    let mut hm = second.split(':');
    let (h, m) = (hm.next().and_then(|s| s.parse::<u32>().ok()), hm.next().and_then(|s| s.parse::<u32>().ok()));
    let (Some(h), Some(m), None) = (h, m, hm.next()) else {
        return Err(bad("the time looks like 09:30"));
    };
    let time = NaiveTime::from_hms_opt(h, m, 0).ok_or_else(|| bad("the time must be between 00:00 and 23:59"))?;
    Ok(Spec::At { days, time })
}

/// The next time the spec is due after `from`, as RFC 3339 UTC.
pub fn next_after(spec: &Spec, from: DateTime<Local>) -> Option<DateTime<Local>> {
    match spec {
        Spec::Every(interval) => Some(from + *interval),
        Spec::At { days, time } => {
            for offset in 0..=8 {
                let date = (from + Duration::days(offset)).date_naive();
                if !days.contains(&date.weekday()) {
                    continue;
                }
                let Some(candidate) = date.and_time(*time).and_local_timezone(Local).earliest() else { continue };
                if candidate > from {
                    return Some(candidate);
                }
            }
            None
        }
    }
}

pub fn next_due(spec_text: &str, from: DateTime<Local>) -> std::result::Result<String, String> {
    let spec = parse_spec(spec_text)?;
    next_after(&spec, from).map(|d| d.with_timezone(&Utc).to_rfc3339()).ok_or_else(|| format!("`{spec_text}` has no next time"))
}

/// The automation mode: what the director may do without a person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Each run works out a plan and waits for a person's approval (default).
    PlanFirst,
    /// The director goes ahead on its own: produce, render, and only stop at
    /// the limits (budget, runs per day, failures). Publishing is never automatic.
    Go,
}

impl Mode {
    pub fn parse(s: Option<&str>) -> std::result::Result<Mode, String> {
        match s.map(str::trim).unwrap_or("plan_first") {
            "" | "plan_first" | "plan" | "approve" => Ok(Mode::PlanFirst),
            "go" | "auto" => Ok(Mode::Go),
            other => Err(format!("mode must be `plan_first` (a person approves each plan) or `go` (the director proceeds on its own), got `{other}`")),
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::PlanFirst => "plan_first",
            Mode::Go => "go",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(y: i32, m: u32, d: u32, h: u32, min: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(y, m, d, h, min, 0).earliest().unwrap()
    }

    #[test]
    fn schedules_are_read_the_way_a_person_writes_them() {
        assert_eq!(parse_spec("every 30m").unwrap(), Spec::Every(Duration::minutes(30)));
        assert_eq!(parse_spec("every 6h").unwrap(), Spec::Every(Duration::hours(6)));
        assert_eq!(parse_spec("daily 09:30").unwrap(), Spec::At { days: vec![Weekday::Mon, Weekday::Tue, Weekday::Wed, Weekday::Thu, Weekday::Fri, Weekday::Sat, Weekday::Sun], time: NaiveTime::from_hms_opt(9, 30, 0).unwrap() });
        assert_eq!(parse_spec("weekdays 09:00").unwrap(), Spec::At { days: vec![Weekday::Mon, Weekday::Tue, Weekday::Wed, Weekday::Thu, Weekday::Fri], time: NaiveTime::from_hms_opt(9, 0, 0).unwrap() });
        assert!(parse_spec("every 1m").is_err(), "below the minimum interval");
        assert!(parse_spec("someday 9").is_err());
        assert!(parse_spec("daily 25:00").is_err());
        assert!(parse_spec("every").is_err());
        assert!(parse_spec("mon,won 10:00").is_err());
    }

    #[test]
    fn next_due_moves_to_the_next_matching_day() {
        // 2026-12-22 is a Tuesday; weekdays 09:00 from Tuesday 10:00 is Wednesday 09:00.
        let due = next_after(&parse_spec("weekdays 09:00").unwrap(), at(2026, 12, 22, 10, 0)).unwrap();
        assert_eq!(due.weekday(), Weekday::Wed);
        assert_eq!(due.time(), NaiveTime::from_hms_opt(9, 0, 0).unwrap());
        // Daily at 09:30 from 09:30 exactly is tomorrow, not now.
        let d2 = next_after(&parse_spec("daily 09:30").unwrap(), at(2026, 12, 22, 9, 30)).unwrap();
        assert_eq!((d2.day(), d2.hour()), (23, 9));
        // Every 6h from now is 6h later.
        let d3 = next_after(&parse_spec("every 6h").unwrap(), at(2026, 12, 22, 10, 0)).unwrap();
        assert_eq!(d3, at(2026, 12, 22, 16, 0));
    }

    #[test]
    fn modes_parse() {
        assert_eq!(Mode::parse(None).unwrap(), Mode::PlanFirst);
        assert_eq!(Mode::parse(Some("go")).unwrap(), Mode::Go);
        assert_eq!(Mode::parse(Some("plan_first")).unwrap(), Mode::PlanFirst);
        assert!(Mode::parse(Some("yolo")).is_err());
    }
}
