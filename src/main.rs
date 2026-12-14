use clap::{Parser, Subcommand, ValueEnum};
use crontabguard::config::{Config, DEFAULT_CONFIG};
use crontabguard::parser::{Format, FormatChoice};
use crontabguard::{FileReport, Severity, detect_format, discover, lint_str, output};
use std::io::{IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Clone, Copy, ValueEnum)]
enum OutputFormat {
    Human,
    Json,
    Sarif,
    Github,
}

#[derive(Clone, Copy, ValueEnum)]
enum Color {
    Auto,
    Always,
    Never,
}

/// Fast offline linter for crontabs: /etc/crontab, /etc/cron.d files, user
/// crontabs and `crontab -l` output. Works without cron.
///
/// Exit codes: 0 = no findings at or above --fail-on, 1 = findings,
/// 2 = usage, config or I/O error.
#[derive(Parser)]
#[command(version, about, args_conflicts_with_subcommands = true)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    #[command(flatten)]
    check: CheckArgs,
}

#[derive(Subcommand)]
enum Command {
    /// Lint files (the default when no subcommand is given).
    Check(CheckArgs),
    /// List all rules.
    Rules,
    /// Show the documentation of one rule, e.g. `explain CG010`.
    Explain {
        /// Rule ID.
        id: String,
    },
}

#[derive(clap::Args, Clone)]
struct CheckArgs {
    /// Files or directories to lint. Directories are searched recursively for
    /// files named `crontab`, files in `cron.d`/`crontabs` directories and
    /// `*.cron` / `*.crontab` files. Use `-` to read stdin. Defaults to ".".
    paths: Vec<PathBuf>,
    /// Output format.
    #[arg(short, long, value_enum, default_value = "human")]
    format: OutputFormat,
    /// Crontab syntax: system (with user column), user (without), or auto
    /// (by path: `crontab` and `cron.d/*` are system, everything else user).
    #[arg(long = "format-type", value_name = "FORMAT", value_parser = ["system", "user", "auto"])]
    format_type: Option<String>,
    /// Config file (default: .crontabguard.conf if present).
    #[arg(short, long, conflicts_with = "no_config")]
    config: Option<PathBuf>,
    /// Do not load .crontabguard.conf from the working directory.
    #[arg(long)]
    no_config: bool,
    /// Minimum severity that causes exit code 1: info, warning, error, never.
    #[arg(long)]
    fail_on: Option<String>,
    /// Only run these rules (repeatable, comma-separated).
    #[arg(long = "select", value_name = "RULES", value_delimiter = ',')]
    select: Vec<String>,
    /// Disable a rule (repeatable, comma-separated).
    #[arg(long = "ignore", value_name = "RULES", value_delimiter = ',')]
    ignore: Vec<String>,
    /// Skip files matching a glob (repeatable), e.g. 'examples/**'.
    #[arg(long = "ignore-path", value_name = "GLOB")]
    ignore_path: Vec<String>,
    /// Read a crontab from standard input (same as passing `-`).
    #[arg(long)]
    stdin: bool,
    /// File name to report, and to detect the format from, for stdin input.
    #[arg(long, value_name = "PATH", default_value = "<stdin>")]
    stdin_filename: PathBuf,
    /// Colorize human output.
    #[arg(long, value_enum, default_value = "auto")]
    color: Color,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Some(Command::Rules) => {
            print!("{}", output::rules_table());
            ExitCode::SUCCESS
        }
        Some(Command::Explain { id }) => match output::explain(&id) {
            Some(t) => {
                print!("{t}");
                ExitCode::SUCCESS
            }
            None => fatal(&format!(
                "unknown rule id '{id}' (see `crontabguard rules`)"
            )),
        },
        Some(Command::Check(args)) => run(args),
        None => run(cli.check),
    }
}

fn run(cli: CheckArgs) -> ExitCode {
    let mut cfg = match &cli.config {
        Some(p) => Config::load(p),
        None if cli.no_config => Ok(Config::default()),
        None if Path::new(DEFAULT_CONFIG).exists() => Config::load(Path::new(DEFAULT_CONFIG)),
        None => Ok(Config::default()),
    }
    .unwrap_or_else(|e| fatal(&format!("config error: {e}")));
    for id in cli.ignore.iter().chain(cli.select.iter()) {
        if crontabguard::rules::rule(id).is_none() {
            fatal(&format!("unknown rule id '{id}'"));
        }
    }
    cfg.ignore
        .extend(cli.ignore.iter().map(|s| s.to_uppercase()));
    cfg.select
        .extend(cli.select.iter().map(|s| s.to_uppercase()));
    cfg.add_ignore_paths(cli.ignore_path.clone())
        .unwrap_or_else(|e| fatal(&e));
    let choice: FormatChoice = cli
        .format_type
        .as_deref()
        .map(|s| s.parse().unwrap())
        .or(cfg.format)
        .unwrap_or_default();

    let fail_on = cli
        .fail_on
        .clone()
        .or(cfg.fail_on.clone())
        .unwrap_or_else(|| "warning".into());
    let threshold: Option<Severity> = match fail_on.parse() {
        Ok(s) => Some(s),
        Err(e) if e == "never" => None,
        Err(e) => fatal(&e),
    };

    let mut inputs = cli.paths.clone();
    let want_stdin = cli.stdin || inputs.iter().any(|p| p.as_os_str() == "-");
    inputs.retain(|p| p.as_os_str() != "-");
    if inputs.is_empty() && !want_stdin {
        inputs.push(PathBuf::from("."));
    }
    for p in &inputs {
        if !p.exists() {
            fatal(&format!("{}: no such file or directory", p.display()));
        }
    }
    let files: Vec<PathBuf> = discover(&inputs)
        .unwrap_or_else(|e| fatal(&e.to_string()))
        .into_iter()
        .filter(|p| !cfg.path_ignored(&p.display().to_string()))
        .collect();
    if files.is_empty() && !want_stdin {
        fatal("no crontab files found; pass a file, or `-` to read stdin");
    }

    let mut reports = Vec::new();
    let mut io_errors = false;
    if want_stdin {
        let mut bytes = Vec::new();
        if let Err(e) = std::io::stdin().read_to_end(&mut bytes) {
            fatal(&format!("stdin: {e}"));
        }
        let display = cli.stdin_filename.display().to_string();
        match String::from_utf8(bytes) {
            Ok(src) => reports.push(FileReport {
                findings: lint_str(
                    &src,
                    &cli.stdin_filename,
                    resolve(choice, &cli.stdin_filename),
                    &cfg,
                ),
                path: display,
            }),
            Err(e) => {
                eprintln!("crontabguard: {display}: not valid UTF-8 ({e})");
                io_errors = true;
            }
        }
    }
    for f in &files {
        let display = f.display().to_string();
        let display = display.strip_prefix("./").unwrap_or(&display).to_string();
        let bytes = match std::fs::read(f) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("crontabguard: {display}: {e}");
                io_errors = true;
                continue;
            }
        };
        let src = match String::from_utf8(bytes) {
            Ok(s) => s,
            Err(_) => {
                eprintln!("crontabguard: {display}: not valid UTF-8");
                io_errors = true;
                continue;
            }
        };
        reports.push(FileReport {
            findings: lint_str(&src, f, resolve(choice, f), &cfg),
            path: display,
        });
    }

    let color = match cli.color {
        Color::Always => true,
        Color::Never => false,
        Color::Auto => std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none(),
    };
    let text = match cli.format {
        OutputFormat::Human => output::human(&reports, color),
        OutputFormat::Json => output::json(&reports),
        OutputFormat::Sarif => output::sarif(&reports),
        OutputFormat::Github => output::github(&reports),
    };
    print!("{text}");
    if matches!(cli.format, OutputFormat::Json | OutputFormat::Sarif) {
        println!();
    }

    if io_errors {
        return ExitCode::from(2);
    }
    let failed = threshold.is_some_and(|t| {
        reports
            .iter()
            .flat_map(|r| &r.findings)
            .any(|f| f.severity >= t)
    });
    if failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn resolve(choice: FormatChoice, path: &Path) -> Format {
    match choice {
        FormatChoice::System => Format::System,
        FormatChoice::User => Format::User,
        FormatChoice::Auto => detect_format(path).unwrap_or(Format::User),
    }
}

fn fatal(msg: &str) -> ! {
    eprintln!("crontabguard: {msg}");
    std::process::exit(2)
}
