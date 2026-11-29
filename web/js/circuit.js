export const GRID = 20;

export function snap(value) {
  return Math.round(value / GRID) * GRID;
}

export function nodeId(x, y) {
  return `n${snap(x)}_${snap(y)}`;
}

export const TERMINALS = {
  wire: 2,
  ground: 1,
  resistor: 2,
  voltage_source: 2,
  current_source: 2,
  capacitor: 2,
  inductor: 2,
  diode: 2,
  switch: 2,
  bjt: 3,
  mosfet: 3,
  vactrol: 4,
};

export function terminalPoints(element) {
  const { kind, x, y, x2, y2 } = element;
  if (kind === "ground") return [{ x, y }];
  if (kind === "bjt" || kind === "mosfet") {
    return [{ x, y }, { x: x2, y: y2 }, { x: x2, y: y2 + GRID * 2 }];
  }
  if (kind === "vactrol") {
    return [
      { x, y },
      { x, y: y + GRID * 2 },
      { x: x2, y: y2 },
      { x: x2, y: y2 + GRID * 2 },
    ];
  }
  return [{ x, y }, { x: x2, y: y2 }];
}

export const ENGINEERING_MULTIPLIERS = {
  "k": 1e3, "K": 1e3, "M": 1e6, "m": 1e-3, "u": 1e-6, "µ": 1e-6, "μ": 1e-6,
  "n": 1e-9, "p": 1e-12, "G": 1e9, "T": 1e12,
};

export const UNIT_ALIASES = {
  ohm: ["ohm", "ohms", "Ω", "ω"],
  v: ["v", "volt", "volts"],
  a: ["a", "amp", "amps", "ampere", "amperes"],
  f: ["f", "farad", "farads"],
  h: ["h", "henry", "henrys"],
  s: ["s", "sec", "secs", "second", "seconds"],
  "a/v²": ["a/v²", "a/v2", "a/v^2"],
};

function normalizeUnit(unit) {
  return String(unit || "").trim().toLowerCase();
}

export function parseEngineering(text, unit = null) {
  if (typeof text === "number") {
    return Number.isFinite(text) ? { ok: true, value: text } : { ok: false, error: "nonfinite number" };
  }
  if (text == null) return { ok: false, error: "empty value" };
  const raw = String(text).trim();
  if (!raw) return { ok: false, error: "empty value" };
  const match = raw.match(/^([+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?)\s*([\p{L}µμ·Ω]*)$/u);
  if (!match) return { ok: false, error: "invalid number" };
  const number = Number(match[1]);
  if (!Number.isFinite(number)) return { ok: false, error: "number must be finite" };
  const suffix = match[2] || "";
  const prefix = suffix[0] || "";
  const prefixMultiplier = ENGINEERING_MULTIPLIERS[prefix];
  let multiplier = 1;
  let rest = suffix;
  if (prefixMultiplier !== undefined) {
    multiplier = prefixMultiplier;
    rest = suffix.slice(1);
  }
  const value = number * multiplier;
  if (!Number.isFinite(value)) return { ok: false, error: "nonfinite number" };
  if (unit === null || unit === undefined || unit === "" || unit === "1") {
    return { ok: true, value };
  }
  const fieldUnit = normalizeUnit(unit);
  if (!rest) return { ok: true, value };
  const aliases = UNIT_ALIASES[fieldUnit];
  if (!aliases || !aliases.includes(rest.trim().toLowerCase())) {
    return { ok: false, error: `wrong unit (expected ${unit})` };
  }
  return { ok: true, value };
}

export function formatEngineering(value) {
  if (value === undefined || value === null || !Number.isFinite(value)) return "?";
  if (value === 0) return "0";
  const absolute = Math.abs(value);
  const table = [
    [1e12, "T"], [1e9, "G"], [1e6, "M"], [1e3, "k"], [1, ""], [1e-3, "m"], [1e-6, "µ"], [1e-9, "n"], [1e-12, "p"],
  ];
  for (const [scale, suffix] of table) {
    if (absolute >= scale) {
      const scaled = value / scale;
      return `${Number(scaled.toPrecision(3))}${suffix}`;
    }
  }
  return value.toPrecision(3);
}

export const DEFAULT_PARAMS = {
  wire: {},
  ground: {},
  resistor: { resistance_ohm: 1000 },
  voltage_source: { voltage_v: 5 },
  current_source: { current_a: 0.001 },
  capacitor: { capacitance_f: 1e-6 },
  inductor: { inductance_h: 1e-3 },
  diode: { is_a: 1e-12, emission: 1 },
  switch: { closed: 1, resistance_ohm: 1e-3 },
  bjt: { beta: 100, is_a: 1e-12, emission: 1, pnp: 0 },
  mosfet: { pnp: 0, vt: 1.5, beta: 0.02 },
  vactrol: {
    dark_resistance_ohm: 10e6,
    resistance_at_1ma_ohm: 30e3,
    response_exponent: 0.8,
    minimum_resistance_ohm: 1.5e3,
    turn_on_s: 2.5e-3,
    turn_off_s: 8.403422185645153e-3,
  },
};

function clone(elements) {
  return JSON.parse(JSON.stringify(elements));
}

export function elementBox(element) {
  const points = terminalPoints(element);
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const point of points) {
    minX = Math.min(minX, point.x);
    maxX = Math.max(maxX, point.x);
    minY = Math.min(minY, point.y);
    maxY = Math.max(maxY, point.y);
  }
  if (element.kind === "ground") {
    minX -= 18; maxX += 18; minY -= 4; maxY += 26;
  }
  const pad = 8;
  return { minX: minX - pad, minY: minY - pad, maxX: maxX + pad, maxY: maxY + pad };
}

function geometryOf(element) {
  return { x1: element.x, y1: element.y, x2: element.x2, y2: element.y2 };
}

export class CircuitDocument {
  constructor() {
    this.elements = [];
    this.synced = [];
    this.undoStack = [];
    this.redoStack = [];
    this.nextId = 1;
    this.nextNodeId = 1;
  }

  find(id) {
    return this.elements.find((element) => element.id === id);
  }

  nodesFor(kind, x, y, x2, y2) {
    const element = { kind, x, y, x2, y2 };
    return terminalPoints(element).map((point) => nodeId(point.x, point.y));
  }

  commit(change) {
    const snapshot = clone(this.elements);
    const token = { snapshot, prevRedo: this.redoStack };
    this.undoStack.push(snapshot);
    if (this.undoStack.length > 60) this.undoStack.shift();
    this.redoStack = [];
    change(this.elements);
    return token;
  }

  revertCommit(token) {
    if (!token) return false;
    const top = this.undoStack[this.undoStack.length - 1];
    if (!top || top !== token.snapshot) return false;
    this.undoStack.pop();
    this.redoStack = token.prevRedo;
    this.elements = token.snapshot;
    return true;
  }

  add(kind, x, y, x2 = x + GRID * 4, y2 = y, requestedId = null, defaultOverrides = null, explicitNodes = null) {
    const generated = `d${this.nextId++}`;
    const id = requestedId || generated;
    if (this.find(id)) return null;
    this.commit((elements) => {
      elements.push({
        id,
        kind,
        x: snap(x),
        y: snap(y),
        x2: snap(x2),
        y2: snap(y2),
        nodes: explicitNodes ? [...explicitNodes] : this.nodesFor(kind, x, y, x2, y2),
        params: { ...DEFAULT_PARAMS[kind], ...(defaultOverrides || {}) },
      });
    });
    return id;
  }

  move(id, dx, dy) {
    const before = this.find(id);
    if (!before) return;
    const nx = snap(before.x + dx);
    const ny = snap(before.y + dy);
    const nx2 = snap(before.x2 + dx);
    const ny2 = snap(before.y2 + dy);
    if (nx === before.x && ny === before.y && nx2 === before.x2 && ny2 === before.y2) return;
    this.commit((elements) => {
      const element = elements.find((candidate) => candidate.id === id);
      element.x = nx;
      element.y = ny;
      element.x2 = nx2;
      element.y2 = ny2;
    });
  }

  remove(id) {
    if (!this.find(id)) return;
    this.commit((elements) => {
      const index = elements.findIndex((element) => element.id === id);
      elements.splice(index, 1);
    });
  }

  moveSelection(ids, dx, dy) {
    const idSet = new Set(ids);
    if (!this.elements.some((element) => idSet.has(element.id))) return;
    this.commit((elements) => {
      for (const element of elements) {
        if (!idSet.has(element.id)) continue;
        element.x = snap(element.x + dx);
        element.y = snap(element.y + dy);
        element.x2 = snap(element.x2 + dx);
        element.y2 = snap(element.y2 + dy);
      }
    });
  }

  removeSelection(ids) {
    const idSet = new Set(ids);
    if (!this.elements.some((element) => idSet.has(element.id))) return false;
    this.commit((elements) => {
      for (let index = elements.length - 1; index >= 0; index -= 1) {
        if (idSet.has(elements[index].id)) elements.splice(index, 1);
      }
    });
    return true;
  }

  duplicateSelection(ids, dx = GRID * 3, dy = GRID * 3) {
    const sources = ids.map((id) => this.find(id)).filter(Boolean);
    if (!sources.length) return [];
    const nodeMap = new Map();
    const newIds = [];
    this.commit((elements) => {
      for (const element of sources) {
        const newId = `d${this.nextId++}`;
        const freshNodes = element.nodes.map((node) => {
          if (!nodeMap.has(node)) nodeMap.set(node, `n${this.nextNodeId++}`);
          return nodeMap.get(node);
        });
        newIds.push(newId);
        elements.push({
          id: newId,
          kind: element.kind,
          x: snap(element.x + dx),
          y: snap(element.y + dy),
          x2: snap(element.x2 + dx),
          y2: snap(element.y2 + dy),
          nodes: freshNodes,
          params: { ...element.params },
        });
      }
    });
    return newIds;
  }

  setParam(id, key, value) {
    const element = this.find(id);
    if (!element || element.params[key] === value) return;
    this.commit((elements) => {
      elements.find((candidate) => candidate.id === id).params[key] = value;
    });
  }

  setParams(id, values) {
    const element = this.find(id);
    if (!element) return null;
    let changed = false;
    for (const [key, value] of Object.entries(values)) {
      if (element.params[key] !== value) { changed = true; break; }
    }
    if (!changed) return null;
    return this.commit((elements) => {
      const target = elements.find((candidate) => candidate.id === id);
      Object.assign(target.params, values);
    });
  }

  restoreParams(id, params) {
    const element = this.find(id);
    if (!element) return;
    this.commit((elements) => {
      const target = elements.find((candidate) => candidate.id === id);
      Object.assign(target.params, params);
    });
  }

  undo() {
    if (!this.undoStack.length) return false;
    this.redoStack.push(clone(this.elements));
    this.elements = this.undoStack.pop();
    return true;
  }

  redo() {
    if (!this.redoStack.length) return false;
    this.undoStack.push(clone(this.elements));
    this.elements = this.redoStack.pop();
    return true;
  }

  loadElements(elements) {
    this.commit((current) => {
      current.length = 0;
      for (const element of elements) current.push(clone([element])[0]);
      this.nextId = Math.max(this.nextId, elements.length + 1);
    });
  }

  async sync(transport) {
    const before = new Map(this.synced.map((element) => [element.id, element]));
    const after = new Map(this.elements.map((element) => [element.id, element]));
    const ops = [];
    for (const element of this.synced) {
      if (!after.has(element.id)) ops.push({ op: "remove", element_id: element.id });
    }
    for (const element of this.elements) {
      const previous = before.get(element.id);
      const geometry = geometryOf(element);
      if (!previous) {
        ops.push({
          op: "add",
          element_id: element.id,
          kind: element.kind,
          node_ids: [...element.nodes],
          geometry,
        });
      } else {
        const nodesChanged = JSON.stringify(previous.nodes) !== JSON.stringify(element.nodes);
        const geometryChanged =
          previous.x !== element.x ||
          previous.y !== element.y ||
          previous.x2 !== element.x2 ||
          previous.y2 !== element.y2;
        if (nodesChanged || geometryChanged) {
          ops.push({ op: "connect", element_id: element.id, node_ids: [...element.nodes], geometry });
        }
      }
    }
    let baseline = this.synced.map((element) => ({
      id: element.id,
      kind: element.kind,
      x: element.x,
      y: element.y,
      x2: element.x2,
      y2: element.y2,
      nodes: [...element.nodes],
      params: { ...element.params },
    }));
    if (ops.length) {
      const result = await transport.send("topology_edit", {
        base_revision: transport.revision,
        ops,
      });
      if (!result.ok) {
        this.synced = baseline;
        return result;
      }
      baseline = this.elements.map((element) => {
        const previous = before.get(element.id);
        return {
          id: element.id,
          kind: element.kind,
          nodes: [...element.nodes],
          params: previous ? { ...previous.params } : {},
        };
      });
    }
    const baselineMap = new Map(baseline.map((element) => [element.id, element]));
    for (const element of this.elements) {
      const previous = baselineMap.get(element.id);
      const changed = {};
      for (const [key, value] of Object.entries(element.params)) {
        if (previous && previous.params[key] === value) continue;
        changed[key] = value;
      }
      if (!Object.keys(changed).length) continue;
      const result = await transport.send("parameter_edit", {
        base_revision: transport.revision,
        element_id: element.id,
        params: changed,
      });
      if (!result.ok) {
        this.synced = baseline;
        return result;
      }
    }
    this.synced = clone(this.elements);
    return { ok: true };
  }

  resetSynced() {
    this.synced = clone(this.elements);
    this.undoStack.length = 0;
    this.redoStack.length = 0;
  }
}
