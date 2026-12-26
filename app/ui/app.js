// Popover UI. All item text goes in through textContent, never innerHTML.
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const GROUPS = [
  ["launch-agent", "LaunchAgents"],
  ["login-item", "Login Items"],
  ["container", "Docker containers"],
  ["colima", "Colima"],
  ["cron", "Cron jobs"],
  ["system-agent", "System agents (/Library)"],
  ["system-daemon", "System daemons (/Library)"],
];
const open = { "system-agent": false, "system-daemon": false };
const errors = {};
let listing = { items: [], warnings: [] };
let visible = false;
let busy = false;
let loading = false; // one list call at a time: a slow one must not pile up
let applied = 0; // counts applies, so a list call older than an apply is dropped

const $ = (id) => document.getElementById(id);

function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
}

async function load() {
  if (busy || loading) return;
  loading = true;
  const seen = applied;
  let fresh;
  try {
    fresh = await invoke("list_items");
  } catch (e) {
    fresh = { items: [], warnings: [{ source: "app", message: String(e) }] };
  }
  loading = false;
  // A toggle or apply that started during the call wins over this old list.
  if (busy || seen !== applied) return;
  listing = fresh;
  render();
}

function render() {
  const warn = $("warnings");
  warn.replaceChildren(...listing.warnings.map((w) => el("div", null, `${w.source}: ${w.message}`)));
  const q = $("filter").value.trim().toLowerCase();
  const items = listing.items.filter(
    (i) => !q || i.name.toLowerCase().includes(q) || i.id.toLowerCase().includes(q) || i.detail.toLowerCase().includes(q)
  );
  const list = $("list");
  const scroll = list.scrollTop;
  const groups = [];
  for (const [source, title] of GROUPS) {
    const rows = items.filter((i) => i.source === source);
    if (!rows.length) continue;
    const d = el("details");
    d.open = q ? true : open[source] !== false;
    d.addEventListener("toggle", () => { if (!q) open[source] = d.open; });
    const s = el("summary", null, `${title} `);
    s.append(el("span", "count", `(${rows.length})`));
    d.append(s, ...rows.map(row));
    groups.push(d);
  }
  list.replaceChildren(...(groups.length ? groups : [el("p", "empty", "Nothing found.")]));
  list.scrollTop = scroll;
}

function row(item) {
  const r = el("div", "row");
  const info = el("div", "info");
  const name = el("div", "name");
  name.append(el("span", "label", item.name));
  name.title = item.id;
  if (item.last_exit != null && item.last_exit !== 0) {
    name.append(el("span", "bad", `exit ${item.last_exit}`));
  }
  const parts = [item.schedule || item.detail];
  if (item.pid != null) parts.push(`PID ${item.pid}`);
  const small = el("div", "small", parts.filter(Boolean).join(" \u00b7 "));
  small.title = small.textContent;
  info.append(name, small);
  if (errors[item.id]) info.append(el("div", "error", errors[item.id]));
  r.append(info);
  if (item.read_only) {
    r.append(el("div", "readonly", item.read_only));
  } else {
    const sw = el("div", "switches");
    for (const key of ["active", "autostart"]) {
      if (item.switches.includes(key)) sw.append(toggle(item, key));
    }
    r.append(sw);
  }
  return r;
}

function toggle(item, key) {
  const label = el("label", "switch");
  const input = el("input");
  input.type = "checkbox";
  input.checked = item[key] === true;
  input.addEventListener("change", () => change(item, key, input));
  label.append(input, el("span", "slider"), el("span", null, key === "active" ? "Active" : "Autostart"));
  return label;
}

async function change(item, key, input) {
  const on = input.checked;
  input.checked = !on;
  const word = on ? "ON" : "OFF";
  const what = key === "active" ? "Active (running now)" : "Autostart (start at login)";
  if (!(await ask(`Turn ${what} ${word} for "${item.name}"?\n\n${item.id}`))) return;
  busy = true;
  input.disabled = true;
  try {
    const fresh = await invoke("apply_action", { id: item.id, switch: key, on });
    delete errors[item.id];
    listing.items = listing.items.map((i) => (i.id === fresh.id ? fresh : i));
  } catch (e) {
    errors[item.id] = String(e);
  }
  applied += 1;
  busy = false;
  render();
}

function ask(text) {
  busy = true;
  $("modal-text").textContent = text;
  $("modal-text").style.whiteSpace = "pre-wrap";
  $("modal").hidden = false;
  return new Promise((resolve) => {
    const done = (answer) => {
      $("modal").hidden = true;
      $("modal-yes").onclick = $("modal-no").onclick = null;
      busy = false;
      resolve(answer);
    };
    $("modal-yes").onclick = () => done(true);
    $("modal-no").onclick = () => done(false);
  });
}

$("filter").addEventListener("input", render);
$("refresh").addEventListener("click", load);
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && !$("modal").hidden) $("modal-no").click();
});
listen("popover-shown", () => { visible = true; load(); });
listen("popover-hidden", () => {
  visible = false;
  if (!$("modal").hidden) $("modal-no").click();
});
listen("refresh", load);
setInterval(() => { if (visible) load(); }, 5000);
load();
