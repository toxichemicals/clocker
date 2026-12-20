/// Formats seconds into an "Elegant" breakdown matching your `since` style:
/// e.g. `3m 2w 2d 12h 1320s` (using 30-day months for duration rollups).
pub fn format_elegant(total_seconds: i64) -> String {
    let mut rem = total_seconds.max(0);

    let month_secs = 30 * 86_400;
    let week_secs = 7 * 86_400;
    let day_secs = 86_400;
    let hour_secs = 3_600;

    let months = rem / month_secs;
    rem %= month_secs;

    let weeks = rem / week_secs;
    rem %= week_secs;

    let days = rem / day_secs;
    rem %= day_secs;

    let hours = rem / hour_secs;
    rem %= hour_secs;

    let seconds = rem;

    let mut parts = Vec::new();
    if months > 0 {
        parts.push(format!("{}m", months));
    }
    if weeks > 0 {
        parts.push(format!("{}w", weeks));
    }
    if days > 0 {
        parts.push(format!("{}d", days));
    }
    if hours > 0 {
        parts.push(format!("{}h", hours));
    }
    if seconds > 0 || parts.is_empty() {
        parts.push(format!("{}s", seconds));
    }
    parts.join(" ")
}

pub fn format_hms(total_seconds: i64) -> String {
    let s = total_seconds.max(0);
    let h = s / 3600;
    let m = (s % 3600) / 60;
    let sec = s % 60;
    format!("{:02}:{:02}:{:02}", h, m, sec)
}

