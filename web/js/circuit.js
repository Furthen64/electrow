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
  voltage_rail: 1,
  variable_rail: 1,
  clock_source: 1,
  sine_source: 2,
  square_source: 2,
  triangle_source: 2,
  sawtooth_source: 2,
  pulse_source: 2,
  sweep_source: 1,
  am_source: 1,
  fm_source: 1,
  noise_source: 1,
  current_source: 2,
  capacitor: 2,
  inductor: 2,
  potentiometer: 3,
  diode: 2,
  led: 2,
  zener: 2,
  tunnel_diode: 2,
  diac: 2,
  varactor: 2,
  switch: 2,
  switch_spdt: 3,
  switch_dpdt: 6,
  relay_coil: 2,
  relay_contact: 3,
  relay_spdt: 5,
  bjt: 3,
  jfet: 3,
  darlington: 3,
  scr: 3,
  triac: 3,
  unijunction: 3,
  triode: 3,
  mosfet: 3,
  mosfet_body: 4,
  vactrol: 4,
  transformer: 4,
  tapped_transformer: 5,
  custom_transformer: 4,
  transmission_line: 4,
};

export function transformerPosts(element) {
  const { x, y, x2, y2 } = element;
  const flags = element.geometry?.flags ?? element.flags ?? 0;
  const vertical = (flags & 8) !== 0;
  const flip = (flags & 16) !== 0 ? -1 : 1;
  const dsign = y === y2 ? Math.sign(x2 - x) : Math.sign(y2 - y);
  const first = { x, y };
  const second = vertical ? { x, y: y2 } : { x: x2, y };
  if (first.x === second.x && first.y === second.y) return [first, second, first, second];
  const magnitude = vertical
    ? Math.max(32, Math.abs(x2 - x))
    : Math.max(32, Math.abs(y2 - y));
  const width = vertical ? -magnitude : magnitude;
  const offset = -dsign * width * flip;
  const gx = second.y - first.y;
  const gy = first.x - second.x;
  const length = Math.hypot(gx, gy) || 1;
  const at = (f) => ({
    x: Math.floor(first.x * (1 - f) + second.x * f + offset * gx / length + 0.48),
    y: Math.floor(first.y * (1 - f) + second.y * f + offset * gy / length + 0.48),
  });
  return [first, second, at(0), at(1)];
}

export function parseCustomWindingDescription(description) {
  const source = String(description || "");
  if (!source || source.length > 512) return null;
  const ratios = [];
  const separators = [];
  let token = "";
  const flush = (separator = null) => {
    const ratio = Number(token.trim());
    if (!token.trim() || !Number.isFinite(ratio) || ratio === 0 || Math.abs(ratio) > 1e6) return false;
    ratios.push(ratio);
    if (separator !== null) separators.push(separator);
    token = "";
    return true;
  };
  for (const character of source) {
    if ([",", "+", ":"].includes(character) && !(character === "+" && /[eE]$/.test(token))) {
      if (!flush(character)) return null;
    } else {
      token += character;
    }
  }
  if (!flush() || ratios.length < 2 || ratios.length > 16 || separators.length + 1 !== ratios.length) return null;
  const colon = separators.indexOf(":");
  if (colon < 0 || colon !== separators.lastIndexOf(":") || colon >= ratios.length - 1) return null;
  let nextNode = 0;
  const windings = ratios.map((ratio, index) => {
    const nodeA = index > 0 && separators[index - 1] === "+" ? nextNode - 1 : nextNode;
    const nodeB = nodeA + 1;
    nextNode = nodeB + 1;
    return { ratio, nodeA, nodeB, primary: index <= colon };
  });
  if (nextNode > 32) return null;
  return { windings, nodeCount: nextNode, separators };
}

export function customTransformerTerminalNames(description) {
  const parsed = parseCustomWindingDescription(description);
  if (!parsed) return [];
  const names = Array.from({ length: parsed.nodeCount }, () => []);
  let primary = 0;
  let secondary = 0;
  for (const winding of parsed.windings) {
    const name = winding.primary ? `primary${++primary}` : `secondary${++secondary}`;
    names[winding.nodeA].push(`${name}_a`);
    names[winding.nodeB].push(`${name}_b`);
  }
  return names.map((parts) => parts.join("/"));
}

function offsetPoint(start, end, fraction, offset) {
  const dx = end.x - start.x;
  const dy = end.y - start.y;
  const length = Math.hypot(dx, dy) || 1;
  return {
    x: Math.floor(start.x * (1 - fraction) + end.x * fraction - dy * offset / length + 0.48),
    y: Math.floor(start.y * (1 - fraction) + end.y * fraction + dx * offset / length + 0.48),
  };
}

export function tappedTransformerPosts(element) {
  const start = { x: element.x, y: element.y };
  const end = { x: element.x2, y: element.y2 };
  const flags = element.geometry?.flags ?? element.flags ?? 0;
  const flip = (flags & 1) !== 0 ? -1 : 1;
  return [
    start,
    offsetPoint(start, end, 0, 64 * flip),
    end,
    offsetPoint(start, end, 1, 32 * flip),
    offsetPoint(start, end, 1, 64 * flip),
  ];
}

export function customTransformerPosts(element) {
  const parsed = parseCustomWindingDescription(element.winding_description || "1:1");
  if (!parsed) return [];
  const points = new Array(parsed.nodeCount);
  for (const primary of [true, false]) {
    const windings = parsed.windings.filter((winding) => winding.primary === primary);
    const groupSeparators = windings.slice(0, -1).map((winding, index) => {
      const sourceIndex = parsed.windings.indexOf(winding);
      return parsed.separators[sourceIndex];
    });
    const height = windings.length * 32 + groupSeparators.filter((separator) => separator === ",").length * 16;
    let cursor = (primary ? element.y : element.y2 ?? element.y) - height / 2;
    const x = primary ? element.x : element.x2;
    for (let index = 0; index < windings.length; index += 1) {
      const winding = windings[index];
      points[winding.nodeA] = { x, y: cursor };
      points[winding.nodeB] = { x, y: cursor + 32 };
      const sourceIndex = parsed.windings.indexOf(winding);
      cursor += parsed.separators[sourceIndex] === "+" ? 32 : 48;
    }
  }
  return points;
}

export function transmissionLinePosts(element) {
  const start = { x: element.x, y: element.y };
  const end = { x: element.x2, y: element.y2 };
  const width = Math.max(1, Number(element.params?.width ?? 32));
  return [
    offsetPoint(start, end, 0, width),
    offsetPoint(start, end, 1, width),
    start,
    end,
  ];
}

export function terminalPoints(element) {
  const { kind, x, y, x2, y2 } = element;
  if (kind === "ground") return [{ x, y }];
  if (kind === "potentiometer") {
    // The control moves along the symbol; the electrical post stays fixed.
    const offset = Number(element.params?.wiper_pin_offset ?? 0);
    const wiper = offset === 0
      ? { x: snap((x + x2) / 2), y: snap((y + y2) / 2) }
      : offsetPoint({ x, y }, { x: x2, y: y2 }, 0.5, offset);
    return [{ x, y }, { x: x2, y: y2 }, wiper];
  }
  if (kind === "relay_coil") return [{ x, y }, { x, y: y + GRID * 2 }];
  if (kind === "relay_contact") return [
    { x, y }, { x: x2, y: y2 - GRID }, { x: x2, y: y2 + GRID },
  ];
  if (kind === "switch_spdt") return [
    { x, y }, { x: x2, y: y2 - GRID }, { x: x2, y: y2 + GRID },
  ];
  if (kind === "switch_dpdt") return [
    { x, y: y - GRID }, { x: x + GRID * 2, y: y - GRID * 2 }, { x: x + GRID * 2, y },
    { x: x2, y: y + GRID }, { x: x2 - GRID * 2, y: y }, { x: x2 - GRID * 2, y: y + GRID * 2 },
  ];
  if (kind === "relay_spdt") return [
    { x, y }, { x, y: y + GRID * 2 }, { x: x2, y: y2 },
    { x: x2, y: y2 - GRID }, { x: x2, y: y2 + GRID },
  ];
  if (
    kind === "voltage_rail" || kind === "variable_rail" || kind === "clock_source" ||
    kind === "sweep_source" || kind === "am_source" || kind === "fm_source" || kind === "noise_source"
  ) {
    return [{ x, y }];
  }
  if (kind === "bjt" || kind === "jfet" || kind === "darlington" || kind === "mosfet" || kind === "unijunction" || kind === "triode") {
    return [{ x, y }, { x: x2, y: y2 }, { x: x2, y: y2 + GRID * 2 }];
  }
  if (kind === "scr" || kind === "triac" || kind === "unijunction" || kind === "triode") return [{ x, y }, { x: x2, y: y2 }, { x: x2, y: y2 + GRID * 2 }];
  if (kind === "mosfet_body") {
    return [
      { x, y },
      { x: x2, y: y2 },
      { x: x2, y: y2 + GRID * 2 },
      { x: x2 + GRID, y: y2 + GRID },
    ];
  }
  if (kind === "vactrol") {
    return [
      { x, y },
      { x, y: y + GRID * 2 },
      { x: x2, y: y2 },
      { x: x2, y: y2 + GRID * 2 },
    ];
  }
  if (kind === "transformer") return transformerPosts(element);
  if (kind === "tapped_transformer") return tappedTransformerPosts(element);
  if (kind === "custom_transformer") return customTransformerPosts(element);
  if (kind === "transmission_line") return transmissionLinePosts(element);
  return [{ x, y }, { x: x2, y: y2 }];
}

export const ENGINEERING_MULTIPLIERS = {
  "k": 1e3, "K": 1e3, "M": 1e6, "m": 1e-3, "u": 1e-6, "µ": 1e-6, "μ": 1e-6,
  "n": 1e-9, "p": 1e-12, "G": 1e9, "T": 1e12,
};

export const UNIT_ALIASES = {
  ohm: ["ohm", "ohms", "Ω", "ω"],
  hz: ["hz", "hertz"],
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
  voltage_rail: { voltage_v: 5 },
  variable_rail: { min_voltage_v: 0, max_voltage_v: 5, voltage_v: 5 },
  clock_source: { amplitude_v: 2.5, frequency_hz: 100, bias_v: 2.5, phase_rad: 0, duty_cycle: 0.5 },
  sine_source: { amplitude_v: 5, frequency_hz: 100, bias_v: 0, phase_rad: 0 },
  square_source: { amplitude_v: 5, frequency_hz: 100, bias_v: 0, phase_rad: 0, duty_cycle: 0.5 },
  triangle_source: { amplitude_v: 5, frequency_hz: 100, bias_v: 0, phase_rad: 0 },
  sawtooth_source: { amplitude_v: 5, frequency_hz: 100, bias_v: 0, phase_rad: 0 },
  pulse_source: { amplitude_v: 5, frequency_hz: 1000, bias_v: 0, phase_rad: 0, pulse_width_s: 0.0005 },
  sweep_source: { min_frequency_hz: 20, max_frequency_hz: 4000, amplitude_v: 5, sweep_time_s: 0.1, logarithmic: 0, bidirectional: 1 },
  am_source: { carrier_frequency_hz: 1000, signal_frequency_hz: 40, amplitude_v: 5 },
  fm_source: { carrier_frequency_hz: 800, signal_frequency_hz: 40, amplitude_v: 5, deviation_hz: 200 },
  noise_source: { amplitude_v: 5, bias_v: 0, noise_seed: 1 },
  current_source: { current_a: 0.001, max_voltage_v: 0 },
  capacitor: { capacitance_f: 1e-6, polarized: 0, max_reverse_voltage_v: 1 },
  inductor: { inductance_h: 1e-3 },
  diode: { is_a: 1e-12, emission: 1 },
  led: { is_a: 93.2e-12, emission: 3.73, color_r: 1, color_g: 0, color_b: 0, max_brightness_current_a: 0.01 },
  zener: { is_a: 1.7143528192808883e-7, emission: 2, breakdown_v: 5.6 },
  tunnel_diode: {},
  diac: {},
  varactor: { capacitance_f: 1e-10, junction_voltage_v: 0.7, grading_coefficient: 0.5, initial_voltage_v: 0 },
  switch: { closed: 1, resistance_ohm: 1e-3 },
  switch_spdt: { position: 0, resistance_ohm: 1e-3 },
  switch_dpdt: { position: 0, resistance_ohm: 1e-3, make_before_break: 0 },
  relay_coil: { resistance_ohm: 1000, inductance_h: 0.1, pickup_current_a: 0.02, dropout_current_a: 0.01 },
  relay_contact: { resistance_ohm: 1e-3 },
  relay_spdt: { resistance_ohm: 1000, inductance_h: 0.1, pickup_current_a: 0.02, dropout_current_a: 0.01, contact_resistance_ohm: 1e-3 },
  bjt: { beta: 100, is_a: 1e-12, emission: 1, pnp: 0 },
  jfet: { idss_a: 0.01, pinch_off_v: 4, p_channel: 0 },
  darlington: { beta: 10000, is_a: 1e-12, emission: 1, pnp: 0 },
  scr: {
    gate_trigger_current_a: 1e-3,
    gate_forward_voltage_v: 0.6,
    gate_resistance_ohm: 100,
    holding_current_a: 5e-3,
    on_voltage_v: 1,
    on_resistance_ohm: 1,
    off_conductance_s: 1e-9,
  },
  triac: {
    gate_trigger_current_a: 1e-3,
    gate_forward_voltage_v: 0.6,
    gate_resistance_ohm: 100,
    holding_current_a: 5e-3,
    on_voltage_v: 1,
    on_resistance_ohm: 1,
    off_conductance_s: 1e-9,
  },
  unijunction: {
    intrinsic_standoff_ratio: 0.6,
    interbase_resistance_ohm: 10000,
    peak_voltage_offset_v: 0.6,
    valley_voltage_v: 1.5,
    valley_current_a: 1e-3,
    on_resistance_ohm: 100,
    off_conductance_s: 1e-9,
  },
  triode: { amplification_factor: 20, perveance_a_per_v_3_2: 2e-5 },
  mosfet: { pnp: 0, vt: 1.5, beta: 0.02, body_diode: 0, max_vds_v: 0, max_id_a: 0 },
  mosfet_body: { pnp: 0, vt: 1.5, beta: 0.02, body_diode: 1, max_vds_v: 0, max_id_a: 0 },
  transformer: {
    inductance_h: 1e-3,
    turns_ratio: 1,
    coupling_coefficient: 0.999,
    reverse_polarity: 0,
    backward_euler: 0,
    initial_primary_current_a: 0,
    initial_secondary_current_a: 0,
  },
  tapped_transformer: {
    inductance_h: 1e-3,
    turns_ratio: 1,
    coupling_coefficient: 0.999,
    backward_euler: 0,
  },
  custom_transformer: {
    inductance_h: 1e-3,
    coupling_coefficient: 0.999,
    backward_euler: 0,
  },
  transmission_line: {
    delay_s: 1e-3,
    characteristic_impedance_ohm: 75,
    width: 32,
  },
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

// Orthogonal route between two posts: straight if axis-aligned, otherwise an
// L-route (horizontal first). Returns grid-snapped points.
export function routeOrthogonal(sx, sy, ex, ey) {
  const start = { x: snap(sx), y: snap(sy) };
  const end = { x: snap(ex), y: snap(ey) };
  if (start.x === end.x || start.y === end.y) return [start, end];
  return [start, { x: end.x, y: start.y }, end];
}

// Is snapped integer point P strictly inside segment a->b (not at its ends)?
export function pointOnWireBody(px, py, a, b) {
  const minX = Math.min(a.x, b.x);
  const maxX = Math.max(a.x, b.x);
  const minY = Math.min(a.y, b.y);
  const maxY = Math.max(a.y, b.y);
  if (px < minX || px > maxX || py < minY || py > maxY) return false;
  if ((px === a.x && py === a.y) || (px === b.x && py === b.y)) return false;
  // collinearity (integer grid, axis-aligned or diagonal wires)
  const cross = (b.x - a.x) * (py - a.y) - (b.y - a.y) * (px - a.x);
  return cross === 0;
}

export const TERMINAL_SWAP_PAIRS = {
  wire: [[0, 1]],
  resistor: [[0, 1]],
  voltage_source: [[0, 1]],
  sine_source: [[0, 1]],
  square_source: [[0, 1]],
  triangle_source: [[0, 1]],
  sawtooth_source: [[0, 1]],
  pulse_source: [[0, 1]],
  current_source: [[0, 1]],
  capacitor: [[0, 1]],
  inductor: [[0, 1]],
  diode: [[0, 1]],
  led: [[0, 1]],
  zener: [[0, 1]],
  tunnel_diode: [[0, 1]],
  diac: [[0, 1]],
  varactor: [[0, 1]],
  switch: [[0, 1]],
  bjt: [[1, 2]],
  jfet: [[1, 2]],
  darlington: [[1, 2]],
  scr: [[0, 1]],
  triac: [[0, 1]],
  mosfet: [[1, 2]],
  mosfet_body: [[1, 2]],
  vactrol: [[0, 1], [2, 3]],
  transformer: [[0, 2], [1, 3]],
  tapped_transformer: [[0, 1], [2, 4]],
  transmission_line: [[0, 2], [1, 3]],
};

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
  return { x1: element.x, y1: element.y, x2: element.x2, y2: element.y2, flags: element.flags ?? element.geometry?.flags ?? 0 };
}

function pushWire(elements, doc, a, b, na, nb) {
  if (a.x === b.x && a.y === b.y) return;
  elements.push({
    id: `d${doc.nextId++}`,
    kind: "wire",
    x: a.x, y: a.y, x2: b.x, y2: b.y,
    nodes: [na, nb],
    _nodeOverrides: { 0: na, 1: nb },
    params: {},
  });
}

function splitWireInArray(elements, id, px, py, junction, freshId) {
  const index = elements.findIndex((candidate) => candidate.id === id);
  if (index < 0) return null;
  const element = elements[index];
  if (element.kind !== "wire") return null;
  const a = { x: element.x, y: element.y };
  const b = { x: element.x2, y: element.y2 };
  if (!pointOnWireBody(px, py, a, b)) return null;
  const p = { x: px, y: py };
  const nodeA = element.nodes[0];
  const nodeB = element.nodes[1];
  const first = { ...element, x2: p.x, y2: p.y, nodes: [nodeA, junction], params: { ...element.params } };
  const second = { ...element, id: freshId(), x: p.x, y: p.y, x2: element.x2, y2: element.y2, nodes: [junction, nodeB], params: { ...element.params } };
  // only the original first post keeps its explicit node; the far post keeps
  // its explicit node; both halves re-derive the junction slot from geometry.
  first._nodeOverrides = { 0: nodeA };
  second._nodeOverrides = { 1: nodeB };
  // reuse original id for the first half; second half gets a fresh id
  elements.splice(index, 1, first, second);
  return junction;
}

// Resolve which node id a wire endpoint at snapped point `p` should use.
function resolveJunctionNode(elements, p, preferred, freshId) {
  // existing post at p?
  for (const element of elements) {
    const points = terminalPoints(element);
    for (let i = 0; i < points.length; i += 1) {
      if (points[i].x === p.x && points[i].y === p.y && element.nodes?.[i]) return element.nodes[i];
    }
  }
  // wire body through p? split it, share a position-derived junction
  const wire = elements.find((element) =>
    element.kind === "wire" &&
    pointOnWireBody(p.x, p.y, { x: element.x, y: element.y }, { x: element.x2, y: element.y2 }));
  if (wire) return splitWireInArray(elements, wire.id, p.x, p.y, nodeId(p.x, p.y), freshId);
  return preferred || nodeId(p.x, p.y);
}

export function movePostGeometry(element, postIndex, nx, ny) {
  const kind = element.kind;
  if (kind === "ground") {
    element.x = nx;
    element.y = ny;
    return;
  }
  if (kind === "bjt" || kind === "jfet" || kind === "darlington" || kind === "mosfet" || kind === "scr" || kind === "triac" || kind === "unijunction" || kind === "triode") {
    if (postIndex === 0) { element.x = nx; element.y = ny; }
    else if (postIndex === 1) { element.x2 = nx; element.y2 = ny; }
    else { element.x2 = nx; element.y2 = ny - GRID * 2; }
    return;
  }
  if (kind === "mosfet_body") {
    if (postIndex === 0) { element.x = nx; element.y = ny; }
    else if (postIndex === 1) { element.x2 = nx; element.y2 = ny; }
    else if (postIndex === 2) { element.x2 = nx; element.y2 = ny - GRID * 2; }
    else { element.x2 = nx - GRID; element.y2 = ny - GRID; }
    return;
  }
  if (kind === "vactrol") {
    if (postIndex === 0) { element.x = nx; element.y = ny; }
    else if (postIndex === 1) { element.x = nx; element.y = ny - GRID * 2; }
    else if (postIndex === 2) { element.x2 = nx; element.y2 = ny; }
    else { element.x2 = nx; element.y2 = ny - GRID * 2; }
    return;
  }
  if (postIndex === 0) { element.x = nx; element.y = ny; }
  else { element.x2 = nx; element.y2 = ny; }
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
    const before = new Map(this.elements.map((element) => [element.id, terminalPoints(element)]));
    const snapshot = clone(this.elements);
    const token = { snapshot, prevRedo: this.redoStack };
    this.undoStack.push(snapshot);
    if (this.undoStack.length > 60) this.undoStack.shift();
    this.redoStack = [];
    change(this.elements);
    for (const element of this.elements) {
      const overrides = element._nodeOverrides;
      if (!overrides) continue;
      if (!before.has(element.id)) continue;
      const prev = before.get(element.id);
      const current = terminalPoints(element);
      for (const key of Object.keys(overrides)) {
        const index = Number(key);
        const prevPoint = prev ? prev[index] : null;
        const currentPoint = current[index];
        if (!prevPoint || !currentPoint) { delete overrides[key]; continue; }
        if (currentPoint.x !== prevPoint.x || currentPoint.y !== prevPoint.y) delete overrides[key];
      }
      if (!Object.keys(overrides).length) delete element._nodeOverrides;
    }
    this.reconcileNodes();
    return token;
  }

  // Connectivity follows geometry: every terminal post's node id is derived
  // from its snapped position, shared by posts occupying the same point.
  // Deliberate swap-terminal overrides on specific slots are preserved.
  reconcileNodes() {
    for (const element of this.elements) {
      const points = terminalPoints(element);
      const overrides = element._nodeOverrides || {};
      element.nodes = points.map((point, index) => {
        const override = overrides[index];
        if (override !== undefined) return override;
        return nodeId(point.x, point.y);
      });
    }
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
      const element = {
        id,
        kind,
        x: snap(x),
        y: snap(y),
        x2: snap(x2),
        y2: snap(y2),
        nodes: explicitNodes ? [...explicitNodes] : this.nodesFor(kind, x, y, x2, y2),
        params: { ...DEFAULT_PARAMS[kind], ...(defaultOverrides || {}) },
        ...(kind === "custom_transformer" ? { winding_description: "1:1" } : {}),
      };
      if (explicitNodes && explicitNodes.length) {
        const overrides = {};
        explicitNodes.forEach((node, index) => { overrides[index] = node; });
        element._nodeOverrides = overrides;
      }
      elements.push(element);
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
    return this.insertCopies(sources, dx, dy);
  }

  // Deep-cloned snapshot of elements, safe to stash on a clipboard.
  cloneSelection(ids) {
    const sources = ids.map((id) => this.find(id)).filter(Boolean);
    return clone(sources);
  }

  // Paste copies with fresh element IDs and fresh node IDs for terminals;
  // internal connections between pasted elements are preserved, connections
  // to elements outside the pasted set are not reconnected. One undo action.
  insertCopies(sources, dx = GRID * 3, dy = GRID * 3) {
    const copies = clone(sources || []).filter((element) => element && element.id);
    if (!copies.length) return [];
    const nodeMap = new Map();
    const newIds = [];
    this.commit((elements) => {
      for (const element of copies) {
        const newId = `d${this.nextId++}`;
        const freshNodes = (element.nodes || []).map((node) => {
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
          params: { ...(element.params || {}) },
          ...(element.winding_description
            ? { winding_description: element.winding_description }
            : {}),
        });
      }
    });
    return newIds;
  }

  // Rotate selected elements `degrees` (screen-clockwise) around each element's
  // own center, snapped to the grid. Pin order is unchanged; position-derived
  // connectivity updates with the terminal geometry. One undo action.
  rotateSelection(ids, degrees = 90) {
    const idSet = new Set(ids);
    const radians = (degrees * Math.PI) / 180;
    const cos = Math.round(Math.cos(radians));
    const sin = Math.round(Math.sin(radians));
    if (!this.elements.some((element) => idSet.has(element.id))) return null;
    return this.commit((elements) => {
      for (const element of elements) {
        if (!idSet.has(element.id)) continue;
        const cx = (element.x + element.x2) / 2;
        const cy = (element.y + element.y2) / 2;
        const x1 = element.x;
        const y1 = element.y;
        const x2 = element.x2;
        const y2 = element.y2;
        element.x = snap(cx + (x1 - cx) * cos - (y1 - cy) * sin);
        element.y = snap(cy + (x1 - cx) * sin + (y1 - cy) * cos);
        element.x2 = snap(cx + (x2 - cx) * cos - (y2 - cy) * sin);
        element.y2 = snap(cy + (x2 - cx) * sin + (y2 - cy) * cos);
      }
    });
  }

  // Mirror selected elements across their own center. axis "horizontal" flips
  // left/right, "vertical" flips top/bottom. Pin order is unchanged;
  // position-derived connectivity updates with the terminal geometry.
  // One undo action.
  mirrorSelection(ids, axis = "horizontal") {
    const idSet = new Set(ids);
    if (!this.elements.some((element) => idSet.has(element.id))) return null;
    return this.commit((elements) => {
      for (const element of elements) {
        if (!idSet.has(element.id)) continue;
        if (axis === "vertical") {
          const cy = (element.y + element.y2) / 2;
          const y1 = element.y;
          const y2 = element.y2;
          element.y = snap(2 * cy - y1);
          element.y2 = snap(2 * cy - y2);
        } else {
          const cx = (element.x + element.x2) / 2;
          const x1 = element.x;
          const x2 = element.x2;
          element.x = snap(2 * cx - x1);
          element.x2 = snap(2 * cx - x2);
        }
      }
    });
  }

  // Swap the node ids occupying two terminal slots (2-post swap for 2-post
  // elements; correct pairings for multi-post devices). Pin slots, names and
  // order are unchanged; only which node connects to each pin changes.
  swapTerminals(id, pairs = null) {
    const element = this.find(id);
    if (!element) return null;
    const list = pairs || TERMINAL_SWAP_PAIRS[element.kind] || [[0, element.nodes.length - 1]];
    const valid = list.filter(([a, b]) =>
      Number.isInteger(a) && Number.isInteger(b) && a !== b &&
      a >= 0 && b >= 0 && a < element.nodes.length && b < element.nodes.length);
    if (!valid.length) return null;
    return this.commit((elements) => {
      const target = elements.find((candidate) => candidate.id === id);
      const overrides = (target._nodeOverrides || {});
      for (const [a, b] of valid) {
        const tmp = target.nodes[a];
        target.nodes[a] = target.nodes[b];
        target.nodes[b] = tmp;
        overrides[a] = target.nodes[a];
        overrides[b] = target.nodes[b];
      }
      target._nodeOverrides = overrides;
    });
  }

  // Move one terminal post to (x, y) snapped to the grid, updating element
  // geometry (including derived posts) and following wire endpoints that share
  // the old node id. Other terminals stay in place and may disconnect.
  // One undo action.
  movePost(id, postIndex, x, y) {
    const element = this.find(id);
    if (!element || !Number.isInteger(postIndex)) return null;
    if (postIndex < 0 || postIndex >= element.nodes.length) return null;
    const nx = snap(x);
    const ny = snap(y);
    return this.commit((elements) => {
      const target = elements.find((candidate) => candidate.id === id);
      movePostGeometry(target, postIndex, nx, ny);
    });
  }

  freshNode() {
    return `n${this.nextNodeId++}`;
  }

  // ---- Task 13.4 wires ----

  // Split a wire at a snapped grid point strictly inside it into two wires
  // sharing one node (junction). `sharedNode` reuses an existing node id;
  // otherwise a fresh one is created. One undo action.
  splitWireAtPoint(id, px, py, sharedNode = null) {
    const element = this.find(id);
    if (!element || element.kind !== "wire") return null;
    const nx = snap(px);
    const ny = snap(py);
    const a = { x: element.x, y: element.y };
    const b = { x: element.x2, y: element.y2 };
    if (!pointOnWireBody(nx, ny, a, b)) return null;
    const junction = sharedNode || nodeId(nx, ny);
    const token = this.commit((elements) => {
      splitWireInArray(elements, id, nx, ny, junction, () => `d${this.nextId++}`);
    });
    return { token, node: junction };
  }

  // Wire with junction semantics, one undo:
  // - endpoints snapped to an existing post reuse that node;
  // - an endpoint landing on a wire body splits that wire and shares a node;
  // - crossings without a junction stay disconnected.
  // `routed` synthesizes an orthogonal L-route (two segments + shared junction).
  addWireWithJunctions(start, end, nodeStart = null, nodeEnd = null, routed = false) {
    const s = { x: snap(start.x), y: snap(start.y) };
    const e = { x: snap(end.x), y: snap(end.y) };
    if (s.x === e.x && s.y === e.y) return null;
    return this.commit((elements) => {
      const freshId = () => `d${this.nextId++}`;
      const startNode = resolveJunctionNode(elements, s, nodeStart, freshId);
      const endNode = resolveJunctionNode(elements, e, nodeEnd, freshId);
      if (routed && s.x !== e.x && s.y !== e.y) {
        const corner = { x: e.x, y: s.y };
        const junction = nodeId(corner.x, corner.y);
        pushWire(elements, this, s, corner, startNode, junction);
        pushWire(elements, this, corner, e, junction, endNode);
      } else {
        pushWire(elements, this, s, e, startNode, endNode);
      }
    });
  }

  // Row/column/whole-circuit drag variants of moveSelection (one undo).
  moveRow(ids, dx, dy = 0) { return this.moveMode(ids, dx, dy, "row"); }
  moveColumn(ids, dx, dy = 0) { return this.moveMode(ids, dx, dy, "column"); }
  moveAll(dx, dy) { return this.moveMode(null, dx, dy, "all"); }

  moveMode(ids, dx, dy, mode) {
    let targets;
    if (mode === "all") {
      targets = new Set(this.elements.map((element) => element.id));
    } else {
      const seeds = (ids || []).filter((id) => this.find(id));
      if (!seeds.length) return null;
      targets = new Set(seeds);
      const seedSet = new Set(seeds);
      if (mode === "row" || mode === "column") {
        // row: elements sharing any seed's row (y); column: sharing any seed's column (x)
        const keys = new Set();
        for (const id of seeds) {
          const element = this.find(id);
          keys.add(mode === "row" ? element.y : element.x);
        }
        for (const element of this.elements) {
          if (seedSet.has(element.id)) continue;
          if (keys.has(mode === "row" ? element.y : element.x)) targets.add(element.id);
        }
      }
    }
    if (!targets.size) return null;
    return this.commit((elements) => {
      for (const element of elements) {
        if (!targets.has(element.id)) continue;
        element.x = snap(element.x + dx);
        element.y = snap(element.y + dy);
        element.x2 = snap(element.x2 + dx);
        element.y2 = snap(element.y2 + dy);
      }
    });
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

  setWindingDescription(id, description) {
    const element = this.find(id);
    if (!element || element.kind !== "custom_transformer") return null;
    const parsed = parseCustomWindingDescription(description);
    if (!parsed) return null;
    if (element.winding_description === description) return null;
    return this.commit((elements) => {
      const target = elements.find((candidate) => candidate.id === id);
      target.winding_description = description;
      delete target._nodeOverrides;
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
      for (const element of elements) {
        const loaded = clone([element])[0];
        if (loaded.nodes?.length) {
          loaded._nodeOverrides = { ...loaded._nodeOverrides };
          loaded.nodes.forEach((node, index) => { loaded._nodeOverrides[index] = node; });
        }
        current.push(loaded);
      }
      let maxId = 0;
      for (const element of elements) {
        const match = /^d(\d+)$/.exec(element.id || "");
        if (match) maxId = Math.max(maxId, Number(match[1]));
      }
      this.nextId = Math.max(this.nextId, maxId + 1, elements.length + 1);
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
      const windingChanged = element.kind === "custom_transformer" &&
        previous?.winding_description !== element.winding_description;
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
          previous.y2 !== element.y2 ||
          (previous.flags ?? 0) !== (element.flags ?? 0);
        if ((nodesChanged || geometryChanged) && windingChanged) {
          if (geometryChanged) {
            ops.push({ op: "connect", element_id: element.id, node_ids: [...previous.nodes], geometry });
          }
        } else if (nodesChanged || geometryChanged) {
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
      winding_description: element.winding_description,
    }));
    if (ops.length) {
      const result = await transport.send("topology_edit", {
        base_revision: transport.revision,
        ops,
      });
      if (!result.ok) {
        // Engine did not accept this gesture; keep the document optimistic and
        // claim nothing about it. Callers with a gesture token revert via revertCommit.
        this.synced = baseline;
        return result;
      }
      baseline = this.elements.map((element) => {
        const previous = before.get(element.id);
        const windingChanged = element.kind === "custom_transformer" &&
          previous?.winding_description !== element.winding_description;
        return {
          id: element.id,
          kind: element.kind,
          nodes: [...(windingChanged && previous ? previous.nodes : element.nodes)],
          winding_description: !previous
            ? undefined
            : windingChanged
              ? previous.winding_description
              : element.winding_description,
          params: previous ? { ...previous.params } : {},
        };
      });
    }
    const baselineMap = new Map(baseline.map((element) => [element.id, element]));
    const succeededParams = new Map();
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
        // Only report the parameter edits that actually landed in the engine.
        this.synced = baseline.map((element) => {
          const succeeded = succeededParams.get(element.id);
          if (!succeeded) return element;
          return { ...element, params: { ...element.params, ...succeeded } };
        });
        return result;
      }
      succeededParams.set(element.id, changed);
    }
    for (const element of this.elements) {
      if (element.kind !== "custom_transformer") continue;
      const previous = baselineMap.get(element.id);
      if (!previous || previous.winding_description === element.winding_description) continue;
      const result = await transport.send("winding_description_edit", {
        base_revision: transport.revision,
        element_id: element.id,
        winding_description: element.winding_description,
        nodes: [...element.nodes],
      });
      if (!result.ok) {
        this.synced = baseline.map((item) => {
          const succeeded = succeededParams.get(item.id);
          return succeeded ? { ...item, params: { ...item.params, ...succeeded } } : item;
        });
        return result;
      }
      previous.nodes = [...element.nodes];
      previous.winding_description = element.winding_description;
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
