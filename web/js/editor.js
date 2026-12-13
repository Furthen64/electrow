import { GRID, snap, nodeId, formatEngineering, parseEngineering, customTransformerTerminalNames, placementFlags, terminalPoints } from "./circuit.js";

export const PALETTE = [
  { label: "NPN", group: "Common", kind: "bjt", defaults: { pnp: 0 } },
  { label: "PNP", group: "Semiconductors", kind: "bjt", defaults: { pnp: 1 } },
  { label: "N-channel JFET", group: "Semiconductors", kind: "jfet", defaults: { p_channel: 0 } },
  { label: "P-channel JFET", group: "Semiconductors", kind: "jfet", defaults: { p_channel: 1 } },
  { label: "SCR", group: "Semiconductors", kind: "scr", defaults: {} },
  { label: "DIAC", group: "Semiconductors", kind: "diac", defaults: {} },
  { label: "TRIAC", group: "Semiconductors", kind: "triac", defaults: {} },
  { label: "Varactor", group: "Semiconductors", kind: "varactor", defaults: {} },
  { label: "Unijunction transistor", group: "Semiconductors", kind: "unijunction", defaults: {} },
  { label: "Triode", group: "Semiconductors", kind: "triode", defaults: {} },
  { label: "NPN Darlington", group: "Semiconductors", kind: "darlington", defaults: { pnp: 0 } },
  { label: "PNP Darlington", group: "Semiconductors", kind: "darlington", defaults: { pnp: 1 } },
  { label: "NMOS", group: "Common", kind: "mosfet", defaults: { pnp: 0 } },
  { label: "PMOS", group: "Semiconductors", kind: "mosfet", defaults: { pnp: 1 } },
  {
    label: "NMOS small (50V/200mA)",
    group: "Semiconductors",
    kind: "mosfet",
    defaults: { pnp: 0, vt: 2, beta: 0.025, body_diode: 1, max_vds_v: 50, max_id_a: 0.2 },
  },
  {
    label: "NMOS power (50V/5A)",
    group: "Semiconductors",
    kind: "mosfet",
    defaults: { pnp: 0, vt: 2, beta: 2.5, body_diode: 1, max_vds_v: 50, max_id_a: 5 },
  },
  { label: "NMOS (bulk)", group: "Semiconductors", kind: "mosfet_body", defaults: { pnp: 0, body_diode: 1 } },
  { label: "PMOS (bulk)", group: "Semiconductors", kind: "mosfet_body", defaults: { pnp: 1, body_diode: 1 } },
  { label: "Vactrol", group: "Semiconductors", kind: "vactrol", defaults: {} },
  { label: "Phototransistor optocoupler", group: "Semiconductors", kind: "phototransistor_opto", defaults: {} },
  { label: "Coupled inductors", group: "Magnetics & lines", kind: "transformer", defaults: { turns_ratio: 1, coupling_coefficient: 0.9 } },
  { label: "Transformer", group: "Magnetics & lines", kind: "transformer", defaults: { turns_ratio: 2, coupling_coefficient: 0.999 } },
  { label: "Tapped transformer", group: "Magnetics & lines", kind: "tapped_transformer", defaults: {} },
  { label: "Custom transformer", group: "Magnetics & lines", kind: "custom_transformer", defaults: {} },
  { label: "Transmission line", group: "Magnetics & lines", kind: "transmission_line", defaults: {} },
  { label: "Resistor", group: "Common", kind: "resistor", defaults: {} },
  { label: "Voltage source", group: "Common", kind: "voltage_source", defaults: {} },
  { label: "Voltage rail", group: "Sources", kind: "voltage_rail", defaults: {} },
  { label: "Variable rail", group: "Sources", kind: "variable_rail", defaults: {} },
  { label: "Clock", group: "Sources", kind: "clock_source", defaults: {} },
  { label: "AC Voltage Source", group: "Sources", kind: "sine_source", defaults: {} },
  { label: "Square source", group: "Sources", kind: "square_source", defaults: {} },
  { label: "Triangle source", group: "Sources", kind: "triangle_source", defaults: {} },
  { label: "Sawtooth source", group: "Sources", kind: "sawtooth_source", defaults: {} },
  { label: "Pulse source", group: "Sources", kind: "pulse_source", defaults: {} },
  { label: "Sweep source", group: "Sources", kind: "sweep_source", defaults: {} },
  { label: "AM source", group: "Sources", kind: "am_source", defaults: {} },
  { label: "FM source", group: "Sources", kind: "fm_source", defaults: {} },
  { label: "Noise source", group: "Sources", kind: "noise_source", defaults: {} },
  { label: "Current source", group: "Sources", kind: "current_source", defaults: {} },
  { label: "VCVS", group: "Sources", kind: "vcvs", defaults: {} },
  { label: "VCCS", group: "Sources", kind: "vccs", defaults: {} },
  { label: "CCCS", group: "Sources", kind: "cccs", defaults: {} },
  { label: "CCVS", group: "Sources", kind: "ccvs", defaults: {} },
  { label: "CCII+", group: "Sources", kind: "current_conveyor", defaults: { gain: 1 } },
  { label: "CCII−", group: "Sources", kind: "current_conveyor", defaults: { gain: -1 } },
  { label: "OTA", group: "Sources", kind: "ota", defaults: {} },
  { label: "CircuitJS OTA (five-pin)", group: "Sources", kind: "ota_circuitjs", defaults: {} },
  { label: "Norton amplifier", group: "Sources", kind: "norton_amp", defaults: {} },
  { label: "555 timer", group: "Sources", kind: "timer_555", defaults: {} },
  { label: "Monostable", group: "Sources", kind: "monostable", defaults: {} },
  { label: "Phase comparator", group: "Sources", kind: "phase_comparator", defaults: {} },
  { label: "VCO", group: "Sources", kind: "vco", defaults: {} },
  { label: "Ideal op-amp", group: "Sources", kind: "opamp", defaults: {} },
  { label: "Powered op-amp", group: "Sources", kind: "opamp_powered", defaults: {} },
  { label: "Delayed buffer", group: "Sources", kind: "delay_buffer", defaults: {} },
  { label: "Comparator", group: "Sources", kind: "comparator", defaults: {} },
  { label: "Schmitt trigger", group: "Sources", kind: "schmitt_trigger", defaults: { hysteresis_v: 1 } },
  { label: "Analog switch (SPST)", group: "Sources", kind: "analog_switch_spst", defaults: {} },
  { label: "Analog switch (SPDT)", group: "Sources", kind: "analog_switch_spdt", defaults: {} },
  { label: "Analog multiplexer (2:1)", group: "Sources", kind: "analog_mux_2to1", defaults: {} },
  { label: "Analog multiplexer (2:1, single-ended)", group: "Sources", kind: "analog_mux_2to1_single_ended", defaults: {} },
  { label: "Analog multiplexer (4:1)", group: "Sources", kind: "analog_mux_4to1", defaults: {} },
  { label: "Analog multiplexer (8:1)", group: "Sources", kind: "analog_mux_8to1", defaults: {} },
  { label: "Analog multiplexer (16:1)", group: "Sources", kind: "analog_mux_16to1", defaults: {} },
  { label: "Analog multiplexer (32:1)", group: "Sources", kind: "analog_mux_32to1", defaults: {} },
  { label: "Analog multiplexer (64:1)", group: "Sources", kind: "analog_mux_64to1", defaults: {} },
  { label: "Capacitor", group: "Common", kind: "capacitor", defaults: {} },
  { label: "Polarized capacitor", group: "Common", kind: "capacitor", defaults: { polarized: 1, max_reverse_voltage_v: 1 } },
  { label: "Inductor", group: "Common", kind: "inductor", defaults: {} },
  { label: "Potentiometer", group: "Common", kind: "potentiometer", defaults: { wiper_ratio: 0.5 } },
  { label: "Diode", group: "Common", kind: "diode", defaults: {} },
  { label: "LED", group: "Common", kind: "led", defaults: {} },
  { label: "Zener", group: "Semiconductors", kind: "zener", defaults: {} },
  { label: "Tunnel diode", group: "Semiconductors", kind: "tunnel_diode", defaults: {} },
  { label: "Switch", group: "Common", kind: "switch", defaults: {} },
  { label: "SPDT switch", group: "Common", kind: "switch_spdt", defaults: {} },
  { label: "Momentary push-button", group: "Common", kind: "switch", defaults: { momentary: 1, closed: 0 } },
  { label: "DPDT switch (provisional)", group: "Common", kind: "switch_dpdt", defaults: {} },
  { label: "Standard SPDT relay", group: "Magnetics & lines", kind: "relay_spdt", defaults: {} },
  { label: "Delayed SPDT relay (provisional)", group: "Magnetics & lines", kind: "relay_spdt", defaults: { pickup_delay_s: 0.01, dropout_delay_s: 0.01, current_filter_s: 0.001 } },
  { label: "Relay coil", group: "Magnetics & lines", kind: "relay_coil", defaults: {} },
  { label: "Relay contacts", group: "Magnetics & lines", kind: "relay_contact", defaults: {} },
  { label: "Ground", group: "Common", kind: "ground", defaults: {} },
];

export const BJT_PRESETS = {
  "2N2222": { beta: 200, is_a: 14.34e-15 },
  "2N2222A": { beta: 200, is_a: 14.34e-15 },
  "2N3904": { beta: 200, is_a: 6.734e-15 },
};

export class Editor {
  constructor({ transport, view, document, scope, onStatus, onDirty, onSave, onOpen, onNew, onScopeChange, onCircuitReset, onAddToScope }) {
    this._syncTail = Promise.resolve();
    this._syncDepth = 0;
    this.transport = transport;
    this.view = view;
    this.document = document;
    this.scope = scope;
    this.onStatus = onStatus || (() => {});
    this.onDirty = onDirty || (() => {});
    this.onSave = onSave || (() => {});
    this.onOpen = onOpen || (() => {});
    this.onNew = onNew || (() => {});
    this.onScopeChange = onScopeChange || (() => {});
    this.onCircuitReset = onCircuitReset || (() => {});
    this.onAddToScope = onAddToScope || (() => {});
    this.selected = null;
    this.selection = [];
    this.busy = false;
    this.clipboard = [];
    this.dragMode = "element";
    this.registry = null;
    this.view.registry = this.registry;

    view.setDocument(document);
    view.callbacks.onSelect = ({ anchor, ids } = {}) => {
      this.selection = Array.isArray(ids) ? [...ids] : [];
      this.selected = anchor || null;
      this.view.selected = this.selected;
      const count = this.selection.length;
      this.onStatus(count ? `Selected ${anchor || count + " element(s)"}${count > 1 ? ` (${count} selected)` : ""}` : "Nothing selected");
      this.refreshPropertiesPanel();
    };
    view.callbacks.onMove = (ids, dx, dy) => {
      const idList = Array.isArray(ids) ? ids : [ids];
      this.applyDrag(idList, dx, dy);
      this.sync();
    };
    view.callbacks.onPostDrag = (id, postIndex, x, y) => this.postDrag(id, postIndex, x, y);
    view.callbacks.onWiperDrag = async (id, ratio) => {
      const element = this.document.find(id);
      if (!element || element.kind !== "potentiometer") return;
      this.document.setParam(id, "wiper_ratio", ratio);
      const result = await this.sync();
      if (result && !result.ok) this.onStatus(`Wiper edit rejected: ${result.error?.message || "unknown"}`);
      else this.onStatus(`Potentiometer ${id} wiper ${Math.round(ratio * 100)}%`);
    };
    view.callbacks.onMomentary = async (id, pressed) => {
      const element = this.document.find(id);
      if (!element || element.kind !== "switch" || element.params?.momentary !== 1) return;
      this.document.setParam(id, "closed", pressed ? 1 : 0);
      const result = await this.sync();
      if (result && !result.ok) this.onStatus(`Momentary switch edit rejected: ${result.error?.message || "unknown"}`);
    };
    view.callbacks.onWire = (start, end, routed = false) => {
      const startNode = start.nodeId || nodeId(start.x, start.y);
      const endNode = end.nodeId || nodeId(end.x, end.y);
      const token = this.document.addWireWithJunctions(start, end, startNode, endNode, routed);
      if (!token) {
        this.onStatus("Wire could not be created");
        return;
      }
      this.sync();
      this.onStatus("Wire added");
    };
    view.callbacks.onPlace = (kind, x, y, x2, y2, defaults, snapInfo) => {
      const snappedX = snap(x);
      const snappedY = snap(y);
      const snappedX2 = snap(x2);
      const snappedY2 = snap(y2);
      const explicit = [];
      if (snapInfo?.nodeId) {
        const posts = terminalPoints({
          kind, x: snappedX, y: snappedY, x2: snappedX2, y2: snappedY2,
          flags: placementFlags(kind), params: defaults,
        });
        const index = posts.findIndex((post) => post.x === snapInfo.x && post.y === snapInfo.y);
        if (index >= 0) explicit[index] = snapInfo.nodeId;
      }
      const id = this.document.add(kind, snappedX, snappedY, snappedX2, snappedY2, null, defaults, explicit);
      if (!id) {
        this.onStatus("Placement failed");
        return;
      }
      this.selected = id;
      this.view.selected = id;
      this.sync();
      this.onStatus(`Added ${kind} ${id}`);
      this.refreshPropertiesPanel();
    };
    view.callbacks.onDoubleClick = (id) => {
      if (id) {
        this.selection = [id];
        this.selected = id;
        this.view.selected = id;
        this.view.selection = new Set([id]);
        this.openProperties();
      }
    };
    view.callbacks.onContextMenu = (clientX, clientY, world, hit) => this.showContextMenu(clientX, clientY, world, hit);

    this.transport.onSnapshot((snapshot) => this.onSnapshot(snapshot));
    this.transport.onAcquisition((page) => {
      this.scope.addAcquisition(page);
      this.onScopeChange();
    });
    this.bindControls();
    this.bindKeys();
    this.setTool("select");
    this.loadRegistry();
  }

  status(text) {
    this.onStatus(text);
  }

  async loadRegistry() {
    const result = await this.transport.send("model_list", {});
    if (!result.ok) return;
    this.registry = new Map();
    for (const model of result.result.models || []) {
      this.registry.set(model.kind, model);
    }
    this.view.registry = this.registry;
    this.buildPalette();
    this.refreshPropertiesPanel();
  }

  registryFor(kind) {
    return this.registry?.get(kind) || null;
  }

  presetsFor(kind) {
    const presets = {};
    if (kind === "bjt") Object.assign(presets, BJT_PRESETS);
    for (const preset of this.registryFor(kind)?.presets || []) {
      presets[preset.name] = preset.params;
    }
    return presets;
  }

  setTool(tool) {
    this.view.setTool(tool);
    for (const name of ["select", "wire", "pan", "probe"]) {
      document.getElementById(`tool-${name}`)?.classList.toggle("active", tool === name);
    }
    this.status(tool.startsWith("wire") ? "Wire (orthogonal): click two endpoints (Esc to cancel)" :
      tool === "pan" ? "Pan: drag to move the viewport" :
      tool === "probe" ? "Probe: click a terminal or wire to send its node voltage to the scope" :
      "Select: click to select, drag to move");
  }

  buildPalette() {
    const palette = document.getElementById("palette");
    if (!palette) return;
    palette.replaceChildren();

    const groups = new Map([
      ["Sources", []],
      ["Semiconductors", []],
      ["Magnetics & lines", []],
    ]);
    const commonEntries = [];
    for (const entry of PALETTE) {
      if (entry.group === "Common") commonEntries.push(entry);
      else {
        const groupEntries = groups.get(entry.group);
        if (!groupEntries) throw new Error(`Unknown palette group: ${entry.group}`);
        groupEntries.push(entry);
      }
    }

    const makeButton = (entry, common = false) => {
      const button = document.createElement("button");
      button.type = "button";
      button.textContent = entry.label;
      if (common) button.classList.add("palette-common-button");
      button.addEventListener("click", () => {
        this.startPlacement(entry.kind, entry.defaults);
        const category = button.closest("details.palette-category");
        if (category) category.open = false;
      });
      return button;
    };

    const commonLabel = document.createElement("span");
    commonLabel.className = "palette-group-label";
    commonLabel.textContent = "Common";
    palette.append(commonLabel);
    for (const entry of commonEntries) palette.append(makeButton(entry, true));

    for (const [name, entries] of groups) {
      const category = document.createElement("details");
      category.className = "palette-category";
      const summary = document.createElement("summary");
      summary.textContent = `${name} (${entries.length})`;
      const items = document.createElement("div");
      items.className = "palette-category-items";
      items.setAttribute("role", "group");
      items.setAttribute("aria-label", name);
      for (const entry of entries) items.append(makeButton(entry));
      category.append(summary, items);
      category.addEventListener("toggle", () => {
        if (!category.open) return;
        for (const other of palette.querySelectorAll("details.palette-category[open]")) {
          if (other !== category) other.open = false;
        }
      });
      palette.append(category);
    }
  }

  bindControls() {
    for (const name of ["select", "wire", "pan", "probe"]) {
      document.getElementById(`tool-${name}`)?.addEventListener("click", () => this.setTool(name));
    }
    this.buildPalette();
    document.getElementById("btn-undo")?.addEventListener("click", () => this.undo());
    document.getElementById("btn-redo")?.addEventListener("click", () => this.redo());
    document.getElementById("btn-delete")?.addEventListener("click", () => this.deleteSelected());
    document.getElementById("btn-fit")?.addEventListener("click", () => this.view.fitToCircuit());
    document.getElementById("btn-toggle-switch")?.addEventListener("click", () => this.toggleSwitch());
  }

  bindKeys() {
    window.addEventListener("keydown", (event) => {
      const tag = event.target?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") {
        this.onSave(); event.preventDefault();
      } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "o") {
        this.onOpen(); event.preventDefault();
      } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "n") {
        this.onNew(); event.preventDefault();
      } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "a") {
      this.selectAll(); event.preventDefault();
      } else if ((event.ctrlKey || event.metaKey) && event.shiftKey && event.key.toLowerCase() === "d") {
      this.duplicateSelection(); event.preventDefault();
    } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "c") {
      this.copySelection(); event.preventDefault();
    } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "x") {
      this.cutSelection(); event.preventDefault();
    } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "v") {
      this.pasteClipboard(); event.preventDefault();
    } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "f") {
      this.findPrompt(); event.preventDefault();
    } else if (!event.ctrlKey && !event.metaKey && event.key.toLowerCase() === "r" && !event.shiftKey) {
      this.rotateSelection(90); event.preventDefault();
    } else if (!event.ctrlKey && !event.metaKey && event.key.toLowerCase() === "m") {
      this.mirrorSelection(event.shiftKey ? "vertical" : "horizontal"); event.preventDefault();
    } else if (!event.ctrlKey && !event.metaKey && event.key.toLowerCase() === "s" && !event.shiftKey) {
      this.splitSelectedWire(); event.preventDefault();
    } else if (event.key === "Delete" || event.key === "Backspace") {
        this.deleteSelected(); event.preventDefault();
      } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "z") {
        if (event.shiftKey) this.redo(); else this.undo(); event.preventDefault();
      } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "y") {
        this.redo(); event.preventDefault();
      } else if (!event.ctrlKey && !event.metaKey && !event.shiftKey && event.key.toLowerCase() === "w") {
        this.setTool("wire"); event.preventDefault();
      } else if (!event.ctrlKey && !event.metaKey && !event.shiftKey && event.key.toLowerCase() === "g") {
        this.place("ground"); event.preventDefault();
      } else if (event.key === "Escape") {
        if (this.view?.printView) this.view.callbacks.onClosePrintView?.();
        this.view.cancelPlacement?.();
        this.setTool("select");
        this.hideContextMenu();
      } else if (event.code === "Space") {
        this.setTool("select"); event.preventDefault();
      }
    });
  }

  startPlacement(kind, defaults = null) {
    const registry = this.registryFor(kind);
    const full = {};
    if (registry) for (const param of registry.params) full[param.key] = param.default;
    Object.assign(full, defaults || {});
    this.view.startPlacement(kind, full);
    this.status(`Placing ${this.registryFor(kind)?.label || kind} — click the canvas to drop it (Esc to cancel)`);
  }

  place(kind, defaults = null) {
    this.startPlacement(kind, defaults);
  }

  deleteSelected() {
    const ids = this.selection.filter((id) => this.document.find(id));
    if (!ids.length) return;
    this.document.removeSelection(ids);
    this.selected = null;
    this.selection = [];
    this.view.selected = null;
    this.view.selection = new Set();
    this.sync();
    this.status(ids.length === 1 ? `Deleted ${ids[0]}` : `Deleted ${ids.length} elements`);
    this.refreshPropertiesPanel();
  }

  selectAll() {
    this.selection = this.document.elements.map((element) => element.id);
    this.selected = this.selection[0] || null;
    this.view.selected = this.selected;
    this.view.selection = new Set(this.selection);
    this.status(this.selection.length ? `Selected ${this.selection.length} elements` : "Nothing selected");
    this.refreshPropertiesPanel();
  }

  async duplicateSelection() {
    const ids = this.selection.filter((id) => this.document.find(id));
    if (!ids.length) return;
    const newIds = this.document.duplicateSelection(ids);
    if (!newIds.length) return;
    this.selection = [...newIds];
    this.selected = newIds[0];
    this.view.selected = this.selected;
    this.view.selection = new Set(this.selection);
    this.sync();
    this.status(`Duplicated ${newIds.length} element${newIds.length === 1 ? "" : "s"}`);
    this.refreshPropertiesPanel();
  }

  setDragMode(mode) {
    this.dragMode = mode;
    this.view.dragMode = mode;
    this.status(`Drag mode: ${mode}`);
  }

  applyDrag(ids, dx, dy) {
    const mode = this.dragMode || "element";
    if (mode === "all") return this.document.moveAll(dx, dy);
    if (mode === "row") return this.document.moveRow(ids, dx, dy);
    if (mode === "column") return this.document.moveColumn(ids, dx, dy);
    return this.document.moveSelection(ids, dx, dy);
  }

  // ---- clipboard ----

  copySelection() {
    const ids = this.selection.filter((id) => this.document.find(id));
    if (!ids.length) { this.status("Nothing to copy"); return false; }
    this.clipboard = this.document.cloneSelection(ids);
    this.status(`Copied ${ids.length} element${ids.length === 1 ? "" : "s"}`);
    return true;
  }

  cutSelection() {
    const ids = this.selection.filter((id) => this.document.find(id));
    if (!ids.length) { this.status("Nothing to cut"); return false; }
    this.clipboard = this.document.cloneSelection(ids);
    this.document.removeSelection(ids);
    this.selected = null;
    this.selection = [];
    this.view.selected = null;
    this.view.selection = new Set();
    this.sync();
    this.status(`Cut ${ids.length} element${ids.length === 1 ? "" : "s"}`);
    this.refreshPropertiesPanel();
    return true;
  }

  pasteClipboard(dx = null, dy = null) {
    if (!this.clipboard.length) { this.status("Clipboard is empty"); return []; }
    const newIds = this.document.insertCopies(this.clipboard, dx ?? undefined, dy ?? undefined);
    if (!newIds.length) return [];
    this.selection = [...newIds];
    this.selected = newIds[0];
    this.view.selected = this.selected;
    this.view.selection = new Set(this.selection);
    this.sync();
    this.status(`Pasted ${newIds.length} element${newIds.length === 1 ? "" : "s"}`);
    this.refreshPropertiesPanel();
    return newIds;
  }

  // ---- find ----

  findElements(query) {
    const needle = String(query || "").trim().toLowerCase();
    if (!needle) return [];
    return this.document.elements.filter((element) => {
      if (element.id.toLowerCase().includes(needle)) return true;
      if (element.kind.toLowerCase().includes(needle)) return true;
      const kindLabel = this.registryFor(element.kind)?.label || "";
      if (kindLabel.toLowerCase().includes(needle)) return true;
      const elementLabel = element.label || element.name || "";
      return String(elementLabel).toLowerCase().includes(needle);
    });
  }

  findAndFocus(query) {
    const matches = this.findElements(query);
    if (!matches.length) { this.status(`No match for "${query}"`); return []; }
    const ids = matches.map((element) => element.id);
    this.selection = [...ids];
    this.selected = ids[0];
    this.view.selected = this.selected;
    this.view.selection = new Set(ids);
    this.focusElement(matches[0]);
    this.status(`Found ${ids.length} match${ids.length === 1 ? "" : "es"} for "${query}"`);
    this.refreshPropertiesPanel();
    return ids;
  }

  findPrompt() {
    const query = window.prompt("Find by ID, kind or label");
    if (query === null) return [];
    return this.findAndFocus(query);
  }

  focusElement(element) {
    if (!element) return;
    const cx = (element.x + element.x2) / 2;
    const cy = (element.y + element.y2) / 2;
    this.view.camera = { x: cx, y: cy };
  }

  // ---- post manipulation ----

  async splitWireAt(id, x, y) {
    if (this.busy) return false;
    const result = this.document.splitWireAtPoint(id, x, y);
    if (!result) { this.status("No wire point there"); return false; }
    const syncResult = await this.sync();
    if (syncResult && !syncResult.ok) {
      const code = syncResult.error?.code;
      if (code !== "stale_revision" && code !== "session_lost") {
        this.document.revertCommit(result.token);
        await this.sync();
        this.status(`Split rejected: ${syncResult.error?.message || "unknown"}`);
        return false;
      }
    }
    this.status("Wire split");
    return true;
  }

  splitSelectedWire() {
    const element = this.selected ? this.document.find(this.selected) : null;
    if (!element || element.kind !== "wire") { this.status("Select a wire first"); return false; }
    const mx = snap((element.x + element.x2) / 2);
    const my = snap((element.y + element.y2) / 2);
    // midpoint must be strictly inside; fall back to quarter point
    const px = (mx === element.x && my === element.y) || (mx === element.x2 && my === element.y2) ? snap(element.x + (element.x2 - element.x) / 4) : mx;
    const py = (mx === element.x && my === element.y) || (mx === element.x2 && my === element.y2) ? snap(element.y + (element.y2 - element.y) / 4) : my;
    return this.splitWireAt(element.id, px, py);
  }

  async postDrag(id, postIndex, x, y) {
    if (this.busy) return false;
    const token = this.document.movePost(id, postIndex, x, y);
    if (!token) return false;
    const result = await this.sync();
    if (result && !result.ok) {
      const code = result.error?.code;
      if (code !== "stale_revision" && code !== "session_lost") {
        this.document.revertCommit(token);
        await this.sync();
        this.status(`Post move rejected: ${result.error?.message || "unknown"}`);
        return false;
      }
    }
    this.status("Terminal moved");
    return true;
  }

  // ---- rotate / mirror / swap-terminal ----

  async rotateSelection(degrees = 90) {
    return this.applyGeometryEdit("rotate", (ids) => this.document.rotateSelection(ids, degrees));
  }

  async mirrorSelection(axis = "horizontal") {
    return this.applyGeometryEdit("mirror", (ids) => this.document.mirrorSelection(ids, axis));
  }

  async swapTerminals(id = null) {
    const elementId = id || this.selected;
    if (!elementId || !this.document.find(elementId)) { this.status("Select an element first"); return false; }
    return this.applyGeometryEdit("swap-terminal", () => this.document.swapTerminals(elementId));
  }

  async applyGeometryEdit(label, edit) {
    if (this.busy) { this.status("Another edit is in progress"); return false; }
    const ids = this.selection.filter((id) => this.document.find(id));
    if (!ids.length) { this.status("Nothing selected"); return false; }
    const token = edit(ids);
    if (!token) { this.status(`${label}: no change`); return false; }
    const result = await this.sync();
    if (result && !result.ok) {
      const code = result.error?.code;
      if (code !== "stale_revision" && code !== "session_lost") {
        this.document.revertCommit(token);
        await this.sync();
        this.status(`${label} rejected: ${result.error?.message || "unknown"}`);
        return false;
      }
    }
    this.status(`${label} applied`);
    this.refreshPropertiesPanel();
    return true;
  }

  undo() {
    if (!this.document.undo()) return;
    this.clampSelection();
    this.sync();
    this.status("Undo");
    this.refreshPropertiesPanel();
  }

  redo() {
    if (!this.document.redo()) return;
    this.clampSelection();
    this.sync();
    this.status("Redo");
    this.refreshPropertiesPanel();
  }

  clampSelection() {
    this.selection = this.selection.filter((id) => this.document.find(id));
    if (!this.document.find(this.selected)) {
      this.selected = this.selection[0] || null;
    }
    this.view.selection = new Set(this.selection);
    this.view.selected = this.selected;
  }

  sync() {
    if (this._syncDepth > 0) {
      return this._doSync();
    }
    const run = this._syncTail.then(() => this._doSync());
    this._syncTail = run.catch(() => {});
    return run;
  }

  async _doSync() {
    this._syncDepth += 1;
    this.busy = true;
    let result = null;
    try {
      result = await this.document.sync(this.transport);
      if (!result.ok) {
        const error = result.error || {};
        this.status(`Sync failed: ${error.message || "unknown"}`);
        if (error.code === "stale_revision" || error.code === "session_lost") {
          await this.recoverFromStale();
        }
      } else {
        this.onDirty();
        this.refreshPropertiesPanel();
      }
      await this.subscribeSignals();
    } catch (error) {
      result = { ok: false, error: { code: "sync_failed", message: String(error) } };
    } finally {
      this._syncDepth -= 1;
      this.busy = false;
    }
    return result;
  }

  async recoverFromStale() {
    try {
      await this.loadFromBackend();
    } catch (_) {}
  }

  async subscribeSignals() {
    const signals = [];
    const scopeSignals = [];
    const signalIds = new Set();
    const addSignal = (signal) => {
      if (signals.length >= 60 || signalIds.has(signal.id)) return false;
      signals.push(signal);
      signalIds.add(signal.id);
      return true;
    };

    for (const channel of this.scope.signals.values()) {
      if (channel.source === "probe") {
        const node_id = channel.nodeId;
        const exists = node_id && this.document.elements.some((element) => element.nodes.includes(node_id));
        if (!exists) continue;
        const signal = { id: channel.id, element_id: "", quantity: "node_voltage", node_id, unit: channel.unit };
        if (addSignal(signal)) scopeSignals.push({ ...channel });
        continue;
      }
      if (channel.source !== "schematic") continue;
      const separator = channel.id.indexOf(":");
      if (separator <= 0) continue;
      const prefix = channel.id.slice(0, separator);
      const element_id = channel.id.slice(separator + 1);
      if (!this.document.find(element_id)) continue;
      const quantity = prefix === "i" ? "current" : prefix === "p" ? "power" : "voltage";
      const signal = { id: channel.id, element_id, quantity, unit: channel.unit };
      if (addSignal(signal)) scopeSignals.push(signal);
    }

    for (const element of this.document.elements) {
      if (signals.length >= 60) break;
      addSignal({
        id: `i:${element.id}`,
        element_id: element.id,
        quantity: "current",
        unit: "A",
      });
      if (element.kind !== "ground" && signals.length < 60) {
        addSignal({
          id: `v:${element.id}`,
          element_id: element.id,
          quantity: "voltage",
          unit: "V",
        });
      }
    }
    let result;
    if (!signals.length) {
      result = await this.transport.send("unsubscribe", { stream_id: "schematic" }, { silent: true });
    } else {
      result = await this.transport.send("subscribe", { stream_id: "schematic", signals }, { silent: true });
    }
    if (!result?.ok) {
      this.status(`Scope subscription update failed: ${result?.error?.message || "unknown error"}`);
      return result;
    }
    this.scope.setSignals(scopeSignals);
    this.onScopeChange();
    return result;
  }

  onSnapshot(snapshot) {
    this.view.setSnapshot(snapshot);
    this.scope.draw();
  }

  async newCircuit() {
    this.transport.setPolling(false);
    await this.transport.send("create", { circuit_id: "schematic" });
    this.document.loadElements([]);
    this.document.resetSynced();
    this.selected = null;
    this.view.selected = null;
    this.scope.reset();
    this.onDirty(false);
    this.onCircuitReset();
    this.status("New empty circuit");
    this.refreshPropertiesPanel();
  }

  async loadFromDocument(elements) {
    this.document.loadElements(elements);
    this.document.resetSynced();
    this.selected = null;
    this.view.selected = null;
    this.scope.reset();
    this.onCircuitReset();
    await this.sync();
    this.onDirty(false);
    this.status(`Loaded ${elements.length} elements`);
    this.refreshPropertiesPanel();
  }

  async loadFromBackend() {
    const response = await this.transport.send("export_circuit", {});
    if (!response.ok) return;
    const source = response.result;
    const current = new Map(this.document.elements.map((element) => [element.id, element]));
    const layout = this.autoLayout((source.elements || []).length);
    const elements = (source.elements || []).map((element, index) => {
      const existing = current.get(element.id);
      const geometry = element.geometry;
      const fallback = layout[index];
      const x = existing ? existing.x : geometry ? geometry.x1 : fallback.x;
      const y = existing ? existing.y : geometry ? geometry.y1 : fallback.y;
      const x2 = existing ? existing.x2 : geometry ? geometry.x2 : fallback.x2;
      const y2 = existing ? existing.y2 : geometry ? geometry.y2 : fallback.y2;
      return {
        id: element.id,
        kind: element.kind,
        x,
        y,
        x2,
        y2,
        flags: existing?.flags ?? geometry?.flags ?? 0,
        nodes: [...element.nodes],
        params: { ...(element.params || {}) },
        ...(element.winding_description ? { winding_description: element.winding_description } : {}),
        ...(element.relay_id ? { relay_id: element.relay_id } : {}),
        ...(element.control_element_id ? { control_element_id: element.control_element_id } : {}),
      };
    });
    await this.loadFromDocument(elements);
  }

  async pullFromBackend() {
    const response = await this.transport.send("export_circuit", {});
    if (!response.ok) return null;
    const source = response.result;
    const layout = this.autoLayout((source.elements || []).length);
    const elements = (source.elements || []).map((element, index) => {
      const geometry = element.geometry;
      const fallback = layout[index];
      return {
        id: element.id,
        kind: element.kind,
        x: geometry ? geometry.x1 : fallback.x,
        y: geometry ? geometry.y1 : fallback.y,
        x2: geometry ? geometry.x2 : fallback.x2,
        y2: geometry ? geometry.y2 : fallback.y2,
        flags: geometry?.flags ?? 0,
        nodes: [...element.nodes],
        params: { ...(element.params || {}) },
        ...(element.winding_description ? { winding_description: element.winding_description } : {}),
        ...(element.relay_id ? { relay_id: element.relay_id } : {}),
        ...(element.control_element_id ? { control_element_id: element.control_element_id } : {}),
      };
    });
    await this.loadFromDocument(elements);
    return elements.length;
  }

  autoLayout(count) {
    const result = [];
    for (let i = 0; i < count; i += 1) {
      const column = i % 4;
      const row = Math.floor(i / 4);
      result.push({
        id: `e${i + 1}`,
        x: snap(100 + column * 160),
        y: snap(100 + row * 100),
        x2: snap(180 + column * 160),
        y2: snap(100 + row * 100),
      });
    }
    return result;
  }

  async applyPreset(id, name) {
    if (this.busy) {
      this.status("Another edit is in progress");
      return false;
    }
    const element = this.document.find(id);
    const values = element ? this.presetsFor(element.kind)[name] : null;
    if (!values || !element) {
      this.status("Select a component and choose a compatible preset");
      return false;
    }
    const token = this.document.setParams(id, { ...values });
    if (!token) {
      this.status("No change");
      return false;
    }
    const result = await this.sync();
    if (result && !result.ok) {
      const code = result.error?.code;
      if (code !== "stale_revision" && code !== "session_lost") {
        this.document.revertCommit(token);
      }
      this.status(`Preset rejected: ${result.error?.message || "unknown"}`);
      return false;
    }
    this.status(`Applied ${name} parameters to ${id}`);
    return true;
  }

  // ---- properties editor ----

  openProperties() {
    const panel = document.getElementById("properties-panel");
    if (!panel) return;
    panel.hidden = false;
    panel.scrollIntoView({ block: "nearest" });
    this.refreshPropertiesPanel();
  }

  refreshPropertiesPanel() {
    const panel = document.getElementById("properties-panel");
    if (!panel) return;
    const element = this.selected ? this.document.find(this.selected) : null;
    const empty = panel.querySelector("[data-empty]");
    const body = panel.querySelector("[data-body]");
    panel.classList.toggle("has-selection", Boolean(element));
    if (!element) {
      if (empty) empty.hidden = false;
      if (body) body.hidden = true;
      return;
    }
    if (empty) empty.hidden = true;
    if (body) body.hidden = false;
    const registry = this.registryFor(element.kind);
    const title = panel.querySelector("[data-title]");
    const subtitle = panel.querySelector("[data-subtitle]");
    if (title) title.textContent = `${element.id} — ${registry?.label || element.kind}`;
    if (subtitle) subtitle.textContent = registry ? `${registry.description}` : element.kind;
    const terminals = panel.querySelector("[data-terminals]");
    if (terminals) {
      terminals.replaceChildren();
      const names = ["vcvs", "vccs"].includes(element.kind)
        ? ["out+", "out-", ...Array.from({ length: Math.max(1, Math.min(8, Math.trunc(Number(element.params?.input_count ?? 2)))) }, (_, i) => `control ${String.fromCharCode(65 + i)}`)]
        : element.kind === "custom_transformer"
        ? customTransformerTerminalNames(element.winding_description || "1:1")
        : registry?.terminals || element.nodes.map((n, i) => `t${i}`);
      element.nodes.forEach((node, index) => {
        const chip = document.createElement("span");
        chip.className = "terminal-chip";
        chip.textContent = `${names[index] || index}: ${node}`;
        terminals.append(chip);
      });
    }
    const fields = panel.querySelector("[data-fields]");
    if (fields) {
      const previousValues = new Map(Object.entries(element.params));
      fields.replaceChildren();
      if (element.kind === "custom_transformer") {
        const row = document.createElement("label");
        row.className = "prop-row";
        const label = document.createElement("span");
        label.textContent = "Windings";
        const input = document.createElement("input");
        input.type = "text";
        input.className = "prop-input";
        input.value = element.winding_description || "1:1";
        input.dataset.key = "winding_description";
        input.placeholder = "1+1:1";
        const unit = document.createElement("span");
        unit.className = "prop-unit";
        unit.textContent = "ratio";
        const error = document.createElement("small");
        error.className = "prop-error";
        error.dataset.key = "winding_description";
        row.append(label, input, unit, error);
        fields.append(row);
        const apply = () => this.applyWindingDescription(element, input, error);
        input.addEventListener("change", apply);
        input.addEventListener("keydown", (event) => {
          if (event.key === "Enter") {
            event.preventDefault();
            apply();
          }
        });
      }
      if (element.kind === "relay_coil" || element.kind === "relay_contact") {
        const row = document.createElement("label");
        row.className = "prop-row";
        const label = document.createElement("span");
        label.textContent = "Relay identity";
        const input = document.createElement("input");
        input.type = "text";
        input.className = "prop-input";
        input.value = element.relay_id || "";
        input.dataset.key = "relay_id";
        input.placeholder = "shared-id";
        const unit = document.createElement("span");
        unit.className = "prop-unit";
        unit.textContent = "pair";
        const error = document.createElement("small");
        error.className = "prop-error";
        error.dataset.key = "relay_id";
        row.append(label, input, unit, error);
        fields.append(row);
        const apply = async () => {
          const value = input.value.trim();
          if (!value) {
            error.textContent = "required";
            return;
          }
          const response = await this.transport.send("relay_id_edit", {
            base_revision: this.transport.revision,
            element_id: element.id,
            relay_id: value,
          });
          if (!response.ok) {
            error.textContent = response.error?.message || "invalid";
            return;
          }
          element.relay_id = value;
          error.textContent = "";
          this.onDirty(true);
          this.status(`Relay identity set to ${value}`);
        };
        input.addEventListener("change", apply);
        input.addEventListener("keydown", (event) => {
          if (event.key === "Enter") {
            event.preventDefault();
            apply();
          }
        });
      }
      if (element.kind === "cccs" || element.kind === "ccvs") {
        const row = document.createElement("label");
        row.className = "prop-row";
        const label = document.createElement("span");
        label.textContent = "Controlling branch";
        const select = document.createElement("select");
        select.className = "prop-input";
        select.dataset.key = "control_element_id";
        const placeholder = document.createElement("option");
        placeholder.value = "";
        placeholder.textContent = "Select voltage source";
        select.append(placeholder);
        for (const candidate of this.document.elements.filter((item) => item.id !== element.id && ["voltage_source", "vcvs"].includes(item.kind))) {
          const option = document.createElement("option");
          option.value = candidate.id;
          option.textContent = `${candidate.id} — ${this.registryFor(candidate.kind)?.label || candidate.kind}`;
          select.append(option);
        }
        select.value = element.control_element_id || "";
        const unit = document.createElement("span");
        unit.className = "prop-unit";
        unit.textContent = "branch";
        const error = document.createElement("small");
        error.className = "prop-error";
        error.dataset.key = "control_element_id";
        row.append(label, select, unit, error);
        fields.append(row);
        select.addEventListener("change", async () => {
          if (!select.value) { error.textContent = "required"; return; }
          const response = await this.transport.send("control_element_edit", {
            base_revision: this.transport.revision,
            element_id: element.id,
            control_element_id: select.value,
          });
          if (!response.ok) { error.textContent = response.error?.message || "invalid"; return; }
          element.control_element_id = select.value;
          error.textContent = "";
          this.onDirty(true);
          this.status(`Controlling branch set to ${select.value}`);
        });
      }
      for (const param of registry?.params || []) {
        const row = document.createElement("label");
        row.className = "prop-row";
        const label = document.createElement("span");
        label.textContent = param.label;
        const input = document.createElement("input");
        input.type = "text";
        input.className = "prop-input";
        input.dataset.key = param.key;
        input.value = formatEngineering(element.params[param.key]);
        input.dataset.paramKey = param.key;
        input.placeholder = param.unit;
        const unit = document.createElement("span");
        unit.className = "prop-unit";
        unit.textContent = param.unit;
        const error = document.createElement("small");
        error.className = "prop-error";
        error.dataset.key = param.key;
        row.append(label, input, unit, error);
        fields.append(row);
        input.addEventListener("change", () => this.applyPropertyField(element, param, input, error, fields));
        input.addEventListener("keydown", (event) => {
          if (event.key === "Enter") {
            event.preventDefault();
            this.applyPropertyField(element, param, input, error, fields);
          }
        });
      }
      if (element.kind === "variable_rail") {
        const min = element.params.min_voltage_v ?? 0;
        const max = element.params.max_voltage_v ?? 5;
        const row = document.createElement("label");
        row.className = "rail-slider-row";
        const label = document.createElement("span");
        label.textContent = "Live output";
        const slider = document.createElement("input");
        slider.type = "range";
        slider.min = String(min);
        slider.max = String(max);
        slider.step = "any";
        slider.disabled = !Number.isFinite(min) || !Number.isFinite(max) || max <= min;
        const voltage = element.params.voltage_v ?? 5;
        slider.value = String(Math.max(min, Math.min(max, voltage)));
        const value = document.createElement("output");
        value.textContent = `${formatEngineering(Number(slider.value))} V`;
        slider.addEventListener("input", () => {
          value.textContent = `${formatEngineering(Number(slider.value))} V`;
        });
        slider.addEventListener("change", () => {
          void this.applyVariableRailVoltage(element.id, Number(slider.value));
        });
        row.append(label, slider, value);
        fields.append(row);
      }
      this._pendingValues = previousValues;
    }
    const toggleBtn = panel.querySelector("[data-toggle-switch]");
    if (toggleBtn) toggleBtn.hidden = !["switch", "switch_spdt", "switch_dpdt"].includes(element.kind);
    const toggle = document.getElementById("btn-toggle-switch");
    if (toggle) toggle.hidden = !["switch", "switch_spdt", "switch_dpdt"].includes(element.kind);
    const presetRow = panel.querySelector("[data-preset]");
    const presets = this.presetsFor(element.kind);
    const names = Object.keys(presets);
    if (presetRow) {
      presetRow.hidden = names.length === 0;
      const presetLabel = panel.querySelector("[data-preset-label]");
      if (presetLabel) presetLabel.textContent = `${registry?.label || element.kind} preset`;
      const select = document.getElementById("prop-preset");
      if (select) {
        select.replaceChildren();
        const blank = document.createElement("option");
        blank.value = "";
        blank.textContent = "choose…";
        select.append(blank);
        for (const name of names) {
          const option = document.createElement("option");
          option.value = name;
          option.textContent = name;
          select.append(option);
        }
      }
    }
  }

  async applyPropertyField(element, param, input, error) {
    if (this.busy) {
      this.status("Another edit is in progress");
      return;
    }

    const elementNow = this.document.find(element.id);
    if (!elementNow) return;
    const raw = input.value.trim();
    const parsed = parseEngineering(raw, param.unit === "1" ? null : param.unit);
    if (!parsed.ok) {
      error.textContent = parsed.error;
      input.classList.add("invalid");
      return;
    }
    const value = parsed.value;
    if (!Number.isFinite(value)) {
      error.textContent = "nonfinite value";
      input.classList.add("invalid");
      return;
    }
    if (param.binary && value !== 0 && value !== 1) {
      error.textContent = "must be 0 or 1";
      input.classList.add("invalid");
      return;
    }
    if (["vcvs", "vccs"].includes(elementNow.kind) && param.key === "input_count" &&
        (!Number.isInteger(value) || value < 1 || value > 8)) {
      error.textContent = "must be an integer from 1 through 8";
      input.classList.add("invalid");
      return;
    }
    if (param.positive && value <= 0) {
      error.textContent = "must be positive";
      input.classList.add("invalid");
      return;
    }
    if ((param.key === "series_resistance_ohm" || param.key === "max_reverse_voltage_v") && value < 0) {
      error.textContent = "must be non-negative";
      input.classList.add("invalid");
      return;
    }
    error.textContent = "";
    input.classList.remove("invalid");
    const before = elementNow.params[param.key];
    if (before === value) return;
    const token = this.document.setParams(elementNow.id, { [param.key]: value });
    if (!token) return;
    if (["vcvs", "vccs"].includes(elementNow.kind) && param.key === "input_count") {
      this.refreshPropertiesPanel();
    }
    const result = await this.sync();
    if (result && !result.ok) {
      const code = result.error?.code;
      if (code !== "stale_revision" && code !== "session_lost") {
        const reverted = this.document.revertCommit(token);
        const current = this.document.find(elementNow.id);
        if (!reverted && current) {
          this.document.restoreParams(current.id, { [param.key]: before });
        }
        error.textContent = `rejected: ${result.error?.message || "unknown"}`;
        input.value = formatEngineering(before);
        this.refreshPropertiesPanel();
      } else {
        this.status("Stale session refreshed from engine");
      }
      return;
    }
    this.refreshPropertiesPanel();
  }

  async applyWindingDescription(element, input, error) {
    if (this.busy) {
      this.status("Another edit is in progress");
      return;
    }
    const description = input.value.trim();
    const current = this.document.find(element.id);
    if (current?.winding_description === description) {
      error.textContent = "";
      input.classList.remove("invalid");
      return;
    }
    const token = this.document.setWindingDescription(element.id, description);
    if (!token) {
      error.textContent = "invalid winding description";
      input.classList.add("invalid");
      return;
    }
    error.textContent = "";
    input.classList.remove("invalid");
    const result = await this.sync();
    if (result && !result.ok) {
      const code = result.error?.code;
      if (code !== "stale_revision" && code !== "session_lost") {
        this.document.revertCommit(token);
        error.textContent = `rejected: ${result.error?.message || "unknown"}`;
        this.refreshPropertiesPanel();
      } else {
        this.status("Stale session refreshed from engine");
      }
      return;
    }
    this.refreshPropertiesPanel();
  }

  async applyVariableRailVoltage(id, voltage) {
    if (this.busy) {
      this.status("Another edit is in progress");
      this.refreshPropertiesPanel();
      return false;
    }
    const element = this.document.find(id);
    if (!element || element.kind !== "variable_rail" || !Number.isFinite(voltage)) return false;
    if (element.params.voltage_v === voltage) return true;
    const token = this.document.setParams(id, { voltage_v: voltage });
    if (!token) return false;
    const result = await this.sync();
    if (result && !result.ok) {
      const code = result.error?.code;
      if (code !== "stale_revision" && code !== "session_lost") {
        this.document.revertCommit(token);
        this.status(`Variable rail update rejected: ${result.error?.message || "unknown"}`);
      }
      this.refreshPropertiesPanel();
      return false;
    }
    this.status(`Variable rail set to ${formatEngineering(voltage)} V`);
    return true;
  }

  async toggleSwitch(id) {
    if (this.busy) {
      this.status("Another edit is in progress");
      return false;
    }
    const element = id ? this.document.find(id) : (this.selected ? this.document.find(this.selected) : null);
    if (!element || !["switch", "switch_spdt", "switch_dpdt"].includes(element.kind)) {
      this.status("Select a switch first");
      return false;
    }
    const key = element.kind === "switch" ? "closed" : "position";
    const next = element.params[key] === 1 ? 0 : 1;
    const token = this.document.setParams(element.id, { [key]: next });
    if (!token) return false;
    const result = await this.sync();
    if (result && !result.ok) {
      const code = result.error?.code;
      if (code !== "stale_revision" && code !== "session_lost") {
        this.document.revertCommit(token);
        this.status(`${element.id} toggle rejected: ${result.error?.message || "unknown"}`);
        return false;
      }
      this.status("Stale session refreshed from engine");
      return false;
    }
    this.status(element.kind === "switch" ? `${element.id} ${next ? "closed" : "open"}` : `${element.id} position ${next}`);
    this.refreshPropertiesPanel();
    return true;
  }

  // ---- context menu ----

  showContextMenu(clientX, clientY, world, hit) {
    const menu = document.getElementById("context-menu");
    if (!menu) return;
    const element = hit || (this.selected ? this.document.find(this.selected) : null);
    if (element) {
      this.selected = element.id;
      this.selection = [element.id];
      this.view.selected = element.id;
      this.view.selection = new Set([element.id]);
      this.refreshPropertiesPanel();
    }
    menu.replaceChildren();
    const addItem = (label, action) => {
      const button = document.createElement("button");
      button.type = "button";
      button.textContent = label;
      button.addEventListener("click", () => {
        this.hideContextMenu();
        action();
      });
      menu.append(button);
    };
    if (element) {
      addItem(`Properties…`, () => { this.selected = element.id; this.view.selected = element.id; this.openProperties(); });
      if (element.kind !== "wire" && element.kind !== "ground") {
        addItem("Add to scope", () => this.onAddToScope(element.id));
      }
      if (element.kind === "switch") {
        addItem(element.params.closed === 1 ? "Open switch" : "Close switch", () => this.toggleSwitch(element.id));
      }
      if (["switch_spdt", "switch_dpdt"].includes(element.kind)) {
        addItem("Change switch position", () => this.toggleSwitch(element.id));
      }
      if (element.kind === "wire") {
        addItem("Split wire here", () => this.splitWireAt(element.id, world.x, world.y));
      }
      addItem("Rotate 90°", () => this.rotateSelection(90));
      addItem("Mirror horizontal", () => this.mirrorSelection("horizontal"));
      addItem("Mirror vertical", () => this.mirrorSelection("vertical"));
      if (element.nodes.length >= 2) addItem("Swap terminals", () => this.swapTerminals(element.id));
      addItem("Cut", () => this.cutSelection());
      addItem("Copy", () => this.copySelection());
      addItem("Delete element", () => { this.selected = element.id; this.deleteSelected(); });
    }
    addItem("Paste", () => this.pasteClipboard());
    if (!element) {
      addItem("New empty circuit", () => this.onNew());
    }
    menu.style.left = `${Math.min(clientX, window.innerWidth - 180)}px`;
    menu.style.top = `${Math.min(clientY, window.innerHeight - 180)}px`;
    menu.hidden = false;
  }

  hideContextMenu() {
    const menu = document.getElementById("context-menu");
    if (menu) menu.hidden = true;
  }
}
