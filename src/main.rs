mod engine;
mod name_match;
mod ownership;
mod plugin_ui;
mod provider;
mod template;
mod transcode;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};

use engine::{Format, Options};
use provider::Registry;

#[derive(Parser)]
#[command(
    name = "amp-downloader",
    version,
    about = "Provider-driven audio fetch engine.",
    subcommand_precedence_over_arg = true
)]
struct Cli {
    /// Directory holding provider folders
    #[arg(long, global = true, value_name = "DIR")]
    providers_dir: Option<PathBuf>,

    /// Run inside the AMP Verse plug-in host
    #[arg(long, hide = true)]
    amp_plugin: bool,

    #[command(subcommand)]
    cmd: Option<Cmd>,

    #[command(flatten)]
    get: GetArgs,
}

#[derive(Args, Clone)]
struct GetArgs {
    /// Page URLs to fetch
    urls: Vec<String>,

    /// Output directory
    #[arg(short, long, value_name = "DIR", default_value = "downloads")]
    out: PathBuf,

    /// Output format
    #[arg(short, long, value_enum, default_value = "keep")]
    format: Format,

    /// mp3 bitrate (with --format mp3)
    #[arg(long, default_value = "192k")]
    bitrate: String,

    /// Write a .json sidecar per track
    #[arg(long)]
    json: bool,

    /// Overwrite existing files
    #[arg(long)]
    force: bool,

    /// Resolve and report without fetching
    #[arg(long)]
    dry_run: bool,

    /// Read URLs from a file, one per line (# comments)
    #[arg(long, value_name = "FILE")]
    batch: Option<PathBuf>,
}

#[derive(Subcommand)]
enum Cmd {
    /// List or check installed providers
    Providers {
        #[command(subcommand)]
        action: ProviderCmd,
    },
    /// Scaffold a new provider directory
    New { name: String },
}

#[derive(Subcommand)]
enum ProviderCmd {
    List,
    Check,
}

fn provider_root(explicit: Option<PathBuf>) -> PathBuf {
    let explicit = explicit.or_else(|| std::env::var_os("AMPD_PROVIDERS").map(PathBuf::from));
    if let Some(p) = explicit {
        return p;
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join("providers");
            if candidate.is_dir() {
                return candidate;
            }
        }
    }
    PathBuf::from("providers")
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    if cli.amp_plugin {
        return plugin_ui::run().await;
    }
    let root = provider_root(cli.providers_dir.clone());

    match cli.cmd {
        Some(Cmd::New { name }) => {
            return match template::scaffold(&root, &name) {
                Ok(dir) => {
                    println!("created {}", dir.display());
                    println!("fill in resolve() and fetch(), then: amp-downloader providers check");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            };
        }
        Some(Cmd::Providers { action }) => {
            let registry = match Registry::load(&root) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("{e}");
                    return ExitCode::FAILURE;
                }
            };
            if registry.all().is_empty() {
                eprintln!("no providers in {}", root.display());
                return ExitCode::FAILURE;
            }
            match action {
                ProviderCmd::List => {
                    for p in registry.all() {
                        let hosts = p.manifest.hosts.join(", ");
                        println!("{:<20} {hosts}", p.name());
                        if !p.manifest.description.is_empty() {
                            println!("{:<20}   {}", "", p.manifest.description);
                        }
                    }
                    ExitCode::SUCCESS
                }
                ProviderCmd::Check => {
                    let mut bad = 0;
                    for p in registry.all() {
                        match provider::process::ping(p).await {
                            Ok(()) => println!("{:<20} ok", p.name()),
                            Err(e) => {
                                println!("{:<20} FAIL {e}", p.name());
                                bad += 1;
                            }
                        }
                    }
                    if bad > 0 {
                        ExitCode::FAILURE
                    } else {
                        ExitCode::SUCCESS
                    }
                }
            }
        }
        None => {
            let mut args = cli.get;
            if let Some(path) = &args.batch {
                match tokio::fs::read_to_string(path).await {
                    Ok(text) => args.urls.extend(
                        text.lines()
                            .map(str::trim)
                            .filter(|l| !l.is_empty() && !l.starts_with('#'))
                            .map(str::to_string),
                    ),
                    Err(e) => {
                        eprintln!("cannot read {}: {e}", path.display());
                        return ExitCode::FAILURE;
                    }
                }
            }
            if args.urls.is_empty() {
                eprintln!("no URLs. try: amp-downloader <url>");
                return ExitCode::from(2);
            }
            let registry = match Registry::load(&root) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("{e}");
                    return ExitCode::FAILURE;
                }
            };
            if registry.all().is_empty() {
                eprintln!(
                    "no providers in {}. run: amp-downloader new <name>",
                    root.display()
                );
                return ExitCode::FAILURE;
            }
            let opts = Options {
                completed: None,
                out: args.out,
                quiet: false,
                errors: None,
                converter: "ffmpeg".into(),
                format: args.format,
                bitrate: args.bitrate,
                json: args.json,
                force: args.force,
                dry_run: args.dry_run,
            };
            match engine::run(&args.urls, &opts, &registry).await {
                Ok(0) => ExitCode::SUCCESS,
                Ok(n) => {
                    eprintln!("{n} failed");
                    ExitCode::FAILURE
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    ExitCode::FAILURE
                }
            }
        }
    }
}

#[cfg(test)]
mod cli_tests {
    use super::*;
    #[test]
    fn management_commands_are_not_download_urls() {
        let cli = Cli::try_parse_from([
            "amp-downloader",
            "--providers-dir",
            "folder",
            "providers",
            "list",
        ])
        .unwrap();
        assert!(matches!(
            cli.cmd,
            Some(Cmd::Providers {
                action: ProviderCmd::List
            })
        ));
        let cli = Cli::try_parse_from(["amp-downloader", "providers", "list"]).unwrap();
        assert!(matches!(
            cli.cmd,
            Some(Cmd::Providers {
                action: ProviderCmd::List
            })
        ));
        let cli = Cli::try_parse_from(["amp-downloader", "new", "fixture"]).unwrap();
        assert!(matches!(cli.cmd, Some(Cmd::New { .. })));
    }
}
