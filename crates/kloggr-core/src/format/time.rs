//! Times in log lines, read as sort keys (#53).
//!
//! A [`TimeKey`] is microseconds since 1970-01-01 00:00 UTC. A time written
//! with a zone offset (`+01:00`, `Z`) is moved to UTC; one without is taken
//! as written, so the times of one file still compare as they read. A time
//! without a year (syslog, logcat) is put in 1970, and one with no date at
//! all on 1970-01-01: keys then order the lines within a year, or a day.
//!
//! [`parse_auto`] reads the common ways logs write times. A
//! [`TimeLayout`] reads one given layout, in the letters Java and logback
//! use (`yyyy-MM-dd HH:mm:ss.SSS`).

use std::fmt;

/// Microseconds since 1970-01-01 00:00 UTC.
pub type TimeKey = i64;

const MONTHS: [&[u8; 3]; 12] = [
    b"Jan", b"Feb", b"Mar", b"Apr", b"May", b"Jun", b"Jul", b"Aug", b"Sep", b"Oct", b"Nov", b"Dec",
];

const FULL_MONTHS: [&[u8]; 12] = [
    b"January",
    b"February",
    b"March",
    b"April",
    b"May",
    b"June",
    b"July",
    b"August",
    b"September",
    b"October",
    b"November",
    b"December",
];

/// The days in `month` (1–12) of `year`; a date without a year may be
/// February 29.
fn days_in_month(year: Option<i64>, month: u32) -> u32 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 => {
            let leap = year.is_none_or(|y| y % 4 == 0 && (y % 100 != 0 || y % 400 == 0));
            if leap { 29 } else { 28 }
        }
        _ => 31,
    }
}

/// The largest zone offset accepted: ±18 hours, as in Java.
const MAX_OFFSET: i32 = 18 * 3_600;

/// Days from 1970-01-01 to the given date of the proleptic Gregorian
/// calendar (Howard Hinnant's `days_from_civil`).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(m);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The parts of a time as read, before they become a key.
#[derive(Clone, Copy, Debug, Default)]
struct Parts {
    year: Option<i64>,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
    micros: u32,
    /// Seconds east of UTC, when the text gives a zone.
    offset: Option<i32>,
    /// A 12-hour clock (`h`), and AM or PM (`a`) if given.
    twelve: bool,
    pm: Option<bool>,
}

impl Parts {
    /// The time as a key; `None` for an impossible date or time
    /// (2027-02-31, month 0, 24:59), which then sorts last.
    fn key(&self) -> Option<TimeKey> {
        let (month, day) = match (self.month, self.day) {
            // A time of day (or a year) alone.
            (0, 0) => (1, 1),
            (0, _) => return None,
            (m, d) => (m, d.max(1)),
        };
        if month > 12 || day > days_in_month(self.year, month) {
            return None;
        }
        let hour = if self.twelve {
            if !(1..=12).contains(&self.hour) {
                return None;
            }
            self.hour % 12 + if self.pm == Some(true) { 12 } else { 0 }
        } else {
            self.hour
        };
        if hour > 23 || self.minute > 59 || self.second > 60 {
            return None;
        }
        if self.offset.is_some_and(|o| o.abs() > MAX_OFFSET) {
            return None;
        }
        let days = days_from_civil(self.year.unwrap_or(1970), month, day);
        let secs = days * 86_400
            + i64::from(hour) * 3_600
            + i64::from(self.minute) * 60
            + i64::from(self.second)
            - i64::from(self.offset.unwrap_or(0));
        Some(secs * 1_000_000 + i64::from(self.micros))
    }
}

/// A cursor over the text of a time.
struct Cursor<'a> {
    s: &'a [u8],
    i: usize,
}

impl<'a> Cursor<'a> {
    fn new(s: &'a [u8]) -> Self {
        Self { s, i: 0 }
    }

    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }

    fn eat(&mut self, c: u8) -> bool {
        if self.peek() == Some(c) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    /// Exactly `n` digits.
    fn digits(&mut self, n: usize) -> Option<u32> {
        let d = self.s.get(self.i..self.i + n)?;
        if !d.iter().all(u8::is_ascii_digit) {
            return None;
        }
        self.i += n;
        Some(d.iter().fold(0, |v, &c| v * 10 + u32::from(c - b'0')))
    }

    /// One or two digits, or a space then a digit ("Dec  7").
    fn day(&mut self) -> Option<u32> {
        if self.eat(b' ') {
            return self.digits(1);
        }
        let first = self.digits(1)?;
        match self.peek() {
            Some(c) if c.is_ascii_digit() => {
                self.i += 1;
                Some(first * 10 + u32::from(c - b'0'))
            }
            _ => Some(first),
        }
    }

    /// One or two digits.
    fn number12(&mut self) -> Option<u32> {
        let first = self.digits(1)?;
        match self.peek() {
            Some(c) if c.is_ascii_digit() => {
                self.i += 1;
                Some(first * 10 + u32::from(c - b'0'))
            }
            _ => Some(first),
        }
    }

    /// A month's full name (`January`), in any case.
    fn full_month_name(&mut self) -> Option<u32> {
        let rest = &self.s[self.i..];
        let m = FULL_MONTHS.iter().position(|m| {
            rest.get(..m.len())
                .is_some_and(|r| r.eq_ignore_ascii_case(m))
        })?;
        self.i += FULL_MONTHS[m].len();
        Some(m as u32 + 1)
    }

    /// `AM` or `PM`, in any case: whether it is PM.
    fn am_pm(&mut self) -> Option<bool> {
        let r = self.s.get(self.i..self.i + 2)?;
        let pm = if r.eq_ignore_ascii_case(b"AM") {
            false
        } else if r.eq_ignore_ascii_case(b"PM") {
            true
        } else {
            return None;
        };
        self.i += 2;
        Some(pm)
    }

    /// A weekday's name (`Mon`, `Monday`), skipped: at least 3 letters.
    fn weekday(&mut self) -> Option<()> {
        let n = self.s[self.i..]
            .iter()
            .take_while(|c| c.is_ascii_alphabetic())
            .count();
        (n >= 3).then(|| self.i += n)
    }

    fn month_name(&mut self) -> Option<u32> {
        let name = self.s.get(self.i..self.i + 3)?;
        let m = MONTHS.iter().position(|m| m.eq_ignore_ascii_case(name))?;
        self.i += 3;
        Some(m as u32 + 1)
    }

    /// A fraction of a second after `.` or `,`: 1 to 9 digits, as
    /// microseconds.
    fn fraction(&mut self) -> Option<u32> {
        let start = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.i += 1;
        }
        let digits = &self.s[start..self.i];
        if digits.is_empty() || digits.len() > 9 {
            return None;
        }
        let mut v: u32 = 0;
        for k in 0..6 {
            v = v * 10 + digits.get(k).map_or(0, |&c| u32::from(c - b'0'));
        }
        Some(v)
    }

    /// `Z`, `+hh`, `+hhmm` or `+hh:mm` (also `UTC`, `GMT`).
    fn zone(&mut self) -> Option<i32> {
        if self.eat(b'Z') {
            return Some(0);
        }
        for name in [&b"UTC"[..], b"GMT"] {
            if self.s[self.i..].starts_with(name) {
                self.i += 3;
                if !matches!(self.peek(), Some(b'+' | b'-')) {
                    return Some(0);
                }
            }
        }
        let sign = match self.peek()? {
            b'+' => 1,
            b'-' => -1,
            _ => return None,
        };
        let save = self.i;
        self.i += 1;
        let Some(h) = self.digits(2) else {
            self.i = save;
            return None;
        };
        self.eat(b':');
        let m = self.digits(2).unwrap_or(0);
        if h > 18 || m > 59 {
            // A zone out of range: past the limit, so the time has no key
            // (rather than being read without its zone).
            return Some(MAX_OFFSET + 1);
        }
        Some(sign * (h as i32 * 3_600 + m as i32 * 60))
    }

    /// `HH:mm:ss` with an optional fraction and zone.
    fn clock(&mut self, p: &mut Parts) -> Option<()> {
        p.hour = self.digits(2)?;
        if !self.eat(b':') {
            return None;
        }
        p.minute = self.digits(2)?;
        if !self.eat(b':') {
            return None;
        }
        p.second = self.digits(2)?;
        if self.eat(b'.') || self.eat(b',') {
            p.micros = self.fraction()?;
        }
        let save = self.i;
        self.eat(b' ');
        p.offset = self.zone();
        if p.offset.is_none() {
            self.i = save;
        }
        Some(())
    }
}

/// Reads a time written in one of the common ways, from the start of
/// `text` (what follows it is ignored):
/// - ISO 8601 / RFC 3339: `2027-01-02 10:00:01.120`, `2027-01-02T10:00:01Z`,
///   `2027-01-02T10:00:01.123456+01:00`, also with `,` before the fraction;
/// - syslog and journalctl: `Jan  2 10:00:01`, `Jan 02 10:00:01.123456`;
/// - Android logcat: `01-02 10:00:01.120`;
/// - HTTP access logs: `02/Jan/2027:10:00:01 +0100`;
/// - a time of day only: `10:00:01.120`;
/// - epoch seconds, milliseconds or microseconds (10, 13 or 16 digits).
pub fn parse_auto(text: &[u8]) -> Option<TimeKey> {
    let text = text.trim_ascii();
    if text.first()?.is_ascii_digit() && text.iter().all(u8::is_ascii_digit) {
        let v: i64 = std::str::from_utf8(text).ok()?.parse().ok()?;
        return match text.len() {
            9 | 10 => Some(v * 1_000_000),
            12 | 13 => Some(v * 1_000),
            15 | 16 => Some(v),
            _ => None,
        };
    }
    let mut p = Parts::default();
    let mut c = Cursor::new(text);
    if text.len() >= 5 && text[..4].iter().all(u8::is_ascii_digit) && text[4] == b'-' {
        // 2027-01-02[ T]10:00:01
        p.year = Some(i64::from(c.digits(4)?));
        c.eat(b'-');
        p.month = c.digits(2)?;
        if !c.eat(b'-') {
            return None;
        }
        p.day = c.digits(2)?;
        if !(c.eat(b' ') || c.eat(b'T')) {
            return p.key();
        }
        c.clock(&mut p)?;
    } else if text.first()?.is_ascii_alphabetic() {
        // Jan  2 10:00:01 [2027]
        p.month = c.month_name()?;
        if !c.eat(b' ') {
            return None;
        }
        p.day = c.day()?;
        if !c.eat(b' ') {
            return None;
        }
        c.clock(&mut p)?;
        if c.eat(b' ')
            && let Some(y) = c.digits(4)
        {
            p.year = Some(i64::from(y));
        }
    } else if text.len() >= 3 && text[2] == b'/' {
        // 02/Jan/2027:10:00:01 +0100
        p.day = c.digits(2)?;
        c.eat(b'/');
        p.month = c.month_name()?;
        if !c.eat(b'/') {
            return None;
        }
        p.year = Some(i64::from(c.digits(4)?));
        if !c.eat(b':') {
            return None;
        }
        c.clock(&mut p)?;
    } else if text.len() >= 3 && text[2] == b'-' {
        // 01-02 10:00:01.120
        p.month = c.digits(2)?;
        c.eat(b'-');
        p.day = c.digits(2)?;
        if !c.eat(b' ') {
            return None;
        }
        c.clock(&mut p)?;
    } else {
        c.clock(&mut p)?;
    }
    p.key()
}

/// One piece of a [`TimeLayout`].
#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    Year4,
    Year2,
    Month2,
    /// One or two digits.
    Month,
    MonthName,
    FullMonthName,
    Day2,
    /// One or two digits, or a space and a digit.
    Day,
    Hour2,
    /// One or two digits.
    Hour,
    /// A 12-hour clock: `hh`, `h`.
    Hour12(bool),
    AmPm,
    Weekday,
    Minute2,
    Second2,
    /// That many digits exactly; `S` alone: 1 to 9.
    Fraction(usize),
    Zone,
    Literal(u8),
}

/// A time layout in the letters of Java's `DateTimeFormatter` and
/// logback's `%d{…}`: [`LAYOUT_LETTERS`], and `'text'` for literal letters.
/// Also `epoch-s`, `epoch-ms` and `epoch-us`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimeLayout {
    source: String,
    kind: LayoutKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum LayoutKind {
    Epoch(i64),
    Tokens(Vec<Token>),
}

/// The letters a [`TimeLayout`] knows, for the docs and its errors.
pub const LAYOUT_LETTERS: &str = "yyyy yy MM M MMM MMMM dd d HH H hh h a mm ss S… EEE EEEE Z X XXX";

/// A layout with a letter kloggr doesn't know.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("time layout {layout:?}: {problem}")]
pub struct LayoutError {
    layout: String,
    problem: String,
}

impl TimeLayout {
    pub fn new(layout: &str) -> Result<Self, LayoutError> {
        let err = |problem: String| LayoutError {
            layout: layout.to_owned(),
            problem,
        };
        let kind = match layout.trim() {
            "epoch-s" => LayoutKind::Epoch(1_000_000),
            "epoch-ms" => LayoutKind::Epoch(1_000),
            "epoch-us" => LayoutKind::Epoch(1),
            _ => {
                let mut tokens = Vec::new();
                let chars: Vec<char> = layout.chars().collect();
                let mut i = 0;
                while i < chars.len() {
                    let c = chars[i];
                    let run = chars[i..].iter().take_while(|&&x| x == c).count();
                    if c == '\'' {
                        let end = chars[i + 1..]
                            .iter()
                            .position(|&x| x == '\'')
                            .ok_or_else(|| err("a quote isn't closed".into()))?;
                        for &q in &chars[i + 1..i + 1 + end] {
                            push_literal(&mut tokens, q);
                        }
                        i += end + 2;
                        continue;
                    }
                    let token = match (c, run) {
                        ('y', 4) => Token::Year4,
                        ('y', 2) => Token::Year2,
                        ('M', 2) => Token::Month2,
                        ('M', 1) => Token::Month,
                        ('M', 3) => Token::MonthName,
                        ('M', 4) => Token::FullMonthName,
                        ('d', 2) => Token::Day2,
                        ('d', 1) => Token::Day,
                        ('H', 2) => Token::Hour2,
                        ('H', 1) => Token::Hour,
                        ('h', 2) => Token::Hour12(true),
                        ('h', 1) => Token::Hour12(false),
                        ('a', 1) => Token::AmPm,
                        ('E', 3 | 4) => Token::Weekday,
                        ('m', 2) => Token::Minute2,
                        ('s', 2) => Token::Second2,
                        ('S', 1) => Token::Fraction(0),
                        ('S', n) if n <= 9 => Token::Fraction(n),
                        ('Z' | 'X', 1..=3) => Token::Zone,
                        (c, _) if c.is_ascii_alphabetic() => {
                            return Err(err(format!(
                                "unknown letters {:?} (known: {LAYOUT_LETTERS})",
                                c.to_string().repeat(run)
                            )));
                        }
                        (c, _) => {
                            for _ in 0..run {
                                push_literal(&mut tokens, c);
                            }
                            i += run;
                            continue;
                        }
                    };
                    tokens.push(token);
                    i += run;
                }
                if tokens.is_empty() {
                    return Err(err("it is empty".into()));
                }
                LayoutKind::Tokens(tokens)
            }
        };
        Ok(Self {
            source: layout.to_owned(),
            kind,
        })
    }

    /// Reads a time in this layout from the start of `text`.
    pub fn parse(&self, text: &[u8]) -> Option<TimeKey> {
        let text = text.trim_ascii_start();
        let tokens = match &self.kind {
            LayoutKind::Epoch(scale) => {
                let end = text
                    .iter()
                    .position(|c| !c.is_ascii_digit())
                    .unwrap_or(text.len());
                let v: i64 = std::str::from_utf8(&text[..end]).ok()?.parse().ok()?;
                return v.checked_mul(*scale);
            }
            LayoutKind::Tokens(t) => t,
        };
        let mut p = Parts::default();
        let mut c = Cursor::new(text);
        for t in tokens {
            match t {
                Token::Year4 => p.year = Some(i64::from(c.digits(4)?)),
                Token::Year2 => p.year = Some(2000 + i64::from(c.digits(2)?)),
                Token::Month2 => p.month = c.digits(2)?,
                Token::Month => p.month = c.number12()?,
                Token::MonthName => p.month = c.month_name()?,
                Token::FullMonthName => p.month = c.full_month_name()?,
                Token::Day2 => p.day = c.digits(2)?,
                Token::Day => p.day = c.day()?,
                Token::Hour2 => p.hour = c.digits(2)?,
                Token::Hour => p.hour = c.number12()?,
                Token::Hour12(two) => {
                    p.hour = if *two { c.digits(2)? } else { c.number12()? };
                    p.twelve = true;
                }
                Token::AmPm => p.pm = Some(c.am_pm()?),
                Token::Weekday => c.weekday()?,
                Token::Minute2 => p.minute = c.digits(2)?,
                Token::Second2 => p.second = c.digits(2)?,
                Token::Fraction(0) => p.micros = c.fraction()?,
                Token::Fraction(n) => {
                    let start = c.i;
                    c.digits(*n)?;
                    c.i = start;
                    p.micros = c.fraction()?;
                }
                Token::Zone => p.offset = Some(c.zone()?),
                Token::Literal(b) => {
                    if !c.eat(*b) {
                        return None;
                    }
                }
            }
        }
        p.key()
    }
}

fn push_literal(tokens: &mut Vec<Token>, c: char) {
    let mut buf = [0; 4];
    for &b in c.encode_utf8(&mut buf).as_bytes() {
        tokens.push(Token::Literal(b));
    }
}

impl fmt::Display for TimeLayout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.source)
    }
}

/// A number at the start of `text`, after spaces: `1204`, `-3.5`, `+7`,
/// `12ms` (12), `0.25s`. `None` when it doesn't start with one. The
/// decimal point is always `.`, whatever the locale, and there are no
/// thousands separators (`1,204` reads as 1).
pub fn parse_number(text: &[u8]) -> Option<f64> {
    let text = text.trim_ascii_start();
    let mut end = 0;
    if matches!(text.first(), Some(b'+' | b'-')) {
        end = 1;
    }
    let digits_start = end;
    while text.get(end).is_some_and(u8::is_ascii_digit) {
        end += 1;
    }
    let mut any = end > digits_start;
    if text.get(end) == Some(&b'.') {
        let frac = end + 1;
        let mut k = frac;
        while text.get(k).is_some_and(u8::is_ascii_digit) {
            k += 1;
        }
        if k > frac {
            end = k;
            any = true;
        }
    }
    if !any {
        return None;
    }
    std::str::from_utf8(&text[..end]).ok()?.parse().ok()
}

/// Whether all of `text` is a number (`-5`, `3.25`), for the formula guard
/// of CSV exports.
pub fn is_number(text: &str) -> bool {
    let t = text.trim();
    !t.is_empty()
        && parse_number(t.as_bytes()).is_some()
        && t.trim_start_matches(['+', '-'])
            .bytes()
            .all(|c| c.is_ascii_digit() || c == b'.')
        && t.bytes().filter(|&c| c == b'.').count() <= 1
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The key of a UTC date and time, for the expected values.
    fn at(y: i64, mo: u32, d: u32, h: u32, mi: u32, s: u32, us: u32) -> TimeKey {
        Parts {
            year: Some(y),
            month: mo,
            day: d,
            hour: h,
            minute: mi,
            second: s,
            micros: us,
            offset: None,
            ..Parts::default()
        }
        .key()
        .unwrap()
    }

    #[test]
    fn civil_days() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        assert_eq!(days_from_civil(1969, 12, 31), -1);
        // 2027-01-02 is 20,820 days after 1970-01-01 (checked with `date`).
        assert_eq!(days_from_civil(2027, 1, 2), 20_820);
    }

    #[test]
    fn auto_reads_the_usual_times() {
        let t = at(2027, 1, 2, 10, 0, 1, 120_000);
        assert_eq!(parse_auto(b"2027-01-02 10:00:01.120"), Some(t));
        assert_eq!(parse_auto(b"2027-01-02 10:00:01,120"), Some(t));
        assert_eq!(parse_auto(b"2027-01-02T10:00:01.120Z"), Some(t));
        assert_eq!(parse_auto(b"2027-01-02T11:00:01.120+01:00"), Some(t));
        assert_eq!(parse_auto(b"2027-01-02T11:00:01.120 +0100"), Some(t));
        assert_eq!(parse_auto(b"2027-01-02T10:00:01.120123"), Some(t + 123));
        assert_eq!(parse_auto(b"1798884001120"), Some(t), "epoch ms");
        assert_eq!(parse_auto(b"1798884001"), Some(t - 120_000), "epoch s");
        // The date alone.
        assert_eq!(parse_auto(b"2027-01-02"), Some(at(2027, 1, 2, 0, 0, 0, 0)));
        // No year: 1970.
        assert_eq!(
            parse_auto(b"Jan  2 10:00:01"),
            Some(at(1970, 1, 2, 10, 0, 1, 0))
        );
        assert_eq!(
            parse_auto(b"Jan 02 10:00:01.5"),
            Some(at(1970, 1, 2, 10, 0, 1, 500_000))
        );
        assert_eq!(
            parse_auto(b"Jan 2 10:00:01 2027"),
            Some(at(2027, 1, 2, 10, 0, 1, 0))
        );
        assert_eq!(
            parse_auto(b"01-02 10:00:01.120"),
            Some(at(1970, 1, 2, 10, 0, 1, 120_000))
        );
        assert_eq!(
            parse_auto(b"02/Jan/2027:11:00:01 +0100"),
            Some(at(2027, 1, 2, 10, 0, 1, 0))
        );
        assert_eq!(
            parse_auto(b"10:00:01.120"),
            Some(at(1970, 1, 1, 10, 0, 1, 120_000))
        );
        for bad in [
            &b""[..],
            b"hello",
            b"2027-13-02 10:00:00",
            b"10:61:00",
            b"12345",
            b"Foo 2 10:00:01",
        ] {
            assert_eq!(parse_auto(bad), None, "{}", String::from_utf8_lossy(bad));
        }
    }

    #[test]
    fn auto_keys_order_as_the_times_do() {
        let a = parse_auto(b"2026-12-31 23:59:59.999").unwrap();
        let b = parse_auto(b"2027-01-01 00:00:00.000").unwrap();
        let c = parse_auto(b"2027-01-01 00:00:00.001").unwrap();
        assert!(a < b && b < c);
    }

    #[test]
    fn layouts() {
        let l = TimeLayout::new("yyyy-MM-dd HH:mm:ss.SSS").unwrap();
        assert_eq!(
            l.parse(b"2027-01-02 10:00:01.120 rest"),
            Some(at(2027, 1, 2, 10, 0, 1, 120_000))
        );
        assert_eq!(
            l.parse(b"2027-01-02 10:00:01.12"),
            None,
            "SSS is three digits"
        );
        let l = TimeLayout::new("dd/MM/yy HH:mm:ss").unwrap();
        assert_eq!(
            l.parse(b"02/01/27 10:00:01"),
            Some(at(2027, 1, 2, 10, 0, 1, 0))
        );
        let l = TimeLayout::new("dd/MMM/yyyy:HH:mm:ss Z").unwrap();
        assert_eq!(
            l.parse(b"02/Jan/2027:11:00:01 +0100"),
            Some(at(2027, 1, 2, 10, 0, 1, 0))
        );
        let l = TimeLayout::new("yyyy-MM-dd'T'HH:mm:ss.SXXX").unwrap();
        assert_eq!(
            l.parse(b"2027-01-02T10:00:01.5Z"),
            Some(at(2027, 1, 2, 10, 0, 1, 500_000))
        );
        let l = TimeLayout::new("MMM d HH:mm:ss").unwrap();
        assert_eq!(
            l.parse(b"Jan  2 10:00:01"),
            Some(at(1970, 1, 2, 10, 0, 1, 0))
        );
        let l = TimeLayout::new("epoch-ms").unwrap();
        assert_eq!(
            l.parse(b"1798884001120"),
            Some(at(2027, 1, 2, 10, 0, 1, 120_000))
        );
        assert_eq!(l.to_string(), "epoch-ms");
        assert!(TimeLayout::new("yyyy-QQ").is_err());
        assert!(TimeLayout::new("'open").is_err());
        assert!(TimeLayout::new("").is_err());
    }

    /// Impossible dates, times and zones give no key (they sort last).
    #[test]
    fn invalid_times() {
        for bad in [
            &b"2027-02-31 10:00:00"[..],
            b"2027-00-15 10:00:00",
            b"2027-04-31",
            b"2027-01-02 24:59:00",
            b"2027-01-02 23:60:00",
            b"2027-01-02T10:00:00+99:99",
            b"2027-01-02T10:00:00+19:00",
        ] {
            assert_eq!(parse_auto(bad), None, "{}", String::from_utf8_lossy(bad));
        }
        // Leap years, a leap second and the widest zone are fine.
        assert!(parse_auto(b"2028-02-29 10:00:00").is_some());
        assert!(parse_auto(b"2027-02-29 10:00:00").is_none());
        assert!(parse_auto(b"2000-02-29").is_some() && parse_auto(b"1900-02-29").is_none());
        assert!(
            parse_auto(b"Feb 29 10:00:00").is_some(),
            "no year: may be leap"
        );
        assert!(parse_auto(b"2027-06-30 23:59:60").is_some());
        assert!(parse_auto(b"2027-01-02T10:00:00-18:00").is_some());
        let l = TimeLayout::new("dd/MM/yyyy").unwrap();
        assert_eq!(l.parse(b"31/02/2027"), None);
    }

    /// 12-hour clocks, weekdays, full month names and one-digit fields.
    #[test]
    fn more_layout_letters() {
        let l = TimeLayout::new("EEE, d MMMM yyyy h:mm:ss a").unwrap();
        assert_eq!(
            l.parse(b"Sat, 2 January 2027 1:05:09 PM"),
            Some(at(2027, 1, 2, 13, 5, 9, 0))
        );
        assert_eq!(
            l.parse(b"Sat, 2 January 2027 12:05:09 am"),
            Some(at(2027, 1, 2, 0, 5, 9, 0))
        );
        assert_eq!(l.parse(b"Sat, 2 January 2027 13:05:09 PM"), None);
        let l = TimeLayout::new("M/d/yyyy H:mm").unwrap();
        assert_eq!(l.parse(b"1/2/2027 9:30"), Some(at(2027, 1, 2, 9, 30, 0, 0)));
        assert_eq!(
            l.parse(b"12/25/2027 17:30"),
            Some(at(2027, 12, 25, 17, 30, 0, 0))
        );
        let l = TimeLayout::new("EEEE hh:mm a").unwrap();
        assert_eq!(
            l.parse(b"Monday 07:00 PM"),
            Some(at(1970, 1, 1, 19, 0, 0, 0))
        );
        let e = TimeLayout::new("yyyy-QQ").unwrap_err().to_string();
        assert!(e.contains("known: yyyy"), "{e}");
    }

    #[test]
    fn numbers() {
        assert_eq!(parse_number(b"1204"), Some(1204.));
        assert_eq!(parse_number(b" -3.5 s"), Some(-3.5));
        assert_eq!(parse_number(b"+7"), Some(7.));
        assert_eq!(parse_number(b"12ms"), Some(12.));
        assert_eq!(parse_number(b".25"), Some(0.25));
        assert_eq!(parse_number(b"3."), Some(3.));
        for bad in [&b""[..], b"-", b"abc", b".", b"-x"] {
            assert_eq!(parse_number(bad), None);
        }
        assert!(is_number("-5") && is_number("3.25") && is_number("+1"));
        assert!(
            !is_number("-5 apples") && !is_number("=1+1") && !is_number("1.2.3") && !is_number("")
        );
    }
}
