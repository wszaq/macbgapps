//! `macbgapps`: a thin CLI over the core `Inventory`.

use std::path::Path;
use std::process::ExitCode;

use clap::{builder::PossibleValuesParser, Parser, Subcommand};
use macbgapps_core::{FixtureHost, Host, Inventory, Listing, RealHost, Source};

const AFTER_HELP: &str = "\
Examples:
  macbgapps list                         table of all background items
  macbgapps list --json                  {\"items\":[...],\"warnings\":[...]} for agents
  macbgapps list --source launch-agent   only user LaunchAgents

Exit codes:
  0  ok
  1  action failed
  2  usage error or unknown item id
  3  declined at the prompt

Environment:
  MACBGAPPS_FIXTURE_DIR  answer commands from <dir>/commands.json and use a
                         temp copy of <dir>/home as HOME (tests only)";

#[derive(Parser)]
#[command(name = "macbgapps", version, about = "List and control what runs in the background on this Mac", after_help = AFTER_HELP)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// List background items. A source that fails to list gives a warning.
    List {
        /// Print JSON: {"items":[...],"warnings":[...]}
        #[arg(long)]
        json: bool,
        /// Only list items of this source
        #[arg(long, value_parser = PossibleValuesParser::new(Source::ALL.map(Source::as_str)))]
        source: Option<String>,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let fixture;
    let host: &dyn Host = match std::env::var_os("MACBGAPPS_FIXTURE_DIR") {
        Some(dir) => match FixtureHost::new(Path::new(&dir)) {
            Ok(h) => {
                fixture = h;
                &fixture
            }
            Err(e) => {
                eprintln!("error: MACBGAPPS_FIXTURE_DIR: {e}");
                return ExitCode::from(2);
            }
        },
        None => &RealHost,
    };
    let inventory = Inventory::new(host);
    match cli.command {
        Cmd::List { json, source } => {
            let listing = inventory.list(source.as_deref().and_then(Source::parse));
            if json {
                println!("{}", serde_json::to_string_pretty(&listing).unwrap());
            } else {
                print_table(&listing);
            }
            ExitCode::SUCCESS
        }
    }
}

fn print_table(listing: &Listing) {
    let flag = |b: Option<bool>| match b {
        Some(true) => "on",
        Some(false) => "off",
        None => "-",
    };
    let opt = |v: Option<String>| v.unwrap_or_else(|| "-".to_string());
    println!(
        "{:<6} {:<5} {:>7} {:>5}  {:<50} SCHEDULE",
        "ACTIVE", "AUTO", "PID", "EXIT", "ID"
    );
    for i in &listing.items {
        println!(
            "{:<6} {:<5} {:>7} {:>5}  {:<50} {}",
            flag(i.active),
            flag(i.autostart),
            opt(i.pid.map(|p| p.to_string())),
            opt(i.last_exit.map(|e| e.to_string())),
            i.id,
            i.read_only
                .as_deref()
                .map(|r| format!("read-only: {r}"))
                .or(i.schedule.clone())
                .unwrap_or_default(),
        );
    }
    for w in &listing.warnings {
        eprintln!("warning: {}: {}", w.source, w.message);
    }
}
