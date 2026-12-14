# crontabguard rules

<!-- Generated from src/rules.rs by `UPDATE_DOCS=1 cargo test --test docs`. Do not edit by hand. -->

Severity is the default; override it per rule in `.crontabguard.conf` (`[Severity]` section). Suppress a finding with a `# crontabguard: ignore CGxxx` comment on the line above, or `# crontabguard: ignore-file` anywhere in the file. Rules can also be turned off with `--ignore CGxxx`, or limited with `--select CGxxx`.

Rules describe the behaviour of Vixie cron (Debian `cron`) and cronie as documented in `crontab(5)` and as observed with `crontab -n` / `crontab -T`. Where the two differ, the message says so.

| ID | Name | Severity | Category |
|---|---|---|---|
| [CG001](#cg001) | `syntax-error` | error | syntax |
| [CG002](#cg002) | `wrong-field-count` | error | syntax |
| [CG003](#cg003) | `out-of-range` | error | value |
| [CG004](#cg004) | `reversed-range` | error | value |
| [CG005](#cg005) | `invalid-step` | error | value |
| [CG006](#cg006) | `step-larger-than-range` | warning | value |
| [CG007](#cg007) | `invalid-name` | error | value |
| [CG008](#cg008) | `invalid-macro` | error | syntax |
| [CG009](#cg009) | `invalid-field-syntax` | error | syntax |
| [CG010](#cg010) | `unescaped-percent` | warning | command |
| [CG011](#cg011) | `missing-trailing-newline` | warning | file |
| [CG012](#cg012) | `invalid-cron-d-filename` | warning | file |
| [CG013](#cg013) | `missing-user` | error | format |
| [CG014](#cg014) | `user-looks-like-schedule` | error | format |
| [CG015](#cg015) | `empty-command` | warning | command |
| [CG016](#cg016) | `invalid-mailto` | warning | environment |
| [CG017](#cg017) | `relative-command-without-path` | warning | command |
| [CG018](#cg018) | `duplicate-entry` | warning | correctness |
| [CG019](#cg019) | `impossible-date` | error | schedule |
| [CG020](#cg020) | `dom-and-dow-restricted` | info | schedule |
| [CG021](#cg021) | `carriage-return` | warning | file |
| [CG022](#cg022) | `suspicious-character` | warning | file |
| [CG023](#cg023) | `suspicious-secret` | warning | security |
| [CG024](#cg024) | `invalid-env-name` | error | environment |
| [CG025](#cg025) | `env-no-expansion` | warning | environment |
| [CG026](#cg026) | `invalid-random-delay` | warning | environment |
| [CG027](#cg027) | `user-format-with-user-column` | warning | format |
| [CG028](#cg028) | `trailing-whitespace` | info | style |
| [CG029](#cg029) | `cronie-extension` | info | portability |
| [CG030](#cg030) | `unknown-inline-ignore` | warning | correctness |
| [CG031](#cg031) | `trailing-junk-in-field` | warning | portability |

## CG001

**syntax-error** · error · syntax

A line that is neither a comment, an environment assignment (`NAME=value`) nor a job (a job starts with a digit, `*` or `@`). cron rejects it and logs an error such as `bad minute`, and the line never runs.

**Fix:** Fix the line, or comment it out with `#`

## CG002

**wrong-field-count** · error · syntax

A job has fewer than five time fields (minute, hour, day of month, month, day of week). cron rejects the entry. Six-field Quartz/seconds syntax is not supported by cron either.

**Fix:** Write exactly five time fields, e.g. `30 2 * * *`

## CG003

**out-of-range** · error · value

A value is outside the allowed range: minute 0-59, hour 0-23, day of month 1-31, month 1-12, day of week 0-7. cron rejects the entry.

**Fix:** Use a value inside the range named in the message

## CG004

**reversed-range** · error · value

A range whose start is greater than its end (`5-1`, `fri-mon`). cron does not wrap ranges around and rejects the entry.

**Fix:** Swap the ends, or write a list (`fri,sat,sun,mon`)

## CG005

**invalid-step** · error · value

A step that is 0, not a number, or attached to a single value (`5/10`). cron only allows steps after `*`, a range, or in cronie a name range, and rejects the entry otherwise.

**Fix:** Write `*/n`, `a-b/n`, or a list of values

## CG006

**step-larger-than-range** · warning · value

A step larger than the range it steps through (`1-5/10`, `*/61` in minutes). cron accepts the entry but warns `Step size N higher than possible maximum`, and the field only ever matches its first value, which is rarely intended.

**Fix:** Use a smaller step, or a single value

## CG007

**invalid-name** · error · value

A month or weekday name that cron does not know. Names must be the first three letters (`jan`..`dec`, `sun`..`sat`), case-insensitive; names are not allowed in the minute, hour or day-of-month fields. cron rejects the entry.

**Fix:** Use the three-letter name or the number

## CG008

**invalid-macro** · error · syntax

An `@` shortcut that cron does not know. The valid ones are `@reboot`, `@yearly`, `@annually`, `@monthly`, `@weekly`, `@daily`, `@midnight` and `@hourly` (lowercase). cron rejects the entry.

**Fix:** Use one of the supported shortcuts, or five time fields

## CG009

**invalid-field-syntax** · error · syntax

A time field with malformed syntax: an empty list item (`1,,2`, `1,`), a range missing a start or end (`-5`, `5-`), `**`, or stray characters. cron rejects the entry.

**Fix:** Fix the field; lists are `a,b,c`, ranges `a-b`, steps `a-b/n` or `*/n`

## CG010

**unescaped-percent** · warning · command

An unescaped `%` in the command. cron turns the first unescaped `%` into a newline and sends everything after it to the command's standard input, so `date +%Y-%m-%d` runs as `date +` with `-m-%d` on stdin. Quoting does not protect `%`.

**Fix:** Escape every literal `%` as `\%`

## CG011

**missing-trailing-newline** · warning · file

The file does not end with a newline. cron requires every entry to end in a newline; the last line may be ignored and cron logs that the crontab is (at least partially) broken.

**Fix:** Add a newline at the end of the file

## CG012

**invalid-cron-d-filename** · warning · file

A file in a `cron.d` directory whose name contains characters outside `[A-Za-z0-9_-]`, for example a dot (`backup.cron`) or a `~` suffix. Debian cron skips such files silently, like run-parts; cronie skips names starting with `.` or `#`, ending in `~`, `.rpmsave`, `.rpmorig` or `.rpmnew`. Either way the jobs may never run.

**Fix:** Rename the file using only letters, digits, `_` and `-`

## CG013

**missing-user** · error · format

A system-format entry (`/etc/crontab`, `/etc/cron.d`) has no user column: the sixth field is missing or is clearly a command (a path, an option, a variable, a redirection). cron reads the sixth field as the user name; if no such user exists the entry is dropped, and if it does exist the command runs as that user.

**Fix:** Insert the user to run as between the schedule and the command, e.g. `* * * * * root /usr/bin/job`

## CG014

**user-looks-like-schedule** · error · format

The user column of a system-format entry looks like a schedule field (`*`, a number, a range) or an `@` shortcut, which usually means an extra time field (seconds, year) was written. No real user is named that way, so cron drops the entry.

**Fix:** Remove the extra field; cron has five time fields and no seconds or year field

## CG015

**empty-command** · warning · command

A job entry has a schedule (and user) but no command. cron rejects the entry.

**Fix:** Add the command to run

## CG016

**invalid-mailto** · warning · environment

A `MAILTO` value that cannot receive mail: whitespace inside an unquoted-looking address list, an empty item in a comma-separated list, or characters not valid in a user name or address. cron only sends mail to valid local users on some systems, and a malformed value can silently lose job output.

**Fix:** Use `MAILTO=""` to disable mail, or a comma-separated list of users/addresses without spaces

## CG017

**relative-command-without-path** · warning · command

The command is a relative path (`./job.sh`, `bin/job`) and no `PATH` is set earlier in the file. cron runs commands with the working directory set to the user's home directory and a minimal default `PATH`, so relative paths depend on where the job's owner keeps files and usually fail.

**Fix:** Use an absolute path, or `cd` into the right directory first

## CG018

**duplicate-entry** · warning · correctness

The same schedule, user and command appear more than once in the file. cron runs every entry, so the job runs twice at the same time.

**Fix:** Remove the duplicate entry

## CG019

**impossible-date** · error · schedule

The day-of-month and month fields can never match a real date together, for example day 30 or 31 in February, or day 31 in April, June, September or November. The job never runs (unless the day-of-week field is restricted, see CG020).

**Fix:** Pick a day that exists in the selected months

## CG020

**dom-and-dow-restricted** · info · schedule

Both day of month and day of week are restricted (neither starts with `*`). cron runs the job when *either* field matches, not both: `0 0 13 * 5` runs on the 13th and on every Friday. This surprises people who expect AND.

**Fix:** If you meant AND, restrict one field and test the other in the command, e.g. `0 0 13 * * [ "$(date +\%u)" = 5 ] && cmd`

## CG021

**carriage-return** · warning · file

A line ends with a carriage return (Windows CRLF line endings). cron does not strip `\r`, so it becomes part of the command or of an environment value, which breaks commands and paths in confusing ways.

**Fix:** Convert the file to Unix line endings (LF)

## CG022

**suspicious-character** · warning · file

A non-ASCII space (such as a no-break space) or a smart quote (`“ ” ‘ ’`) outside a comment. These often come from copying snippets from web pages or word processors; cron does not treat them as whitespace or quotes, so the line fails or behaves differently.

**Fix:** Replace them with plain spaces and ASCII quotes

## CG023

**suspicious-secret** · warning · security

A command or environment value looks like it contains a password, token or access key. Crontabs are often world-readable (`/etc/crontab` and `/etc/cron.d` are), end up in backups and configuration management, and the command line is visible in the process list.

**Fix:** Load secrets from a root-only file or a secret manager inside the job instead of writing them into the crontab

## CG024

**invalid-env-name** · error · environment

An environment assignment whose name is not a valid variable name (letters, digits and `_`, not starting with a digit). cron stores it anyway, but no program can read it.

**Fix:** Rename the variable

## CG025

**env-no-expansion** · warning · environment

An environment value uses `$VAR`, `${VAR}` or a leading `~`. cron does not expand variables or tildes in assignments, so `PATH=$HOME/bin:$PATH` sets a literal `$HOME/...` path (cronie expands only `MAILTO` and `MAILFROM`).

**Fix:** Write the full value, e.g. `PATH=/home/alice/bin:/usr/bin:/bin`

## CG026

**invalid-random-delay** · warning · environment

`RANDOM_DELAY` (cronie) is not a non-negative number of minutes, so cronie ignores it or treats it unexpectedly.

**Fix:** Set `RANDOM_DELAY` to a whole number of minutes, e.g. `RANDOM_DELAY=10`

## CG027

**user-format-with-user-column** · warning · format

A user-format entry (no user column) whose command starts with `root` or another account name followed by a command. This usually means a system-format line was pasted into a user crontab; cron then tries to run `root` as a command and fails.

**Fix:** Remove the user name, or lint the file as a system crontab with `--format-type system`

## CG028

**trailing-whitespace** · info · style

Trailing spaces or tabs. Harmless for job lines, but in an unquoted environment value only trailing blanks are trimmed, and trailing whitespace makes diffs noisy.

**Fix:** Remove the trailing whitespace

## CG029

**cronie-extension** · info · portability

Random-range syntax with `~` that the two cron implementations interpret differently: a leading `~` (`~`, `~15`) is accepted only by cronie, and a reversed random range (`15~6`) is rejected by cronie while Debian cron ignores the `~...` part. Well-formed ranges such as `6~15` and cronie variables (`CRON_TZ`, `RANDOM_DELAY`, `MAILFROM`, ...) are not flagged.

**Fix:** Write an explicit value or list if the crontab must behave the same on Debian cron and cronie

## CG030

**unknown-inline-ignore** · warning · correctness

A `# crontabguard: ignore` comment names a rule ID that does not exist, so it suppresses nothing.

**Fix:** Use a valid rule ID (see `crontabguard rules`)

## CG031

**trailing-junk-in-field** · warning · portability

Extra characters after a value, range or step (`1-2-3`, `*2`, `*/5/2`, `5x`). Debian cron silently ignores the extra characters, but cronie rejects the entry (`bad minute`...), so the crontab is not portable.

**Fix:** Remove the extra characters
