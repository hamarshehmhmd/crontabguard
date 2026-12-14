//! Parser for crontab syntax (`crontab(5)`), following Vixie cron (Debian
//! `cron`) and cronie.
//!
//! Lines are classified as blank, comment, environment assignment, or job
//! entry. Job entries are split into the five time fields, an optional user
//! column (system format) and the command. Time fields are parsed into the set
//! of values they match, and every syntax problem is recorded with its
//! position so the rules can report it precisely.

/// Crontab format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// `/etc/crontab` and `/etc/cron.d/*`: minute hour dom month dow USER command
    System,
    /// User crontabs (spool files, `crontab -l`): minute hour dom month dow command
    User,
}

/// `--format-type` / config `Format=`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FormatChoice {
    #[default]
    Auto,
    System,
    User,
}

impl std::str::FromStr for FormatChoice {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "auto" => Ok(FormatChoice::Auto),
            "system" | "system-crontab" => Ok(FormatChoice::System),
            "user" | "user-crontab" => Ok(FormatChoice::User),
            o => Err(format!(
                "unknown crontab format '{o}' (expected system, user, auto)"
            )),
        }
    }
}

/// The five time fields, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    Minute,
    Hour,
    Dom,
    Month,
    Dow,
}

pub const FIELD_KINDS: [FieldKind; 5] = [
    FieldKind::Minute,
    FieldKind::Hour,
    FieldKind::Dom,
    FieldKind::Month,
    FieldKind::Dow,
];

impl FieldKind {
    pub fn name(&self) -> &'static str {
        match self {
            FieldKind::Minute => "minute",
            FieldKind::Hour => "hour",
            FieldKind::Dom => "day-of-month",
            FieldKind::Month => "month",
            FieldKind::Dow => "day-of-week",
        }
    }
    pub fn bounds(&self) -> (u32, u32) {
        match self {
            FieldKind::Minute => (0, 59),
            FieldKind::Hour => (0, 23),
            FieldKind::Dom => (1, 31),
            FieldKind::Month => (1, 12),
            FieldKind::Dow => (0, 7),
        }
    }
    fn names(&self) -> &'static [&'static str] {
        match self {
            FieldKind::Month => &MONTHS,
            FieldKind::Dow => &DAYS,
            _ => &[],
        }
    }
}

pub const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];
pub const DAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

/// `@` shortcuts understood by cron.
pub const MACROS: [&str; 8] = [
    "reboot", "yearly", "annually", "monthly", "weekly", "daily", "midnight", "hourly",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Blank,
    Comment,
    Env,
    Job,
    /// Neither a valid assignment nor a job (reported by the rules).
    Invalid,
}

/// A whitespace-separated token with its 1-based column.
#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub text: String,
    pub column: usize,
}

/// A problem found while parsing a time field.
#[derive(Debug, Clone, PartialEq)]
pub enum FieldError {
    /// Value outside the field's range.
    OutOfRange { text: String, column: usize },
    /// `5-1`: first value greater than the second.
    ReversedRange { text: String, column: usize },
    /// Step of 0, non-numeric step, or a step on a single value (`5/10`).
    InvalidStep {
        text: String,
        column: usize,
        message: String,
    },
    /// Unknown month/day name, or a name in a numeric field.
    InvalidName { text: String, column: usize },
    /// Anything else malformed: empty list items, `1-`, `**`, ...
    Syntax {
        text: String,
        column: usize,
        message: String,
    },
}

/// A parsed time field.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub kind: FieldKind,
    pub text: String,
    pub column: usize,
    /// Values the field matches (empty if it failed to parse).
    pub values: Vec<u32>,
    /// Starts with `*`. Debian cron (and, effectively, cronie) treat such a
    /// day field as unrestricted for the day-of-month / day-of-week rule.
    pub star: bool,
    /// Uses cronie's random `~` syntax.
    pub random: bool,
    /// Starts with a bare `~` (cronie only; Debian cron rejects it).
    pub random_bare: bool,
    /// Trailing junk that Debian cron skips but cronie rejects (`1-2-3`, `*2`).
    pub junk: Vec<(String, usize)>,
    /// Steps that are larger than the range they step through.
    pub big_steps: Vec<(String, usize, u32, u32)>,
    pub errors: Vec<FieldError>,
}

impl Field {
    pub fn ok(&self) -> bool {
        self.errors.is_empty()
    }
}

/// Environment assignment.
#[derive(Debug, Clone, PartialEq)]
pub struct Env {
    pub name: String,
    pub name_column: usize,
    pub value: String,
    pub value_column: usize,
    pub quoted: bool,
}

/// A job entry.
#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    /// `@macro` text without the `@`, if the entry uses one.
    pub macro_name: Option<String>,
    pub macro_column: usize,
    /// Parsed time fields (empty for `@` macros or when the line is too short).
    pub fields: Vec<Field>,
    /// The raw time-field tokens (for field-count diagnostics).
    pub time_tokens: Vec<Token>,
    pub user: Option<Token>,
    pub command: String,
    pub command_column: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line<'a> {
    /// 1-based line number.
    pub no: usize,
    /// Line content without the line terminator (a trailing `\r` is kept).
    pub text: &'a str,
    pub kind: LineKind,
    pub env: Option<Env>,
    pub job: Option<Job>,
}

/// A parsed crontab.
#[derive(Debug)]
pub struct Document<'a> {
    pub src: &'a str,
    pub format: Format,
    pub lines: Vec<Line<'a>>,
    /// The file is non-empty and does not end with a newline.
    pub missing_final_newline: bool,
    pub bom: bool,
}

fn split_lines(src: &str) -> Vec<&str> {
    if src.is_empty() {
        return vec![];
    }
    let mut v: Vec<&str> = src.split('\n').collect();
    if src.ends_with('\n') {
        v.pop();
    }
    v.into_iter()
        .map(|l| l.strip_suffix('\r').map(|_| l).unwrap_or(l))
        .collect()
}

fn is_blank(c: char) -> bool {
    c == ' ' || c == '\t'
}

/// Split into tokens on spaces and tabs, keeping 1-based char columns.
pub fn tokens(s: &str, offset_col: usize) -> Vec<Token> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut start = 0;
    for (i, c) in s.chars().enumerate() {
        if is_blank(c) {
            if !cur.is_empty() {
                out.push(Token {
                    text: std::mem::take(&mut cur),
                    column: offset_col + start,
                });
            }
        } else {
            if cur.is_empty() {
                start = i;
            }
            cur.push(c);
        }
    }
    if !cur.is_empty() {
        out.push(Token {
            text: cur,
            column: offset_col + start,
        });
    }
    out
}

/// Character index (0-based) -> 1-based column.
fn col_of(s: &str, byte: usize) -> usize {
    s[..byte].chars().count() + 1
}

/// Try to parse an environment assignment the way cron's `load_env` does.
/// Returns `None` if the line is not an assignment.
fn parse_env(line: &str) -> Option<Env> {
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    let n = chars.len();
    let mut i = 0;
    while i < n && is_blank(chars[i].1) {
        i += 1;
    }
    if i >= n {
        return None;
    }
    let name_start = i;
    let mut name = String::new();
    let mut quote = None;
    if chars[i].1 == '\'' || chars[i].1 == '"' {
        quote = Some(chars[i].1);
        i += 1;
    }
    while i < n {
        let c = chars[i].1;
        if let Some(q) = quote {
            if c == q {
                i += 1;
                break;
            }
            if c == '=' {
                return None;
            }
        } else if c == '=' || is_blank(c) {
            break;
        }
        name.push(c);
        i += 1;
    }
    if name.is_empty() {
        return None;
    }
    if quote.is_none() {
        while i < n && is_blank(chars[i].1) {
            i += 1;
        }
    }
    if i >= n || chars[i].1 != '=' {
        return None;
    }
    i += 1;
    while i < n && is_blank(chars[i].1) {
        i += 1;
    }
    let rest: String = chars[i..].iter().map(|c| c.1).collect();
    let mut value = rest.trim_end_matches([' ', '\t', '\r']).to_string();
    let mut quoted = false;
    let vchars: Vec<char> = value.chars().collect();
    if vchars.len() >= 2
        && (vchars[0] == '\'' || vchars[0] == '"')
        && vchars[vchars.len() - 1] == vchars[0]
    {
        value = vchars[1..vchars.len() - 1].iter().collect();
        quoted = true;
    }
    let name_column = chars[name_start].0;
    let value_column = if i < n { chars[i].0 } else { line.len() };
    Some(Env {
        name,
        name_column: col_of(line, name_column),
        value,
        value_column: col_of(line, value_column),
        quoted,
    })
}

fn lookup_name(kind: FieldKind, t: &str) -> Option<u32> {
    let lower = t.to_ascii_lowercase();
    kind.names()
        .iter()
        .position(|n| *n == lower)
        .map(|p| p as u32 + kind.bounds().0)
}

enum Num {
    Value(u32),
    OutOfRange,
    BadName,
    NotNumber,
}

fn parse_number(kind: FieldKind, t: &str) -> Num {
    if t.is_empty() || !t.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Num::NotNumber;
    }
    let (lo, hi) = kind.bounds();
    if t.chars().all(|c| c.is_ascii_digit()) {
        return match t.parse::<u64>() {
            Ok(v) if v >= lo as u64 && v <= hi as u64 => Num::Value(v as u32),
            _ => Num::OutOfRange,
        };
    }
    match lookup_name(kind, t) {
        Some(v) => Num::Value(v),
        None => Num::BadName,
    }
}

/// Parse one time field.
pub fn parse_field(kind: FieldKind, text: &str, column: usize) -> Field {
    let mut f = Field {
        kind,
        text: text.to_string(),
        column,
        values: vec![],
        star: text.starts_with('*'),
        random: false,
        random_bare: false,
        junk: vec![],
        big_steps: vec![],
        errors: vec![],
    };
    let (lo, hi) = kind.bounds();
    let chars: Vec<char> = text.chars().collect();
    let mut set = std::collections::BTreeSet::new();
    let mut failed = false;
    for item in split_commas(&chars) {
        let (start, item_chars) = item;
        let item_text: String = item_chars.iter().collect();
        let icol = column + start;
        if item_chars.is_empty() {
            f.errors.push(FieldError::Syntax {
                text: text.to_string(),
                column: icol,
                message: "empty list item".into(),
            });
            failed = true;
            continue;
        }
        if !parse_item(
            kind,
            &item_chars,
            &item_text,
            icol,
            lo,
            hi,
            &mut f,
            &mut set,
        ) {
            failed = true;
        }
    }
    if !failed {
        f.values = set.into_iter().collect();
    }
    f
}

fn split_commas(chars: &[char]) -> Vec<(usize, Vec<char>)> {
    let mut out = vec![];
    let mut start = 0;
    let mut cur = vec![];
    for (i, &c) in chars.iter().enumerate() {
        if c == ',' {
            out.push((start, std::mem::take(&mut cur)));
            start = i + 1;
        } else {
            cur.push(c);
        }
    }
    out.push((start, cur));
    out
}

#[allow(clippy::too_many_arguments)]
fn parse_item(
    kind: FieldKind,
    item: &[char],
    item_text: &str,
    icol: usize,
    lo: u32,
    hi: u32,
    f: &mut Field,
    set: &mut std::collections::BTreeSet<u32>,
) -> bool {
    // Split off a step.
    let slash = item.iter().position(|&c| c == '/');
    let (base, step_part) = match slash {
        Some(p) => (&item[..p], Some(&item[p + 1..])),
        None => (item, None),
    };
    let base_text: String = base.iter().collect();

    // cronie random syntax: [a]~[b]
    if let Some(t) = base.iter().position(|&c| c == '~') {
        f.random = true;
        f.random_bare = t == 0;
        if step_part.is_some() {
            f.errors.push(FieldError::Syntax {
                text: item_text.to_string(),
                column: icol,
                message: "a random range cannot have a step".into(),
            });
            return false;
        }
        let a: String = base[..t].iter().collect();
        let b: String = base[t + 1..].iter().collect();
        let av = if a.is_empty() {
            lo
        } else {
            match parse_number(kind, &a) {
                Num::Value(v) => v,
                _ => {
                    f.errors.push(FieldError::OutOfRange {
                        text: a,
                        column: icol,
                    });
                    return false;
                }
            }
        };
        let bv = if b.is_empty() {
            hi
        } else {
            match parse_number(kind, &b) {
                Num::Value(v) => v,
                _ => {
                    f.errors.push(FieldError::OutOfRange {
                        text: b,
                        column: icol,
                    });
                    return false;
                }
            }
        };
        if av > bv {
            // cronie rejects a reversed random range; record the values in
            // order so the rules can report it as a portability problem.
            for v in bv..=av {
                set.insert(v);
            }
            return true;
        }
        for v in av..=bv {
            set.insert(v);
        }
        return true;
    }

    let (a, b, is_range);
    let star_junk = base_text.starts_with('*') && base_text.len() > 1;
    if star_junk {
        f.junk.push((item_text.to_string(), icol));
    }
    if base_text == "*" || star_junk {
        a = lo;
        b = hi;
        is_range = true;
    } else if let Some(d) = base.iter().position(|&c| c == '-') {
        let left: String = base[..d].iter().collect();
        let right_all: Vec<char> = base[d + 1..].to_vec();
        let keep = right_all
            .iter()
            .take_while(|c| c.is_ascii_alphanumeric())
            .count();
        let right: String = right_all[..keep].iter().collect();
        if keep < right_all.len() && keep > 0 {
            f.junk.push((item_text.to_string(), icol));
        }
        is_range = true;
        let mut ok = true;
        a = match parse_number(kind, &left) {
            Num::Value(v) => v,
            Num::OutOfRange => {
                f.errors.push(FieldError::OutOfRange {
                    text: left.clone(),
                    column: icol,
                });
                ok = false;
                0
            }
            Num::BadName => {
                f.errors.push(FieldError::InvalidName {
                    text: left.clone(),
                    column: icol,
                });
                ok = false;
                0
            }
            Num::NotNumber => {
                f.errors.push(FieldError::Syntax {
                    text: item_text.to_string(),
                    column: icol,
                    message: "range start is missing or invalid".into(),
                });
                ok = false;
                0
            }
        };
        let rcol = icol + d + 1;
        b = match parse_number(kind, &right) {
            Num::Value(v) => v,
            Num::OutOfRange => {
                f.errors.push(FieldError::OutOfRange {
                    text: right.clone(),
                    column: rcol,
                });
                ok = false;
                0
            }
            Num::BadName => {
                f.errors.push(FieldError::InvalidName {
                    text: right.clone(),
                    column: rcol,
                });
                ok = false;
                0
            }
            Num::NotNumber => {
                f.errors.push(FieldError::Syntax {
                    text: item_text.to_string(),
                    column: rcol,
                    message: "range end is missing or invalid".into(),
                });
                ok = false;
                0
            }
        };
        if !ok {
            return false;
        }
        if a > b {
            // Both crons accept a reversed range but select no value at all,
            // so the entry silently never runs.
            f.errors.push(FieldError::ReversedRange {
                text: item_text.to_string(),
                column: icol,
            });
        }
    } else {
        is_range = false;
        let keep = base
            .iter()
            .take_while(|c| c.is_ascii_alphanumeric())
            .count();
        let head: String = base[..keep].iter().collect();
        if keep < base.len() && keep > 0 {
            // `*2` or `5x`: cronie rejects, Debian cron ignores the tail.
            f.junk.push((item_text.to_string(), icol));
        }
        match parse_number(kind, if keep > 0 { &head } else { &base_text }) {
            Num::Value(v) => {
                a = v;
                b = v;
            }
            Num::OutOfRange => {
                f.errors.push(FieldError::OutOfRange {
                    text: base_text.clone(),
                    column: icol,
                });
                return false;
            }
            Num::BadName => {
                f.errors.push(FieldError::InvalidName {
                    text: base_text.clone(),
                    column: icol,
                });
                return false;
            }
            Num::NotNumber => {
                f.errors.push(FieldError::Syntax {
                    text: item_text.to_string(),
                    column: icol,
                    message: "expected a number, name, `*`, range or list".into(),
                });
                return false;
            }
        }
    }

    let mut step = 1;
    if let Some(sp) = step_part {
        let stext: String = sp.iter().collect();
        let scol = icol + base.len() + 1;
        if !is_range {
            f.errors.push(FieldError::InvalidStep {
                text: item_text.to_string(),
                column: scol,
                message: "a step needs a range or `*` before it (e.g. `5-59/10` or `*/10`), a single value with `/step` is rejected by cron".into(),
            });
            return false;
        }
        let digits: String = stext.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.len() < stext.chars().count() && !digits.is_empty() {
            // `*/5/2`: cronie rejects, Debian cron ignores the tail.
            f.junk.push((item_text.to_string(), scol));
        }
        if digits.is_empty() {
            f.errors.push(FieldError::InvalidStep {
                text: item_text.to_string(),
                column: scol,
                message: "step must be a positive number".into(),
            });
            return false;
        }
        match digits.parse::<u32>() {
            Ok(0) | Err(_) => {
                f.errors.push(FieldError::InvalidStep {
                    text: item_text.to_string(),
                    column: scol,
                    message: if digits.parse::<u32>().is_ok() {
                        "step must not be 0".into()
                    } else {
                        "step is too large".into()
                    },
                });
                return false;
            }
            Ok(v) => step = v,
        }
    }
    if step > 1 && step > b - a {
        f.big_steps
            .push((item_text.to_string(), icol, step, (b - a).max(1)));
    }
    let mut v = a;
    while v <= b {
        set.insert(v);
        v += step;
    }
    true
}

fn looks_like_job_start(t: &str) -> bool {
    let t = t.strip_prefix('-').unwrap_or(t);
    t.starts_with('@')
        || t.starts_with('*')
        || t.starts_with('~')
        || MONTHS.contains(&t.to_ascii_lowercase().as_str())
        || DAYS.contains(&t.to_ascii_lowercase().as_str())
        || t.chars().next().is_some_and(|c| c.is_ascii_digit())
}

/// Parse a whole crontab.
pub fn parse(src: &str, format: Format) -> Document<'_> {
    let bom = src.starts_with('\u{feff}');
    let body = src.strip_prefix('\u{feff}').unwrap_or(src);
    let raw = split_lines(body);
    let missing_final_newline = !body.is_empty() && !body.ends_with('\n');
    let mut lines = Vec::new();
    for (i, text) in raw.into_iter().enumerate() {
        let no = i + 1;
        let content = text.strip_suffix('\r').unwrap_or(text);
        let trimmed = content.trim_start_matches([' ', '\t']);
        let mut line = Line {
            no,
            text,
            kind: LineKind::Invalid,
            env: None,
            job: None,
        };
        if trimmed.is_empty() || trimmed == "\r" {
            line.kind = LineKind::Blank;
        } else if trimmed.starts_with('#') {
            line.kind = LineKind::Comment;
        } else if let Some(env) = parse_env(content) {
            line.kind = LineKind::Env;
            line.env = Some(env);
        } else {
            let job = parse_job(content, format);
            line.kind = if job.is_some() {
                LineKind::Job
            } else {
                LineKind::Invalid
            };
            line.job = job;
        }
        lines.push(line);
    }
    Document {
        src,
        format,
        lines,
        missing_final_newline,
        bom,
    }
}

fn parse_job(content: &str, format: Format) -> Option<Job> {
    let lead = content.chars().take_while(|c| is_blank(*c)).count();
    let mut body: String = content.chars().skip(lead).collect();
    let mut extra = 0;
    if body.starts_with('-')
        && body[1..]
            .chars()
            .next()
            .is_some_and(|c| c == '@' || c == '*' || c.is_ascii_digit())
    {
        body.remove(0);
        extra = 1;
    }
    let first = tokens(&body, lead + extra + 1);
    let first_tok = first.first()?;
    if !looks_like_job_start(&first_tok.text) {
        return None;
    }
    let mut job = Job {
        macro_name: None,
        macro_column: 0,
        fields: vec![],
        time_tokens: vec![],
        user: None,
        command: String::new(),
        command_column: 0,
    };
    let need_user = format == Format::System;
    // Byte offset in `content` where the command starts.
    if let Some(m) = first_tok.text.strip_prefix('@') {
        job.macro_name = Some(m.to_string());
        job.macro_column = first_tok.column;
        job.time_tokens.push(first_tok.clone());
    } else {
        for (k, kind) in FIELD_KINDS.iter().enumerate() {
            let Some(tok) = first.get(k) else { break };
            // Stop if a token clearly cannot be a time field and we already
            // have something: keep it simple and take up to 5 tokens that look
            // like fields. A token is a field candidate if it starts with a
            // digit, `*`, or a letter (names) or `~`.
            let c = tok.text.chars().next().unwrap_or(' ');
            if !(c.is_ascii_alphanumeric() || c == '*' || c == '~') {
                break;
            }
            job.fields.push(parse_field(*kind, &tok.text, tok.column));
            job.time_tokens.push(tok.clone());
        }
    }
    let mut idx = job.time_tokens.len();
    let complete = job.time_tokens.len() == if job.macro_name.is_some() { 1 } else { 5 };
    if need_user
        && complete
        && let Some(u) = first.get(idx)
    {
        job.user = Some(u.clone());
        idx += 1;
    }
    // Command: rest of the line after the consumed tokens, trimmed at start.
    let chars: Vec<char> = content.chars().collect();
    let mut pos = 0;
    let mut seen = 0;
    let mut in_tok = false;
    while pos < chars.len() && seen < idx {
        if is_blank(chars[pos]) {
            if in_tok {
                in_tok = false;
                seen += 1;
            }
        } else {
            in_tok = true;
        }
        pos += 1;
    }
    while pos < chars.len() && is_blank(chars[pos]) {
        pos += 1;
    }
    let cmd: String = chars[pos..].iter().collect();
    job.command = cmd.trim_end_matches('\r').to_string();
    job.command_column = pos + 1;
    Some(job)
}
