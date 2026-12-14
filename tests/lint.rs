use crontabguard::parser::{Format, FormatChoice};
use crontabguard::{Config, detect_format, lint_str};
use std::collections::BTreeSet;
use std::path::Path;

fn fixture(p: &str) -> String {
    std::fs::read_to_string(format!("{}/tests/fixtures/{p}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn format_of(p: &str) -> Format {
    if p.starts_with("user/") {
        return Format::User;
    }
    detect_format(Path::new(p)).unwrap_or(Format::User)
}

fn findings_fmt(p: &str, f: Format) -> Vec<crontabguard::Finding> {
    lint_str(&fixture(p), Path::new(p), f, &Config::default())
}

fn findings(p: &str) -> Vec<crontabguard::Finding> {
    findings_fmt(p, format_of(p))
}

fn rules(p: &str) -> BTreeSet<&'static str> {
    findings(p).iter().map(|f| f.rule).collect()
}

fn ids(list: &[&'static str]) -> BTreeSet<&'static str> {
    list.iter().copied().collect()
}

fn lint(src: &str, name: &str) -> Vec<crontabguard::Finding> {
    let f = detect_format(Path::new(name)).unwrap_or(Format::User);
    lint_str(src, Path::new(name), f, &Config::default())
}

fn lint_rules(src: &str, name: &str) -> BTreeSet<&'static str> {
    lint(src, name).iter().map(|f| f.rule).collect()
}

fn user(src: &str) -> BTreeSet<&'static str> {
    lint_str(src, Path::new("stdin"), Format::User, &Config::default())
        .iter()
        .map(|f| f.rule)
        .collect()
}

fn system(src: &str) -> BTreeSet<&'static str> {
    lint_str(src, Path::new("stdin"), Format::System, &Config::default())
        .iter()
        .map(|f| f.rule)
        .collect()
}

#[test]
fn good_fixtures_are_clean() {
    for f in [
        "good/crontab",
        "good/cron.d/sysstat",
        "good/cron.d/e2scrub_all",
        "good/cron.d/backup-jobs",
        "good/var/spool/cron/crontabs/alice",
        "user/bob.crontab",
    ] {
        let got = findings(f);
        assert!(got.is_empty(), "{f}: {got:#?}");
    }
}

#[test]
fn format_detection_from_paths() {
    assert_eq!(format_of("good/crontab"), Format::System);
    assert_eq!(format_of("good/cron.d/sysstat"), Format::System);
    assert_eq!(
        format_of("good/var/spool/cron/crontabs/alice"),
        Format::User
    );
    assert_eq!(
        "system".parse::<FormatChoice>().unwrap(),
        FormatChoice::System
    );
    assert!("weird".parse::<FormatChoice>().is_err());
}

#[test]
fn syntax_fixture_hits_expected_rules() {
    let got = rules("bad/syntax.crontab");
    let want = ids(&[
        "CG001", "CG002", "CG003", "CG004", "CG005", "CG006", "CG007", "CG008", "CG009", "CG015",
        "CG029", "CG031",
    ]);
    assert_eq!(got, want);
}

#[test]
fn semantics_fixture_hits_expected_rules() {
    let got = rules("bad/semantics.crontab");
    let want = ids(&[
        "CG010", "CG016", "CG017", "CG018", "CG019", "CG020", "CG022", "CG023", "CG025", "CG026",
        "CG027", "CG030",
    ]);
    assert_eq!(got, want);
}

#[test]
fn file_level_rules() {
    assert_eq!(rules("bad/no-newline.crontab"), ids(&["CG011"]));
    assert_eq!(rules("bad/crlf.crontab"), ids(&["CG021"]));
    assert_eq!(findings("bad/crlf.crontab").len(), 2);
    assert_eq!(rules("bad/cron.d/backup.cron"), ids(&["CG012"]));
}

#[test]
fn system_format_rules() {
    assert_eq!(
        rules("bad/cron.d/system-format"),
        ids(&["CG013", "CG014", "CG015"])
    );
    let f = findings("bad/cron.d/system-format");
    assert_eq!(f.iter().filter(|f| f.rule == "CG013").count(), 2);
    assert_eq!(f.iter().filter(|f| f.rule == "CG014").count(), 2);
}

#[test]
fn inline_suppressions() {
    assert_eq!(rules("ignored/legacy.crontab"), ids(&["CG010"]));
    assert!(rules("ignored/skip.crontab").is_empty());
}

#[test]
fn inline_ignore_before_first_entry_covers_file_level_findings() {
    let src = "# crontabguard: ignore CG012\n0 0 * * * root /bin/x\n";
    let got = lint_str(
        src,
        Path::new("etc/cron.d/x.cron"),
        Format::System,
        &Config::default(),
    );
    assert!(got.is_empty(), "{got:#?}");
}

#[test]
fn config_ignores_and_overrides() {
    let cfg = Config::parse("[crontabguard]\nIgnore=CG020\n[Severity]\nCG010=error\n").unwrap();
    let f = lint_str(
        &fixture("bad/semantics.crontab"),
        Path::new("bad/semantics.crontab"),
        Format::User,
        &cfg,
    );
    assert!(!f.iter().any(|f| f.rule == "CG020"));
    let r = f.iter().find(|f| f.rule == "CG010").unwrap();
    assert_eq!(r.severity, crontabguard::Severity::Error);
}

#[test]
fn select_runs_only_selected_rules() {
    let cfg = Config::parse("[crontabguard]\nSelect=CG019\n").unwrap();
    let f = lint_str(
        &fixture("bad/semantics.crontab"),
        Path::new("x.crontab"),
        Format::User,
        &cfg,
    );
    assert!(!f.is_empty());
    assert!(f.iter().all(|f| f.rule == "CG019"));
}

#[test]
fn positions_are_precise() {
    let f = findings("bad/syntax.crontab");
    let rev = f.iter().find(|f| f.rule == "CG004").unwrap();
    assert_eq!((rev.line, rev.column), (13, 4));
    let pct = findings("bad/semantics.crontab");
    let p = pct.iter().find(|f| f.rule == "CG010").unwrap();
    assert_eq!((p.line, p.column), (6, 34));
}

#[test]
fn valid_schedules_are_accepted() {
    for s in [
        "* * * * * /bin/x\n",
        "*/5 * * * * /bin/x\n",
        "0-30/5 1,2,3 1-15/2 jan-mar * /bin/x\n",
        "0 0 * * 7 /bin/x\n",
        "0 0 * * SUN /bin/x\n",
        "0 0 * * Sat,Sun /bin/x\n",
        "00 06 * * 07 /bin/x\n",
        "0 0 29 2 * /bin/x\n",
        "0 0 31 1,3,5,7,8,10,12 * /bin/x\n",
        "0 0 */2 * sun /bin/x\n",
        "@reboot /bin/x\n",
        "@yearly /bin/x\n",
        "@annually /bin/x\n",
        "@monthly /bin/x\n",
        "@weekly /bin/x\n",
        "@daily /bin/x\n",
        "@midnight /bin/x\n",
        "@hourly /bin/x\n",
        "  # indented comment\n\t\n0 0 * * * /bin/x # trailing comment is part of the command\n",
        "FOO = bar\n\"BAR\"='x y'\nbaz=1 # not a comment\n0 0 * * * /bin/x\n",
        "MAILTO=\"\"\nMAILTO=root\nMAILTO=a@example.com,b@example.com\n0 0 * * * /bin/x\n",
        "CRON_TZ=UTC\nRANDOM_DELAY=5\nMAILFROM=cron@example.com\nCONTENT_TYPE=text/plain\n6~15 * * * * /bin/x\n5~ * * * * /bin/x\n",
        "-0 0 * * * /bin/x\n",
        "0 0 * * * echo 100\\%\n",
        "0 0 * * * echo 'back\\\\slash'\\%\n",
    ] {
        let got = user(s);
        assert!(got.is_empty(), "{s:?}: {got:?}");
    }
}

#[test]
fn field_errors() {
    assert_eq!(user("60 * * * * /bin/x\n"), ids(&["CG003"]));
    assert_eq!(user("0 24 * * * /bin/x\n"), ids(&["CG003"]));
    assert_eq!(user("0 0 32 * * /bin/x\n"), ids(&["CG003"]));
    assert_eq!(user("0 0 * 0 * /bin/x\n"), ids(&["CG003"]));
    assert_eq!(user("5-1 * * * * /bin/x\n"), ids(&["CG004"]));
    assert_eq!(user("0 0 * * 5-0 /bin/x\n"), ids(&["CG004"]));
    assert_eq!(user("5/10 * * * * /bin/x\n"), ids(&["CG005"]));
    assert_eq!(user("*/0 * * * * /bin/x\n"), ids(&["CG005"]));
    assert_eq!(user("*/x * * * * /bin/x\n"), ids(&["CG005"]));
    assert_eq!(user("*/61 * * * * /bin/x\n"), ids(&["CG006"]));
    assert_eq!(user("0 0 * sept * /bin/x\n"), ids(&["CG007"]));
    assert_eq!(user("0 0 * * monday /bin/x\n"), ids(&["CG007"]));
    assert_eq!(user("@Daily /bin/x\n"), ids(&["CG008"]));
    assert_eq!(user("@every /bin/x\n"), ids(&["CG008"]));
    assert_eq!(user("1, * * * * /bin/x\n"), ids(&["CG009"]));
    assert_eq!(user("* * * *\n"), ids(&["CG002"]));
    assert_eq!(user("*/5/2 * * * * /bin/x\n"), ids(&["CG031"]));
    assert_eq!(user("1-2-3 * * * * /bin/x\n"), ids(&["CG031"]));
}

#[test]
fn percent_handling() {
    assert!(user("0 0 * * * date +\\%Y\n").is_empty());
    assert!(user("0 0 * * * date +%Y\n").contains("CG010"));
    // `\\%` is an escaped backslash followed by an unescaped percent.
    assert!(user("0 0 * * * echo a\\\\%b\n").contains("CG010"));
    assert!(user("0 0 * * * mail x\\%a\\%b\n").is_empty());
}

#[test]
fn system_and_user_formats_differ() {
    let line = "0 0 * * * /usr/bin/job\n";
    assert!(user(line).is_empty());
    assert!(system(line).contains("CG013"));
    assert!(system("0 0 * * * root /usr/bin/job\n").is_empty());
    assert!(system("@daily root /usr/bin/job\n").is_empty());
    assert!(system("@daily /usr/bin/job\n").contains("CG013"));
    assert!(system("0 0 * * * * /usr/bin/job\n").contains("CG014"));
    assert!(system("0 0 * * * * * * root /usr/bin/job\n").contains("CG014"));
    assert!(user("0 0 * * * root /usr/bin/job\n").contains("CG027"));
    assert!(system("0 0 * * * root\n").contains("CG015"));
    assert!(user("0 0 * * *\n").contains("CG015"));
}

#[test]
fn impossible_dates() {
    assert!(user("0 0 30 2 * /bin/x\n").contains("CG019"));
    assert!(user("0 0 31 4 * /bin/x\n").contains("CG019"));
    assert!(user("0 0 31 2,4 * /bin/x\n").contains("CG019"));
    assert!(!user("0 0 31 2,3 * /bin/x\n").contains("CG019"));
    assert!(!user("0 0 29 2 * /bin/x\n").contains("CG019"));
    assert!(!user("0 0 30 2 1 /bin/x\n").contains("CG019"));
    assert!(user("0 0 30 2 1 /bin/x\n").contains("CG020"));
    assert!(user("0 0 1 * mon /bin/x\n").contains("CG020"));
    assert!(!user("0 0 */2 * mon /bin/x\n").contains("CG020"));
    assert!(!user("0 0 1 * */2 /bin/x\n").contains("CG020"));
}

#[test]
fn duplicates_compare_normalized_entries() {
    let src = "0 0 * * * /bin/x\n0  0 * * *   /bin/x\n0 0 * * * /bin/y\n";
    let f: Vec<_> = lint_str(
        src,
        Path::new("a.crontab"),
        Format::User,
        &Config::default(),
    )
    .into_iter()
    .filter(|f| f.rule == "CG018")
    .collect();
    assert_eq!(f.len(), 1);
    assert_eq!(f[0].line, 2);
    assert!(f[0].message.contains("line 1"));
}

#[test]
fn environment_rules() {
    assert!(user("1VAR=x\n0 0 * * * /bin/x\n").contains("CG024"));
    assert!(user("PATH=~/bin\n0 0 * * * /bin/x\n").contains("CG025"));
    assert!(user("MAILTO=$USER\n0 0 * * * /bin/x\n").is_empty());
    assert!(user("RANDOM_DELAY=abc\n0 0 * * * /bin/x\n").contains("CG026"));
    assert!(user("RANDOM_DELAY=10\n0 0 * * * /bin/x\n").is_empty());
    assert!(user("MAILTO=foo;bar\n0 0 * * * /bin/x\n").contains("CG016"));
    assert!(lint_rules("X=1\n", "a.crontab").is_empty());
}

#[test]
fn secrets_detection() {
    assert!(user("0 0 * * * backup --password=hunter2\n").contains("CG023"));
    assert!(user("0 0 * * * PGPASSWORD=s3cret psql\n").contains("CG023"));
    assert!(user("0 0 * * * backup --password=$PW\n").is_empty());
    assert!(user("0 0 * * * backup --password-file /etc/pw\n").is_empty());
    assert!(user("API_TOKEN=ghp_abcdefghijklmnopqrstuvwxyz\n").contains("CG023"));
}

#[test]
fn relative_paths_and_path_setting() {
    assert!(user("0 0 * * * ./job.sh\n").contains("CG017"));
    assert!(user("PATH=/usr/bin\n0 0 * * * ./job.sh\n").is_empty());
    assert!(user("0 0 * * * /bin/job.sh\n").is_empty());
    assert!(user("0 0 * * * $HOME/job.sh\n").is_empty());
    assert!(user("0 0 * * * ~/job.sh\n").is_empty());
    assert!(user("0 0 * * * job.sh\n").is_empty());
}

#[test]
fn character_issues() {
    assert!(user("0 0 * * * echo\u{a0}hi\n").contains("CG022"));
    assert!(user("# comment with “smart quotes”\n").is_empty());
    assert!(user("\u{feff}0 0 * * * /bin/x\n").contains("CG022"));
    assert!(user("0 0 * * * /bin/x   \n").contains("CG028"));
    assert!(user("# trailing in comment   \n").is_empty());
    assert!(user("0 0 * * * café\n").is_empty());
}

#[test]
fn cron_d_filenames() {
    for (p, bad) in [
        ("etc/cron.d/ok-name_1", false),
        ("etc/cron.d/foo.cron", true),
        ("etc/cron.d/foo.dpkg-dist", true),
        ("etc/cron.d/foo~", true),
        ("etc/cron.d/.hidden", true),
        ("etc/crontab", false),
        ("deploy/foo.cron", false),
    ] {
        let got = lint_rules("0 0 * * * root /bin/x\n", p);
        assert_eq!(got.contains("CG012"), bad, "{p}: {got:?}");
    }
}

#[test]
fn bom_and_empty_files() {
    assert!(user("").is_empty());
    assert!(user("\n\n").is_empty());
    assert!(user("# only comments\n").is_empty());
}
