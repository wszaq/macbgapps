//! System agents and daemons: `/Library/LaunchAgents` and `/Library/LaunchDaemons`.
//! They are read-only: changing them needs admin rights.
//! The agents load in the gui domain, so `launchctl list` gives their state.
//! The daemons live in the system domain, which needs admin to read: no state.

use super::launch_agents::{launchctl_list, scan_plists};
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
        let mut items = scan_plists(&lib.join("LaunchAgents"), Source::SystemAgent);
        let loaded = if items.is_empty() {
            Ok(Default::default())
        } else {
            launchctl_list(host)
        };
        if let Ok(loaded) = &loaded {
            for item in &mut items {
                let state = loaded.get(&item.name);
                item.active = Some(state.is_some());
                item.pid = state.and_then(|s| s.0);
                item.last_exit = state.map(|s| s.1);
            }
        }
        items.extend(scan_plists(
            &lib.join("LaunchDaemons"),
            Source::SystemDaemon,
        ));
        for item in &mut items {
            item.read_only = Some("needs admin".to_string());
            item.switches.clear();
        }
        match loaded {
            Ok(_) => Ok(items),
            Err(message) => Err(ListError { items, message }),
        }
    }

    fn apply(&self, _: &dyn Host, _: &Item, _: Switch, _: bool) -> Result<(), ApplyError> {
        unreachable!("lookup refuses read-only items")
    }
}
