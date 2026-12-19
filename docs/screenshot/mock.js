// Demo data for the README screenshot. Not shipped.
const la = (name, schedule, active, autostart, extra = {}) => ({
  id: `launch-agent:${name}`, source: "launch-agent", name, detail: "", active, autostart,
  schedule, last_exit: null, pid: null, read_only: null, switches: ["active", "autostart"], ...extra });
const items = [
  la("com.example.backup", "daily 03:30", true, true),
  la("com.example.photo-sync", "every 5m; at load", true, true, { pid: 4211 }),
  la("com.example.ssh-tunnel", "at load; keep alive", true, true, { pid: 812, last_exit: 255 }),
  la("com.example.cleanup", "every 1h", false, false),
  { id: "login-item:Notes Helper", source: "login-item", name: "Notes Helper", detail: "/Applications/Notes Helper.app",
    active: true, autostart: true, schedule: null, last_exit: null, pid: 1530, read_only: null, switches: ["autostart"] },
  { id: "container:redis", source: "container", name: "redis", detail: "redis:7 · Up 2 hours", active: true, autostart: true,
    schedule: null, last_exit: null, pid: null, read_only: null, switches: ["active", "autostart"] },
  { id: "container:postgres", source: "container", name: "postgres", detail: "postgres:16 · Exited (0) 3 days ago", active: false, autostart: false,
    schedule: null, last_exit: null, pid: null, read_only: null, switches: ["active", "autostart"] },
  { id: "colima:default", source: "colima", name: "default", detail: "Colima VM", active: true, autostart: null,
    schedule: null, last_exit: null, pid: null, read_only: null, switches: ["active"] },
  { id: "cron:3f9a1c2b7e", source: "cron", name: "/opt/scripts/rotate-logs.sh", detail: "0 4 * * *", active: true, autostart: null,
    schedule: "0 4 * * *", last_exit: null, pid: null, read_only: null, switches: ["active"] },
];
window.__TAURI__ = {
  core: { invoke: async (cmd) => cmd === "list_items" ? { items, warnings: [] } : null },
  event: { listen: () => {} },
};
