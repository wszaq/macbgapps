//! Core of macbgapps: the `Inventory` facade over all background sources.

mod appdata;
#[cfg(feature = "fixtures")]
mod fixture;
mod host;
mod sources;
mod undo;

use serde::{Serialize, Serializer};

#[cfg(feature = "fixtures")]
pub use fixture::{Call, FixtureHost};
pub use host::{CmdOutput, Host, RealHost};

/// Where a background item comes from. `as_str` is its one name, in JSON too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    LaunchAgent,
    SystemAgent,
    SystemDaemon,
    Container,
    Colima,
    Cron,
    LoginItem,
}

impl Source {
    pub const ALL: [Source; 7] = [
        Source::LaunchAgent,
        Source::SystemAgent,
        Source::SystemDaemon,
        Source::Container,
        Source::Colima,
        Source::Cron,
        Source::LoginItem,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Source::LaunchAgent => "launch-agent",
            Source::SystemAgent => "system-agent",
            Source::SystemDaemon => "system-daemon",
            Source::Container => "container",
            Source::Colima => "colima",
            Source::Cron => "cron",
            Source::LoginItem => "login-item",
        }
    }

    pub fn parse(s: &str) -> Option<Source> {
        Source::ALL.into_iter().find(|src| src.as_str() == s)
    }
}

impl Serialize for Source {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

/// An on/off control of an item. `as_str` is its one name, in JSON too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Switch {
    Active,
    Autostart,
}

impl Switch {
    pub const ALL: [Switch; 2] = [Switch::Active, Switch::Autostart];

    pub fn as_str(self) -> &'static str {
        match self {
            Switch::Active => "active",
            Switch::Autostart => "autostart",
        }
    }

    pub fn parse(s: &str) -> Option<Switch> {
        Switch::ALL.into_iter().find(|sw| sw.as_str() == s)
    }
}

impl Serialize for Switch {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

/// One background item. `id` is `<source>:<key>` and stays stable over time.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    pub id: String,
    pub source: Source,
    pub name: String,
    pub detail: String,
    pub active: Option<bool>,
    pub autostart: Option<bool>,
    pub schedule: Option<String>,
    pub last_exit: Option<i32>,
    pub pid: Option<u32>,
    pub read_only: Option<String>,
    pub switches: Vec<Switch>,
}

/// A source that failed to list. The other sources still list.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Warning {
    pub source: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Listing {
    pub items: Vec<Item>,
    pub warnings: Vec<Warning>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplyError {
    /// No item has this id.
    UnknownId(String),
    /// The item is read-only, or it has no such switch.
    Unsupported(String),
    /// The command ran and failed. Holds its error text.
    Failed(String),
}

impl std::fmt::Display for ApplyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApplyError::UnknownId(id) => write!(f, "unknown item id: {id}"),
            ApplyError::Unsupported(text) | ApplyError::Failed(text) => f.write_str(text),
        }
    }
}

pub struct Inventory<'h> {
    host: &'h dyn Host,
}

impl<'h> Inventory<'h> {
    pub fn new(host: &'h dyn Host) -> Self {
        Inventory { host }
    }

    /// Lists all items, or only the items of one source. A source that
    /// fails gives a warning; the other sources still list.
    pub fn list(&self, only: Option<Source>) -> Listing {
        let mut listing = Listing {
            items: vec![],
            warnings: vec![],
        };
        for src in sources::all() {
            if only.is_some_and(|o| !src.kinds().contains(&o)) {
                continue;
            }
            let items = match src.list(self.host) {
                Ok(items) => items,
                Err(e) => {
                    listing.warnings.push(Warning {
                        source: src.name().to_string(),
                        message: e.message,
                    });
                    e.items
                }
            };
            listing.items.extend(
                items
                    .into_iter()
                    .filter(|i| only.is_none_or(|o| i.source == o)),
            );
        }
        listing
    }

    /// Finds an item and checks that its switch can be changed. `apply` runs
    /// this first; a caller can run it to ask for confirmation before `apply`.
    pub fn lookup(&self, id: &str, switch: Switch) -> Result<Item, ApplyError> {
        let source = id.split(':').next().and_then(Source::parse);
        let item = source
            .and_then(|s| self.list(Some(s)).items.into_iter().find(|i| i.id == id))
            .ok_or_else(|| ApplyError::UnknownId(id.to_string()))?;
        if let Some(reason) = &item.read_only {
            return Err(ApplyError::Unsupported(format!(
                "{id} is read-only: {reason}"
            )));
        }
        if !item.switches.contains(&switch) {
            return Err(ApplyError::Unsupported(format!(
                "{id} has no {switch:?} switch"
            )));
        }
        Ok(item)
    }

    /// Turns one switch of one item on or off and returns the item as it is now.
    /// Every command that runs is written to the action log.
    pub fn apply(&self, id: &str, switch: Switch, on: bool) -> Result<Item, ApplyError> {
        let item = self.lookup(id, switch)?;
        let module = sources::all()
            .into_iter()
            .find(|m| m.kinds().contains(&item.source))
            .expect("each Source is a kind of one module in sources::all()");
        let old = match switch {
            Switch::Active => item.active,
            Switch::Autostart => item.autostart,
        };
        let result = module.apply(self.host, &item, switch, on);
        let error = result.as_ref().err().map(ToString::to_string);
        appdata::log_action(self.host, id, switch, old, on, error.as_deref());
        result?;
        self.list(Some(item.source))
            .items
            .into_iter()
            .find(|i| i.id == id)
            .ok_or_else(|| ApplyError::Failed(format!("{id} is gone after the change")))
    }
}
