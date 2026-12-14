# Changelog

All notable changes to this project are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.0] - 2026-12-14

### Added

- First release: an offline linter for system crontabs (`/etc/crontab`), `/etc/cron.d/*` files, user crontabs (spool files) and `crontab -l` output on stdin.
- 31 rules covering syntax cron rejects, silent behaviour changes (`%`, missing newline, CRLF, smart quotes, `cron.d` file names), system/user format mix-ups, schedules that never or unexpectedly run, environment and `MAILTO` problems, relative commands, and hard-coded secrets.
- Automatic format detection by path, with `--format-type system|user|auto`.
- Output formats: human, JSON, SARIF 2.1.0 and GitHub annotations. Inline `# crontabguard: ignore` comments and a `.crontabguard.conf` config file. `--select`, `--ignore`, `--ignore-path` and `--fail-on`.
- Composite GitHub Action with checksum-verified binary download and optional SARIF upload, plus a pre-commit hook.
- Prebuilt binaries for Linux (x86_64 gnu/musl, aarch64), macOS (x86_64, arm64) and Windows (x86_64).

[Unreleased]: https://github.com/hamarshehmhmd/crontabguard/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/hamarshehmhmd/crontabguard/releases/tag/v0.1.0
