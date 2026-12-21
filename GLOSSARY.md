# macbgapps

macbgapps lists what runs in the background on a Mac and switches it on and off.

## Language

**Item**:
One thing that runs, or can run, in the background, such as a LaunchAgent or a container.
_Avoid_: Job, service, process

**Source**:
The kind of place that an **Item** comes from, such as cron or Login Items.
_Avoid_: Provider, backend

**Switch**:
An on/off control of an **Item**: **Active** or **Autostart**.
_Avoid_: Toggle, setting

**Active**:
The **Switch** for whether the **Item** is on now.
_Avoid_: Enabled, running

**Autostart**:
The **Switch** for whether the **Item** starts by itself at login or boot.
_Avoid_: Enabled, run at load

**Undo entry**:
What macbgapps keeps about an **Item** when it turns a **Switch** off, so that turning it on puts back the same setting.
_Avoid_: Saved item, backup

**Action log**:
The record of every change that macbgapps made or tried to make.
_Avoid_: History, audit log
