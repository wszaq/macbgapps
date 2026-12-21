//! Each background source is one private module that implements `BgSource`.
//! To add a source: write the module, then add one line to `all()`.

mod cron;
mod docker;
mod launch_agents;
mod launchd;
mod library;
mod login_items;

use crate::{ApplyError, CmdOutput, Host, Item, Source, Switch};

pub(crate) trait BgSource {
    /// A short name for warnings, e.g. "launch-agents".
    fn name(&self) -> &'static str;
    /// The item sources that this module lists.
    fn kinds(&self) -> &'static [Source];
    fn list(&self, host: &dyn Host) -> Result<Vec<Item>, ListError>;
    /// Changes one switch of an item. `Inventory::apply` has already checked
    /// that the item exists, is not read-only and has this switch.
    fn apply(
        &self,
        host: &dyn Host,
        item: &Item,
        switch: Switch,
        on: bool,
    ) -> Result<(), ApplyError>;
}

/// A source that failed to list. `items` holds the part that still listed.
pub(crate) struct ListError {
    pub items: Vec<Item>,
    pub message: String,
}

impl From<String> for ListError {
    fn from(message: String) -> Self {
        ListError {
            items: vec![],
            message,
        }
    }
}

/// The error text of a failed command: its stderr, or else `<cmd> failed with status N`.
pub(crate) fn error_text(cmd: &str, out: &CmdOutput) -> String {
    match out.stderr.trim() {
        "" => format!("{cmd} failed with status {}", out.status),
        text => text.to_string(),
    }
}

pub(crate) fn all() -> Vec<Box<dyn BgSource>> {
    vec![
        Box::new(launch_agents::LaunchAgents),
        Box::new(library::Library),
        Box::new(login_items::LoginItems),
        Box::new(docker::Docker),
        Box::new(cron::Cron),
    ]
}
