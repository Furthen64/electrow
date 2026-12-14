import { Transport } from "./js/transport.js";
import { CircuitDocument, snap, parseEngineering, formatEngineering, terminalPoints } from "./js/circuit.js";
import { SchematicView } from "./js/renderer.js";
import { Scope } from "./js/scope.js";
import { Editor } from "./js/editor.js";
import { analyzeChannel, findTrigger } from "./js/analysis.js";
import { initTheme, bindThemeSelector } from "./js/theme.js";

initTheme();

const transport = new Transport();
const documentModel = new CircuitDocument();
let manualSignal = null;
const scope = new Scope(document.getElementById("scope"));
const scopeMode = document.getElementById("scope-mode");
const scopeDuration = document.getElementById("scope-duration");
const scopeDurationControl = document.getElementById("scope-duration-control");
const scopeCaptureButton = document.getElementById("btn-scope-capture");
const scopeCaptureStatus = document.getElementById("scope-capture-status");

function updateScopeCaptureStatus(state = scope.captureState()) {
  const timed = scopeMode.value === "timed";
  scopeDurationControl.hidden = !timed;
  scopeCaptureButton.hidden = !timed;
  scopeCaptureButton.disabled = state.active;
  scopeCaptureButton.textContent = state.active ? "Capturing…" : "Start capture";
  if (!timed) {
    scopeCaptureStatus.textContent = "Continuous · rolling buffer";
  } else if (state.active) {
    scopeCaptureStatus.textContent = state.elapsed > 0
      ? `Recording ${state.elapsed.toPrecision(3)} / ${state.duration} s`
      : `Armed · run simulation to capture ${state.duration} s`;
  } else if (state.truncated) {
    scopeCaptureStatus.textContent = `Capture stopped at buffer limit (${state.elapsed.toPrecision(3)} / ${state.duration} s)`;
  } else if (state.complete) {
    scopeCaptureStatus.textContent = `Captured ${state.duration} s`;
  } else {
    scopeCaptureStatus.textContent = "Timed capture · ready";
  }
}

scope.onCaptureChange = updateScopeCaptureStatus;
updateScopeCaptureStatus();
scope.onCursor = (text) => {
  document.getElementById("scope-readout").textContent = text;
};
scope.onMeasure = (text) => {
  document.getElementById("scope-measure-readout").textContent = text;
};
scope.onDraw = () => renderScopeStats();
const view = new SchematicView(document.getElementById("schematic"));
const editor = new Editor({
  transport,
  view,
  document: documentModel,
  scope,
  onStatus: (text) => {
    document.getElementById("editor-status").textContent = text;
  },
  onDirty: (dirty = true) => setDirty(dirty),
  onSave: () => saveLocalFile(),
  onOpen: () => openCircuitFilePicker(),
  onNew: () => newCircuit(),
  onScopeChange: () => renderScopeChannels(),
  onAddToScope: (id) => addScopeChannel(id),
  onCircuitReset: () => {
    if (manualSignal) {
      void transport.send("unsubscribe", { stream_id: "scope-1" }, { silent: true });
    }
    manualSignal = null;
    renderScopeChannels();
  },
});
view.callbacks.onProbe = (target) => addProbeChannel(target);
view.callbacks.onOpenPrintView = () => void openPrintView();
view.callbacks.onClosePrintView = () => closePrintView();

document.getElementById("btn-apply-preset-props")?.addEventListener("click", async () => {
  const name = document.getElementById("prop-preset").value;
  const id = editor.selected;
  if (!name || !id) return;
  const ok = await editor.applyPreset(id, name);
  if (!ok) showResult({ ok: false, error: { code: "bad_request", message: "Select a compatible component and preset" } });
});


document.addEventListener("click", (event) => {
  const menu = document.getElementById("context-menu");
  if (menu && !menu.hidden && !menu.contains(event.target)) menu.hidden = true;
});

const els = {
  status: document.getElementById("status"),
  engineInfo: document.getElementById("engine-info"),
  response: document.getElementById("response"),
  circuit: document.getElementById("stat-circuit"),
  revision: document.getElementById("stat-revision"),
  sequence: document.getElementById("stat-sequence"),
  time: document.getElementById("stat-time"),
  dt: document.getElementById("stat-dt"),
  settings: document.getElementById("stat-settings"),
  simStatus: document.getElementById("stat-status"),
  measurements: document.getElementById("measurements-body"),
  nodes: document.getElementById("nodes-body"),
  diagnostics: document.getElementById("diagnostics-list"),
  exportOutput: document.getElementById("export-output"),
  backendHealth: document.getElementById("backend-health"),
  backendState: document.getElementById("backend-state"),
  backendWorker: document.getElementById("backend-worker"),
  backendEngine: document.getElementById("backend-engine"),
  backendProtocol: document.getElementById("backend-protocol"),
  backendCircuit: document.getElementById("backend-circuit"),
  backendRevision: document.getElementById("backend-revision"),
  backendSolver: document.getElementById("backend-solver"),
  backendChecked: document.getElementById("backend-checked"),
  backendDiagnostics: document.getElementById("backend-diagnostics"),
  backendLogs: document.getElementById("backend-logs"),
  circuitSolverStatus: document.getElementById("circuit-solver-status"),
  circuitSolverMessage: document.getElementById("circuit-solver-message"),
  scopePanel: document.getElementById("scope-panel"),
  scopeChannels: document.getElementById("scope-channels"),
  scopeReadout: document.getElementById("scope-readout"),
  scopeCsv: document.getElementById("scope-csv"),
  scopeStats: document.getElementById("scope-stats"),
  triggerChannel: document.getElementById("trigger-channel"),
  triggerEdge: document.getElementById("trigger-edge"),
  triggerLevel: document.getElementById("trigger-level"),
  triggerInfo: document.getElementById("scope-trigger-info"),
};

function setBadge(element, text, kind) {
  element.textContent = text;
  element.className = `badge badge-${kind}`;
}

let toastTimer = null;
function showToast(message) {
  const toast = document.getElementById("toast");
  toast.textContent = message;
  toast.hidden = false;
  window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => {
    toast.hidden = true;
    toastTimer = null;
  }, 3000);
}

function renderRows(target, rows, emptyText) {
  target.replaceChildren();
  if (!rows.length) {
    const tr = document.createElement("tr");
    const td = document.createElement("td");
    td.colSpan = 4;
    td.className = "muted";
    td.textContent = emptyText;
    tr.append(td);
    target.append(tr);
    return;
  }
  for (const cells of rows) {
    const tr = document.createElement("tr");
    for (const cell of cells) {
      const td = document.createElement("td");
      td.textContent = String(cell);
      tr.append(td);
    }
    target.append(tr);
  }
}

const openLoopKinds = new Set([
  "no_ground", "floating_node", "no_source", "open_path", "open_loop", "singular_matrix",
]);

function isOpenLoop(snapshot) {
  if (snapshot.closed_loop === false) return true;
  return (snapshot.status || "unknown") === "failed"
    && (snapshot.diagnostics || []).some((item) => openLoopKinds.has(item.kind));
}

function diagnosticMessage(item) {
  switch (item.kind) {
    case "no_ground":
      return `No ground reference on ${item.node_id} — add a ground element.`;
    case "floating_node":
      return `Floating node ${item.node_id} — a component is disconnected.`;
    case "no_source":
      return "No voltage or current source — add a source to drive the loop.";
    case "open_path":
      return `${item.element_id} is not part of a closed path — reconnect it.`;
    case "open_loop":
      return "Open loop — no closed current path from a source to ground.";
    case "singular_matrix":
      return "Open loop — no closed current path; the solver stopped.";
    case "invalid_value":
      return `Invalid ${item.parameter} on ${item.element_id}.`;
    case "rating_exceeded": {
      const voltageRating = item.parameter === "max_vds_v";
      const name = voltageRating ? "VDS" : "drain-current";
      const unit = voltageRating ? "V" : "A";
      return `${item.element_id} exceeds its ${name} rating (${Number(item.value).toPrecision(4)} ${unit} > ${Number(item.limit).toPrecision(4)} ${unit}).`;
    }
    case "non_convergence":
      return item.change_v === undefined
        ? "Solver did not converge."
        : `Solver did not converge (ΔV ${Number(item.change_v).toPrecision(3)}).`;
    default:
      return String(item.kind);
  }
}

function renderInfoList(target, entries, emptyText) {
  target.replaceChildren();
  if (!entries.length) {
    const li = document.createElement("li");
    li.className = "muted empty";
    li.textContent = emptyText;
    target.append(li);
    return;
  }
  for (const entry of entries) {
    const li = document.createElement("li");
    if (entry.kind) li.className = `level-${entry.kind}`;
    if (entry.title) li.title = entry.title;
    li.textContent = entry.text;
    target.append(li);
  }
}

function setRunBlocked(blocked, message) {
  const button = document.getElementById("btn-run");
  button.disabled = Boolean(blocked);
  button.title = blocked ? (message || "Circuit is not connected") : "";
}

function updateSolverStatus(snapshot) {
  els.backendCircuit.textContent = snapshot.circuit_id || "—";
  els.backendRevision.textContent = String(snapshot.revision ?? "—");
  const state = snapshot.status || "unknown";
  const diagnostics = snapshot.diagnostics || [];
  const hasCircuit = documentModel.elements.length > 0;
  const blocked = hasCircuit && isOpenLoop(snapshot);
  const running = Boolean(snapshot.running) || state === "running";
  const primaryDiagnostic = diagnostics.find((item) => openLoopKinds.has(item.kind)) || diagnostics[0];
  setRunBlocked(blocked, blocked ? "Circuit is not connected — check the loop or press Reset" : "");
  const circuitStatus = !hasCircuit ? "No circuit" : blocked ? "Check wiring" : running ? "Running" : state;
  let circuitStatusKind = "muted";
  if (hasCircuit && (blocked || state === "failed")) circuitStatusKind = "bad";
  else if (hasCircuit && (running || state === "ready")) circuitStatusKind = "good";
  setBadge(els.circuitSolverStatus, circuitStatus, circuitStatusKind);
  let circuitMessage;
  if (!hasCircuit) {
    circuitMessage = "Add components and wires, then run the solver.";
  } else if (blocked) {
    circuitMessage = primaryDiagnostic
      ? diagnosticMessage(primaryDiagnostic)
      : "Connect the circuit into a closed loop before running.";
  } else if (state === "failed") {
    circuitMessage = primaryDiagnostic
      ? diagnosticMessage(primaryDiagnostic)
      : "Solver failed; inspect Expert Panels for details.";
  } else if (running) {
    circuitMessage = "Simulation is running.";
  } else if (state === "paused") {
    circuitMessage = "Simulation is paused.";
  } else if (state === "ready") {
    circuitMessage = "Circuit is ready to run.";
  } else {
    circuitMessage = "Add components and wires, then run the solver.";
  }
  els.circuitSolverMessage.textContent = circuitMessage;
  setBadge(
    els.backendSolver,
    blocked ? "failed · open loop" : state,
    state === "failed" ? "bad" : state === "running" ? "good" : "muted"
  );
  renderInfoList(
    els.backendDiagnostics,
    diagnostics.map((item) => ({
      text: diagnosticMessage(item),
      kind: openLoopKinds.has(item.kind) ? "error" : "",
    })),
    "Healthy — no solver diagnostics."
  );
}

let statusRefreshPending = false;
async function refreshBackendStatus() {
  if (statusRefreshPending) return;
  statusRefreshPending = true;
  try {
    const [healthResult, logsResult] = await Promise.all([transport.health(), transport.logs()]);
    const data = healthResult.data || {};
    const healthy = healthResult.ok && data.status === "ok";
    const error = data.error || healthResult.error;
    els.backendState.textContent = healthy ? "online" : "offline";
    els.backendWorker.textContent = healthy ? "responding" : "unavailable";
    els.backendEngine.textContent =
      healthy && data.engine_version ? `v${data.engine_version}` : "unknown";
    els.backendProtocol.textContent =
      healthy && data.protocol !== undefined ? String(data.protocol) : "—";
    els.backendChecked.textContent = new Date().toLocaleTimeString();
    setBadge(els.backendHealth, healthy ? "backend online" : "backend offline", healthy ? "good" : "bad");
    setBadge(els.status, healthy ? "connected" : "disconnected", healthy ? "good" : "bad");
    els.engineInfo.textContent = healthy && data.engine_version ? `engine ${data.engine_version}` : "engine: unknown";
    els.backendHealth.title = healthy ? "" : `${error?.code || "error"}: ${error?.message || "backend unreachable"}`;
    const entries = logsResult.ok ? logsResult.data?.entries || [] : [];
    renderInfoList(
      els.backendLogs,
      entries.slice(-8).reverse().map((entry) => ({
        text: `${String(entry.ts || "").slice(11, 19)} ${entry.level} ${entry.message}`,
        kind: entry.level === "error" || entry.level === "warn" ? entry.level : "info",
        title: `${entry.ts || ""} ${entry.level}: ${entry.message}`,
      })),
      "No log entries yet."
    );
  } finally {
    statusRefreshPending = false;
  }
}

transport.onSnapshot((snapshot) => {
  updateSolverStatus(snapshot);
  if (isOpenLoop(snapshot) && transport.pollTimer !== null) transport.setPolling(false);
  els.circuit.textContent = snapshot.circuit_id;
  els.revision.textContent = String(snapshot.revision);
  els.sequence.textContent = String(snapshot.sequence);
  els.time.textContent = `${Number(snapshot.simulation_time_s).toPrecision(4)} s`;
  els.dt.textContent = `${Number(snapshot.time_step_s).toPrecision(3)} s`;
  document.getElementById("automatic-refs").checked = snapshot.automatic_refs !== false;
  const references = [];
  if (snapshot.reference_node) references.push(`${snapshot.automatic_zero ? "Automatic" : "Ground"} 0 V: ${snapshot.reference_node}`);
  for (const node of snapshot.weak_refs || []) references.push(`${node}: 100 MΩ to reference`);
  document.getElementById("reference-details").textContent = references.join(" · ") || "No voltage reference";
  const settings = snapshot.settings;
  if (settings && els.settings) {
    const adaptive = settings.adaptive === false ? "fixed" : "adaptive";
    els.settings.textContent = `Bounds: ${settings.min_dt_s} s – ${settings.max_dt_s} s (${adaptive})`;
  }
  const state = snapshot.status || "unknown";
  const kind = state === "failed" ? "bad" : state === "running" ? "good" : "muted";
  setBadge(els.simStatus, `${state}${snapshot.running ? " · running" : ""}`, kind);

  renderRows(
    els.measurements,
    (snapshot.measurements || []).map((m) => [
      m.id,
      m.element_id || (m.reference_node_id ? `${m.node_id} − ${m.reference_node_id}` : m.node_id || "—"),
      m.quantity,
      m.available === false ? "n/a" : `${Number(m.value).toPrecision(6)} ${m.unit}`,
    ]),
    "No subscriptions yet."
  );
  if (manualSignal && !documentModel.find(manualSignal.elementId)) {
    void transport.send("unsubscribe", { stream_id: "scope-1" }, { silent: true });
    manualSignal = null;
    scope.removeChannel("signal");
    renderScopeChannels();
  }
  els.nodes.replaceChildren();
  const nodes = snapshot.nodes || [];
  if (!nodes.length) {
    const row = document.createElement("tr");
    const cell = document.createElement("td");
    cell.colSpan = 3;
    cell.className = "muted";
    cell.textContent = "No nodes yet.";
    row.append(cell);
    els.nodes.append(row);
  } else {
    for (const node of nodes) {
      const row = document.createElement("tr");
      const idCell = document.createElement("td");
      idCell.textContent = node.id;
      const valueCell = document.createElement("td");
      valueCell.textContent = `${Number(node.voltage_v).toPrecision(6)} V`;
      const actionCell = document.createElement("td");
      const probeButton = document.createElement("button");
      probeButton.type = "button";
      probeButton.className = "node-probe-button";
      probeButton.textContent = "Scope";
      probeButton.title = `Add ${node.id} voltage to scope`;
      probeButton.addEventListener("click", () => addProbeChannel({ nodeId: node.id }));
      actionCell.append(probeButton);
      row.append(idCell, valueCell, actionCell);
      els.nodes.append(row);
    }
  }

  els.diagnostics.replaceChildren();
  const items = snapshot.diagnostics || [];
  if (!items.length) {
    view.diagnosticNodeIds.clear();
    const li = document.createElement("li");
    li.className = "muted empty";
    li.textContent = "None — circuit looks healthy.";
    els.diagnostics.append(li);
  } else {
    for (const item of items) {
      const li = document.createElement("li");
      li.tabIndex = 0;
      li.classList.add("diagnostic-target");
      li.textContent =
        `${item.kind}` +
        (item.node_id ? ` · node ${item.node_id}` : "") +
        (item.element_id ? ` · ${item.element_id}` : "") +
        (item.parameter ? ` · ${item.parameter}` : "") +
        (item.change_v !== undefined ? ` · ΔV ${Number(item.change_v).toPrecision(3)}` : "");
      const focus = () => {
        const element = item.element_id ? documentModel.find(item.element_id) : null;
        if (element) {
          editor.selection = [element.id];
          editor.selected = element.id;
          view.selection = new Set([element.id]);
          view.selected = element.id;
          editor.refreshPropertiesPanel();
        }
        const nodeId = item.node_id;
        view.diagnosticNodeIds = new Set(nodeId ? [nodeId] : []);
        let point = null;
        for (const candidate of documentModel.elements) {
          const points = terminalPoints(candidate);
          const index = candidate.nodes?.findIndex((id) => id === nodeId) ?? -1;
          if (index >= 0 && points[index]) { point = points[index]; break; }
        }
        if (!point && element) point = { x: (element.x + element.x2) / 2, y: (element.y + element.y2) / 2 };
        if (point) {
          view.camera = { ...point };
          view.zoom = Math.max(view.zoom, 1.25);
        }
        view.draw();
      };
      li.addEventListener("click", focus);
      li.addEventListener("keydown", (event) => { if (event.key === "Enter" || event.key === " ") { event.preventDefault(); focus(); } });
      els.diagnostics.append(li);
    }
  }
});

transport.onSessionLost = async () => {
  setBadge(els.status, "session restarted", "bad");
  setBadge(els.backendHealth, "session restarted", "bad");
  await editor.newCircuit();
  await refreshBackendStatus();
};

transport.onStateChange = ({ polling }) => {
  for (const id of ["btn-run", "t-run"]) {
    document.getElementById(id)?.classList.toggle("running", polling);
  }
};
for (const [t, target] of [["t-run","btn-run"],["t-pause","btn-pause"],["t-step","btn-step"],["t-reset","btn-reset"]]) {
  document.getElementById(t)?.addEventListener("click", () => document.getElementById(target)?.click());
}

async function showResult(promiseOrResult) {
  const result = await promiseOrResult;
  if (!result.ok) {
    const error = result.error || { code: "error", message: "unknown" };
    els.response.textContent = `${error.code}: ${error.message}`;
    setBadge(els.status, "error", "bad");
    return null;
  }
  els.response.textContent = JSON.stringify(result.result, null, 2);
  setBadge(els.status, "connected", "good");
  return result.result;
}

function refreshTriggerChannelOptions() {
  const channels = scope.channelList();
  const previous = els.triggerChannel.value;
  els.triggerChannel.replaceChildren(new Option("auto", ""));
  for (const channel of channels) els.triggerChannel.add(new Option(`${channel.label} (${channel.unit})`, channel.id));
  if (channels.some((channel) => channel.id === previous)) els.triggerChannel.value = previous;
}

function renderScopeStats() {
  const channels = scope.channelList();
  els.scopeStats.replaceChildren();
  if (!channels.length) {
    const tr = document.createElement("tr");
    const td = document.createElement("td");
    td.colSpan = 6;
    td.className = "muted";
    td.textContent = "No channels.";
    tr.append(td);
    els.scopeStats.append(tr);
    return;
  }
  for (const channel of channels) {
    const stats = analyzeChannel(scope.samplesFor(channel.id));
    const tr = document.createElement("tr");
    const cells = [
      `${channel.label}`,
      stats.p2p === null ? "—" : stats.p2p.toPrecision(4),
      stats.mean === null ? "—" : stats.mean.toPrecision(4),
      stats.rms === null ? "—" : stats.rms.toPrecision(4),
      stats.frequency === null ? "—" : `${stats.frequency.toPrecision(3)} Hz`,
      stats.dutyCycle === null ? "—" : `${(stats.dutyCycle * 100).toFixed(1)}%`,
    ];
    for (const cell of cells) {
      const td = document.createElement("td");
      td.textContent = cell;
      tr.append(td);
    }
    tr.title = `${channel.unit} · ${stats.valid} samples`;
    els.scopeStats.append(tr);
  }
}

function updateTrigger() {
  const edge = els.triggerEdge.value;
  const channels = scope.channelList();
  const channelId = els.triggerChannel.value || (channels[0] && channels[0].id);
  if (edge === "off" || !channelId) {
    scope.setTrigger(null);
    els.triggerInfo.textContent = "";
    return;
  }
  const raw = els.triggerLevel.value.trim();
  const threshold = raw === "" ? null : Number(raw);
  const hit = findTrigger(scope.samplesFor(channelId), edge, threshold);
  if (!hit) {
    scope.setTrigger(null);
    els.triggerInfo.textContent = `No ${edge} edge in buffer.`;
    return;
  }
  scope.setTrigger({ time: hit.time, edge });
  els.triggerInfo.textContent = `Trigger: ${edge} · t=${(hit.time * 1000).toFixed(3)} ms · level ${hit.level.toPrecision(4)}`;
}

function renderScopeChannels() {
  const channels = scope.channelList();
  els.scopePanel.hidden = channels.length === 0;
  view.setProbeNodes([...scope.signals.values()]
    .filter((signal) => signal.source === "probe" && signal.nodeId)
    .map((signal) => signal.nodeId));
  refreshTriggerChannelOptions();
  updateTrigger();
  const measureChannel = document.getElementById("scope-measure-channel");
  const selectedMeasureChannel = scope.measureChannel;
  measureChannel.replaceChildren();
  if (!channels.length) {
    const option = document.createElement("option");
    option.value = "";
    option.textContent = "No channels";
    measureChannel.append(option);
  } else {
    for (const channel of channels) {
      const option = document.createElement("option");
      option.value = channel.id;
      option.textContent = `${channel.label} (${channel.unit})`;
      measureChannel.append(option);
    }
    measureChannel.value = channels.some((channel) => channel.id === selectedMeasureChannel)
      ? selectedMeasureChannel
      : channels[0].id;
  }
  scope.setMeasureChannel(measureChannel.value);
  els.scopeChannels.replaceChildren();
  if (!channels.length) {
    const li = document.createElement("li");
    li.className = "muted empty";
    li.textContent = "No channels.";
    els.scopeChannels.append(li);
    return;
  }
  for (const channel of channels) {
    const li = document.createElement("li");
    const label = document.createElement("span");
    label.textContent = `${channel.label} (${channel.unit})`;
    const scale = document.createElement("input");
    scale.type = "number";
    scale.min = "0.1";
    scale.step = "0.5";
    scale.value = String(channel.scale);
    scale.dataset.scale = channel.id;
    scale.title = `Amplitude scale for ${channel.id}`;
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = "Remove";
    button.dataset.channel = channel.id;
    li.append(label, scale, button);
    els.scopeChannels.append(li);
  }
}

async function removeScopeChannel(id) {
  if (!scope.removeChannel(id)) return;
  if (id === "signal") {
    manualSignal = null;
    await showResult(transport.send("unsubscribe", { stream_id: "scope-1" }, { silent: true }));
  } else {
    const result = await editor.subscribeSignals();
    if (!result?.ok) await showResult(result);
  }
  renderScopeChannels();
  scope.draw();
}

els.scopeChannels.addEventListener("click", (event) => {
  const button = event.target?.closest?.("button[data-channel]");
  if (button) removeScopeChannel(button.dataset.channel);
});
els.scopeChannels.addEventListener("change", (event) => {
  const input = event.target?.closest?.("input[data-scale]");
  if (input) scope.setChannelScale(input.dataset.scale, Number(input.value));
});
els.triggerEdge.addEventListener("change", updateTrigger);
els.triggerChannel.addEventListener("change", updateTrigger);
els.triggerLevel.addEventListener("input", updateTrigger);

function bind(id, handler) {
  document.getElementById(id)?.addEventListener("click", handler);
}

function focusField(id) {
  const element = document.getElementById(id);
  if (!element) return;
  element.scrollIntoView({ block: "center" });
  element.focus({ preventScroll: true });
}

function bindMenus() {
  const menubar = document.getElementById("menubar");
  const topbarMenus = document.getElementById("topbar-menus");
  const menuContainers = [topbarMenus, menubar].filter(Boolean);
  if (!menuContainers.length) return;
  const triggers = menuContainers.flatMap((container) => [...container.querySelectorAll(".menu-trigger")]);
  const popover = (trigger) => document.getElementById(trigger.getAttribute("aria-controls"));
  const circuitMenu = document.getElementById("menu-circuits");
  const circuitSearch = document.getElementById("circuit-search");
  const circuitExamples = [...(circuitMenu?.querySelectorAll("[data-circuit-example]") || [])];
  const circuitGroups = [...(circuitMenu?.querySelectorAll("[data-circuit-group]") || [])];
  const circuitSearchEmpty = circuitMenu?.querySelector(".circuit-search-empty");

  function filterCircuitExamples(query = "") {
    const terms = query.trim().toLocaleLowerCase();
    let visibleCount = 0;
    for (const example of circuitExamples) {
      const searchable = `${example.textContent} ${example.dataset.search || ""}`.toLocaleLowerCase();
      example.hidden = terms.length > 0 && !searchable.includes(terms);
      if (!example.hidden) visibleCount += 1;
    }
    for (const group of circuitGroups) {
      group.hidden = !group.querySelector("[data-circuit-example]:not([hidden])");
    }
    if (circuitSearchEmpty) circuitSearchEmpty.hidden = visibleCount > 0;
  }

  circuitSearch?.addEventListener("input", () => filterCircuitExamples(circuitSearch.value));

  function closeMenus() {
    for (const trigger of triggers) {
      trigger.setAttribute("aria-expanded", "false");
      popover(trigger).hidden = true;
    }
  }

  function openMenu(trigger) {
    closeMenus();
    trigger.setAttribute("aria-expanded", "true");
    popover(trigger).hidden = false;
    if (popover(trigger) === circuitMenu && circuitSearch) {
      circuitSearch.value = "";
      filterCircuitExamples();
      circuitSearch.focus();
    }
  }

  for (const trigger of triggers) {
    trigger.addEventListener("click", (event) => {
      event.stopPropagation();
      if (popover(trigger).hidden) openMenu(trigger);
      else closeMenus();
    });
    trigger.addEventListener("mouseenter", () => {
      if (triggers.some((item) => item.getAttribute("aria-expanded") === "true")) openMenu(trigger);
    });
  }

  const actions = {
    "new": () => newCircuit(),
    "open": () => openCircuitFilePicker(),
    "save": () => saveLocalFile(),
    "save-as": () => saveLocalFileAs(),
    "archive": () => {
      renderDraftArchive();
      document.getElementById("draft-archive").showModal();
    },
    "circuit-library": () => {
      const panels = document.getElementById("expert-panels");
      if (panels.hidden) {
        panels.hidden = false;
        document.querySelector('[data-menu-action="toggle-expert-panels"]')
          .setAttribute("aria-checked", "true");
      }
      document.getElementById("btn-save-file").closest(".panel").scrollIntoView({ block: "start" });
    },
    "focus-import": () => focusField("dump-input"),
    "export": () => document.getElementById("btn-export").click(),
    "share-link": () => document.getElementById("btn-copy-link").click(),
    "open-link": () => focusField("link-input"),
    "export-png": () => document.getElementById("btn-export-png").click(),
    "print": () => document.getElementById("btn-print").click(),
    "undo": () => editor.undo(),
    "redo": () => editor.redo(),
    "delete": () => editor.deleteSelected(),
    "duplicate": () => editor.duplicateSelection(),
    "cut": () => editor.cutSelection(),
    "copy": () => editor.copySelection(),
    "paste": () => editor.pasteClipboard(),
    "find": () => editor.findPrompt(),
    "rotate": () => editor.rotateSelection(90),
    "mirror-h": () => editor.mirrorSelection("horizontal"),
    "mirror-v": () => editor.mirrorSelection("vertical"),
    "swap-terminals": () => editor.swapTerminals(),
    "select-all": () => editor.selectAll(),
    "fit": () => document.getElementById("btn-fit").click(),
    "focus-schematic": () => focusField("schematic"),
    "focus-scope": () => focusField("scope"),
    "toggle-expert-panels": () => {
      const panels = document.getElementById("expert-panels");
      panels.hidden = !panels.hidden;
      document.querySelector('[data-menu-action="toggle-expert-panels"]')
        .setAttribute("aria-checked", String(!panels.hidden));
    },
    "toggle-export": () => {
      els.exportOutput.hidden = !els.exportOutput.hidden;
    },
    "focus-build": () => focusField("build-kind"),
    "focus-param": () => focusField("param-id"),
    "focus-preset": () => focusField("transistor-preset"),
    "demo": () => buildDividerDemo(),
    "demo-momentary-switch": () => buildMomentarySwitchDemo(),
    "demo-rl": () => buildRlDemo(),
    "demo-induction": () => buildInductionTimingDemo(),
    "demo-rlc": () => buildRlcDemo(),
    "demo-bjt": () => buildBjtDemo(),
    "demo-bjt-common-emitter": () => buildBjtCommonEmitterDemo(),
    "demo-bjt-emitter-follower": () => buildBjtEmitterFollowerDemo(),
    "refresh-files": () => document.getElementById("btn-refresh-files").click(),
    "run": () => document.getElementById("btn-run").click(),
    "pause": () => document.getElementById("btn-pause").click(),
    "step": () => document.getElementById("btn-step").click(),
    "reset": () => document.getElementById("btn-reset").click(),
    "snapshot": () => document.getElementById("btn-snapshot").click(),
    "shortcuts": () => editor.status("Shortcuts: Ctrl+N/O/S, Ctrl+Z/Y, Delete, Esc, Space = Select"),
    "admin": () => { window.location.href = "/admin"; },
    "about": () => editor.status("Electrow — local circuit simulator backed by the Rust engine"),
  };

  for (const container of menuContainers) {
    container.addEventListener("click", (event) => {
      const item = event.target.closest("[data-menu-action]");
      if (!item) return;
      closeMenus();
      const action = item.dataset.menuAction;
      if (action.startsWith("place:")) editor.place(action.slice("place:".length));
      else if (action.startsWith("tool:")) editor.setTool(action.slice("tool:".length));
      else if (action.startsWith("drag:")) editor.setDragMode(action.slice("drag:".length));
      else actions[action]?.();
    });
  }

  document.addEventListener("click", (event) => {
    if (!menuContainers.some((container) => container.contains(event.target))) closeMenus();
  });
  window.addEventListener("keydown", (event) => {
    if (event.key === "Escape") closeMenus();
  });
}

async function buildCircuitDemo(status, build) {
  await editor.newCircuit();
  currentFile = null;
  currentLocalFileName = null;
  currentLocalFileHandle = null;
  setFileLocation("Demo circuit");
  clearDraft();
  build();
  const syncResult = await editor.sync();
  if (!syncResult?.ok) {
    await showResult(syncResult);
    return;
  }
  const stepResult = await transport.send("step", { dt_s: 0.000005, steps: 1 });
  if (!stepResult.ok) {
    await showResult(stepResult);
    return;
  }
  editor.status(status);
}

async function buildDividerDemo() {
  await buildCircuitDemo("Divider ready — vout should read 5 V", () => {
    documentModel.add("ground", 220, 300, 220, 300);
    const source = documentModel.add("voltage_source", 220, 100, 220, 300);
    const upper = documentModel.add("resistor", 220, 100, 420, 100);
    const lower = documentModel.add("resistor", 420, 100, 420, 300);
    documentModel.add("wire", 420, 300, 220, 300);
    documentModel.setParam(source, "voltage_v", 10);
    documentModel.setParam(upper, "resistance_ohm", 1000);
    documentModel.setParam(lower, "resistance_ohm", 1000);
  });
}

async function buildMomentarySwitchDemo() {
  await buildCircuitDemo("Momentary switch ready — click Run, then hold the button to light the LED", () => {
    documentModel.add("ground", 220, 300, 220, 300);
    const source = documentModel.add("voltage_source", 220, 100, 220, 300);
    const button = documentModel.add("switch", 220, 100, 420, 100);
    const resistor = documentModel.add("resistor", 420, 100, 620, 100);
    documentModel.add("led", 620, 100, 620, 300);
    documentModel.add("wire", 620, 300, 220, 300);
    documentModel.setParam(source, "voltage_v", 5);
    documentModel.setParams(button, { momentary: 1, closed: 0 });
    documentModel.setParam(resistor, "resistance_ohm", 330);
  });
}

async function buildRlDemo() {
  await buildCircuitDemo("RL step circuit ready — try the Step response preset", () => {
    documentModel.add("ground", 220, 300, 220, 300);
    const source = documentModel.add("voltage_source", 220, 100, 220, 300);
    const resistor = documentModel.add("resistor", 220, 100, 420, 100);
    const inductor = documentModel.add("inductor", 420, 100, 620, 100);
    documentModel.add("wire", 620, 100, 620, 300);
    documentModel.add("wire", 620, 300, 220, 300);
    documentModel.setParam(source, "voltage_v", 5);
    documentModel.setParam(resistor, "resistance_ohm", 10);
    documentModel.setParam(inductor, "inductance_h", 0.1);
  });
}

async function buildInductionTimingDemo() {
  await buildCircuitDemo("Induction Timing Demo ready — τ = L/R = 0.5 s; steady-state current is 5 A", () => {
    documentModel.add("ground", 220, 300, 220, 300);
    const source = documentModel.add("voltage_source", 220, 100, 220, 300);
    const inductor = documentModel.add("inductor", 320, 100, 440, 100);
    const resistor = documentModel.add("resistor", 520, 100, 640, 100);
    documentModel.add("wire", 220, 100, 320, 100);
    documentModel.add("wire", 440, 100, 520, 100);
    documentModel.add("wire", 640, 100, 640, 300);
    documentModel.add("wire", 640, 300, 220, 300);
    documentModel.setParam(source, "voltage_v", 5);
    documentModel.setParam(inductor, "inductance_h", 0.5);
    documentModel.setParam(resistor, "resistance_ohm", 1);
  });
}

async function buildRlcDemo() {
  await buildCircuitDemo("RLC step circuit ready — expect damped ringing", () => {
    documentModel.add("ground", 220, 300, 220, 300);
    const source = documentModel.add("voltage_source", 220, 100, 220, 300);
    const resistor = documentModel.add("resistor", 220, 100, 360, 100);
    const inductor = documentModel.add("inductor", 360, 100, 500, 100);
    const capacitor = documentModel.add("capacitor", 500, 100, 500, 300);
    documentModel.add("wire", 500, 300, 220, 300);
    documentModel.setParam(source, "voltage_v", 5);
    documentModel.setParam(resistor, "resistance_ohm", 10);
    documentModel.setParam(inductor, "inductance_h", 0.1);
    documentModel.setParam(capacitor, "capacitance_f", 0.0001);
  });
}

async function buildBjtDemo() {
  await buildCircuitDemo("BJT switch ready — collector should pull low", () => {
    documentModel.add("ground", 220, 300, 220, 300);
    const supply = documentModel.add("voltage_source", 220, 100, 220, 300);
    const baseSupply = documentModel.add("voltage_source", 220, 180, 220, 300);
    const collectorResistor = documentModel.add("resistor", 220, 100, 420, 100);
    const baseResistor = documentModel.add("resistor", 220, 180, 320, 180);
    const transistor = documentModel.add("bjt", 320, 180, 420, 100);
    documentModel.add("wire", 420, 140, 420, 300);
    documentModel.add("wire", 420, 300, 220, 300);
    documentModel.setParam(supply, "voltage_v", 5);
    documentModel.setParam(baseSupply, "voltage_v", 5);
    documentModel.setParam(collectorResistor, "resistance_ohm", 1000);
    documentModel.setParam(baseResistor, "resistance_ohm", 10000);
    documentModel.setParams(transistor, { beta: 200, is_a: 14.34e-15, pnp: 0 });
  });
}

async function buildBjtCommonEmitterDemo() {
  await buildCircuitDemo("Common-emitter bias ready — base near 1.5 V, collector near mid-supply", () => {
    documentModel.add("ground", 220, 300, 220, 300);
    const supply = documentModel.add("voltage_source", 220, 100, 220, 300);
    const collectorResistor = documentModel.add("resistor", 220, 100, 520, 100);
    documentModel.add("wire", 220, 100, 220, 180);
    const baseUpper = documentModel.add("resistor", 220, 180, 420, 180);
    const baseLower = documentModel.add("resistor", 420, 180, 420, 300);
    const transistor = documentModel.add("bjt", 420, 180, 520, 100);
    const emitterResistor = documentModel.add("resistor", 520, 140, 520, 300);
    documentModel.add("wire", 420, 300, 220, 300);
    documentModel.add("wire", 520, 300, 220, 300);
    documentModel.setParam(supply, "voltage_v", 9);
    documentModel.setParam(collectorResistor, "resistance_ohm", 4700);
    documentModel.setParam(baseUpper, "resistance_ohm", 82000);
    documentModel.setParam(baseLower, "resistance_ohm", 18000);
    documentModel.setParam(emitterResistor, "resistance_ohm", 1000);
    documentModel.setParams(transistor, { beta: 100, is_a: 1e-12, pnp: 0 });
  });
}

async function buildBjtEmitterFollowerDemo() {
  await buildCircuitDemo("Emitter follower ready — emitter should sit about 0.7 V below the 3 V base drive", () => {
    documentModel.add("ground", 220, 300, 220, 300);
    const collectorSupply = documentModel.add("voltage_source", 220, 100, 220, 300);
    const baseSupply = documentModel.add("voltage_source", 220, 180, 220, 300);
    const baseResistor = documentModel.add("resistor", 220, 180, 420, 180);
    const transistor = documentModel.add("bjt", 420, 180, 520, 100);
    const emitterResistor = documentModel.add("resistor", 520, 140, 520, 300);
    documentModel.add("wire", 220, 100, 520, 100);
    documentModel.add("wire", 520, 300, 220, 300);
    documentModel.setParam(collectorSupply, "voltage_v", 9);
    documentModel.setParam(baseSupply, "voltage_v", 3);
    documentModel.setParam(baseResistor, "resistance_ohm", 10000);
    documentModel.setParam(emitterResistor, "resistance_ohm", 1000);
    documentModel.setParams(transistor, { beta: 100, is_a: 1e-12, pnp: 0 });
  });
}

function buildTerminalInputs(kind) {
  const container = document.getElementById("build-nodes");
  container.replaceChildren();
  const registry = editor.registryFor(kind);
  const terminals = registry?.terminals || { bjt: ["base","collector","emitter"], mosfet: ["gate","source","drain"], mosfet_body: ["gate","source","drain","body"], vactrol: ["led_anode","led_cathode","cell_a","cell_b"], scr: ["anode","cathode","gate"] }[kind] || ["a","b"];
  for (let index = 0; index < terminals.length; index += 1) {
    const wrap = document.createElement("label");
    wrap.className = "build-node-field";
    wrap.textContent = `${terminals[index]} `;
    const input = document.createElement("input");
    input.type = "text";
    input.value = `n${index + 1}`;
    input.className = "build-node-input";
    input.dataset.terminal = String(index);
    wrap.append(input);
    container.append(wrap);
  }
}

document.getElementById("build-kind")?.addEventListener("change", (event) => buildTerminalInputs(event.target.value));
buildTerminalInputs(document.getElementById("build-kind")?.value || "resistor");

bind("btn-add-element", async () => {
  const kind = document.getElementById("build-kind").value;
  buildTerminalInputs(kind);
  const manualId = document.getElementById("build-id").value.trim() || null;
  if (manualId && documentModel.find(manualId)) {
    editor.status(`Element id "${manualId}" already exists`);
    return;
  }
  const id = documentModel.add(
    kind,
    snap(view.camera.x),
    snap(view.camera.y),
    snap(view.camera.x + 100),
    snap(view.camera.y),
    manualId
  );
  if (!id) {
    editor.status("Element add failed");
    return;
  }
  const element = documentModel.find(id);
  const inputs = [...document.querySelectorAll("#build-nodes .build-node-input")];
  const nodeIds = inputs.map((input, index) => input.value.trim() || `n${index + 1}`);
  const seen = new Set();
  const invalid = [];
  for (const node of nodeIds) {
    if (seen.has(node)) invalid.push(node);
    seen.add(node);
  }
  if (invalid.length) {
    editor.status(`Duplicate node ids: ${invalid.join(", ")}`);
    documentModel.remove(id);
    await editor.sync();
    return;
  }
  element.nodes = nodeIds;
  const result = await editor.sync();
  if (result && !result.ok) {
    editor.status(`Add rejected: ${result.error?.message}`);
    documentModel.remove(id);
    await editor.sync();
    return;
  }
  editor.status(`Added ${kind} ${id}`);
  document.getElementById("param-id").value = id;
  document.getElementById("param-id").focus();
});

bind("btn-set-param", async () => {
  const id = document.getElementById("param-id").value.trim();
  const key = document.getElementById("param-key").value;
  const raw = document.getElementById("param-value").value.trim();
  const element = documentModel.find(id);
  const registry = element ? editor.registryFor(element.kind) : null;
  const param = registry?.params.find((p) => p.key === key);
  const before = element?.params[key];
  const parsed = parseEngineering(raw, param && param.unit !== "1" ? param.unit : null);
  if (!parsed.ok) {
    editor.status(`Invalid value: ${parsed.error}`);
    return;
  }
  const value = parsed.value;
  if (!element) {
    await showResult(transport.send("parameter_edit", {
      base_revision: transport.revision,
      element_id: id,
      params: { [key]: value },
    }));
    return;
  }
  if (param?.binary && value !== 0 && value !== 1) {
    editor.status("Value must be 0 or 1");
    return;
  }
  if (param?.positive && value <= 0) {
    editor.status("Value must be positive");
    return;
  }
  if (before === value) {
    editor.status("No change");
    return;
  }
  const token = documentModel.setParams(id, { [key]: value });
  const result = await editor.sync();
  if (result && !result.ok) {
    const code = result.error?.code;
    if (code !== "stale_revision" && code !== "session_lost") {
      documentModel.revertCommit(token);
      editor.status(`Rejected: ${result.error?.message}`);
    } else {
      editor.status("Stale session refreshed");
    }
    return;
  }
  editor.status(`Parameter ${key} set to ${formatEngineering(value)}`);
});

function revealScope() {
  scope.canvas.scrollIntoView({ block: "nearest", inline: "nearest" });
}

bind("btn-subscribe", async () => {
  const elementId = document.getElementById("signal-id").value.trim();
  const quantity = document.getElementById("signal-quantity").value;
  const unit = quantity === "current" ? "A" : quantity === "power" ? "W" : "V";
  const scopeWasHidden = els.scopePanel.hidden;
  const result = await showResult(transport.send("subscribe", {
    stream_id: "scope-1",
    signals: [{ id: "signal", element_id: elementId, quantity, unit }],
  }));
  if (!result) return;
  manualSignal = { elementId, quantity, unit };
  scope.addChannel({ id: "signal", unit, label: `${quantity} ${elementId}`, source: "manual" });
  renderScopeChannels();
  if (scopeWasHidden && !els.scopePanel.hidden) revealScope();
  scope.draw();
});
bind("btn-unsubscribe", async () => {
  const result = await showResult(transport.send("unsubscribe", { stream_id: "scope-1" }));
  if (!result) return;
  manualSignal = null;
  scope.removeChannel("signal");
  renderScopeChannels();
  scope.draw();
});
async function addScopeChannel(id) {
  if (!id) {
    void showResult({ ok: false, error: { code: "bad_request", message: "Select an element first" } });
    return;
  }
  const quantity = document.getElementById("signal-quantity").value;
  const current = quantity === "current";
  const power = quantity === "power";
  const prefix = current ? "i" : power ? "p" : "v";
  const channelId = `${prefix}:${id}`;
  const scopeWasHidden = els.scopePanel.hidden;
  const added = scope.addChannel({
    id: channelId,
    unit: current ? "A" : power ? "W" : "V",
    label: `${quantity} ${id}`,
    source: "schematic",
  });
  const result = await editor.subscribeSignals();
  if (!result?.ok) {
    if (added) scope.removeChannel(channelId);
    renderScopeChannels();
    scope.draw();
    return;
  }
  renderScopeChannels();
  if (scopeWasHidden && !els.scopePanel.hidden) revealScope();
  scope.draw();
  editor.status(`Scope channel added: ${prefix}:${id}`);
}

async function addProbeChannel(target) {
  if (!target?.nodeId) {
    editor.status("Probe: click a component terminal or wire to select a node");
    return;
  }
  const channelId = `node:${target.nodeId}`;
  const scopeWasHidden = els.scopePanel.hidden;
  const added = scope.addChannel({
    id: channelId,
    unit: "V",
    label: `node ${target.nodeId}`,
    source: "probe",
    nodeId: target.nodeId,
  });
  const result = await editor.subscribeSignals();
  if (!result?.ok) {
    if (added) scope.removeChannel(channelId);
    renderScopeChannels();
    return;
  }
  if (!scope.signals.has(channelId)) {
    editor.status("Scope signal limit reached; remove a channel before adding another probe");
    renderScopeChannels();
    return;
  }
  renderScopeChannels();
  if (scopeWasHidden && !els.scopePanel.hidden) revealScope();
  scope.draw();
  editor.status(`Voltage probe added at ${target.nodeId}`);
}

bind("btn-scope-selected", () => addScopeChannel(editor.selected));

document.getElementById("scope-window")?.addEventListener("input", (event) => {
  scope.setWindowSeconds(Number(event.target.value) / 1000);
});
document.getElementById("scope-measure-channel")?.addEventListener("change", (event) => {
  scope.setMeasureChannel(event.target.value);
});
bind("btn-scope-cursors", (event) => {
  const enabled = !scope.measureCursorsEnabled;
  scope.setMeasureCursorsEnabled(enabled);
  event.currentTarget.textContent = `A/B cursors: ${enabled ? "On" : "Off"}`;
  event.currentTarget.setAttribute("aria-pressed", String(enabled));
});
bind("btn-scope-reset-zoom", () => {
  scope.resetView();
  editor.status("Scope zoom reset");
});
scopeMode.addEventListener("change", () => {
  if (scopeMode.value === "continuous") {
    scope.setContinuous();
    const freezeButton = document.getElementById("btn-scope-freeze");
    freezeButton.textContent = "Freeze";
    freezeButton.classList.remove("running");
  } else {
    updateScopeCaptureStatus();
  }
});
bind("btn-scope-capture", () => {
  const duration = Number(scopeDuration.value);
  if (!scopeDuration.checkValidity() || !Number.isFinite(duration) || duration <= 0) {
    void showResult({
      ok: false,
      error: { code: "bad_request", message: "Capture duration must be between 0.001 and 10 seconds" },
    });
    return;
  }
  scope.startCapture(duration);
  editor.status(`Timed scope capture armed for ${duration} s`);
});
bind("btn-scope-freeze", () => {
  const frozen = !scope.frozen;
  scope.setFrozen(frozen);
  const button = document.getElementById("btn-scope-freeze");
  button.textContent = frozen ? "Resume" : "Freeze";
  button.classList.toggle("running", frozen);
  editor.status(frozen ? "Scope frozen" : "Scope running");
});
bind("btn-scope-csv", () => {
  const csv = scope.toCSV();
  els.scopeCsv.hidden = false;
  els.scopeCsv.textContent = csv;
  const url = URL.createObjectURL(new Blob([csv], { type: "text/csv" }));
  const link = document.createElement("a");
  link.href = url;
  link.download = "electrow-scope.csv";
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 0);
  editor.status(`Scope CSV exported (${csv.split("\n").length - 1} samples)`);
});

bind("btn-run", async () => {
  if (!documentModel.elements.length) {
    showToast("No circuit exist");
    return;
  }
  if (document.getElementById("btn-run").disabled) {
    await showResult({ ok: false, error: { code: "open_loop", message: "Circuit is not connected — nothing to run" } });
    return;
  }
  const result = await transport.send("run");
  if (result.ok) transport.setPolling(true);
  else await showResult(result);
});
bind("btn-pause", async () => {
  transport.setPolling(false);
  await showResult(transport.send("pause"));
});
bind("btn-step", async () =>
  await showResult(transport.send("step", {
    dt_s: Number(document.getElementById("step-dt").value),
    steps: Number(document.getElementById("step-count").value),
  }))
);
function applySimulationSettings() {
  const minDt = Number(document.getElementById("set-min-dt").value);
  const maxDt = Number(document.getElementById("set-max-dt").value);
  const adaptive = document.getElementById("set-adaptive").checked;
  return transport.send("set_settings", { min_dt_s: minDt, max_dt_s: maxDt, adaptive });
}

document.getElementById("automatic-refs").addEventListener("change", async (event) => {
  await showResult(transport.send("set_settings", { automatic_refs: event.target.checked }));
});

bind("btn-apply-settings", async () => await showResult(applySimulationSettings()));

bind("btn-apply-view-preset", async () => {
  const preset = document.getElementById("simulation-view-preset").value;
  const configuration = preset === "step-response"
    ? { maxDt: 1e-6, windowMs: 100, mode: "timed", duration: 0.1 }
    : { maxDt: 2.5e-4, windowMs: 1000, mode: "continuous", duration: null };
  const minDtInput = document.getElementById("set-min-dt");
  const scopeWindowInput = document.getElementById("scope-window");
  const requestedMinDt = Number(minDtInput.value);
  const minDt = Number.isFinite(requestedMinDt) && requestedMinDt >= 1e-12
    ? Math.min(requestedMinDt, configuration.maxDt)
    : Math.min(5e-11, configuration.maxDt);
  const applied = await showResult(transport.send("set_settings", {
    min_dt_s: minDt,
    max_dt_s: configuration.maxDt,
    adaptive: true,
  }));
  if (!applied) return;

  minDtInput.value = String(minDt);
  document.getElementById("set-max-dt").value = String(configuration.maxDt);
  document.getElementById("set-adaptive").checked = true;
  scopeWindowInput.value = String(configuration.windowMs);
  scope.setWindowSeconds(configuration.windowMs / 1000);
  if (configuration.duration !== null) scopeDuration.value = String(configuration.duration);
  scopeMode.value = configuration.mode;
  scopeMode.dispatchEvent(new Event("change", { bubbles: true }));
  editor.status(preset === "step-response"
    ? "Step response preset applied. Reset, start capture, then run."
    : "Long-period preset applied.");
});

bind("btn-dc", async () => await showResult(transport.send("dc")));

const speedSlider = document.getElementById("speed-slider");
const speedDisplay = document.getElementById("speed-display");
if (speedSlider) {
  speedSlider.addEventListener("input", async () => {
    const speed = Number(speedSlider.value);
    speedDisplay.textContent = `${speed.toFixed(1)}×`;
    await transport.send("set_speed", { speed }, { silent: true });
  });
}

bind("btn-reset", async () => {
  transport.setPolling(false);
  scope.clear();
  renderScopeChannels();
  await showResult(transport.send("reset"));
  for (const element of editor.document.elements) {
    if (element.kind === "switch" && element.params?.momentary === 1) {
      editor.document.setParam(element.id, "closed", 0);
    }
  }
  editor.view.draw();
});
bind("btn-snapshot", async () => await showResult(transport.send("snapshot")));

let pendingImport = null;
let selectedLocalFile = null;

function detectImportFormat(dump) {
  const trimmed = dump.trimStart();
  if (trimmed.startsWith("<")) return "xml";
  if (trimmed.startsWith("{")) return "electrow-json";
  return "text";
}

function renderImportReport(result) {
  const list = document.getElementById("import-report-list");
  list.replaceChildren();
  const elements = result.element_count ?? 0;
  const withGeometry = result.element_count_with_geometry ?? 0;
  const unsupported = result.unsupported || [];
  const warnings = result.warnings || [];
  const summary = document.createElement("li");
  summary.textContent = `Importing ${elements} element${elements === 1 ? "" : "s"} (${withGeometry} with geometry).`;
  list.append(summary);
  for (const record of unsupported) {
    const item = document.createElement("li");
    item.className = "warn";
    item.textContent = `Unsupported line ${record.line}: ${record.type_token || "unknown"} — ${record.reason || "no reason given"}`;
    list.append(item);
  }
  for (const warning of warnings) {
    const item = document.createElement("li");
    item.className = "warn";
    item.textContent = `Warning: ${warning}`;
    list.append(item);
  }
}

async function applyImport(dump, format, localFile = null) {
  transport.setPolling(false);
  const result = await showResult(transport.send("load_circuit", { dump, format, base_revision: transport.revision }));
  if (result) {
    await editor.pullFromBackend();
    currentFile = null;
    currentLocalFileName = localFile?.name || null;
    currentLocalFileHandle = format === "electrow-json" ? localFile?.handle || null : null;
    setFileLocation(localFile ? `Local file · ${localFile.name}` : "Imported circuit");
    setDirty(false);
    clearDraft();
  }
  document.getElementById("import-report").hidden = true;
  pendingImport = null;
}

function parseShareLink(raw) {
  const text = String(raw || "").trim();
  if (!text) return null;
  let kind = null;
  let payload = null;
  try {
    const url = new URL(text, window.location.href);
    const ctz = url.searchParams.get("ctz");
    const electrow = url.searchParams.get("e");
    if (ctz !== null) {
      kind = "ctz";
      payload = ctz;
    } else if (electrow !== null) {
      kind = "electrow";
      payload = electrow;
    } else if (url.hash.startsWith("#ctz=")) {
      kind = "ctz";
      payload = decodeURIComponent(url.hash.slice(5));
    } else if (url.hash.startsWith("#e=")) {
      kind = "electrow";
      payload = decodeURIComponent(url.hash.slice(3));
    }
  } catch {
    // A bare payload is accepted only for Electrow links; CircuitJS links
    // must carry the ?ctz= marker so their alphabet is unambiguous.
  }
  if (!kind && /^[A-Za-z0-9\-_=]+$/.test(text)) {
    kind = "electrow";
    payload = text.replace(/=+$/, "");
  }
  if (!kind || !payload) return null;
  if (kind === "electrow") payload = payload.replace(/\s+/g, "");
  return { kind, payload };
}

async function openSharedLink(raw) {
  const link = parseShareLink(raw);
  if (!link) {
    await showResult({ ok: false, error: { code: "bad_link", message: "Paste an Electrow link or a CircuitJS ?ctz= link" } });
    return false;
  }
  const decoded = await showResult(transport.send("decode_link", { kind: link.kind, payload: link.payload }));
  if (!decoded) return false;
  document.getElementById("link-input").value = raw;
  document.getElementById("dump-input").value = decoded.text;
  document.getElementById("dump-format").value = "text";
  await runImportPreview(decoded.warnings || []);
  return true;
}

const PRINT_PATH = "/printview";
const isPrintRoute = () => window.location.pathname === PRINT_PATH;

async function openPrintView() {
  let url;
  if (currentFile && !isDirty()) {
    url = `${PRINT_PATH}?id=${encodeURIComponent(currentFile)}`;
  } else {
    const encoded = await showResult(transport.send("encode_link", { kind: "electrow" }));
    if (!encoded) return;
    url = `${PRINT_PATH}?e=${encodeURIComponent(encoded.payload)}`;
  }
  history.pushState({}, "", url);
  view.setPrintView(true);
}

function closePrintView() {
  history.replaceState({}, "", "/");
  view.setPrintView(false);
}

async function resetForPrintView() {
  await editor.newCircuit();
  currentFile = null;
  currentLocalFileName = null;
  currentLocalFileHandle = null;
  setFileLocation("Print view");
  setDirty(false);
}

async function loadPrintCircuit(name) {
  transport.setPolling(false);
  const result = await transport.fileCommand("/api/circuit/load", name);
  if (!result.ok) {
    showToast(`Print view: cannot load “${name}”`);
    return false;
  }
  currentFile = name;
  currentLocalFileName = null;
  currentLocalFileHandle = null;
  setFileLocation(`Library · ${name}`);
  await editor.pullFromBackend();
  setDirty(false);
  return true;
}

window.addEventListener("popstate", () => view.setPrintView(isPrintRoute()));

bind("btn-open-link", async () => {
  await openSharedLink(document.getElementById("link-input").value);
});

bind("btn-copy-link", async () => {
  const encoded = await showResult(transport.send("encode_link", { kind: "electrow" }));
  if (!encoded) return;
  const url = `${window.location.origin}${window.location.pathname}?e=${encoded.payload}`;
  const field = document.getElementById("link-input");
  field.value = url;
  let copied = false;
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(url);
      copied = true;
    }
  } catch {
    copied = false;
  }
  if (!copied) field.select();
  const notes = [
    ...(encoded.skipped || []).map((entry) => `Skipped ${entry.element_id}: ${entry.reason}`),
    ...(encoded.warnings || []),
  ];
  await showResult({ ok: true, result: {
    type: "shareable_link",
    copied,
    url,
    element_count: encoded.element_count,
    text_length: encoded.text_length,
    notes,
  } });
});

bind("btn-load-dump", async () => {
  await runImportPreview();
});

bind("btn-import-confirm", async () => {
  if (!pendingImport) return;
  const { dump, format, localFile } = pendingImport;
  const ok = await confirmUnsaved(async () => {
    await applyImport(dump, format, localFile);
    return true;
  }, "Discard unsaved changes? Importing replaces the current circuit.");
  if (!ok && pendingImport) document.getElementById("import-report").hidden = false;
});

bind("btn-import-cancel", async () => {
  pendingImport = null;
  selectedLocalFile = null;
  document.getElementById("import-report").hidden = true;
  await showResult({ ok: false, error: { code: "cancelled", message: "Import cancelled — current circuit kept" } });
});
const DRAFT_KEY = "electrow:draft:v1";
const ARCHIVE_KEY = "electrow:draft-archive:v1";
let pendingArchivedDraft = null;
let currentFile = null;
let currentLocalFileName = null;
let currentLocalFileHandle = null;
let draftTimer = null;
let lastExport = null;
let pendingDiscard = null;

function isDirty() {
  return !document.getElementById("dirty").hidden;
}

function fileExt(format) {
  if (format === "falstad-text") return ".txt";
  if (format === "circuitjs-xml") return ".xml";
  return ".json";
}

async function generateExport() {
  const format = document.getElementById("export-format").value || "electrow-json";
  if (format === "falstad-text" || format === "circuitjs-xml") {
    const response = await transport.send(format === "falstad-text" ? "export_text" : "export_xml", {});
    if (!response.ok) {
      await showResult(response);
      return null;
    }
    return { format, text: response.result.text, skipped: response.result.skipped || [], warnings: response.result.warnings || [] };
  }
  const response = await transport.send("export_circuit", {});
  if (!response.ok) {
    await showResult(response);
    return null;
  }
  return { format, text: JSON.stringify(response.result, null, 2), skipped: [], warnings: [] };
}

function renderExport(result) {
  els.exportOutput.hidden = false;
  els.exportOutput.textContent = result.text;
  const list = document.getElementById("export-warnings-list");
  list.replaceChildren();
  for (const entry of result.skipped || []) {
    const li = document.createElement("li");
    li.className = "warn";
    li.textContent = `Skipped ${entry.element_id}: ${entry.reason}`;
    list.append(li);
  }
  for (const note of result.warnings || []) {
    const li = document.createElement("li");
    li.className = "warn";
    li.textContent = note;
    list.append(li);
  }
  document.getElementById("export-warnings").hidden = list.childElementCount === 0;
}

function readDraftStorage(key) {
  try {
    const raw = localStorage.getItem(key);
    return raw ? JSON.parse(raw) : null;
  } catch {
    return null;
  }
}

function archivedDrafts() {
  const drafts = readDraftStorage(ARCHIVE_KEY);
  return Array.isArray(drafts) ? drafts : [];
}

function archiveStartupDraft() {
  const draft = readDraftStorage(DRAFT_KEY);
  if (!draft?.document?.elements?.length) return;
  const drafts = archivedDrafts();
  try {
    localStorage.setItem(ARCHIVE_KEY, JSON.stringify([draft, ...drafts]));
    clearDraft();
  } catch {
    pendingArchivedDraft = draft;
  }
}

function clearDraft() {
  clearTimeout(draftTimer);
  try { localStorage.removeItem(DRAFT_KEY); } catch {}
  document.getElementById("draft-badge").hidden = true;
}

async function saveDraftNow() {
  if (!isDirty()) return;
  const response = await transport.send("export_circuit", {}, { silent: true });
  if (!response.ok) return;
  try {
    localStorage.setItem(DRAFT_KEY, JSON.stringify({ savedAt: new Date().toISOString(), document: response.result }));
    document.getElementById("draft-badge").hidden = false;
  } catch {}
}

function scheduleDraftSave() {
  clearTimeout(draftTimer);
  draftTimer = setTimeout(() => void saveDraftNow(), 500);
}

function showDiscardWarning(text) {
  return new Promise((resolve) => {
    pendingDiscard = resolve;
    const banner = document.getElementById("discard-warning");
    document.getElementById("discard-warning-text").textContent = text;
    banner.hidden = false;
  });
}

function dismissDiscardWarning(proceed) {
  const banner = document.getElementById("discard-warning");
  banner.hidden = true;
  const resolve = pendingDiscard;
  pendingDiscard = null;
  if (resolve) resolve(proceed);
}

async function confirmUnsaved(action, reasonText) {
  if (!isDirty()) return action();
  const proceed = await showDiscardWarning(reasonText);
  if (!proceed) return false;
  return action();
}

bind("btn-discard-confirm", () => dismissDiscardWarning(true));
bind("btn-discard-cancel", () => dismissDiscardWarning(false));

function renderDraftArchive() {
  const archived = archivedDrafts();
  const drafts = pendingArchivedDraft ? [pendingArchivedDraft, ...archived] : archived;
  const list = document.getElementById("archive-drafts");
  const status = document.getElementById("archive-status");
  status.hidden = true;
  list.replaceChildren();
  document.getElementById("archive-empty").hidden = drafts.length > 0;
  for (const [index, draft] of drafts.entries()) {
    const row = document.createElement("li");
    const label = document.createElement("span");
    const date = new Date(draft.savedAt);
    label.textContent = Number.isFinite(date.getTime()) ? date.toLocaleString() : "Undated draft";
    const actions = document.createElement("div");
    actions.className = "button-row";
    const restore = document.createElement("button");
    restore.type = "button";
    restore.textContent = "Restore draft";
    restore.addEventListener("click", () => void restoreArchivedDraft(draft));
    const discard = document.createElement("button");
    discard.type = "button";
    discard.textContent = "Discard";
    discard.addEventListener("click", () => {
      try {
        if (draft === pendingArchivedDraft) {
          if (JSON.stringify(readDraftStorage(DRAFT_KEY)) === JSON.stringify(draft)) clearDraft();
          pendingArchivedDraft = null;
        } else {
          const archiveIndex = index - (pendingArchivedDraft ? 1 : 0);
          localStorage.setItem(ARCHIVE_KEY, JSON.stringify(archived.toSpliced(archiveIndex, 1)));
        }
        renderDraftArchive();
      } catch {
        status.textContent = "Could not discard the archived draft.";
        status.hidden = false;
      }
    });
    actions.append(restore, discard);
    row.append(label, actions);
    list.append(row);
  }
}

async function restoreArchivedDraft(draft) {
  document.getElementById("draft-archive").close();
  await confirmUnsaved(async () => {
    transport.setPolling(false);
    const dump = JSON.stringify(draft.document);
    const result = await transport.send("load_circuit", { dump, format: "electrow-json", base_revision: transport.revision });
    if (!result.ok) {
      await showResult(result);
      return;
    }
    await editor.pullFromBackend();
    clearDraft();
    currentFile = null;
    currentLocalFileName = null;
    currentLocalFileHandle = null;
    setFileLocation("Restored draft");
    setDirty(true);
  }, "Discard unsaved changes? Restoring a draft replaces the current circuit.");
}

bind("btn-export", async () => {
  const result = await generateExport();
  if (!result) return;
  lastExport = result;
  renderExport(result);
});

bind("btn-export-download", async () => {
  const result = lastExport || await generateExport();
  if (!result) return;
  lastExport = result;
  const contentType = result.format === "falstad-text"
    ? "text/plain"
    : result.format === "circuitjs-xml" ? "application/xml" : "application/json";
  const blob = new Blob([result.text], { type: contentType });
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.download = `electrow${fileExt(result.format)}`;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 500);
});

bind("btn-export-png", async () => {
  const data = view.exportImage();
  if (!data) {
    await showResult({ ok: false, error: { code: "bad_request", message: "Schematic PNG export is unavailable" } });
    return;
  }
  const link = document.createElement("a");
  link.href = data;
  link.download = "electrow.png";
  link.click();
  await showResult({ ok: true, result: { type: "png", data_length: data.length } });
});

bind("btn-print", async () => {
  const data = view.exportImage();
  if (!data) {
    await showResult({ ok: false, error: { code: "bad_request", message: "Schematic PNG export is unavailable" } });
    return;
  }
  const sheet = document.getElementById("print-sheet");
  sheet.src = data;
  try { await sheet.decode(); } catch {}
  window.print();
  await showResult({ ok: true, result: { type: "print", data_length: data.length } });
});

function openCircuitFilePicker() {
  if (typeof window.showOpenFilePicker === "function") {
    void window.showOpenFilePicker({
      multiple: false,
      types: [{ description: "Circuit files", accept: { "application/json": [".json"], "text/plain": [".txt", ".dump"], "application/xml": [".xml"] } }],
    }).then(async ([handle]) => {
      const file = await handle.getFile();
      await previewLocalFile(file, handle);
    }).catch((error) => {
      if (error?.name !== "AbortError") {
        void showResult({ ok: false, error: { code: "file_error", message: error?.message || String(error) } });
      }
    });
    return;
  }
  document.getElementById("file-picker").click();
}

async function previewLocalFile(file, handle = null) {
  selectedLocalFile = { name: file.name, handle };
  document.getElementById("dump-input").value = await file.text();
  document.getElementById("dump-format").value = "auto";
  revealImportPanel();
  await runImportPreview();
}

function revealImportPanel() {
  const expertPanels = document.getElementById("expert-panels");
  if (expertPanels.hidden) {
    expertPanels.hidden = false;
    document.querySelector('[data-menu-action="toggle-expert-panels"]')
      .setAttribute("aria-checked", "true");
  }
}

bind("btn-open-file", openCircuitFilePicker);

document.getElementById("file-picker")?.addEventListener("change", async (event) => {
  const file = event.target.files?.[0];
  event.target.value = "";
  if (!file) return;
  await previewLocalFile(file);
});

(function bindDragDrop() {
  const panel = document.getElementById("import-panel");
  if (!panel) return;
  for (const eventName of ["dragover", "dragenter"]) {
    panel.addEventListener(eventName, (event) => {
      event.preventDefault();
      panel.classList.add("dragover");
    });
  }
  for (const eventName of ["dragleave", "drop"]) {
    panel.addEventListener(eventName, (event) => {
      event.preventDefault();
      panel.classList.remove("dragover");
    });
  }
  panel.addEventListener("drop", async (event) => {
    const file = event.dataTransfer?.files?.[0];
    if (!file) {
      // Paste-style drop: capture clipboard text as the dump input
      const clip = event.dataTransfer?.getData("text/plain") || "";
      if (clip) {
        document.getElementById("dump-input").value = clip;
        await runImportPreview();
      }
      return;
    }
    const text = await file.text();
    document.getElementById("dump-input").value = text;
    document.getElementById("dump-format").value = "auto";
    await runImportPreview();
  });
})();

async function runImportPreview(extraWarnings = []) {
  const localFile = selectedLocalFile;
  selectedLocalFile = null;
  const dump = document.getElementById("dump-input").value;
  const selected = document.getElementById("dump-format").value;
  const format = selected !== "auto" ? selected : detectImportFormat(dump);
  document.getElementById("import-report").hidden = true;
  pendingImport = null;
  if (!dump.trim()) {
    await showResult({ ok: false, error: { code: "bad_request", message: "Paste or drop a circuit dump first" } });
    return;
  }
  const preview = await transport.send("import_preview", { dump, format });
  if (!preview.ok) {
    await showResult(preview);
    return;
  }
  const unsupported = preview.result.unsupported || [];
  const warnings = [...(preview.result.warnings || []), ...extraWarnings];
  if (unsupported.length === 0 && warnings.length === 0) {
    const applied = await confirmUnsaved(async () => {
      await applyImport(dump, format, localFile);
      return true;
    }, "Discard unsaved changes? Importing replaces the current circuit.");
    if (!applied) selectedLocalFile = null;
    return;
  }
  pendingImport = { dump, format, localFile };
  renderImportReport({ ...preview.result, warnings });
  document.getElementById("import-report").hidden = false;
}

function setDirty(dirty = true) {
  const badge = document.getElementById("dirty");
  badge.hidden = !dirty;
  badge.className = dirty ? "badge badge-warn" : "badge badge-muted";
  if (dirty) scheduleDraftSave();
}

function setFileLocation(label) {
  document.getElementById("file-location").textContent = label;
}

async function localCircuitJson() {
  const response = await transport.send("export_circuit", {});
  if (!response.ok) {
    await showResult(response);
    return null;
  }
  return JSON.stringify(response.result, null, 2);
}

async function saveLocalFile() {
  if (!currentLocalFileHandle) return saveLocalFileAs();
  let writable;
  try {
    writable = await currentLocalFileHandle.createWritable();
    const text = await localCircuitJson();
    if (text === null) {
      await writable.abort?.();
      return false;
    }
    await writable.write(text);
    await writable.close();
    currentLocalFileName = currentLocalFileHandle.name;
    currentFile = null;
    setFileLocation(`Local file · ${currentLocalFileName}`);
    setDirty(false);
    clearDraft();
    await showResult({ ok: true, result: { type: "local_file", name: currentLocalFileName } });
    return true;
  } catch (error) {
    await showResult({ ok: false, error: { code: "file_error", message: error?.message || String(error) } });
    return false;
  }
}

async function saveLocalFileAs() {
  let handle = null;
  let writable = null;
  if (typeof window.showSaveFilePicker === "function") {
    try {
      handle = await window.showSaveFilePicker({
        suggestedName: currentLocalFileName?.replace(/\.[^.]*$/, ".json") || "electrow-circuit.json",
        types: [{ description: "Electrow circuit", accept: { "application/json": [".json"] } }],
      });
      writable = await handle.createWritable();
    } catch (error) {
      if (error?.name === "AbortError") return false;
      await showResult({ ok: false, error: { code: "file_error", message: error?.message || String(error) } });
      return false;
    }
  }
  const text = await localCircuitJson();
  if (text === null) {
    await writable?.abort?.();
    return false;
  }
  if (handle) {
    try {
      await writable.write(text);
      await writable.close();
      currentLocalFileHandle = handle;
      currentLocalFileName = handle.name;
      currentFile = null;
      setFileLocation(`Local file · ${currentLocalFileName}`);
      setDirty(false);
      clearDraft();
      await showResult({ ok: true, result: { type: "local_file", name: currentLocalFileName } });
      return true;
    } catch (error) {
      await writable.abort?.();
      await showResult({ ok: false, error: { code: "file_error", message: error?.message || String(error) } });
      return false;
    }
  }
  const basename = currentLocalFileName?.replace(/\.[^.]*$/, "") || "electrow-circuit";
  const filename = `${basename}.json`;
  const blob = new Blob([text], { type: "application/json" });
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.download = filename;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 500);
  currentLocalFileHandle = null;
  currentLocalFileName = filename;
  currentFile = null;
  setFileLocation(`Download · ${filename}`);
  setDirty(false);
  clearDraft();
  await showResult({ ok: true, result: { type: "local_file_download", name: filename } });
  return true;
}

async function saveFile() {
  const name = document.getElementById("file-name").value.trim();
  if (!name) {
    await showResult({ ok: false, error: { code: "bad_request", message: "Enter a name first" } });
    return false;
  }
  const result = await showResult(transport.fileCommand("/api/circuit/save", name));
  if (result) {
    currentFile = name;
    currentLocalFileName = null;
    currentLocalFileHandle = null;
    setFileLocation(`Library · ${name}`);
    setDirty(false);
    clearDraft();
  }
  return Boolean(result);
}

async function saveAs() {
  const name = document.getElementById("file-name").value.trim();
  if (!name) {
    await showResult({ ok: false, error: { code: "bad_request", message: "Enter a name first" } });
    return false;
  }
  if (name === currentFile) {
    await showResult({ ok: false, error: { code: "bad_request", message: "Save As needs a different name — use Save to overwrite the current file" } });
    return false;
  }
  const files = await transport.listFiles();
  if (files.includes(name)) {
    const proceed = await showDiscardWarning(`Overwrite existing file “${name}”?`);
    if (!proceed) return false;
  }
  const result = await showResult(transport.fileCommand("/api/circuit/save", name));
  if (result) {
    currentFile = name;
    currentLocalFileName = null;
    currentLocalFileHandle = null;
    setFileLocation(`Library · ${name}`);
    setDirty(false);
    clearDraft();
  }
  return Boolean(result);
}

async function loadFile() {
  const name = document.getElementById("file-name").value.trim();
  if (!name) {
    await showResult({ ok: false, error: { code: "bad_request", message: "Enter a name first" } });
    return false;
  }
  const ok = await confirmUnsaved(async () => {
    transport.setPolling(false);
    const result = await showResult(transport.fileCommand("/api/circuit/load", name));
    if (!result) return false;
    currentFile = name;
    currentLocalFileName = null;
    currentLocalFileHandle = null;
    setFileLocation(`Library · ${name}`);
    await editor.pullFromBackend();
    setDirty(false);
    return true;
  }, "Discard unsaved changes? Loading a file replaces the current circuit.");
  if (!ok) return false;
  return true;
}

async function newCircuit() {
  const ok = await confirmUnsaved(async () => {
    await editor.newCircuit();
    currentFile = null;
    currentLocalFileName = null;
    currentLocalFileHandle = null;
    setFileLocation("New circuit");
    setDirty(false);
    clearDraft();
    return true;
  }, "Discard unsaved changes? This resets the circuit.");
  return Boolean(ok);
}

bind("btn-save-file", () => saveFile());
bind("btn-save-as", () => saveAs());
bind("btn-load-file", () => loadFile());
bind("btn-apply-preset", async () => {
  const id = document.getElementById("param-id").value.trim();
  const name = document.getElementById("transistor-preset").value;
  if (!name) return showResult({ ok: false, error: { code: "bad_request", message: "Choose a preset" } });
  const ok = await editor.applyPreset(id, name);
  if (!ok) showResult({ ok: false, error: { code: "bad_request", message: "Select a bjt element" } });
});
bind("btn-refresh-files", async () => {
  const select = document.getElementById("file-list");
  select.replaceChildren(new Option("choose…", ""));
  for (const name of await transport.listFiles()) select.add(new Option(name, name));
});
document.getElementById("file-list").addEventListener("change", (event) => {
  if (event.target.value) document.getElementById("file-name").value = event.target.value;
});

// Clicking the connection badge re-checks backend health.
document.getElementById("status")?.addEventListener("click", () => refreshBackendStatus());
bind("btn-refresh-status", () => refreshBackendStatus());

renderScopeChannels();
document.getElementById("btn-refresh-files").click();
bindMenus();
if (isPrintRoute()) {
  await resetForPrintView();
  view.setPrintView(true);
  const id = new URLSearchParams(window.location.search).get("id");
  if (id) await loadPrintCircuit(id);
  else if (parseShareLink(window.location.href)) await openSharedLink(window.location.href);
  else showToast("Print view needs ?id=<circuit> or ?e=<link>");
} else {
  archiveStartupDraft();
  await editor.newCircuit();
  if (parseShareLink(window.location.href)) await openSharedLink(window.location.href);
}
refreshBackendStatus();
setInterval(refreshBackendStatus, 2000);
window.__electrow = { editor, documentModel, transport, view, scope };

bindThemeSelector();
