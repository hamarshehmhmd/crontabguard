//! `.crontabguard.conf` configuration, an INI file in the same style as the
//! sibling linters:
//!
//! ```ini
//! [crontabguard]
//! FailOn=warning
//! Format=auto
//! Ignore=CG020 CG028
//! IgnorePaths=examples/** vendor/**
//!
//! [Severity]
//! CG010=error
//! ```

use crate::Severity;
use crate::parser::FormatChoice;
use globset::{Glob, GlobSet, GlobSetBuilder};
use std::path::Path;

/// Default config file name searched in the working directory.
pub const DEFAULT_CONFIG: &str = ".crontabguard.conf";

/// Effective configuration.
#[derive(Debug, Clone, Default)]
pub struct Config {
    /// Rule IDs to disable entirely.
    pub ignore: Vec<String>,
    /// If non-empty, only these rule IDs run (`--select`).
    pub select: Vec<String>,
    /// Lowest severity that makes the process exit non-zero (default: warning).
    pub fail_on: Option<String>,
    /// Crontab format from the config file.
    pub format: Option<FormatChoice>,
    /// Per-rule severity overrides.
    pub severity: Vec<(String, Severity)>,
    /// Glob patterns of files to skip.
    pub ignore_paths: Vec<String>,
    globs: Option<GlobSet>,
}

fn check_rule(id: &str, line: usize) -> Result<(), String> {
    if crate::rules::rule(id).is_none() {
        return Err(format!("line {line}: unknown rule id '{id}'"));
    }
    Ok(())
}

impl Config {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let mut cfg = Config::default();
        let mut paths = vec![];
        let mut section = String::new();
        for (i, raw) in text.lines().enumerate() {
            let line_no = i + 1;
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            if line.starts_with('[') {
                let Some(name) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
                    return Err(format!("line {line_no}: malformed section header"));
                };
                section = name.trim().to_string();
                if section != "crontabguard" && section != "Severity" {
                    return Err(format!(
                        "line {line_no}: unknown section [{section}] (expected [crontabguard] or [Severity])"
                    ));
                }
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                return Err(format!("line {line_no}: expected Key=Value"));
            };
            let key = key.trim();
            let value = value.trim();
            match section.as_str() {
                "crontabguard" => match key {
                    "Ignore" => {
                        for id in value.split([' ', ',']).filter(|x| !x.is_empty()) {
                            check_rule(id, line_no)?;
                            cfg.ignore.push(id.to_uppercase());
                        }
                    }
                    "Select" => {
                        for id in value.split([' ', ',']).filter(|x| !x.is_empty()) {
                            check_rule(id, line_no)?;
                            cfg.select.push(id.to_uppercase());
                        }
                    }
                    "FailOn" => {
                        if value != "never" {
                            value
                                .parse::<Severity>()
                                .map_err(|m| format!("line {line_no}: {m}"))?;
                        }
                        cfg.fail_on = Some(value.to_string());
                    }
                    "Format" => {
                        cfg.format = Some(
                            value
                                .parse::<FormatChoice>()
                                .map_err(|m| format!("line {line_no}: {m}"))?,
                        );
                    }
                    "IgnorePaths" => paths.extend(value.split_whitespace().map(str::to_string)),
                    other => {
                        return Err(format!(
                            "line {line_no}: unknown key '{other}' in [crontabguard] (expected Ignore, Select, FailOn, Format, IgnorePaths)"
                        ));
                    }
                },
                "Severity" => {
                    check_rule(key, line_no)?;
                    let sev = value
                        .parse::<Severity>()
                        .map_err(|m| format!("line {line_no}: {m}"))?;
                    cfg.severity.push((key.to_uppercase(), sev));
                }
                _ => {
                    return Err(format!(
                        "line {line_no}: assignment before any section (expected [crontabguard])"
                    ));
                }
            }
        }
        cfg.add_ignore_paths(paths)?;
        Ok(cfg)
    }

    pub fn add_ignore_paths(&mut self, patterns: Vec<String>) -> Result<(), String> {
        self.ignore_paths.extend(patterns);
        let mut b = GlobSetBuilder::new();
        for p in &self.ignore_paths {
            b.add(Glob::new(p).map_err(|e| format!("invalid ignore path glob '{p}': {e}"))?);
        }
        self.globs = Some(b.build().map_err(|e| e.to_string())?);
        Ok(())
    }

    pub fn enabled(&self, id: &str) -> bool {
        if self.ignore.iter().any(|i| i.eq_ignore_ascii_case(id)) {
            return false;
        }
        self.select.is_empty() || self.select.iter().any(|i| i.eq_ignore_ascii_case(id))
    }

    pub fn severity_override(&self, id: &str) -> Option<Severity> {
        self.severity
            .iter()
            .rev()
            .find(|(k, _)| k.eq_ignore_ascii_case(id))
            .map(|(_, v)| *v)
    }

    /// True if `path` matches an ignore glob.
    pub fn path_ignored(&self, path: &str) -> bool {
        let p = path.replace('\\', "/");
        let p = p.trim_start_matches("./");
        self.globs.as_ref().is_some_and(|g| g.is_match(p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_full_config() {
        let c = Config::parse(
            "# comment\n[crontabguard]\nFailOn=error\nFormat=system\nIgnore=CG020, cg028\nIgnorePaths=examples/** vendor/**\n\n[Severity]\nCG010=error\n",
        )
        .unwrap();
        assert!(!c.enabled("CG020"));
        assert!(!c.enabled("CG028"));
        assert!(c.enabled("CG001"));
        assert_eq!(c.fail_on.as_deref(), Some("error"));
        assert_eq!(c.format, Some(FormatChoice::System));
        assert_eq!(c.severity_override("cg010"), Some(Severity::Error));
        assert!(c.path_ignored("./examples/a.cron"));
        assert!(!c.path_ignored("deploy/a.cron"));
    }

    #[test]
    fn select_limits_rules() {
        let c = Config::parse("[crontabguard]\nSelect=CG001\n").unwrap();
        assert!(c.enabled("CG001"));
        assert!(!c.enabled("CG002"));
    }

    #[test]
    fn rejects_bad_config() {
        assert!(Config::parse("[crontabguard]\nIgnore=CG999\n").is_err());
        assert!(Config::parse("[crontabguard]\nBogus=1\n").is_err());
        assert!(Config::parse("[crontabguard]\nFailOn=loud\n").is_err());
        assert!(Config::parse("[crontabguard]\nFormat=weird\n").is_err());
        assert!(Config::parse("[Other]\n").is_err());
        assert!(Config::parse("Ignore=CG001\n").is_err());
        assert!(Config::parse("[Severity]\nCG001=loud\n").is_err());
        assert!(Config::parse("").unwrap().enabled("CG001"));
    }
}
