use chrono::{DateTime, Datelike, Local, Timelike};
use regex::{Captures, Regex};
use std::sync::LazyLock;

const MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September", "October",
    "November", "December",
];
const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

/// Date format with tokens `YYYY MM DD HH mm ss dddd MMMM [literal]`.
pub fn format_date(d: &DateTime<Local>, f: &str) -> String {
    static R: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\[([^\]]*)\]|YYYY|YY|MMMM|MMM|MM|M|dddd|ddd|DD|D|HH|H|hh|h|mm|m|ss|s|WW|A|a").unwrap()
    });
    let short = |s: &str| s.chars().take(3).collect::<String>();
    R.replace_all(f, |c: &Captures| {
        if let Some(l) = c.get(1) {
            return l.as_str().to_string();
        }
        let (month, day) = (MONTHS[d.month0() as usize], DAYS[d.weekday().num_days_from_monday() as usize]);
        match &c[0] {
            "YYYY" => format!("{:04}", d.year()),
            "YY" => format!("{:02}", d.year() % 100),
            "MMMM" => month.into(),
            "MMM" => short(month),
            "MM" => format!("{:02}", d.month()),
            "M" => d.month().to_string(),
            "dddd" => day.into(),
            "ddd" => short(day),
            "DD" => format!("{:02}", d.day()),
            "D" => d.day().to_string(),
            "HH" => format!("{:02}", d.hour()),
            "H" => d.hour().to_string(),
            "hh" => format!("{:02}", d.hour12().1),
            "h" => d.hour12().1.to_string(),
            "mm" => format!("{:02}", d.minute()),
            "m" => d.minute().to_string(),
            "ss" => format!("{:02}", d.second()),
            "s" => d.second().to_string(),
            "WW" => format!("{:02}", d.iso_week().week()),
            "A" => if d.hour() < 12 { "AM" } else { "PM" }.into(),
            _ => if d.hour() < 12 { "am" } else { "pm" }.into(),
        }
    })
    .into_owned()
}

/// Expands `{{title}}`, `{{date}}`, `{{time}}` and `{{date:FORMAT}}`.
pub fn render(t: &str, title: &str, now: &DateTime<Local>) -> String {
    static R: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\{\{\s*(title|date|time)\s*(?::([^}]*))?\}\}").unwrap());
    R.replace_all(t, |c: &Captures| match (&c[1], c.get(2)) {
        ("title", _) => title.to_string(),
        ("date", None) => format_date(now, "YYYY-MM-DD"),
        ("time", None) => format_date(now, "HH:mm"),
        (_, Some(f)) => format_date(now, f.as_str().trim()),
        _ => String::new(),
    })
    .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn variables() {
        let d = Local.with_ymd_and_hms(2026, 3, 5, 14, 7, 9).unwrap();
        assert_eq!(
            render("{{title}} {{date}} {{time}} {{date:dddd D [of] MMMM}}", "T", &d),
            "T 2026-03-05 14:07 Thursday 5 of March"
        );
    }
}
