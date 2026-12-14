//! Rule catalogue and checks.

use crate::config::Config;
use crate::parser::{Document, Env, FieldError, Format, Job, Line, LineKind, MACROS, MONTHS};
use crate::{Finding, Severity, in_cron_d};
use std::path::Path;

/// Static metadata for a rule.
#[derive(Debug, Clone, Copy)]
pub struct Rule {
    pub id: &'static str,
    pub name: &'static str,
    pub severity: Severity,
    pub category: &'static str,
    pub description: &'static str,
    pub fix: &'static str,
}

macro_rules! rule {
    ($id:literal, $name:literal, $sev:ident, $cat:literal, $desc:literal, $fix:literal) => {
        Rule {
            id: $id,
            name: $name,
            severity: Severity::$sev,
            category: $cat,
            description: $desc,
            fix: $fix,
        }
    };
}

/// Every rule, in ID order.
pub const RULES: &[Rule] = &[
    rule!(
        "CG001",
        "syntax-error",
        Error,
        "syntax",
        "A line that is neither a comment, an environment assignment (`NAME=value`) nor a job (a job starts with a digit, `*` or `@`). cron rejects it and logs an error such as `bad minute`, and the line never runs.",
        "Fix the line, or comment it out with `#`"
    ),
    rule!(
        "CG002",
        "wrong-field-count",
        Error,
        "syntax",
        "A job has fewer than five time fields (minute, hour, day of month, month, day of week). cron rejects the entry. Six-field Quartz/seconds syntax is not supported by cron either.",
        "Write exactly five time fields, e.g. `30 2 * * *`"
    ),
    rule!(
        "CG003",
        "out-of-range",
        Error,
        "value",
        "A value is outside the allowed range: minute 0-59, hour 0-23, day of month 1-31, month 1-12, day of week 0-7. cron rejects the entry.",
        "Use a value inside the range named in the message"
    ),
    rule!(
        "CG004",
        "reversed-range",
        Error,
        "value",
        "A range whose start is greater than its end (`5-1`, `fri-mon`). cron does not wrap ranges around and rejects the entry.",
        "Swap the ends, or write a list (`fri,sat,sun,mon`)"
    ),
    rule!(
        "CG005",
        "invalid-step",
        Error,
        "value",
        "A step that is 0, not a number, or attached to a single value (`5/10`). cron only allows steps after `*`, a range, or in cronie a name range, and rejects the entry otherwise.",
        "Write `*/n`, `a-b/n`, or a list of values"
    ),
    rule!(
        "CG006",
        "step-larger-than-range",
        Warning,
        "value",
        "A step larger than the range it steps through (`1-5/10`, `*/61` in minutes). cron accepts the entry but warns `Step size N higher than possible maximum`, and the field only ever matches its first value, which is rarely intended.",
        "Use a smaller step, or a single value"
    ),
    rule!(
        "CG007",
        "invalid-name",
        Error,
        "value",
        "A month or weekday name that cron does not know. Names must be the first three letters (`jan`..`dec`, `sun`..`sat`), case-insensitive; names are not allowed in the minute, hour or day-of-month fields. cron rejects the entry.",
        "Use the three-letter name or the number"
    ),
    rule!(
        "CG008",
        "invalid-macro",
        Error,
        "syntax",
        "An `@` shortcut that cron does not know. The valid ones are `@reboot`, `@yearly`, `@annually`, `@monthly`, `@weekly`, `@daily`, `@midnight` and `@hourly` (lowercase). cron rejects the entry.",
        "Use one of the supported shortcuts, or five time fields"
    ),
    rule!(
        "CG009",
        "invalid-field-syntax",
        Error,
        "syntax",
        "A time field with malformed syntax: an empty list item (`1,,2`, `1,`), a range missing a start or end (`-5`, `5-`), `**`, or stray characters. cron rejects the entry.",
        "Fix the field; lists are `a,b,c`, ranges `a-b`, steps `a-b/n` or `*/n`"
    ),
    rule!(
        "CG010",
        "unescaped-percent",
        Warning,
        "command",
        "An unescaped `%` in the command. cron turns the first unescaped `%` into a newline and sends everything after it to the command's standard input, so `date +%Y-%m-%d` runs as `date +` with `-m-%d` on stdin. Quoting does not protect `%`.",
        "Escape every literal `%` as `\\%`"
    ),
    rule!(
        "CG011",
        "missing-trailing-newline",
        Warning,
        "file",
        "The file does not end with a newline. cron requires every entry to end in a newline; the last line may be ignored and cron logs that the crontab is (at least partially) broken.",
        "Add a newline at the end of the file"
    ),
    rule!(
        "CG012",
        "invalid-cron-d-filename",
        Warning,
        "file",
        "A file in a `cron.d` directory whose name contains characters outside `[A-Za-z0-9_-]`, for example a dot (`backup.cron`) or a `~` suffix. Debian cron skips such files silently, like run-parts; cronie skips names starting with `.` or `#`, ending in `~`, `.rpmsave`, `.rpmorig` or `.rpmnew`. Either way the jobs may never run.",
        "Rename the file using only letters, digits, `_` and `-`"
    ),
    rule!(
        "CG013",
        "missing-user",
        Error,
        "format",
        "A system-format entry (`/etc/crontab`, `/etc/cron.d`) has no user column: the sixth field is missing or is clearly a command (a path, an option, a variable, a redirection). cron reads the sixth field as the user name; if no such user exists the entry is dropped, and if it does exist the command runs as that user.",
        "Insert the user to run as between the schedule and the command, e.g. `* * * * * root /usr/bin/job`"
    ),
    rule!(
        "CG014",
        "user-looks-like-schedule",
        Error,
        "format",
        "The user column of a system-format entry looks like a schedule field (`*`, a number, a range) or an `@` shortcut, which usually means an extra time field (seconds, year) was written. No real user is named that way, so cron drops the entry.",
        "Remove the extra field; cron has five time fields and no seconds or year field"
    ),
    rule!(
        "CG015",
        "empty-command",
        Warning,
        "command",
        "A job entry has a schedule (and user) but no command. cron rejects the entry.",
        "Add the command to run"
    ),
    rule!(
        "CG016",
        "invalid-mailto",
        Warning,
        "environment",
        "A `MAILTO` value that cannot receive mail: whitespace inside an unquoted-looking address list, an empty item in a comma-separated list, or characters not valid in a user name or address. cron only sends mail to valid local users on some systems, and a malformed value can silently lose job output.",
        "Use `MAILTO=\"\"` to disable mail, or a comma-separated list of users/addresses without spaces"
    ),
    rule!(
        "CG017",
        "relative-command-without-path",
        Warning,
        "command",
        "The command is a relative path (`./job.sh`, `bin/job`) and no `PATH` is set earlier in the file. cron runs commands with the working directory set to the user's home directory and a minimal default `PATH`, so relative paths depend on where the job's owner keeps files and usually fail.",
        "Use an absolute path, or `cd` into the right directory first"
    ),
    rule!(
        "CG018",
        "duplicate-entry",
        Warning,
        "correctness",
        "The same schedule, user and command appear more than once in the file. cron runs every entry, so the job runs twice at the same time.",
        "Remove the duplicate entry"
    ),
    rule!(
        "CG019",
        "impossible-date",
        Error,
        "schedule",
        "The day-of-month and month fields can never match a real date together, for example day 30 or 31 in February, or day 31 in April, June, September or November. The job never runs (unless the day-of-week field is restricted, see CG020).",
        "Pick a day that exists in the selected months"
    ),
    rule!(
        "CG020",
        "dom-and-dow-restricted",
        Info,
        "schedule",
        "Both day of month and day of week are restricted (neither starts with `*`). cron runs the job when *either* field matches, not both: `0 0 13 * 5` runs on the 13th and on every Friday. This surprises people who expect AND.",
        "If you meant AND, restrict one field and test the other in the command, e.g. `0 0 13 * * [ \"$(date +\\%u)\" = 5 ] && cmd`"
    ),
    rule!(
        "CG021",
        "carriage-return",
        Warning,
        "file",
        "A line ends with a carriage return (Windows CRLF line endings). cron does not strip `\\r`, so it becomes part of the command or of an environment value, which breaks commands and paths in confusing ways.",
        "Convert the file to Unix line endings (LF)"
    ),
    rule!(
        "CG022",
        "suspicious-character",
        Warning,
        "file",
        "A non-ASCII space (such as a no-break space) or a smart quote (`“ ” ‘ ’`) outside a comment. These often come from copying snippets from web pages or word processors; cron does not treat them as whitespace or quotes, so the line fails or behaves differently.",
        "Replace them with plain spaces and ASCII quotes"
    ),
    rule!(
        "CG023",
        "suspicious-secret",
        Warning,
        "security",
        "A command or environment value looks like it contains a password, token or access key. Crontabs are often world-readable (`/etc/crontab` and `/etc/cron.d` are), end up in backups and configuration management, and the command line is visible in the process list.",
        "Load secrets from a root-only file or a secret manager inside the job instead of writing them into the crontab"
    ),
    rule!(
        "CG024",
        "invalid-env-name",
        Error,
        "environment",
        "An environment assignment whose name is not a valid variable name (letters, digits and `_`, not starting with a digit). cron stores it anyway, but no program can read it.",
        "Rename the variable"
    ),
    rule!(
        "CG025",
        "env-no-expansion",
        Warning,
        "environment",
        "An environment value uses `$VAR`, `${VAR}` or a leading `~`. cron does not expand variables or tildes in assignments, so `PATH=$HOME/bin:$PATH` sets a literal `$HOME/...` path (cronie expands only `MAILTO` and `MAILFROM`).",
        "Write the full value, e.g. `PATH=/home/alice/bin:/usr/bin:/bin`"
    ),
    rule!(
        "CG026",
        "invalid-random-delay",
        Warning,
        "environment",
        "`RANDOM_DELAY` (cronie) is not a non-negative number of minutes, so cronie ignores it or treats it unexpectedly.",
        "Set `RANDOM_DELAY` to a whole number of minutes, e.g. `RANDOM_DELAY=10`"
    ),
    rule!(
        "CG027",
        "user-format-with-user-column",
        Warning,
        "format",
        "A user-format entry (no user column) whose command starts with `root` or another account name followed by a command. This usually means a system-format line was pasted into a user crontab; cron then tries to run `root` as a command and fails.",
        "Remove the user name, or lint the file as a system crontab with `--format-type system`"
    ),
    rule!(
        "CG028",
        "trailing-whitespace",
        Info,
        "style",
        "Trailing spaces or tabs. Harmless for job lines, but in an unquoted environment value only trailing blanks are trimmed, and trailing whitespace makes diffs noisy.",
        "Remove the trailing whitespace"
    ),
    rule!(
        "CG029",
        "cronie-extension",
        Info,
        "portability",
        "Random-range syntax with `~` that the two cron implementations interpret differently: a leading `~` (`~`, `~15`) is accepted only by cronie, and a reversed random range (`15~6`) is rejected by cronie while Debian cron ignores the `~...` part. Well-formed ranges such as `6~15` and cronie variables (`CRON_TZ`, `RANDOM_DELAY`, `MAILFROM`, ...) are not flagged.",
        "Write an explicit value or list if the crontab must behave the same on Debian cron and cronie"
    ),
    rule!(
        "CG030",
        "unknown-inline-ignore",
        Warning,
        "correctness",
        "A `# crontabguard: ignore` comment names a rule ID that does not exist, so it suppresses nothing.",
        "Use a valid rule ID (see `crontabguard rules`)"
    ),
    rule!(
        "CG031",
        "trailing-junk-in-field",
        Warning,
        "portability",
        "Extra characters after a value, range or step (`1-2-3`, `*2`, `*/5/2`, `5x`). Debian cron silently ignores the extra characters, but cronie rejects the entry (`bad minute`...), so the crontab is not portable.",
        "Remove the extra characters"
    ),
];

pub fn rule(id: &str) -> Option<&'static Rule> {
    RULES.iter().find(|r| r.id.eq_ignore_ascii_case(id))
}

struct Ctx<'a, 'b> {
    doc: &'a Document<'b>,
    out: Vec<Finding>,
}

impl Ctx<'_, '_> {
    fn add(&mut self, id: &'static str, line: usize, column: usize, message: String) {
        let r = rule(id).expect("known rule");
        self.out.push(Finding {
            rule: r.id,
            severity: r.severity,
            message,
            line: line.max(1),
            column: column.max(1),
        });
    }
}

pub fn check(doc: &Document, path: &Path, _cfg: &Config) -> Vec<Finding> {
    let mut ctx = Ctx { doc, out: vec![] };

    if doc.missing_final_newline {
        let last = doc.lines.len();
        ctx.add(
            "CG011",
            last,
            1,
            "file does not end with a newline; cron may ignore the last line".into(),
        );
    }
    if doc.bom {
        ctx.add(
            "CG022",
            1,
            1,
            "file starts with a UTF-8 byte order mark; cron reads it as part of the first line"
                .into(),
        );
    }
    check_filename(&mut ctx, path);
    check_inline_ignores(&mut ctx);

    let mut path_set = false;
    let mut seen: Vec<(String, usize)> = Vec::new();

    for line in &doc.lines {
        let text = line.text;
        if text.ends_with('\r') {
            ctx.add(
                "CG021",
                line.no,
                text.chars().count(),
                "line ends with a carriage return (CRLF); cron keeps the `\\r` as part of the line"
                    .into(),
            );
        }
        let body = text.strip_suffix('\r').unwrap_or(text);
        if line.kind != LineKind::Comment
            && line.kind != LineKind::Blank
            && body.len() != body.trim_end_matches([' ', '\t']).len()
        {
            ctx.add(
                "CG028",
                line.no,
                body.trim_end_matches([' ', '\t']).chars().count() + 1,
                "trailing whitespace".into(),
            );
        }
        if line.kind != LineKind::Comment {
            check_suspicious_chars(&mut ctx, line.no, body);
        }
        match line.kind {
            LineKind::Env => {
                let env = line.env.as_ref().unwrap();
                check_env(&mut ctx, line, env);
                if env.name == "PATH" {
                    path_set = true;
                }
                check_secret(&mut ctx, line.no, env.value_column, &env.value);
            }
            LineKind::Job => {
                let job = line.job.as_ref().unwrap();
                check_job(&mut ctx, line, job, path_set);
                check_secret(&mut ctx, line.no, job.command_column, &job.command);
                if !job.command.trim().is_empty() {
                    let key = job_key(job);
                    if let Some((_, first)) = seen.iter().find(|(k, _)| *k == key) {
                        ctx.add(
                            "CG018",
                            line.no,
                            1,
                            format!(
                                "duplicate entry; the same job is already defined on line {first}"
                            ),
                        );
                    } else {
                        seen.push((key, line.no));
                    }
                }
            }
            LineKind::Invalid => {
                let col = body.chars().take_while(|c| *c == ' ' || *c == '\t').count() + 1;
                let word = body.split_whitespace().next().unwrap_or("");
                ctx.add(
                    "CG001",
                    line.no,
                    col,
                    format!(
                        "cannot parse `{word}` as a job, an environment assignment or a comment"
                    ),
                );
            }
            _ => {}
        }
    }
    ctx.out
}

fn job_key(job: &Job) -> String {
    let mut k = String::new();
    if let Some(m) = &job.macro_name {
        k.push('@');
        k.push_str(m);
    }
    for f in &job.fields {
        k.push_str(&f.text);
        k.push(' ');
    }
    if let Some(u) = &job.user {
        k.push_str(&u.text);
    }
    k.push('\u{1}');
    k.push_str(job.command.trim());
    k
}

fn check_filename(ctx: &mut Ctx, path: &Path) {
    if !in_cron_d(path) {
        return;
    }
    let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
        return;
    };
    if name.starts_with('.') {
        ctx.add(
            "CG012",
            1,
            1,
            format!("`{name}` starts with a dot; cron ignores hidden files in cron.d"),
        );
        return;
    }
    if let Some(bad) = name
        .chars()
        .find(|c| !(c.is_ascii_alphanumeric() || *c == '_' || *c == '-'))
    {
        ctx.add(
            "CG012",
            1,
            1,
            format!(
                "cron.d file name `{name}` contains `{bad}`; names must match [A-Za-z0-9_-], otherwise Debian cron silently ignores the file"
            ),
        );
    }
}

fn check_inline_ignores(ctx: &mut Ctx) {
    for line in &ctx.doc.lines {
        if line.kind != LineKind::Comment {
            continue;
        }
        let Some(idx) = line.text.find("crontabguard:") else {
            continue;
        };
        let rest = line.text[idx + "crontabguard:".len()..].trim_start();
        let Some(rest) = rest.strip_prefix("ignore") else {
            continue;
        };
        if rest.starts_with("-file") {
            continue;
        }
        for tok in rest.split(|c: char| c == ',' || c.is_whitespace()) {
            if tok.is_empty() {
                continue;
            }
            let up = tok.to_uppercase();
            if up.starts_with("CG") && rule(&up).is_none() {
                ctx.add(
                    "CG030",
                    line.no,
                    1,
                    format!("inline ignore names unknown rule `{tok}`"),
                );
            } else if !up.starts_with("CG") {
                break;
            }
        }
    }
}

fn check_suspicious_chars(ctx: &mut Ctx, no: usize, body: &str) {
    for (i, c) in body.chars().enumerate() {
        let what = match c {
            '\u{a0}' | '\u{2000}'..='\u{200b}' | '\u{202f}' | '\u{205f}' | '\u{3000}' => {
                "a non-ASCII space"
            }
            '\u{2018}' | '\u{2019}' | '\u{201c}' | '\u{201d}' => "a smart quote",
            '\u{2013}' | '\u{2014}' => "a typographic dash",
            _ => continue,
        };
        ctx.add(
            "CG022",
            no,
            i + 1,
            format!(
                "{what} (U+{:04X}) here; cron does not treat it like its ASCII counterpart",
                c as u32
            ),
        );
    }
}

fn valid_env_name(name: &str) -> bool {
    let mut cs = name.chars();
    cs.next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && cs.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn check_env(ctx: &mut Ctx, line: &Line, env: &Env) {
    if !valid_env_name(&env.name) {
        ctx.add(
            "CG024",
            line.no,
            env.name_column,
            format!("`{}` is not a valid environment variable name", env.name),
        );
    }
    let v = env.value.trim();
    let expands = env.name == "MAILTO" || env.name == "MAILFROM";
    if !expands && !env.quoted {
        let tilde = v.starts_with('~');
        let dollar = v.contains('$');
        if tilde || dollar {
            ctx.add(
                "CG025",
                line.no,
                env.value_column,
                format!(
                    "{}={} uses `$`/`~`, which cron does not expand in assignments",
                    env.name, env.value
                ),
            );
        }
    }
    if env.name == "RANDOM_DELAY" && (v.is_empty() || !v.chars().all(|c| c.is_ascii_digit())) {
        ctx.add(
            "CG026",
            line.no,
            env.value_column,
            format!("RANDOM_DELAY=`{v}` is not a number of minutes"),
        );
    }
    if env.name == "MAILTO" {
        check_mailto(ctx, line.no, env);
    }
}

fn check_mailto(ctx: &mut Ctx, no: usize, env: &Env) {
    let v = env.value.trim();
    if v.is_empty() {
        return; // MAILTO="" disables mail
    }
    let problem = if v.chars().any(|c| c.is_whitespace()) {
        Some("contains whitespace")
    } else if v.split(',').any(|p| p.is_empty()) {
        Some("has an empty item in the comma-separated list")
    } else if v.contains('$') {
        None // cronie expands $USER etc.
    } else if !v
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "@._%+-".contains(c) || c == ',')
    {
        Some("contains characters not valid in a user name or mail address")
    } else {
        None
    };
    if let Some(p) = problem {
        ctx.add("CG016", no, env.value_column, format!("MAILTO=`{v}` {p}"));
    }
}

fn is_command_like(t: &str) -> bool {
    let first = t.chars().next().unwrap_or(' ');
    matches!(
        first,
        '/' | '.'
            | '-'
            | '$'
            | '~'
            | '('
            | '{'
            | '"'
            | '\''
            | '\\'
            | '&'
            | ';'
            | '!'
            | '['
            | '@'
            | '*'
            | '>'
            | '<'
            | '|'
    ) || t.contains('/')
        || t.contains('=') && !t.starts_with('=')
}

fn looks_like_schedule(t: &str) -> bool {
    t.starts_with('@')
        || (!t.is_empty()
            && t.chars()
                .all(|c| c.is_ascii_digit() || matches!(c, '*' | ',' | '-' | '/' | '~')))
}

fn check_job(ctx: &mut Ctx, line: &Line, job: &Job, path_set: bool) {
    let no = line.no;
    if let Some(m) = &job.macro_name {
        if !MACROS.contains(&m.as_str()) {
            let hint = MACROS
                .iter()
                .find(|k| k.eq_ignore_ascii_case(m))
                .map(|k| format!("; did you mean @{k}?"))
                .unwrap_or_default();
            ctx.add(
                "CG008",
                no,
                job.macro_column,
                format!("unknown shortcut `@{m}`{hint}"),
            );
        }
    } else {
        let expected = 5;
        if job.time_tokens.len() < expected {
            ctx.add(
                "CG002",
                no,
                job.time_tokens.first().map(|t| t.column).unwrap_or(1),
                format!(
                    "job has {} time field(s), expected 5 (minute hour day-of-month month day-of-week)",
                    job.time_tokens.len()
                ),
            );
            return;
        }
        for f in &job.fields {
            if f.random && !f.random_bare && random_reversed(&f.text) {
                ctx.add(
                    "CG029",
                    no,
                    f.column,
                    format!("`{}`: Debian cron ignores `~...` and uses only the value before it, cronie treats it as a random range and rejects reversed ranges", f.text),
                );
            }
            for (t, col) in &f.junk {
                ctx.add(
                    "CG031",
                    no,
                    *col,
                    format!("`{t}` in the {} field has extra characters after the value; Debian cron ignores them, cronie rejects the entry", f.kind.name()),
                );
            }
            if f.random_bare {
                ctx.add(
                    "CG029",
                    no,
                    f.column,
                    format!("`{}`: a leading `~` is only accepted by cronie; Debian cron rejects the entry", f.text),
                );
            }
            for (t, col, step, max) in &f.big_steps {
                ctx.add(
                    "CG006",
                    no,
                    *col,
                    format!(
                        "step in `{t}` is {step}, larger than the maximum {max} for this range"
                    ),
                );
            }
            for e in &f.errors {
                let (lo, hi) = f.kind.bounds();
                match e {
                    FieldError::OutOfRange { text, column } => ctx.add(
                        "CG003",
                        no,
                        *column,
                        format!(
                            "{} value `{text}` is out of range ({lo}-{hi})",
                            f.kind.name()
                        ),
                    ),
                    FieldError::ReversedRange { text, column } => ctx.add(
                        "CG004",
                        no,
                        *column,
                        format!("reversed range `{text}` in the {} field", f.kind.name()),
                    ),
                    FieldError::InvalidStep {
                        column, message, ..
                    } => ctx.add(
                        "CG005",
                        no,
                        *column,
                        format!("invalid step in the {} field: {message}", f.kind.name()),
                    ),
                    FieldError::InvalidName { text, column } => {
                        let names = match f.kind {
                            crate::parser::FieldKind::Month => " (expected jan..dec)",
                            crate::parser::FieldKind::Dow => " (expected sun..sat)",
                            _ => " (names are only allowed for month and day of week)",
                        };
                        ctx.add(
                            "CG007",
                            no,
                            *column,
                            format!(
                                "invalid name `{text}` in the {} field{names}",
                                f.kind.name()
                            ),
                        )
                    }
                    FieldError::Syntax {
                        text,
                        column,
                        message,
                    } => ctx.add(
                        "CG009",
                        no,
                        *column,
                        format!("invalid {} field `{text}`: {message}", f.kind.name()),
                    ),
                }
            }
        }
    }

    // User column (system format).
    let mut command = job.command.as_str();
    let mut command_col = job.command_column;
    if ctx.doc.format == Format::System {
        match &job.user {
            None => {
                ctx.add(
                    "CG013",
                    no,
                    job.command_column,
                    "system crontab entry has no user column and no command".into(),
                );
            }
            Some(u) => {
                if looks_like_schedule(&u.text) {
                    ctx.add(
                        "CG014",
                        no,
                        u.column,
                        format!("user column `{}` looks like a schedule field", u.text),
                    );
                } else if is_command_like(&u.text) {
                    ctx.add(
                        "CG013",
                        no,
                        u.column,
                        format!(
                            "user column `{}` looks like a command; system crontabs need a user between the schedule and the command",
                            u.text
                        ),
                    );
                }
            }
        }
    } else {
        // user format: detect a pasted system line
        let toks: Vec<&str> = command.split_whitespace().collect();
        if toks.len() >= 2
            && matches!(
                toks[0],
                "root" | "daemon" | "nobody" | "www-data" | "cron" | "sys" | "bin"
            )
            && (is_command_like(toks[1]) || toks[1].contains('/'))
        {
            ctx.add(
                "CG027",
                no,
                command_col,
                format!("command starts with `{}` followed by a command; is this a system crontab line?", toks[0]),
            );
        }
    }

    if command.trim().is_empty() {
        let user_missing = ctx.doc.format == Format::System
            && job.user.as_ref().is_some_and(|u| is_command_like(&u.text));
        if !user_missing {
            let msg = if ctx.doc.format == Format::System {
                "job has no command after the user column (cronie rejects such entries)"
            } else {
                "job has no command (cronie rejects such entries; Debian cron accepts them but runs nothing)"
            };
            ctx.add("CG015", no, command_col, msg.into());
        }
        return;
    }
    let star_command = command.trim_start().starts_with('*') && ctx.doc.format == Format::User;
    if star_command {
        ctx.add(
            "CG001",
            no,
            command_col,
            "command starts with `*`; cron rejects the entry as a bad command".into(),
        );
    }

    check_percent(ctx, no, command_col, command);

    // Relative command path.
    let first = command.split_whitespace().next().unwrap_or("");
    let word = first.trim_start_matches(['-', '@', '+']);
    let relative = (word.starts_with("./") || word.starts_with("../"))
        || (word.contains('/')
            && !word.starts_with('/')
            && !word.starts_with('$')
            && !word.starts_with('~')
            && !word.starts_with('"')
            && !word.starts_with('\''));
    if relative && !path_set && !star_command {
        ctx.add(
            "CG017",
            no,
            command_col,
            format!("command `{word}` is a relative path and PATH is not set in this crontab; it is resolved from the user's home directory"),
        );
    }

    // Impossible dates and DOM/DOW.
    if job.macro_name.is_none() && job.fields.len() == 5 {
        let dom = &job.fields[2];
        let mon = &job.fields[3];
        let dow = &job.fields[4];
        if dom.ok() && mon.ok() && dow.ok() && !dom.values.is_empty() && !mon.values.is_empty() {
            let possible = dom
                .values
                .iter()
                .any(|d| mon.values.iter().any(|m| *d <= days_in_month(*m)));
            if !possible {
                let id = if dow.star { "CG019" } else { "CG020" };
                if dow.star {
                    ctx.add(
                        id,
                        no,
                        dom.column,
                        format!(
                            "day-of-month `{}` never occurs in month `{}`",
                            dom.text, mon.text
                        ),
                    );
                }
            }
            if !dom.star && !dow.star {
                ctx.add(
                    "CG020",
                    no,
                    dow.column,
                    "day-of-month and day-of-week are both restricted; cron runs the job when either matches (OR), not both".into(),
                );
            }
        }
    }
    let _ = (&mut command, &mut command_col, MONTHS);
}

fn random_reversed(text: &str) -> bool {
    text.split(',').any(|item| {
        let Some((a, b)) = item.split_once('~') else {
            return false;
        };
        matches!((a.parse::<u32>(), b.parse::<u32>()), (Ok(a), Ok(b)) if a > b)
    })
}

fn days_in_month(m: u32) -> u32 {
    match m {
        2 => 29,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn check_percent(ctx: &mut Ctx, no: usize, col: usize, command: &str) {
    // cron: a backslash escapes a following `%` or `\`; any other unescaped
    // `%` ends the command and starts stdin.
    let chars: Vec<char> = command.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() && (chars[i + 1] == '%' || chars[i + 1] == '\\')
        {
            i += 2;
            continue;
        }
        if chars[i] == '%' {
            ctx.add(
                "CG010",
                no,
                col + i,
                "unescaped `%` in the command; cron replaces it with a newline and passes the rest as stdin (write `\\%`)".into(),
            );
            return;
        }
        i += 1;
    }
}

fn check_secret(ctx: &mut Ctx, no: usize, col: usize, text: &str) {
    let lower = text.to_ascii_lowercase();
    let mut hit: Option<&str> = None;
    // Well-known token prefixes.
    for (p, what) in [
        ("akia", "an AWS access key ID"),
        ("asia", "an AWS access key ID"),
        ("ghp_", "a GitHub token"),
        ("gho_", "a GitHub token"),
        ("github_pat_", "a GitHub token"),
        ("xoxb-", "a Slack token"),
        ("xoxp-", "a Slack token"),
        ("-----begin ", "a private key"),
    ] {
        if let Some(pos) = lower.find(p) {
            let after = &text[pos + p.len()..];
            let ok = match p {
                "akia" | "asia" => {
                    after.len() >= 16
                        && after[..16]
                            .chars()
                            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
                        && text[pos..pos + 4].chars().all(|c| c.is_ascii_uppercase())
                }
                "-----begin " => lower[pos..].contains("private key"),
                _ => after.len() >= 10,
            };
            if ok {
                hit = Some(what);
                break;
            }
        }
    }
    if hit.is_none() {
        // key=value or --key=value / --key value with a secret-looking key
        let keys = [
            "password",
            "passwd",
            "pass",
            "secret",
            "token",
            "api_key",
            "apikey",
            "api-key",
            "access_key",
            "auth_token",
        ];
        let bytes: Vec<char> = lower.chars().collect();
        for k in keys {
            let mut from = 0;
            while let Some(p) = lower[from..].find(k) {
                let start = from + p;
                from = start + k.len();
                let before_ok = start == 0
                    || !lower[..start]
                        .chars()
                        .last()
                        .is_some_and(|c| c.is_ascii_alphanumeric())
                    || k.len() >= 5;
                let rest = lower[start + k.len()..].trim_start_matches(['"', '\'']);
                let rest = rest.trim_start();
                let sep = rest.starts_with('=') || rest.starts_with(':');
                if !before_ok || !sep {
                    continue;
                }
                let val = rest[1..].trim_start_matches([' ', '"', '\'']);
                let val_end = val
                    .find(|c: char| {
                        c.is_whitespace() || c == '"' || c == '\'' || c == ';' || c == '&'
                    })
                    .unwrap_or(val.len());
                let v = &val[..val_end];
                if v.len() >= 4
                    && !v.starts_with('$')
                    && !v.starts_with('<')
                    && !v.starts_with('{')
                    && !matches!(
                        v,
                        "xxx"
                            | "xxxx"
                            | "changeme"
                            | "password"
                            | "secret"
                            | "none"
                            | "null"
                            | "redacted"
                    )
                {
                    hit = Some("a hard-coded password or token");
                    break;
                }
            }
            if hit.is_some() {
                break;
            }
        }
        let _ = bytes;
    }
    if let Some(what) = hit {
        ctx.add(
            "CG023",
            no,
            col,
            format!(
                "command appears to contain {what}; crontabs are often readable by other users"
            ),
        );
    }
}
