# crontabguard

[![CI](https://github.com/hamarshehmhmd/crontabguard/actions/workflows/ci.yml/badge.svg)](https://github.com/hamarshehmhmd/crontabguard/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/hamarshehmhmd/crontabguard)](https://github.com/hamarshehmhmd/crontabguard/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

**A fast, offline linter for crontabs.** It checks the system crontab (`/etc/crontab`), `/etc/cron.d/*` files, user crontabs (spool files such as `/var/spool/cron/crontabs/alice`) and `crontab -l` output piped on stdin. It ships as one binary, runs on Linux, macOS, Windows and minimal CI containers, and does not need cron installed. Output formats: human, JSON, SARIF (GitHub code scanning) and GitHub annotations.

cron fails quietly. An unescaped `%` cuts the command short and feeds the rest to stdin. A last line without a newline can be dropped. `/etc/cron.d/backup.cron` is silently ignored by Debian cron because of the dot. A user crontab copied from `/etc/crontab` tries to run `root` as a command. `0 0 30 2 *` never fires. None of these produce an error you would notice before the job simply does not run.

```text
$ crontabguard deploy/
deploy/cron.d/backup.cron:1:1  warning  CG012  cron.d file name `backup.cron` contains `.`; names must match [A-Za-z0-9_-], otherwise Debian cron silently ignores the file
deploy/crontab:2:11  error    CG013  user column `/usr/local/bin/missing-user` looks like a command; system crontabs need a user between the schedule and the command
deploy/crontab:3:11  error    CG014  user column `*` looks like a schedule field
deploy/nightly.crontab:1:34  warning  CG010  unescaped `%` in the command; cron replaces it with a newline and passes the rest as stdin (write `\%`)
deploy/nightly.crontab:3:5  error    CG019  day-of-month `30` never occurs in month `2`
deploy/nightly.crontab:4:3  error    CG005  invalid step in the minute field: a step needs a range or `*` before it (e.g. `5-59/10` or `*/10`), a single value with `/step` is rejected by cron
```

## What it checks

There are 31 rules ([full reference](docs/rules.md)):

- **Syntax cron rejects.** Lines that are neither jobs, assignments nor comments; fewer than five time fields; values out of range for each field; reversed ranges (both crons accept `fri-mon` but it matches no day); invalid steps (`5/10`, `*/0`); unknown month/day names; unknown `@` shortcuts; malformed lists and ranges.
- **Silent behaviour changes.** Unescaped `%`, a missing final newline, CRLF line endings, smart quotes and non-breaking spaces, `cron.d` file names that cron skips, and `$VAR`/`~` in environment assignments, which cron does not expand.
- **System vs user format.** A missing user column, or a user column that looks like a schedule field (an accidental seconds or year field) in `/etc/crontab` and `cron.d`; a system-format line pasted into a user crontab.
- **Schedules that never or unexpectedly run.** Impossible dates (Feb 30, Apr 31), duplicate entries, empty commands, and the day-of-month/day-of-week OR rule (info).
- **Environment and security.** Malformed `MAILTO`, invalid `RANDOM_DELAY`, relative command paths when `PATH` is not set, and hard-coded passwords, tokens and access keys (warning).
- **Portability.** Field syntax that Debian cron and cronie treat differently (trailing junk such as `1-2-3`, cronie-only `~` forms).

The parser follows `crontab(5)` and was checked against the real parsers of Debian `cron` 3.0pl1 (`crontab -n`) and cronie 1.7.2 (`crontab -T`), including edge cases such as `5-0` in the day-of-week field, `1-2-3`, `*2` and `\\%`.

## Quickstart

```sh
crontabguard                          # lint crontab files under the current directory
crontabguard /etc/crontab /etc/cron.d # lint the system crontabs on this host
crontab -l | crontabguard --stdin --stdin-filename user.crontab
crontabguard --format-type system roles/cron/backup   # force the format
crontabguard rules                    # list rules
crontabguard explain CG010            # rule details and fix
```

## Install

**Prebuilt binaries** for Linux (x86_64 glibc and musl, aarch64), macOS (Intel and Apple silicon) and Windows are attached to every [release](https://github.com/hamarshehmhmd/crontabguard/releases), along with `SHA256SUMS`:

```sh
v=v0.1.0; t=x86_64-unknown-linux-musl
curl -sSLO "https://github.com/hamarshehmhmd/crontabguard/releases/download/$v/crontabguard-$v-$t.tar.gz"
tar xzf "crontabguard-$v-$t.tar.gz" && sudo mv "crontabguard-$v-$t/crontabguard" /usr/local/bin/
```

**From source** (Rust 1.88+):

```sh
cargo install --git https://github.com/hamarshehmhmd/crontabguard --tag v0.1.0
```

## Usage

```sh
crontabguard deploy/ roles/*/files    # files or directories (directories are searched recursively)
crontabguard --format sarif > crontabguard.sarif
crontabguard --fail-on error          # only errors fail (default: warning)
crontabguard --select CG010,CG012     # run only these rules
crontabguard --ignore CG020 --ignore CG028
```

**Formats.** With `--format-type auto` (the default), a file named `crontab` and any file inside a `cron.d` directory are read as system crontabs (with a user column). Everything else, including spool files under `/var/spool/cron/` and `*.crontab` files, is read as a user crontab. Use `--format-type system|user` to override, or `Format=` in the config file.

**Directory scans** pick up files named `crontab`, files in directories named `cron.d` or `crontabs`, and `*.cron`, `*.crontab`, `*.cron.d` files. They skip `.git`, `node_modules`, `target`, `vendor` and virtualenvs. Files passed explicitly are always linted, whatever their name.

**stdin.** Pass `-` or `--stdin`. `--stdin-filename PATH` sets the reported path and is also used for format detection (for example `--stdin-filename /etc/crontab`).

Exit codes: `0` means no findings at or above `--fail-on`, `1` means findings, and `2` means a usage, configuration or I/O error.

### Suppressing findings

```cron
# crontabguard: ignore CG020
0 0 13 * 5 /usr/local/bin/friday-13th
```

A comment applies to the next non-comment line. `# crontabguard: ignore-file` skips the whole file. Several IDs can be listed, separated by spaces or commas, and `# crontabguard: ignore` without IDs suppresses every rule on the next line.

### Configuration

`.crontabguard.conf` in the working directory:

```ini
[crontabguard]
FailOn=warning
Format=auto
Ignore=CG020 CG028
IgnorePaths=examples/** vendor/**

[Severity]
CG010=error
```

## GitHub Action

```yaml
- uses: hamarshehmhmd/crontabguard@v0.1.0
  with:
    paths: deploy/           # default: repository root
    fail-on: warning
    upload-sarif: "true"     # optional: send findings to code scanning (needs security-events: write)
```

The action downloads the release binary for the runner and verifies it against `SHA256SUMS`. With `format: github` (the default), findings appear as inline PR annotations.

## pre-commit

```yaml
- repo: https://github.com/hamarshehmhmd/crontabguard
  rev: v0.1.0
  hooks:
    - id: crontabguard
```

The hook builds from source with cargo, so a Rust toolchain is needed. It runs on files named `crontab`, files in `cron.d/` or `crontabs/` directories, and `*.cron` / `*.crontab` files.

## How it compares

| | crontabguard | [chkcrontab](https://github.com/lyda/chkcrontab) | typical `crontab-lint` scripts |
|---|---|---|---|
| Maintained | yes (new) | no: last push Feb 2024, last PyPI release 1.7 (2017) | usually one-off |
| Runtime | single binary, no runtime | Python; fails to build on Python 3.12 ([#26](https://github.com/lyda/chkcrontab/issues/26)) | Python/Node/etc. |
| System crontabs (`/etc/crontab`, `/etc/cron.d`) with user column | yes | yes | rarely |
| User crontabs and `crontab -l` via stdin | yes (`--stdin`, `--stdin-filename`) | requested ([#12](https://github.com/lyda/chkcrontab/issues/12)) | varies |
| `MAILTO` checks | yes (CG016) | requested ([#24](https://github.com/lyda/chkcrontab/issues/24)) | no |
| `cron.d` file-name checks | yes (CG012) | filename flags requested ([#4](https://github.com/lyda/chkcrontab/issues/4)) | no |
| cronie extensions (`~` ranges, `CRON_TZ`, `RANDOM_DELAY`) | accepted, portability notes | no | no |
| Inline ignores and config file | yes | no | no |
| SARIF / GitHub annotations | yes | no | no |

chkcrontab pioneered crontab linting and is still a useful reference. crontabguard aims to be its maintained, dependency-free successor.

## Limitations

- It does not check that the user in the user column exists, or that the command exists. Both depend on the target host.
- `SHELL=` values, time zones in `CRON_TZ`, and `MAILFROM` addresses are not validated.
- Only Vixie cron (Debian `cron`) and cronie semantics are targeted. Other crons (BusyBox, bcron, BSD cron on macOS) accept slightly different syntax; macOS cron, for example, has no `@` shortcuts.
- anacrontab (`/etc/anacrontab`) has a different format and is not supported.
- Secret detection is heuristic and only looks for common patterns.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). New rules and false-positive reports are especially welcome. Please follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## License

[MIT](LICENSE) © Mohammad Hamarsheh.
