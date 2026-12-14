# Contributing

Thanks for helping! Issues and PRs are welcome. New rules and false-positive reports are especially useful.

## Development

```sh
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
cargo run -- --no-config tests/fixtures      # try it on the fixtures
cargo run -- explain CG010
```

All three checks must pass. CI runs them on Linux, macOS and Windows, checks the MSRV (Rust 1.88), and runs the freshly built binary on the clean fixtures and on the crontabs of an Ubuntu runner.

## Project layout

| Path | What |
|------|------|
| `src/parser.rs` | crontab parser (lines, environment assignments, time fields, `@` shortcuts, user column) with positions |
| `src/rules.rs` | rule catalogue (`RULES`) and all checks |
| `src/lib.rs` | `lint_str`, format detection, inline ignores, file discovery |
| `src/config.rs` | `.crontabguard.conf` |
| `src/output.rs` | human / json / sarif / github formatters, `rules` and `explain` |
| `tests/fixtures/` | `good/` (must stay clean), `user/`, `bad/`, `ignored/` |

## Adding a rule

1. If the rule is not obvious, open a "New rule" issue first so we can agree on scope and severity.
2. Append an entry to `RULES` in `src/rules.rs` with the next free ID. IDs are stable: they are never reused or renumbered.
3. Implement the check. Report the most specific line and column, so that positions and inline ignores are precise.
4. Add a fixture that triggers the rule and a focused test in `tests/lint.rs`, and keep `tests/fixtures/good/` clean.
5. Run `UPDATE_DOCS=1 cargo test --test docs` to regenerate `docs/rules.md`, then update `CHANGELOG.md`.

Keep false positives low. When in doubt, use `info` severity. Base facts on `crontab(5)` or the cron sources, and check both Debian cron (`crontab -n file`) and cronie (`crontab -T file`) when they might differ. Before opening the PR, it helps to run the binary on a real system: `cargo run -- --no-config /etc/crontab /etc/cron.d`.

## Commits and PRs

- Keep PRs small and focused with a clear description, and fill in the PR template.
- Conventional-ish commit subjects (`feat:`, `fix:`, `docs:`, `ci:`) are appreciated.
- By contributing you agree that your work is licensed under the MIT license.
