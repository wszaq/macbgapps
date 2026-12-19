//! Each background source is one private module that implements `BgSource`.
//! To add a source: write the module, then add one line to `all()`.

mod cron;
mod docker;
mod launch_agents;
mod library;
mod login_items;

use crate::{ApplyError, Host, Item, Source, Switch};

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
        _host: &dyn Host,
        item: &Item,
        _switch: Switch,
        _on: bool,
    ) -> Result<(), ApplyError> {
        Err(ApplyError::Unsupported(format!(
            "{} cannot be changed yet",
            item.id
        )))
    }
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

pub(crate) fn all() -> Vec<Box<dyn BgSource>> {
    vec![
        Box::new(launch_agents::LaunchAgents),
        Box::new(library::Library),
        Box::new(login_items::LoginItems),
        Box::new(docker::Docker),
        Box::new(cron::Cron),
    ]
}
