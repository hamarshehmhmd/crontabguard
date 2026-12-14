//! Keeps docs/rules.md in sync with the rule catalogue.
//! Regenerate with: UPDATE_DOCS=1 cargo test --test docs

use crontabguard::rules::RULES;

fn render() -> String {
    let mut s = String::from(
        "# crontabguard rules\n\n<!-- Generated from src/rules.rs by `UPDATE_DOCS=1 cargo test --test docs`. Do not edit by hand. -->\n\n",
    );
    s.push_str("Severity is the default; override it per rule in `.crontabguard.conf` (`[Severity]` section). Suppress a finding with a `# crontabguard: ignore CGxxx` comment on the line above, or `# crontabguard: ignore-file` anywhere in the file. Rules can also be turned off with `--ignore CGxxx`, or limited with `--select CGxxx`.\n\n");
    s.push_str("Rules describe the behaviour of Vixie cron (Debian `cron`) and cronie as documented in `crontab(5)` and as observed with `crontab -n` / `crontab -T`. Where the two differ, the message says so.\n\n");
    s.push_str("| ID | Name | Severity | Category |\n|---|---|---|---|\n");
    for r in RULES {
        s.push_str(&format!(
            "| [{}](#{}) | `{}` | {} | {} |\n",
            r.id,
            r.id.to_lowercase(),
            r.name,
            r.severity.as_str(),
            r.category
        ));
    }
    for r in RULES {
        s.push_str(&format!(
            "\n## {}\n\n**{}** · {} · {}\n\n{}\n\n**Fix:** {}\n",
            r.id,
            r.name,
            r.severity.as_str(),
            r.category,
            r.description,
            r.fix
        ));
    }
    s
}

#[test]
fn rules_md_is_up_to_date() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/docs/rules.md");
    let want = render();
    if std::env::var_os("UPDATE_DOCS").is_some() {
        std::fs::write(path, &want).unwrap();
    }
    let got = std::fs::read_to_string(path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert_eq!(
        got, want,
        "docs/rules.md is stale; run UPDATE_DOCS=1 cargo test --test docs"
    );
}

#[test]
fn rule_ids_are_unique_and_sorted() {
    let mut seen = std::collections::BTreeSet::new();
    for r in RULES {
        assert!(seen.insert(r.id), "duplicate {}", r.id);
        assert!(r.id.starts_with("CG") && r.id.len() == 5, "{}", r.id);
    }
    let ids: Vec<_> = RULES.iter().map(|r| r.id).collect();
    let mut sorted = ids.clone();
    sorted.sort();
    assert_eq!(ids, sorted);
}
