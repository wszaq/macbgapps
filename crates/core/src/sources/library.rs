//! System agents and daemons: `/Library/LaunchAgents` and `/Library/LaunchDaemons`.
//! They are read-only: changing them needs admin rights.
//! The agents load in the gui domain, so `launchctl list` gives their state.
//! The daemons live in the system domain, which needs admin to read: no state.

use super::launchd::{self, Domain};
use super::{BgSource, ListError};
use crate::{ApplyError, Host, Item, Source, Switch};

pub(crate) struct Library;

impl BgSource for Library {
    fn name(&self) -> &'static str {
        "library"
    }

    fn kinds(&self) -> &'static [Source] {
        &[Source::SystemAgent, Source::SystemDaemon]
    }

    fn list(&self, host: &dyn Host) -> Result<Vec<Item>, ListError> {
        let lib = host.system_root().join("Library");
        let agents = launchd::scan(
            host,
            &lib.join("LaunchAgents"),
            Source::SystemAgent,
            Domain::Gui,
        );
        let daemons = launchd::scan(
            host,
            &lib.join("LaunchDaemons"),
            Source::SystemDaemon,
            Domain::System,
        );
        let (mut items, message) = match agents {
            Ok(items) => (items, None),
            Err(e) => (e.items, Some(e.message)),
        };
        items.extend(daemons.unwrap_or_else(|e| e.items));
        for item in &mut items {
            item.read_only = Some("needs admin".to_string());
            item.switches.clear();
        }
        match message {
            None => Ok(items),
            Some(message) => Err(ListError { items, message }),
        }
    }

    fn apply(&self, _: &dyn Host, _: &Item, _: Switch, _: bool) -> Result<(), ApplyError> {
        unreachable!("lookup refuses read-only items")
    }
}
