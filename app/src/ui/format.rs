use std::time::SystemTime;

pub const MIB: u64 = 1024 * 1024;

pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

pub fn day_key(ts: i64) -> i64 {
    ts.div_euclid(86_400)
}

// Howard Hinnant's civil-from-days algorithm (UTC, pure Rust).
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year, m as u32, d as u32)
}

pub fn month_abbr(month: u32) -> &'static str {
    match month {
        1 => "Jan",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "May",
        6 => "Jun",
        7 => "Jul",
        8 => "Aug",
        9 => "Sep",
        10 => "Oct",
        11 => "Nov",
        _ => "Dec",
    }
}

pub fn format_time_hhmm(ts: i64) -> String {
    if ts <= 0 {
        return String::new();
    }
    let secs = ts.rem_euclid(86_400);
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    format!("{h:02}:{m:02}")
}

pub fn format_sidebar_date(ts: i64, now_ts: i64) -> String {
    if ts <= 0 {
        return String::new();
    }
    let d = day_key(ts);
    let today = day_key(now_ts);
    if d == today {
        format_time_hhmm(ts)
    } else if d == today - 1 {
        "Yesterday".to_owned()
    } else {
        let (_, m, day) = civil_from_days(d);
        format!("{} {day}", month_abbr(m))
    }
}

pub fn format_divider_date(ts: i64, now_ts: i64) -> String {
    if ts <= 0 {
        return String::new();
    }
    let d = day_key(ts);
    let today = day_key(now_ts);
    if d == today {
        "Today".to_owned()
    } else if d == today - 1 {
        "Yesterday".to_owned()
    } else {
        let (y, m, day) = civil_from_days(d);
        format!("{} {day}, {y}", month_abbr(m))
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const KIB: u64 = 1024;
    if bytes < KIB {
        format!("{bytes} B")
    } else if bytes < MIB {
        format!("{:.1} KiB", bytes as f64 / KIB as f64)
    } else {
        format!("{:.1} MiB", bytes as f64 / MIB as f64)
    }
}

pub fn initials(title: &str) -> String {
    let mut out = String::new();
    for word in title.split_whitespace() {
        if let Some(ch) = word.chars().find(|c| c.is_alphanumeric()) {
            for upper in ch.to_uppercase() {
                out.push(upper);
            }
            if out.chars().count() >= 2 {
                break;
            }
        }
    }
    if out.is_empty() {
        "#".to_owned()
    } else {
        out.chars().take(2).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_bytes_and_initials_cover_edge_cases() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(42), "42 B");
        assert_eq!(format_bytes(1024), "1.0 KiB");
        assert_eq!(format_bytes(2560), "2.5 KiB");
        assert_eq!(format_bytes(2 * MIB + MIB / 2), "2.5 MiB");
        assert_eq!(initials("Garden Planning"), "GP");
        assert_eq!(initials("Alice"), "A");
        assert_eq!(initials("..."), "#");
        assert_eq!(initials("   "), "#");
    }

    #[test]
    fn dates_and_times_format_deterministically() {
        // 2025-01-15 14:30 UTC
        let ts = 1_736_951_400;
        assert_eq!(format_time_hhmm(0), "");
        assert_eq!(format_time_hhmm(ts), "14:30");
        assert_eq!(format_sidebar_date(ts, ts + 60), "14:30");
        assert_eq!(format_sidebar_date(ts - 86_400, ts), "Yesterday");
        assert_eq!(format_sidebar_date(ts - 3 * 86_400, ts), "Jan 12");
        assert_eq!(format_divider_date(ts, ts + 60), "Today");
        assert_eq!(format_divider_date(ts - 86_400, ts), "Yesterday");
        assert_eq!(format_divider_date(ts - 3 * 86_400, ts), "Jan 12, 2025");
    }
}
