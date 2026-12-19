//! System agents and daemons: `/Library/LaunchAgents` and `/Library/LaunchDaemons`.
//! They are read-only: changing them needs admin rights.

use super::launch_agents::scan_plists;
use super::{BgSource, ListError};
use crate::{Host, Item, Source};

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
        items.extend(scan_plists(
            &lib.join("LaunchDaemons"),
            Source::SystemDaemon,
        ));
        for item in &mut items {
            item.read_only = Some("needs admin".to_string());
            item.switches.clear();
        }
        Ok(items)
    }
}
