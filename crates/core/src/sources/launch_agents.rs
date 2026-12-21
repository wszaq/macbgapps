//! User LaunchAgents: `~/Library/LaunchAgents/*.plist`. The launchd work is in `launchd`.

use super::launchd::{self, Know};
use super::{BgSource, ListError};
use crate::{ApplyError, Host, Item, Source, Switch};

pub(crate) struct LaunchAgents;

fn dir(host: &dyn Host) -> std::path::PathBuf {
    host.home().join("Library/LaunchAgents")
}

impl BgSource for LaunchAgents {
    fn name(&self) -> &'static str {
        "launch-agents"
    }

    fn kinds(&self) -> &'static [Source] {
        &[Source::LaunchAgent]
    }

    fn list(&self, host: &dyn Host) -> Result<Vec<Item>, ListError> {
        launchd::scan(
            host,
            &dir(host),
            Source::LaunchAgent,
            Know::LoadedAndAutostart,
        )
    }

    fn apply(
        &self,
        host: &dyn Host,
        item: &Item,
        switch: Switch,
        on: bool,
    ) -> Result<(), ApplyError> {
        launchd::set(host, &dir(host), item, switch, on)
    }
}
