//! `macbgapps`: a thin CLI over the core `Inventory`.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{
    builder::PossibleValuesParser, builder::TypedValueParser, ArgAction, Parser, Subcommand,
};
use macbgapps_core::{ApplyError, FixtureHost, Host, Inventory, Listing, RealHost, Source, Switch};

const AFTER_HELP: &str = "\
Examples:
  macbgapps list                         table of all background items
  macbgapps list --json                  {\"items\":[...],\"warnings\":[...]} for agents
  macbgapps list --source launch-agent   only user LaunchAgents
  macbgapps list --source login-item     only Login Items (system-agent and
                                         system-daemon are read-only)
  macbgapps set launch-agent:com.example.job active off
                                         ask y/n, then unload the job now
  macbgapps set launch-agent:com.example.job autostart off --yes
                                         no prompt: do not start it at login

Exit codes:
  0  ok
  1  action failed (the command error is printed)
  2  usage error, unknown item id, or an item that cannot be changed
  3  declined at the prompt

Environment:
  MACBGAPPS_FIXTURE_DIR  answer commands from <dir>/commands.json and use a
                         temp copy of <dir>/home as HOME (tests only)
  MACBGAPPS_FIXTURE_CALLS  with MACBGAPPS_FIXTURE_DIR: append each command that
                         the fixture Host answers to this file (tests only)

Every action is logged as a JSON line in
~/Library/Application Support/macbgapps/actions.log";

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
        #[arg(long, value_parser = PossibleValuesParser::new(Source::ALL.map(Source::as_str))
            .map(|s| Source::parse(&s).expect("a possible value is a source")))]
        source: Option<Source>,
    },
    /// Turn one switch of one item on or off. Asks y/n unless --yes.
    Set {
        /// Item id, e.g. launch-agent:com.example.job (see `list`)
        id: String,
        /// active = running now; autostart = starts at login
        #[arg(value_parser = PossibleValuesParser::new(Switch::ALL.map(Switch::as_str))
            .map(|s| Switch::parse(&s).expect("a possible value is a switch")))]
        switch: Switch,
        /// on or off
        #[arg(value_name = "STATE", action = ArgAction::Set,
            value_parser = PossibleValuesParser::new(["on", "off"]).map(|s| s == "on"))]
        on: bool,
        /// Do not ask for confirmation
        #[arg(long)]
        yes: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let fixture;
    let host: &dyn Host = match std::env::var_os("MACBGAPPS_FIXTURE_DIR") {
        Some(dir) => match FixtureHost::new(Path::new(&dir)) {
            Ok(h) => {
                eprintln!(
                    "notice: MACBGAPPS_FIXTURE_DIR is set: using recorded test data, no real command runs"
                );
                fixture = match std::env::var_os("MACBGAPPS_FIXTURE_CALLS") {
                    Some(path) => h.log_calls_to(PathBuf::from(path)),
                    None => h,
                };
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
            let listing = inventory.list(source);
            if json {
                println!("{}", serde_json::to_string_pretty(&listing).unwrap());
            } else {
                print_table(&listing);
            }
            ExitCode::SUCCESS
        }
        Cmd::Set {
            id,
            switch,
            on,
            yes,
        } => set(&inventory, &id, switch, on, yes),
    }
}

fn set(inventory: &Inventory, id: &str, switch: Switch, on: bool, yes: bool) -> ExitCode {
    let item = match inventory.lookup(id, switch) {
        Ok(item) => item,
        Err(e) => return fail(&e),
    };
    let name = switch.as_str();
    let word = |on: bool| if on { "on" } else { "off" };
    if !yes {
        let now = match if switch == Switch::Active {
            item.active
        } else {
            item.autostart
        } {
            Some(b) => word(b),
            None => "unknown",
        };
        print!("{id}: set {name} {} (now {now}). Proceed? [y/N] ", word(on));
        let _ = std::io::stdout().flush();
        let mut answer = String::new();
        let _ = std::io::stdin().lock().read_line(&mut answer);
        if !matches!(answer.trim().to_lowercase().as_str(), "y" | "yes") {
            println!("declined");
            return ExitCode::from(3);
        }
    }
    match inventory.apply(id, switch, on) {
        Ok(item) => {
            let now = match switch {
                Switch::Active => item.active,
                Switch::Autostart => item.autostart,
            };
            if now == Some(!on) {
                // For example a container that starts and stops again at once.
                eprintln!(
                    "warning: the command worked, but {id} {name} still shows {}",
                    word(!on)
                );
            } else {
                println!("{id} {name} is now {}", word(on));
            }
            ExitCode::SUCCESS
        }
        Err(e) => fail(&e),
    }
}

fn fail(e: &ApplyError) -> ExitCode {
    eprintln!("error: {e}");
    ExitCode::from(match e {
        ApplyError::Failed(_) => 1,
        ApplyError::UnknownId(_) | ApplyError::Unsupported(_) => 2,
    })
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
