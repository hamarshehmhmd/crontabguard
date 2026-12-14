//! crontabguard: a fast, offline linter for crontabs: the system crontab
//! (`/etc/crontab`), `/etc/cron.d/*` files, user crontabs (spool files) and
//! `crontab -l` output read from stdin.
//!
//! The parser follows the behaviour of Vixie cron (Debian `cron`) and cronie,
//! so it works on any OS (macOS, Windows, minimal CI containers) without cron
//! installed.

pub mod config;
pub mod output;
pub mod parser;
pub mod rules;

use serde::Serialize;
use std::path::{Component, Path, PathBuf};

pub use config::Config;
pub use parser::{Format, FormatChoice};

/// Finding severity, ordered from least to most severe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Warning,
    Error,
}

impl Severity {
    pub fn as_str(&self) -> &'static str {
        match self {
            Severity::Info => "info",
            Severity::Warning => "warning",
            Severity::Error => "error",
        }
    }
}

impl std::str::FromStr for Severity {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "info" | "note" => Ok(Severity::Info),
            "warning" | "warn" => Ok(Severity::Warning),
            "error" => Ok(Severity::Error),
            "never" | "none" => Err("never".into()),
            o => Err(format!(
                "unknown severity '{o}' (expected info, warning, error)"
            )),
        }
    }
}

/// A single lint finding.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Finding {
    pub rule: &'static str,
    pub severity: Severity,
    pub message: String,
    pub line: usize,
    pub column: usize,
}

/// Findings for one file.
#[derive(Debug, Clone, Serialize)]
pub struct FileReport {
    pub path: String,
    pub findings: Vec<Finding>,
}

fn components(path: &Path) -> Vec<String> {
    path.components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect()
}

/// True if `path` is inside an `/etc/cron.d`-style directory.
pub fn in_cron_d(path: &Path) -> bool {
    path.parent().is_some_and(|p| {
        components(p)
            .last()
            .is_some_and(|c| c.eq_ignore_ascii_case("cron.d"))
    })
}

fn is_system_name(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let lower = name.to_ascii_lowercase();
    lower == "crontab" || lower.ends_with(".system-crontab") || lower.ends_with(".syscrontab")
}

fn is_user_spool(path: &Path) -> bool {
    let comps = components(path);
    comps.windows(2).any(|w| w[0] == "spool" && w[1] == "cron")
        || comps.iter().any(|c| c == "crontabs")
}

/// Guess the crontab format from a path: `/etc/crontab` and anything in a
/// `cron.d` directory use the system format (with a user column); spool files
/// (`/var/spool/cron/...`) and everything else default to the user format.
/// `None` means "no opinion, default to user".
pub fn detect_format(path: &Path) -> Option<Format> {
    if is_system_name(path) || in_cron_d(path) {
        Some(Format::System)
    } else if is_user_spool(path) {
        Some(Format::User)
    } else {
        None
    }
}

const MARKER: &str = "crontabguard:";

#[derive(Debug, PartialEq)]
enum Directive {
    IgnoreFile,
    /// Rule IDs to ignore; `ALL` means every rule.
    Ignore(Vec<String>),
}

fn parse_directive(text: &str) -> Option<Directive> {
    let idx = text.find(MARKER)?;
    let rest = text[idx + MARKER.len()..].trim_start();
    if rest.starts_with("ignore-file") {
        return Some(Directive::IgnoreFile);
    }
    let rest = rest.strip_prefix("ignore")?;
    let ids: Vec<String> = rest
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_uppercase())
        .take_while(|s| s.starts_with("CG"))
        .collect();
    Some(Directive::Ignore(if ids.is_empty() {
        vec!["ALL".into()]
    } else {
        ids
    }))
}

/// Lint crontab contents. `path` is only used for path-based checks (the
/// `cron.d` file name) and may be empty.
pub fn lint_str(src: &str, path: &Path, format: Format, cfg: &Config) -> Vec<Finding> {
    let doc = parser::parse(src, format);
    let directives: Vec<(usize, Directive)> = doc
        .lines
        .iter()
        .filter(|l| l.kind == parser::LineKind::Comment)
        .filter_map(|l| parse_directive(l.text).map(|d| (l.no, d)))
        .collect();
    if directives.iter().any(|(_, d)| *d == Directive::IgnoreFile) {
        return vec![];
    }
    let raw = rules::check(&doc, path, cfg);

    // A suppression comment applies to the next non-comment, non-blank line.
    // File-level findings are reported on line 1.
    let mut suppress: Vec<(usize, Vec<String>)> = Vec::new();
    for (line, d) in directives {
        let Directive::Ignore(ids) = d else { continue };
        let next = doc
            .lines
            .iter()
            .find(|l| {
                l.no > line
                    && !matches!(l.kind, parser::LineKind::Comment | parser::LineKind::Blank)
            })
            .map(|l| l.no);
        if let Some(ln) = next {
            suppress.push((ln, ids.clone()));
            let only_comments_before = doc.lines[..ln - 1]
                .iter()
                .all(|l| matches!(l.kind, parser::LineKind::Comment | parser::LineKind::Blank));
            if ln > 1 && only_comments_before {
                suppress.push((1, ids));
            }
        }
    }

    let mut out = Vec::new();
    for mut f in raw {
        if !cfg.enabled(f.rule) {
            continue;
        }
        let ignored = suppress
            .iter()
            .any(|(ln, ids)| *ln == f.line && ids.iter().any(|i| i == f.rule || i == "ALL"));
        if ignored {
            continue;
        }
        if let Some(sev) = cfg.severity_override(f.rule) {
            f.severity = sev;
        }
        out.push(f);
    }
    out.sort_by(|a, b| (a.line, a.column, a.rule).cmp(&(b.line, b.column, b.rule)));
    out.dedup();
    out
}

const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "vendor",
    ".venv",
    "venv",
    ".tox",
];

/// Expand paths: files are kept as-is, directories are searched recursively
/// for crontab files.
pub fn discover(paths: &[PathBuf]) -> std::io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for p in paths {
        if p.is_dir() {
            walk(p, &mut out)?;
        } else {
            out.push(p.clone());
        }
    }
    Ok(out)
}

/// A file counts as a crontab when it sits in a `cron.d` or `crontabs`
/// directory, is named `crontab`, or ends in `.crontab`, `.cron` or
/// `.cron.d`. In the fixture directories of this project every file counts.
fn is_crontab_file(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if name == "crontab"
        || name.ends_with(".crontab")
        || name.ends_with(".cron")
        || name.ends_with(".cron.d")
        || name.ends_with(".crond")
    {
        return true;
    }
    let parent = path
        .parent()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if parent == "cron.d" || parent == "crontabs" {
        return true;
    }
    // Fixture roots: tests/fixtures/<kind>/<file> with no extension.
    components(path)
        .windows(2)
        .any(|w| w[0] == "fixtures" && matches!(w[1].as_str(), "good" | "bad" | "ignored" | "user"))
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let mut entries = std::fs::read_dir(dir)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let path = e.path();
        let name = e.file_name();
        let name = name.to_string_lossy();
        let ft = e.file_type()?;
        if ft.is_dir() {
            if !SKIP_DIRS.contains(&name.as_ref()) {
                walk(&path, out)?;
            }
        } else if ft.is_file() && is_crontab_file(&path) && looks_like_text(&path) {
            out.push(path);
        }
    }
    Ok(())
}

/// Directory scans skip binary files (compiled scripts, archives...). Files
/// passed explicitly are always linted.
fn looks_like_text(path: &Path) -> bool {
    match std::fs::read(path) {
        Ok(bytes) => !bytes.iter().take(8192).any(|&b| b == 0),
        Err(_) => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directive_parsing() {
        assert_eq!(
            parse_directive(" crontabguard: ignore CG301, cg302 because reasons"),
            Some(Directive::Ignore(vec!["CG301".into(), "CG302".into()]))
        );
        assert_eq!(
            parse_directive(" crontabguard: ignore"),
            Some(Directive::Ignore(vec!["ALL".into()]))
        );
        assert_eq!(
            parse_directive(" crontabguard: ignore-file"),
            Some(Directive::IgnoreFile)
        );
        assert_eq!(parse_directive(" plain comment"), None);
    }

    #[test]
    fn format_detection() {
        assert_eq!(
            detect_format(Path::new("/etc/crontab")),
            Some(Format::System)
        );
        assert_eq!(
            detect_format(Path::new("roles/x/files/cron.d/backup")),
            Some(Format::System)
        );
        assert_eq!(
            detect_format(Path::new("/var/spool/cron/crontabs/alice")),
            Some(Format::User)
        );
        assert_eq!(detect_format(Path::new("alice.crontab")), None);
        assert!(in_cron_d(Path::new("etc/cron.d/foo")));
        assert!(!in_cron_d(Path::new("cron.d")));
    }

    #[test]
    fn discovery_names() {
        assert!(is_crontab_file(Path::new("etc/crontab")));
        assert!(is_crontab_file(Path::new("x/cron.d/backup.dpkg-dist")));
        assert!(is_crontab_file(Path::new("deploy/nightly.cron")));
        assert!(!is_crontab_file(Path::new("README.md")));
    }
}
