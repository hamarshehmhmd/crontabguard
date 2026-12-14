use std::io::Write;
use std::process::{Command, Stdio};

fn run(args: &[&str]) -> (i32, String, String) {
    run_stdin(args, None)
}

fn run_stdin(args: &[&str], input: Option<&str>) -> (i32, String, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_crontabguard"));
    c.current_dir(env!("CARGO_MANIFEST_DIR"));
    c.args(args);
    // The repository's own .crontabguard.conf ignores the fixtures.
    if !matches!(args.first(), Some(&"rules" | &"explain")) && !args.contains(&"-c") {
        c.arg("--no-config");
    }
    c.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = c.spawn().unwrap();
    if let Some(s) = input {
        child.stdin.take().unwrap().write_all(s.as_bytes()).unwrap();
    }
    let o = child.wait_with_output().unwrap();
    (
        o.status.code().unwrap(),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

#[test]
fn clean_directory_exits_zero() {
    let (code, out, _) = run(&["tests/fixtures/good", "--color", "never"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("0 problem(s) in 5 file(s)"), "{out}");
}

#[test]
fn findings_exit_one_and_fail_on_controls_it() {
    assert_eq!(run(&["tests/fixtures/bad"]).0, 1);
    assert_eq!(run(&["tests/fixtures/bad", "--fail-on", "never"]).0, 0);
    // Only an info-level finding in this file.
    let (code, out, _) = run_stdin(
        &["--stdin", "--fail-on", "warning", "--color", "never"],
        Some("0 0 13 * 5 /bin/x\n"),
    );
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("CG020"), "{out}");
    assert_eq!(
        run_stdin(
            &["check", "--stdin", "--fail-on", "info"],
            Some("0 0 13 * 5 /bin/x\n")
        )
        .0,
        1
    );
}

#[test]
fn usage_errors_exit_two() {
    assert_eq!(run(&["does/not/exist"]).0, 2);
    assert_eq!(run(&["--ignore", "CG999", "tests/fixtures/good"]).0, 2);
    assert_eq!(run(&["--select", "CG999", "tests/fixtures/good"]).0, 2);
    assert_eq!(run(&["--fail-on", "loud", "tests/fixtures/good"]).0, 2);
    assert_eq!(run(&["--format-type", "bogus", "tests/fixtures/good"]).0, 2);
    assert_eq!(run(&["explain", "CG999"]).0, 2);
    assert_eq!(run(&["--format", "bogus", "tests/fixtures/good"]).0, 2);
}

#[test]
fn stdin_and_stdin_filename() {
    let (code, out, _) = run_stdin(
        &[
            "--stdin",
            "--stdin-filename",
            "etc/cron.d/app",
            "--color",
            "never",
        ],
        Some("0 0 * * * /usr/bin/x\n"),
    );
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("etc/cron.d/app:1:11") && out.contains("CG013"),
        "{out}"
    );
    let (code, out, _) = run_stdin(&["-", "--color", "never"], Some("0 0 * * * /usr/bin/x\n"));
    assert_eq!(code, 0, "{out}");
    let (_, out, _) = run_stdin(
        &[
            "--stdin",
            "--stdin-filename",
            "mine.crontab",
            "--format-type",
            "system",
            "--color",
            "never",
        ],
        Some("0 0 * * * /usr/bin/x\n"),
    );
    assert!(out.contains("CG013"), "{out}");
    let (code, out, _) = run_stdin(
        &[
            "--stdin",
            "--stdin-filename",
            "/etc/crontab",
            "--color",
            "never",
        ],
        Some("@daily root /usr/bin/x\n"),
    );
    assert_eq!(code, 0, "{out}");
}

#[test]
fn crontab_dash_l_output_via_stdin() {
    let listing = "# comment from crontab -l\nMAILTO=\"\"\n*/15 * * * * /home/me/bin/sync.sh\n@reboot /home/me/bin/start.sh\n";
    let (code, out, _) = run_stdin(&["--stdin", "--color", "never"], Some(listing));
    assert_eq!(code, 0, "{out}");
}

#[test]
fn format_type_user_overrides_path() {
    let (code, out, _) = run(&[
        "--format-type",
        "user",
        "--color",
        "never",
        "tests/fixtures/bad/cron.d/system-format",
    ]);
    let _ = code;
    assert!(out.contains("CG001"), "{out}");
    assert!(!out.contains("CG013") && !out.contains("CG014"), "{out}");
}

#[test]
fn select_and_ignore_flags() {
    let (_, out, _) = run(&[
        "tests/fixtures/bad/semantics.crontab",
        "--select",
        "CG019,CG010",
        "--color",
        "never",
    ]);
    assert!(out.contains("CG019") && out.contains("CG010"), "{out}");
    assert!(!out.contains("CG018"), "{out}");
    let (_, out, _) = run(&[
        "tests/fixtures/bad",
        "--ignore",
        "CG003",
        "--ignore",
        "CG001",
        "--color",
        "never",
    ]);
    assert!(!out.contains("CG003") && !out.contains("CG001"), "{out}");
}

#[test]
fn ignore_path_glob() {
    let (code, out, err) = run(&[
        "tests/fixtures",
        "--ignore-path",
        "tests/fixtures/**",
        "--color",
        "never",
    ]);
    assert_eq!(code, 2, "{out}{err}");
    assert!(err.contains("no crontab files"), "{err}");
}

#[test]
fn directory_recursion_finds_cron_files() {
    let (_, out, _) = run(&[
        "tests/fixtures/good",
        "--color",
        "never",
        "--fail-on",
        "never",
    ]);
    assert!(out.contains("in 5 file(s)"), "{out}");
    let (code, out, _) = run(&["tests/fixtures/good/cron.d/backup-jobs", "--color", "never"]);
    assert_eq!(code, 0, "{out}");
}

#[test]
fn json_output_is_structured() {
    let (_, out, _) = run(&["tests/fixtures/bad/semantics.crontab", "--format", "json"]);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let f = &v[0]["findings"];
    assert!(f.as_array().unwrap().iter().any(|x| x["rule"] == "CG019"
        && x["name"] == "impossible-date"
        && x["severity"] == "error"
        && x["line"] == 8));
}

#[test]
fn sarif_output_is_valid() {
    let (_, out, _) = run(&["tests/fixtures/bad", "--format", "sarif"]);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["version"], "2.1.0");
    let run0 = &v["runs"][0];
    assert_eq!(run0["tool"]["driver"]["name"], "crontabguard");
    let n_rules = run0["tool"]["driver"]["rules"].as_array().unwrap().len();
    assert_eq!(n_rules, crontabguard::rules::RULES.len());
    let results = run0["results"].as_array().unwrap();
    assert!(!results.is_empty());
    for r in results {
        let idx = r["ruleIndex"].as_u64().unwrap() as usize;
        assert_eq!(run0["tool"]["driver"]["rules"][idx]["id"], r["ruleId"]);
        assert!(
            r["locations"][0]["physicalLocation"]["region"]["startLine"]
                .as_u64()
                .unwrap()
                >= 1
        );
    }
}

#[test]
fn github_annotations() {
    let (_, out, _) = run(&["tests/fixtures/bad/semantics.crontab", "--format", "github"]);
    assert!(
        out.contains("::error file=tests/fixtures/bad/semantics.crontab,line=8,col=5,title=CG019 impossible-date::"),
        "{out}"
    );
    assert!(out.contains("::notice "), "{out}");
    assert!(out.contains("%25"), "percent signs must be escaped: {out}");
}

#[test]
fn rules_and_explain() {
    let (code, out, _) = run(&["rules"]);
    assert_eq!(code, 0);
    assert_eq!(out.lines().count(), crontabguard::rules::RULES.len());
    let (code, out, _) = run(&["explain", "cg010"]);
    assert_eq!(code, 0);
    assert!(out.contains("unescaped-percent"));
    assert!(out.contains("docs/rules.md#cg010"));
}

#[test]
fn repo_config_is_honoured() {
    let (code, _, err) = run(&["-c", ".crontabguard.conf", "tests/fixtures"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("no crontab files"), "{err}");
}

#[test]
fn bad_config_exits_two() {
    let dir = std::env::temp_dir().join(format!("crontabguard-cfg-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("bad.conf");
    std::fs::write(&p, "[crontabguard]\nIgnore=CG123\n").unwrap();
    let (code, _, err) = run(&["-c", p.to_str().unwrap(), "tests/fixtures/good"]);
    assert_eq!(code, 2);
    assert!(err.contains("config error"), "{err}");
    std::fs::remove_dir_all(&dir).unwrap();
}
