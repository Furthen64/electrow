import {
  GRID,
  parseCustomWindingDescription,
  terminalPoints,
  transformerPosts,
} from "./circuit.js";
const COLORS = {
  wire: "#93a4bb",
  resistor: "#e7c56a",
  voltage_source: "#7ad7ff",
  voltage_rail: "#7ad7ff",
  variable_rail: "#7ad7ff",
  clock_source: "#7ad7ff",
  sweep_source: "#7ad7ff",
  am_source: "#7ad7ff",
  fm_source: "#7ad7ff",
  noise_source: "#7ad7ff",
  current_source: "#ff9ecb",
  controlled_source: "#c5a6ff",
  capacitor: "#a8e6a1",
  inductor: "#c3a6ff",
  diode: "#ffb07a",
  led: "#ff6b6b",
  zener: "#ffcf70",
  tunnel_diode: "#ffb07a",
  varactor: "#ffb07a",
  diac: "#ffb07a",
  triac: "#ffb07a",
  unijunction: "#8fd0b7",
  triode: "#8fd0b7",
  switch: "#d6dee9",
  relay_coil: "#b9a7ff",
  relay_contact: "#b9a7ff",
  analog_switch: "#87d8c6",
  relay_spdt: "#b9a7ff",
  ground: "#9fb0c3",
  bjt: "#8fd0b7",
  jfet: "#8fd0b7",
  darlington: "#8fd0b7",
  scr: "#ffb07a",
  mosfet: "#b9a7ff",
  vactrol: "#f0a6c8",
  transformer: "#c3a6ff",
  tapped_transformer: "#c3a6ff",
  custom_transformer: "#c3a6ff",
  transmission_line: "#83d6d1",
};

function endpoints(element) {
  return [element.x, element.y, element.x2, element.y2];
}

function angle(element) {
  return Math.atan2(element.y2 - element.y, element.x2 - element.x);
}

function line(ctx, x1, y1, x2, y2, width = 2, color = null) {
  if (color === null) color = readVar("--lead", "#8fa2b8");
  ctx.beginPath();
  ctx.moveTo(x1, y1);
  ctx.lineTo(x2, y2);
  ctx.lineWidth = width;
  ctx.strokeStyle = color;
  ctx.stroke();
}

function circle(ctx, x, y, radius, color) {
  ctx.beginPath();
  ctx.arc(x, y, radius, 0, Math.PI * 2);
  ctx.lineWidth = 2;
  ctx.strokeStyle = color;
  ctx.stroke();
}

function drawWinding(ctx, start, end, toward, color) {
  const dx = end.x - start.x;
  const dy = end.y - start.y;
  const length = Math.hypot(dx, dy) || 1;
  const angle = Math.atan2(dy, dx);
  const normalX = -dy / length;
  const normalY = dx / length;
  const midpointX = (start.x + end.x) / 2;
  const midpointY = (start.y + end.y) / 2;
  const side = (toward.x - midpointX) * normalX + (toward.y - midpointY) * normalY > 0 ? -1 : 1;
  const radius = Math.min(4, length / 8);
  const turns = Math.max(1, Math.floor(length / (radius * 2)));
  const coilLength = turns * radius * 2;
  const lead = (length - coilLength) / 2;

  ctx.save();
  ctx.translate(start.x, start.y);
  ctx.rotate(angle);
  line(ctx, 0, 0, lead, 0, 2, color);
  ctx.beginPath();
  ctx.moveTo(lead, 0);
  for (let i = 0; i < turns; i += 1) {
    const center = lead + radius + i * radius * 2;
    if (side > 0) ctx.arc(center, 0, radius, Math.PI, 0);
    else ctx.arc(center, 0, radius, 0, Math.PI);
  }
  ctx.lineWidth = 2;
  ctx.strokeStyle = color;
  ctx.stroke();
  line(ctx, length - lead, 0, length, 0, 2, color);
  ctx.restore();
}

function label(ctx, text, x, y, color = null) {
  if (color === null) color = readVar("--label", "#c7d3e2");
  ctx.fillStyle = color;
  ctx.font = "12px ui-monospace, monospace";
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.fillText(text, x, y);
}

const WAVE_GLYPHS = {
  sine_source(x) { return Math.sin(x); },
  triangle_source(x) { return 2 * Math.abs(2 * ((x * 0.5 + 1.5) % 2 - 1)) - 1; },
  sawtooth_source(x) { return ((x * 0.25 + 0.5) % 1) * 2 - 1; },
  square_source(x) { return Math.sin(x) >= 0 ? 1 : -1; },
  pulse_source(x) { return ((x * 0.25 + 0.5) % 1) < 0.2 ? 1 : -0.4; },
  am_source(x) { return Math.sin(x) * (0.5 + 0.5 * Math.sin(x * 0.25)); },
  fm_source(x) { return Math.sin(x + 1.5 * Math.cos(x * 0.35)); },
  noise_source(x) { return Math.sin(x * 17.3) * Math.sin(x * 5.1); },
};

function drawWaveGlyph(ctx, cx, cy, kind, color) {
  const w = 18, h = 10;
  const fn = WAVE_GLYPHS[kind];
  if (!fn) return;
  ctx.beginPath();
  let first = true;
  for (let i = 0; i <= 48; i += 1) {
    const t = (i / 48) * Math.PI * 2;
    const x = cx - w / 2 + (i / 48) * w;
    const y = cy - fn(t) * (h / 2);
    if (first) { ctx.moveTo(x, y); first = false; } else ctx.lineTo(x, y);
  }
  ctx.lineWidth = 2;
  ctx.strokeStyle = color;
  ctx.stroke();
}

function singleTerminalWaveSource(kind, color) {
  return (ctx, element) => {
    const [x1, y1, x2, y2] = endpoints(element);
    const dx = x2 - x1;
    const dy = y2 - y1;
    const length = Math.hypot(dx, dy) || 1;
    const leadLength = Math.max(0, length - 17);
    line(ctx, x1, y1, x1 + dx * leadLength / length, y1 + dy * leadLength / length, 2, color);
    circle(ctx, x2, y2, 17, color);
    drawWaveGlyph(ctx, x2, y2, kind, color);
    const value = kind === "noise_source"
      ? `${formatValue(element.params.amplitude_v ?? 0)}V`
      : `${formatValue(element.params.carrier_frequency_hz ?? 0)}Hz`;
    label(ctx, value, x2 + 26, y2 - 18, color);
  };
}

function waveformSource(kind, color) {
  return (ctx, element) => {
    const [x1, y1, x2, y2] = endpoints(element);
    const cx = (x1 + x2) / 2;
    const cy = (y1 + y2) / 2;
    line(ctx, x1, y1, cx, cy, 2, color);
    circle(ctx, cx, cy, 16, color);
    drawWaveGlyph(ctx, cx, cy, kind, color);
    line(ctx, cx, cy, x2, y2, 2, color);
    const summary = `${formatValue(element.params.amplitude_v ?? element.params.voltage_v ?? 0)}V @ ${formatValue(element.params.frequency_hz ?? 0)}Hz`;
    label(ctx, summary, cx + 30, cy - 18, color);
  };
}

function drawAnalogMux(ctx, element, selectBits) {
  const points = terminalPoints(element);
  const c = COLORS.analog_switch;
  const inputCount = 1 << selectBits;
  const inputs = points.slice(0, inputCount);
  const selects = points.slice(inputCount, inputCount + selectBits);
  const output = points[points.length - 1];
  const left = Math.min(...inputs.map((p) => p.x)) + 18;
  const right = Math.max(...inputs.map((p) => p.x), output.x) - 18;
  const top = Math.min(...points.map((p) => p.y)) + 10;
  const bottom = Math.max(...points.map((p) => p.y)) - 10;
  inputs.forEach((pin, index) => {
    line(ctx, pin.x, pin.y, left, pin.y, 2, c);
    label(ctx, `I${index}`, left + 9, pin.y - 5, c);
  });
  ctx.strokeStyle = c;
  ctx.lineWidth = 2;
  ctx.strokeRect(left, top, right - left, bottom - top);
  line(ctx, right, (top + bottom) / 2, output.x, output.y, 2, c);
  selects.forEach((pin, index) => {
    const edge = pin.y < (top + bottom) / 2 ? top : bottom;
    line(ctx, pin.x, pin.y, pin.x, edge, 2, c);
    label(ctx, `S${index}`, pin.x, pin.y + 12, c);
  });
  label(ctx, `${inputCount}:1 MUX`, (left + right) / 2, (top + bottom) / 2 + 5, c);
}

function drawControlledSource(ctx, element, name) {
  const points = terminalPoints(element);
  if (points.length < 2) return;
  const flags = Number(element.flags ?? 0);
  const spacing = (flags & 1) !== 0 ? 16 : 32;
  const outputPlus = points[0];
  const outputMinus = points[1];
  const inputCount = points.length - 2;
  const sizeY = Math.max(inputCount, 2);
  const flipXy = (flags & (1 << 12)) !== 0;
  const bodyLeft = element.x + spacing / 2;
  const bodyTop = element.y - spacing / 2;
  const bodyWidth = (flipXy ? sizeY : 2) * spacing;
  const bodyHeight = (flipXy ? 2 : sizeY) * spacing;
  const bodyRight = bodyLeft + bodyWidth;
  const bodyBottom = bodyTop + bodyHeight;
  const color = COLORS.controlled_source;

  ctx.strokeStyle = color;
  ctx.lineWidth = 2;
  ctx.strokeRect(bodyLeft, bodyTop, bodyWidth, bodyHeight);
  const leadToBody = (point, pinLabel) => {
    let edge;
    let textPoint;
    if (point.x < bodyLeft) {
      edge = { x: bodyLeft, y: point.y };
      textPoint = { x: bodyLeft + 8, y: point.y - 6 };
    } else if (point.x > bodyRight) {
      edge = { x: bodyRight, y: point.y };
      textPoint = { x: bodyRight - 8, y: point.y - 6 };
    } else if (point.y < bodyTop) {
      edge = { x: point.x, y: bodyTop };
      textPoint = { x: point.x, y: bodyTop + 12 };
    } else {
      edge = { x: point.x, y: bodyBottom };
      textPoint = { x: point.x, y: bodyBottom - 4 };
    }
    line(ctx, point.x, point.y, edge.x, edge.y, 2, color);
    label(ctx, pinLabel, textPoint.x, textPoint.y, color);
  };
  if (inputCount > 0) {
    for (let input = 0; input < inputCount; input += 1) {
      leadToBody(points[input + 2], String.fromCharCode(65 + input));
    }
  }
  leadToBody(outputPlus, "+");
  leadToBody(outputMinus, "−");
  label(ctx, name, (bodyLeft + bodyRight) / 2, (bodyTop + bodyBottom) / 2 + 5, color);
}

const symbols = {
  wire(ctx, element) {
    const [x1, y1, x2, y2] = endpoints(element);
    line(ctx, x1, y1, x2, y2, 2, COLORS.wire);
  },
  resistor(ctx, element) {
    const [x1, y1, x2, y2] = endpoints(element);
    const dx = x2 - x1;
    const dy = y2 - y1;
    const length = Math.hypot(dx, dy) || 1;
    const ux = dx / length;
    const uy = dy / length;
    const px = -uy;
    const py = ux;
    const a = 0.25;
    const b = 0.75;
    const half = 9;
    line(ctx, x1, y1, x1 + dx * a, y1 + dy * a, 2, COLORS.resistor);
    ctx.beginPath();
    ctx.moveTo(x1 + dx * a + px * half, y1 + dy * a + py * half);
    ctx.lineTo(x1 + dx * b + px * half, y1 + dy * b + py * half);
    ctx.lineTo(x1 + dx * b - px * half, y1 + dy * b - py * half);
    ctx.lineTo(x1 + dx * a - px * half, y1 + dy * a - py * half);
    ctx.closePath();
    ctx.lineWidth = 2;
    ctx.strokeStyle = COLORS.resistor;
    ctx.stroke();
    line(ctx, x1 + dx * b, y1 + dy * b, x2, y2, 2, COLORS.resistor);
    const value = element.params.resistance_ohm;
    label(ctx, `${formatValue(value)}Ω`, (x1 + x2) / 2 + px * 22, (y1 + y2) / 2 + py * 22, COLORS.resistor);
  },
  switch_spdt(ctx, element) {
    const [common, poleA, poleB] = terminalPoints(element);
    const target = element.params?.position === 1 ? poleB : poleA;
    line(ctx, common.x, common.y, target.x, target.y, 3, COLORS.switch);
    for (const point of [common, poleA, poleB]) circle(ctx, point.x, point.y, 4, COLORS.switch);
  },
  switch_dpdt(ctx, element) {
    const points = terminalPoints(element);
    const position = element.params?.position === 1 ? 1 : 0;
    for (const [common, poleA, poleB] of [[points[0], points[1], points[2]], [points[3], points[4], points[5]]]) {
      line(ctx, common.x, common.y, position ? poleB.x : poleA.x, position ? poleB.y : poleA.y, 3, COLORS.switch);
      for (const pole of [poleA, poleB]) circle(ctx, pole.x, pole.y, 4, COLORS.switch);
    }
    for (const point of [points[0], points[3]]) circle(ctx, point.x, point.y, 4, COLORS.switch);
    if (element.params?.make_before_break === 1) label(ctx, "MBB", (element.x + element.x2) / 2, element.y - 20, COLORS.switch);
  },
  potentiometer(ctx, element) {
    const [x1, y1, x2, y2] = endpoints(element);
    const dx = x2 - x1;
    const dy = y2 - y1;
    const length = Math.hypot(dx, dy) || 1;
    const px = -dy / length;
    const py = dx / length;
    const ratio = Math.max(0, Math.min(1, Number(element.params?.wiper_ratio ?? 0.5)));
    line(ctx, x1, y1, x1 + dx * 0.25, y1 + dy * 0.25, 2, COLORS.resistor);
    line(ctx, x1 + dx * 0.25 + px * 8, y1 + dy * 0.25 + py * 8, x1 + dx * 0.75 + px * 8, y1 + dy * 0.75 + py * 8, 2, COLORS.resistor);
    line(ctx, x1 + dx * 0.75 + px * 8, y1 + dy * 0.75 + py * 8, x1 + dx * 0.75 - px * 8, y1 + dy * 0.75 - py * 8, 2, COLORS.resistor);
    line(ctx, x1 + dx * 0.75 - px * 8, y1 + dy * 0.75 - py * 8, x1 + dx * 0.25 - px * 8, y1 + dy * 0.25 - py * 8, 2, COLORS.resistor);
    line(ctx, x1 + dx * 0.25 - px * 8, y1 + dy * 0.25 - py * 8, x1 + dx * 0.25, y1 + dy * 0.25, 2, COLORS.resistor);
    line(ctx, x1 + dx * 0.25, y1 + dy * 0.25, x1, y1, 2, COLORS.resistor);
    const position = 1 - ratio;
    const post = terminalPoints(element)[2];
    line(ctx, post.x, post.y, x1 + dx * position + px * 22, y1 + dy * position + py * 22, 2, COLORS.resistor);
    line(ctx, x1 + dx * position + px * 22, y1 + dy * position + py * 22, x1 + dx * position, y1 + dy * position, 2, COLORS.resistor);
    circle(ctx, x1 + dx * position + px * 22, y1 + dy * position + py * 22, 5, COLORS.accent);
    line(ctx, x1 + dx * 0.75, y1 + dy * 0.75, x2, y2, 2, COLORS.resistor);
  },
  sine_source: waveformSource("sine_source", "#7ad7ff"),
  square_source: waveformSource("square_source", "#7ad7ff"),
  triangle_source: waveformSource("triangle_source", "#7ad7ff"),
  sawtooth_source: waveformSource("sawtooth_source", "#7ad7ff"),
  pulse_source: waveformSource("pulse_source", "#7ad7ff"),
  am_source: singleTerminalWaveSource("am_source", COLORS.am_source),
  fm_source: singleTerminalWaveSource("fm_source", COLORS.fm_source),
  noise_source: singleTerminalWaveSource("noise_source", COLORS.noise_source),
  sweep_source(ctx, element) {
    const [x1, y1, x2, y2] = endpoints(element);
    const dx = x2 - x1;
    const dy = y2 - y1;
    const length = Math.hypot(dx, dy) || 1;
    const leadLength = Math.max(0, length - 17);
    line(ctx, x1, y1, x1 + dx * leadLength / length, y1 + dy * leadLength / length, 2, COLORS.sweep_source);
    circle(ctx, x2, y2, 17, COLORS.sweep_source);
    ctx.beginPath();
    for (let i = 0; i <= 48; i += 1) {
      const progress = i / 48;
      const x = x2 - 10 + progress * 20;
      const y = y2 - Math.sin(progress * Math.PI * 2 * (1 + progress * 2)) * 6;
      if (i === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
    }
    ctx.lineWidth = 2;
    ctx.strokeStyle = COLORS.sweep_source;
    ctx.stroke();
  },
  voltage_source(ctx, element) {
    const [x1, y1, x2, y2] = endpoints(element);
    const cx = (x1 + x2) / 2;
    const cy = (y1 + y2) / 2;
    const dx = x2 - x1;
    const dy = y2 - y1;
    const len = Math.hypot(dx, dy) || 1;
    const ux = dx / len;
    const uy = dy / len;
    const px = -uy;
    const py = ux;
    line(ctx, x1, y1, cx - ux * 4, cy - uy * 4, 2, COLORS.voltage_source);
    line(ctx, cx + ux * 4, cy + uy * 4, x2, y2, 2, COLORS.voltage_source);
    line(ctx, cx - ux * 4 - px * 14, cy - uy * 4 - py * 14, cx - ux * 4 + px * 14, cy - uy * 4 + py * 14, 3, COLORS.voltage_source);
    line(ctx, cx + ux * 4 - px * 6, cy + uy * 4 - py * 6, cx + ux * 4 + px * 6, cy + uy * 4 + py * 6, 3, COLORS.voltage_source);
    label(ctx, `${formatValue(element.params.voltage_v)}V`, cx + 28, cy - 18, COLORS.voltage_source);
  },
  vcvs(ctx, element) { drawControlledSource(ctx, element, "VCVS"); },
  vccs(ctx, element) { drawControlledSource(ctx, element, "VCCS"); },
  ccvs(ctx, element) { drawControlledSource(ctx, element, "CCVS"); },
  cccs(ctx, element) { drawControlledSource(ctx, element, "CCCS"); },
  voltage_rail(ctx, element) {
    drawRail(ctx, element, `${formatValue(element.params.voltage_v)}V`);
  },
  variable_rail(ctx, element) {
    drawRail(ctx, element, `${formatValue(element.params.voltage_v)}V`);
  },
  clock_source(ctx, element) {
    drawRail(ctx, element, "CLK");
  },
  current_source(ctx, element) {
    const [x1, y1, x2, y2] = endpoints(element);
    const cx = (x1 + x2) / 2;
    const cy = (y1 + y2) / 2;
    line(ctx, x1, y1, cx, cy, 2, COLORS.current_source);
    circle(ctx, cx, cy, 16, COLORS.current_source);
    const a = angle(element);
    ctx.save();
    ctx.translate(cx, cy);
    ctx.rotate(a);
    line(ctx, -8, 0, 8, 0, 2, COLORS.current_source);
    line(ctx, 3, -5, 8, 0, 2, COLORS.current_source);
    line(ctx, 3, 5, 8, 0, 2, COLORS.current_source);
    ctx.restore();
    line(ctx, cx, cy, x2, y2, 2, COLORS.current_source);
    label(ctx, `${formatValue(element.params.current_a)}A`, cx + 28, cy - 18, COLORS.current_source);
  },
  capacitor(ctx, element) {
    const [x1, y1, x2, y2] = endpoints(element);
    const cx = (x1 + x2) / 2;
    const cy = (y1 + y2) / 2;
    const a = angle(element);
    const ux = Math.cos(a + Math.PI / 2);
    const uy = Math.sin(a + Math.PI / 2);
    line(ctx, x1, y1, cx - ux * 8, cy - uy * 8, 2, COLORS.capacitor);
    line(ctx, cx - ux * 8, cy - uy * 8, cx + ux * 8, cy + uy * 8, 3, COLORS.capacitor);
    line(ctx, cx - ux * 8 + (x2 - x1) * 0.06, cy - uy * 8 + (y2 - y1) * 0.06,
      cx + ux * 8 + (x2 - x1) * 0.06, cy + uy * 8 + (y2 - y1) * 0.06, 3, COLORS.capacitor);
    line(ctx, cx + ux * 8 + (x2 - x1) * 0.06, cy + uy * 8 + (y2 - y1) * 0.06, x2, y2, 2, COLORS.capacitor);
    label(ctx, `${formatValue(element.params.capacitance_f)}F`, cx + 24, cy - 18, COLORS.capacitor);
    if (element.params?.polarized === 1) {
      label(ctx, "+", cx - Math.cos(a) * 22 - ux * 12, cy - Math.sin(a) * 22 - uy * 12, COLORS.capacitor);
    }
  },
  inductor(ctx, element) {
    const [x1, y1, x2, y2] = endpoints(element);
    const cx = (x1 + x2) / 2;
    const cy = (y1 + y2) / 2;
    const a = angle(element);
    ctx.save();
    ctx.translate(cx, cy);
    ctx.rotate(a);
    ctx.beginPath();
    for (let i = 0; i < 4; i += 1) ctx.arc(-18 + i * 12, 0, 6, Math.PI, 0);
    ctx.lineWidth = 2;
    ctx.strokeStyle = COLORS.inductor;
    ctx.stroke();
    ctx.restore();
    line(ctx, x1, y1, cx - 24 * Math.cos(a), cy - 24 * Math.sin(a), 2, COLORS.inductor);
    line(ctx, cx + 24 * Math.cos(a), cy + 24 * Math.sin(a), x2, y2, 2, COLORS.inductor);
    label(ctx, `${formatValue(element.params.inductance_h)}H`, cx, cy - 20, COLORS.inductor);
  },
  diode(ctx, element) {
    const [x1, y1, x2, y2] = endpoints(element);
    const cx = (x1 + x2) / 2;
    const cy = (y1 + y2) / 2;
    const a = angle(element);
    ctx.save();
    ctx.translate(cx, cy);
    ctx.rotate(a);
    ctx.beginPath();
    ctx.moveTo(-10, -10);
    ctx.lineTo(8, 0);
    ctx.lineTo(-10, 10);
    ctx.closePath();
    ctx.lineWidth = 2;
    ctx.strokeStyle = COLORS.diode;
    ctx.stroke();
    line(ctx, 8, -12, 8, 12, 3, COLORS.diode);
    ctx.restore();
    line(ctx, x1, y1, cx - 10 * Math.cos(a), cy - 10 * Math.sin(a), 2, COLORS.diode);
    line(ctx, cx + 10 * Math.cos(a), cy + 10 * Math.sin(a), x2, y2, 2, COLORS.diode);
    label(ctx, "▶|", cx, cy - 20, COLORS.diode);
  },
  tunnel_diode(ctx, element) {
    const [x1, y1, x2, y2] = endpoints(element);
    const cx = (x1 + x2) / 2;
    const cy = (y1 + y2) / 2;
    const a = angle(element);
    ctx.save();
    ctx.translate(cx, cy);
    ctx.rotate(a);
    ctx.beginPath();
    ctx.moveTo(-10, -10);
    ctx.lineTo(8, 0);
    ctx.lineTo(-10, 10);
    ctx.closePath();
    ctx.lineWidth = 2;
    ctx.strokeStyle = COLORS.tunnel_diode;
    ctx.stroke();
    line(ctx, 7, -13, 13, -7, 2.5, COLORS.tunnel_diode);
    line(ctx, 7, -7, 13, -1, 2.5, COLORS.tunnel_diode);
    ctx.restore();
    line(ctx, x1, y1, cx - 10 * Math.cos(a), cy - 10 * Math.sin(a), 2, COLORS.tunnel_diode);
    line(ctx, cx + 10 * Math.cos(a), cy + 10 * Math.sin(a), x2, y2, 2, COLORS.tunnel_diode);
    label(ctx, "TUNNEL", cx, cy - 22, COLORS.tunnel_diode);
  },
  varactor(ctx, element) {
    const [x1, y1, x2, y2] = endpoints(element);
    const cx = (x1 + x2) / 2;
    const cy = (y1 + y2) / 2;
    const a = angle(element);
    const c = COLORS.varactor;
    ctx.save();
    ctx.translate(cx, cy);
    ctx.rotate(a);
    ctx.beginPath();
    ctx.moveTo(-11, -10);
    ctx.lineTo(5, 0);
    ctx.lineTo(-11, 10);
    ctx.closePath();
    ctx.lineWidth = 2;
    ctx.strokeStyle = c;
    ctx.stroke();
    line(ctx, 5, -12, 5, 12, 2.5, c);
    line(ctx, 9, -12, 9, 12, 2.5, c);
    ctx.restore();
    line(ctx, x1, y1, cx - 11 * Math.cos(a), cy - 11 * Math.sin(a), 2, c);
    line(ctx, cx + 9 * Math.cos(a), cy + 9 * Math.sin(a), x2, y2, 2, c);
    label(ctx, "VARACTOR", cx, cy - 22, c);
  },
  diac(ctx, element) {
    const [x1, y1, x2, y2] = endpoints(element);
    const cx = (x1 + x2) / 2;
    const cy = (y1 + y2) / 2;
    const a = angle(element);
    const c = COLORS.diac;
    ctx.save();
    ctx.translate(cx, cy);
    ctx.rotate(a);
    line(ctx, -10, -13, -10, 13, 2.5, c);
    line(ctx, 10, -13, 10, 13, 2.5, c);
    line(ctx, -10, -8, 0, -14, 2, c);
    line(ctx, 10, 8, 0, 14, 2, c);
    ctx.restore();
    line(ctx, x1, y1, cx - 10 * Math.cos(a), cy - 10 * Math.sin(a), 2, c);
    line(ctx, cx + 10 * Math.cos(a), cy + 10 * Math.sin(a), x2, y2, 2, c);
    label(ctx, "DIAC", cx, cy - 22, c);
  },
  led(ctx, element, style = {}) {
    const [x1, y1, x2, y2] = endpoints(element);
    const cx = (x1 + x2) / 2;
    const cy = (y1 + y2) / 2;
    const a = angle(element);
    const channel = (key, fallback) => Math.round(255 * Math.max(0, Math.min(1, Number(element.params?.[key] ?? fallback))));
    const color = `rgb(${channel("color_r", 1)}, ${channel("color_g", 0)}, ${channel("color_b", 0)})`;
    const maxBrightnessCurrent = Number(element.params?.max_brightness_current_a ?? 0.01);
    const ratio = Math.abs(style.current || 0) / (maxBrightnessCurrent > 0 ? maxBrightnessCurrent : 0.01);
    const brightness = ratio > 0 ? Math.max(0, Math.min(1, 1 + 0.2 * Math.log(ratio))) : 0;
    ctx.save();
    ctx.translate(cx, cy);
    ctx.rotate(a);
    if (brightness > 0) {
      ctx.shadowColor = color;
      ctx.shadowBlur = 8 + brightness * 20;
    }
    ctx.beginPath();
    ctx.moveTo(-10, -10);
    ctx.lineTo(8, 0);
    ctx.lineTo(-10, 10);
    ctx.closePath();
    ctx.lineWidth = 2;
    ctx.strokeStyle = color;
    ctx.stroke();
    line(ctx, 8, -12, 8, 12, 3, color);
    line(ctx, 12, -9, 24, -19, 1.6, color);
    line(ctx, 16, -19, 24, -19, 1.6, color);
    line(ctx, 24, -19, 24, -11, 1.6, color);
    line(ctx, 12, 9, 24, 19, 1.6, color);
    line(ctx, 16, 19, 24, 19, 1.6, color);
    line(ctx, 24, 19, 24, 11, 1.6, color);
    if (brightness > 0) {
      ctx.globalAlpha = 0.25 + brightness * 0.6;
      ctx.fillStyle = color;
      ctx.beginPath();
      ctx.moveTo(-10, -10);
      ctx.lineTo(8, 0);
      ctx.lineTo(-10, 10);
      ctx.closePath();
      ctx.fill();
    }
    ctx.restore();
    line(ctx, x1, y1, cx - 10 * Math.cos(a), cy - 10 * Math.sin(a), 2, color);
    line(ctx, cx + 10 * Math.cos(a), cy + 10 * Math.sin(a), x2, y2, 2, color);
    label(ctx, "LED", cx, cy - 26, color);
  },
  zener(ctx, element) {
    const [x1, y1, x2, y2] = endpoints(element);
    const cx = (x1 + x2) / 2;
    const cy = (y1 + y2) / 2;
    const a = angle(element);
    ctx.save();
    ctx.translate(cx, cy);
    ctx.rotate(a);
    ctx.beginPath();
    ctx.moveTo(-10, -10);
    ctx.lineTo(8, 0);
    ctx.lineTo(-10, 10);
    ctx.closePath();
    ctx.lineWidth = 2;
    ctx.strokeStyle = COLORS.zener;
    ctx.stroke();
    ctx.beginPath();
    ctx.moveTo(8, -12);
    ctx.lineTo(14, -7);
    ctx.lineTo(8, 0);
    ctx.lineTo(14, 7);
    ctx.lineTo(8, 12);
    ctx.lineWidth = 2.5;
    ctx.strokeStyle = COLORS.zener;
    ctx.stroke();
    ctx.restore();
    line(ctx, x1, y1, cx - 10 * Math.cos(a), cy - 10 * Math.sin(a), 2, COLORS.zener);
    line(ctx, cx + 10 * Math.cos(a), cy + 10 * Math.sin(a), x2, y2, 2, COLORS.zener);
    label(ctx, "ZENER", cx, cy - 22, COLORS.zener);
  },
  scr(ctx, element) {
    const [x1, y1, x2, y2] = endpoints(element);
    const cx = (x1 + x2) / 2;
    const cy = (y1 + y2) / 2;
    const a = angle(element);
    ctx.save();
    ctx.translate(cx, cy);
    ctx.rotate(a);
    ctx.beginPath();
    ctx.moveTo(-10, -10);
    ctx.lineTo(7, 0);
    ctx.lineTo(-10, 10);
    ctx.closePath();
    ctx.lineWidth = 2;
    ctx.strokeStyle = COLORS.scr;
    ctx.stroke();
    line(ctx, 8, -12, 8, 12, 3, COLORS.scr);
    ctx.restore();
    line(ctx, x1, y1, cx - 10 * Math.cos(a), cy - 10 * Math.sin(a), 2, COLORS.scr);
    line(ctx, cx + 10 * Math.cos(a), cy + 10 * Math.sin(a), x2, y2, 2, COLORS.scr);
    label(ctx, "SCR", cx, cy - 22, COLORS.scr);
  },
  triac(ctx, element) {
    const [x1, y1, x2, y2] = endpoints(element);
    const gate = terminalPoints(element)[2];
    const cx = (x1 + x2) / 2;
    const cy = (y1 + y2) / 2;
    const a = angle(element);
    const c = COLORS.triac;
    ctx.save();
    ctx.translate(cx, cy);
    ctx.rotate(a);
    line(ctx, -10, -13, -10, 13, 3, c);
    line(ctx, 10, -13, 10, 13, 3, c);
    line(ctx, -10, -8, 0, -14, 2, c);
    line(ctx, 10, 8, 0, 14, 2, c);
    ctx.restore();
    line(ctx, x1, y1, cx - 10 * Math.cos(a), cy - 10 * Math.sin(a), 2, c);
    line(ctx, cx + 10 * Math.cos(a), cy + 10 * Math.sin(a), x2, y2, 2, c);
    line(ctx, gate.x, gate.y, cx + 6 * Math.cos(a + Math.PI / 2), cy + 6 * Math.sin(a + Math.PI / 2), 2, c);
    label(ctx, "TRIAC", cx, cy - 22, c);
  },
  unijunction(ctx, element) {
    const [ex, ey, b1x, b1y] = endpoints(element);
    const b2 = terminalPoints(element)[2];
    const c = COLORS.unijunction;
    const bx = b1x + 12;
    const by = (b1y + b2.y) / 2;
    line(ctx, bx, b1y - 8, bx, b2.y + 8, 2.5, c);
    line(ctx, b1x, b1y, bx, b1y, 2, c);
    line(ctx, b2.x, b2.y, bx, b2.y, 2, c);
    line(ctx, ex, ey, bx - 8, by, 2, c);
    ctx.beginPath();
    ctx.moveTo(bx - 8, by);
    ctx.lineTo(bx - 14, by - 4);
    ctx.lineTo(bx - 14, by + 4);
    ctx.closePath();
    ctx.fillStyle = c;
    ctx.fill();
    label(ctx, "UJT", bx, b1y - 20, c);
  },
  triode(ctx, element) {
    const [gx, gy, px, py] = endpoints(element);
    const cathode = terminalPoints(element)[2];
    const cx = (gx + px) / 2;
    const cy = (py + cathode.y) / 2;
    const c = COLORS.triode;
    ctx.beginPath();
    ctx.arc(cx, cy, 15, 0, Math.PI * 2);
    ctx.lineWidth = 2;
    ctx.strokeStyle = c;
    ctx.stroke();
    line(ctx, px, py, cx + 9, cy - 8, 2, c);
    line(ctx, cathode.x, cathode.y, cx + 9, cy + 8, 2, c);
    line(ctx, gx, gy, cx - 15, cy, 2, c);
    line(ctx, cx - 8, cy - 7, cx + 8, cy - 7, 2.5, c);
    line(ctx, cx - 8, cy + 7, cx + 8, cy + 7, 2.5, c);
    line(ctx, cx - 5, cy - 2, cx + 5, cy - 2, 1.5, c);
    line(ctx, cx - 5, cy + 1, cx + 5, cy + 1, 1.5, c);
    label(ctx, "TRIODE", cx, cy - 23, c);
  },
  opamp(ctx, element) {
    const [plus, minus, output] = terminalPoints(element);
    const cx = (plus.x + output.x) / 2;
    const cy = (plus.y + minus.y) / 2;
    const c = "#a9b8ff";
    ctx.beginPath();
    ctx.moveTo(cx - 12, cy - 18);
    ctx.lineTo(cx - 12, cy + 18);
    ctx.lineTo(cx + 18, cy);
    ctx.closePath();
    ctx.lineWidth = 2;
    ctx.strokeStyle = c;
    ctx.stroke();
    line(ctx, plus.x, plus.y, cx - 12, cy - 9, 2, c);
    line(ctx, minus.x, minus.y, cx - 12, cy + 9, 2, c);
    line(ctx, cx + 18, cy, output.x, output.y, 2, c);
    label(ctx, "+", cx - 6, cy - 5, c);
    label(ctx, "−", cx - 6, cy + 13, c);
    label(ctx, "OPAMP", cx, cy - 25, c);
  },
  ota(ctx, element) {
    const [plus, minus, output] = terminalPoints(element);
    const cx = (plus.x + output.x) / 2;
    const cy = (plus.y + minus.y) / 2;
    const c = "#8de0c1";
    ctx.beginPath();
    ctx.moveTo(cx - 12, cy - 18);
    ctx.lineTo(cx - 12, cy + 18);
    ctx.lineTo(cx + 18, cy);
    ctx.closePath();
    ctx.lineWidth = 2;
    ctx.strokeStyle = c;
    ctx.stroke();
    line(ctx, plus.x, plus.y, cx - 12, cy - 9, 2, c);
    line(ctx, minus.x, minus.y, cx - 12, cy + 9, 2, c);
    line(ctx, cx + 18, cy, output.x, output.y, 2, c);
    label(ctx, "+", cx - 6, cy - 5, c);
    label(ctx, "−", cx - 6, cy + 13, c);
    label(ctx, "OTA", cx, cy - 25, c);
  },
  ota_circuitjs(ctx, element) {
    const [plus, minus, outA, bias, outB] = terminalPoints(element);
    const cx = (plus.x + outB.x) / 2;
    const cy = (plus.y + minus.y) / 2;
    const c = "#8de0c1";
    ctx.beginPath();
    ctx.moveTo(cx - 12, cy - 18);
    ctx.lineTo(cx - 12, cy + 18);
    ctx.lineTo(cx + 18, cy);
    ctx.closePath();
    ctx.lineWidth = 2;
    ctx.strokeStyle = c;
    ctx.stroke();
    line(ctx, plus.x, plus.y, cx - 12, cy - 9, 2, c);
    line(ctx, minus.x, minus.y, cx - 12, cy + 9, 2, c);
    line(ctx, outA.x, outA.y, cx - 12, cy, 2, c);
    line(ctx, bias.x, bias.y, cx + 18, cy - 9, 2, c);
    line(ctx, cx + 18, cy + 9, outB.x, outB.y, 2, c);
    label(ctx, "+", cx - 6, cy - 5, c);
    label(ctx, "−", cx - 6, cy + 13, c);
    label(ctx, "OTA", cx, cy - 25, c);
  },
  norton_amp(ctx, element) {
    const [plus, minus, output] = terminalPoints(element);
    const cx = (plus.x + output.x) / 2;
    const cy = (plus.y + minus.y) / 2;
    const c = "#d8a5e8";
    ctx.beginPath();
    ctx.moveTo(cx - 12, cy - 18);
    ctx.lineTo(cx - 12, cy + 18);
    ctx.lineTo(cx + 18, cy);
    ctx.closePath();
    ctx.lineWidth = 2;
    ctx.strokeStyle = c;
    ctx.stroke();
    line(ctx, plus.x, plus.y, cx - 12, cy - 9, 2, c);
    line(ctx, minus.x, minus.y, cx - 12, cy + 9, 2, c);
    line(ctx, cx + 18, cy, output.x, output.y, 2, c);
    label(ctx, "I+", cx - 7, cy - 5, c);
    label(ctx, "I−", cx - 7, cy + 13, c);
    label(ctx, "NORTON", cx, cy - 25, c);
  },
  timer_555(ctx, element) {
    const [discharge, trigger, threshold, vcc, control, output, reset, ground] = terminalPoints(element);
    const left = element.x + GRID / 2;
    const right = element.x2 - GRID / 2;
    const top = element.y + GRID / 2;
    const bottom = element.y + GRID * 6 + GRID / 2;
    const c = "#e8c17a";
    ctx.strokeStyle = c;
    ctx.lineWidth = 2;
    ctx.strokeRect(left, top, right - left, bottom - top);
    line(ctx, discharge.x, discharge.y, left, discharge.y, 2, c);
    line(ctx, trigger.x, trigger.y, left, trigger.y, 2, c);
    line(ctx, threshold.x, threshold.y, left, threshold.y, 2, c);
    line(ctx, vcc.x, vcc.y, vcc.x, top, 2, c);
    line(ctx, control.x, control.y, control.x, bottom, 2, c);
    line(ctx, output.x, output.y, right, output.y, 2, c);
    line(ctx, reset.x, reset.y, right, reset.y, 2, c);
    line(ctx, ground.x, ground.y, ground.x, bottom, 2, c);
    label(ctx, "7 DIS", left + 18, discharge.y - 5, c);
    label(ctx, "2 TRIG", left + 22, trigger.y - 5, c);
    label(ctx, "6 THRESH", left + 26, threshold.y - 5, c);
    label(ctx, "8 VCC", vcc.x, top + 18, c);
    label(ctx, "5 CTRL", control.x, bottom - 18, c);
    label(ctx, "555", (left + right) / 2, (top + bottom) / 2 + 5, c);
    label(ctx, "3 OUT", right - 18, output.y - 6, c);
    label(ctx, "4 RESET", right - 24, reset.y - 6, c);
    label(ctx, "1 GND", ground.x, bottom - 6, c);
  },
  opamp_powered(ctx, element) {
    symbols.opamp(ctx, element);
    const [, , , positiveSupply, negativeSupply] = terminalPoints(element);
    const c = "#a9b8ff";
    line(ctx, positiveSupply.x, positiveSupply.y, positiveSupply.x, positiveSupply.y + 8, 2, c);
    line(ctx, negativeSupply.x, negativeSupply.y, negativeSupply.x, negativeSupply.y - 8, 2, c);
    label(ctx, "V+", positiveSupply.x, positiveSupply.y - 8, c);
    label(ctx, "V−", negativeSupply.x, negativeSupply.y + 16, c);
  },
  current_conveyor(ctx, element) {
    const [x, y, z] = terminalPoints(element);
    const c = "#8de0c1";
    const left = Math.min(x.x, z.x) + 18;
    const right = Math.max(x.x, z.x) - 18;
    const top = Math.min(x.y, y.y) + 8;
    const bottom = Math.max(x.y, y.y) - 8;
    const cy = (top + bottom) / 2;
    line(ctx, x.x, x.y, left, x.y, 2, c);
    line(ctx, y.x, y.y, left, y.y, 2, c);
    line(ctx, right, cy, z.x, z.y, 2, c);
    ctx.strokeStyle = c;
    ctx.lineWidth = 2;
    ctx.strokeRect(left, top, right - left, bottom - top);
    label(ctx, "X", left + 9, x.y - 7, c);
    label(ctx, "Y", left + 9, y.y + 7, c);
    label(ctx, element.params?.gain === -1 ? "CCII−" : "CCII+", (left + right) / 2, cy, c);
  },
  delay_buffer(ctx, element) {
    const [input, output] = terminalPoints(element);
    const dx = output.x - input.x;
    const dy = output.y - input.y;
    const length = Math.hypot(dx, dy) || 1;
    const ux = dx / length;
    const uy = dy / length;
    const px = -uy;
    const py = ux;
    const cx = (input.x + output.x) / 2;
    const cy = (input.y + output.y) / 2;
    const c = "#d8b8ff";
    line(ctx, input.x, input.y, cx - ux * 16, cy - uy * 16, 2, c);
    line(ctx, cx + ux * 16, cy + uy * 16, output.x, output.y, 2, c);
    ctx.beginPath();
    ctx.moveTo(cx - ux * 16 + px * 16, cy - uy * 16 + py * 16);
    ctx.lineTo(cx - ux * 16 - px * 16, cy - uy * 16 - py * 16);
    ctx.lineTo(cx + ux * 16, cy + uy * 16);
    ctx.closePath();
    ctx.lineWidth = 2;
    ctx.strokeStyle = c;
    ctx.stroke();
    label(ctx, "BUF", cx, cy + 4, c);
  },
  monostable(ctx, element) {
    const [trigger, q, qbar] = terminalPoints(element);
    const left = Math.min(trigger.x, q.x) + 16;
    const right = Math.max(trigger.x, q.x) - 16;
    const top = Math.min(trigger.y, qbar.y) + 2;
    const bottom = Math.max(trigger.y, qbar.y) - 2;
    const centerX = (left + right) / 2;
    const centerY = (top + bottom) / 2;
    const c = "#d8b8ff";
    ctx.strokeStyle = c;
    ctx.lineWidth = 2;
    ctx.strokeRect(left, top, right - left, bottom - top);
    line(ctx, trigger.x, trigger.y, left, trigger.y, 2, c);
    line(ctx, right, q.y, q.x, q.y, 2, c);
    line(ctx, right, qbar.y, qbar.x, qbar.y, 2, c);
    label(ctx, "TRIG", left + 14, trigger.y - 5, c);
    label(ctx, "MONO", centerX, centerY, c);
    label(ctx, "Q", right - 7, q.y - 5, c);
    label(ctx, "Q̅", right - 7, qbar.y - 5, c);
  },
  phase_comparator(ctx, element) {
    const [input1, input2, output] = terminalPoints(element);
    const left = Math.min(input1.x, output.x) + 16;
    const right = Math.max(input1.x, output.x) - 16;
    const top = Math.min(input1.y, input2.y) - 8;
    const bottom = Math.max(input1.y, input2.y) + 8;
    const centerX = (left + right) / 2;
    const centerY = (top + bottom) / 2;
    const c = "#d8b8ff";
    ctx.strokeStyle = c;
    ctx.lineWidth = 2;
    ctx.strokeRect(left, top, right - left, bottom - top);
    line(ctx, input1.x, input1.y, left, input1.y, 2, c);
    line(ctx, input2.x, input2.y, left, input2.y, 2, c);
    line(ctx, right, output.y, output.x, output.y, 2, c);
    label(ctx, "I1", left + 10, input1.y - 5, c);
    label(ctx, "I2", left + 10, input2.y - 5, c);
    label(ctx, "PHASE", centerX, centerY + 4, c);
    label(ctx, "OUT", right - 10, output.y - 5, c);
  },
  vco(ctx, element) {
    const [input, output, capA, capB, r1, r2] = terminalPoints(element);
    const left = Math.min(input.x, capA.x) + 16;
    const right = Math.max(input.x, capA.x) - 16;
    const top = Math.min(input.y, output.y) + 8;
    const bottom = Math.max(input.y, output.y) - 8;
    const centerX = (left + right) / 2;
    const centerY = (top + bottom) / 2;
    const c = "#d8b8ff";
    ctx.strokeStyle = c;
    ctx.lineWidth = 2;
    ctx.strokeRect(left, top, right - left, bottom - top);
    for (const [pin, labelText] of [[input, "VI"], [capA, "C"], [capB, "C"], [r1, "R1"], [r2, "R2"], [output, "OUT"]]) {
      const onLeft = pin.x <= left;
      const edgeX = onLeft ? left : right;
      line(ctx, pin.x, pin.y, edgeX, pin.y, 2, c);
      label(ctx, labelText, edgeX + (onLeft ? 10 : -10), pin.y - 5, c);
    }
    label(ctx, "VCO", centerX, centerY, c);
  },
  comparator(ctx, element) {
    const [plus, minus, output] = terminalPoints(element);
    const cx = (plus.x + output.x) / 2;
    const cy = (plus.y + minus.y) / 2;
    const c = "#e8c17a";
    ctx.beginPath();
    ctx.moveTo(cx - 12, cy - 18);
    ctx.lineTo(cx - 12, cy + 18);
    ctx.lineTo(cx + 18, cy);
    ctx.closePath();
    ctx.lineWidth = 2;
    ctx.strokeStyle = c;
    ctx.stroke();
    line(ctx, plus.x, plus.y, cx - 12, cy - 9, 2, c);
    line(ctx, minus.x, minus.y, cx - 12, cy + 9, 2, c);
    line(ctx, cx + 18, cy, output.x, output.y, 2, c);
    label(ctx, element.kind === "schmitt_trigger" ? "SCHMITT" : "CMP", cx, cy - 25, c);
  },
  analog_switch_spst(ctx, element) {
    const [cp, cn, a, b] = terminalPoints(element);
    const c = COLORS.analog_switch;
    const cx = (a.x + b.x) / 2;
    const cy = (a.y + b.y) / 2;
    line(ctx, cp.x, cp.y, cx - 18, cy - 14, 2, c);
    line(ctx, cn.x, cn.y, cx - 18, cy + 14, 2, c);
    line(ctx, a.x, a.y, cx - 8, cy, 2, c);
    line(ctx, cx - 8, cy, cx + 8, cy - 8, 2, c);
    line(ctx, cx + 8, cy, b.x, b.y, 2, c);
    label(ctx, "ASW", cx, cy + 24, c);
  },
  analog_switch_spdt(ctx, element) {
    const [cp, cn, common, poleA, poleB] = terminalPoints(element);
    const c = COLORS.analog_switch;
    const cx = (common.x + poleA.x) / 2;
    const cy = (poleA.y + poleB.y) / 2;
    line(ctx, cp.x, cp.y, cx - 18, cy - 14, 2, c);
    line(ctx, cn.x, cn.y, cx - 18, cy + 14, 2, c);
    line(ctx, common.x, common.y, cx - 8, cy, 2, c);
    line(ctx, cx - 8, cy, cx + 8, cy - 8, 2, c);
    line(ctx, cx + 8, cy, poleA.x, poleA.y, 2, c);
    line(ctx, cx + 8, cy, poleB.x, poleB.y, 2, c);
    label(ctx, "ASW", cx, cy + 24, c);
  },
  analog_mux_2to1(ctx, element) {
    const [selectPlus, selectMinus, inputA, inputB, output] = terminalPoints(element);
    const c = COLORS.analog_switch;
    const left = (selectPlus.x + inputA.x) / 2;
    const right = (inputA.x + inputB.x) / 2;
    const cy = (inputA.y + inputB.y) / 2;
    line(ctx, selectPlus.x, selectPlus.y, left - 18, cy - 14, 2, c);
    line(ctx, selectMinus.x, selectMinus.y, left - 18, cy + 14, 2, c);
    line(ctx, inputA.x, inputA.y, right - 16, cy - 10, 2, c);
    line(ctx, inputB.x, inputB.y, right - 16, cy + 10, 2, c);
    ctx.strokeStyle = c;
    ctx.lineWidth = 2;
    ctx.strokeRect(left - 18, cy - 20, right - left + 4, 40);
    line(ctx, right - 14, cy, output.x, output.y, 2, c);
    label(ctx, "A", left - 8, cy - 6, c);
    label(ctx, "B", left - 8, cy + 13, c);
    label(ctx, "MUX", (left + right) / 2, cy + 5, c);
  },
  analog_mux_2to1_single_ended(ctx, element) { drawAnalogMux(ctx, element, 1); },
  analog_mux_4to1(ctx, element) { drawAnalogMux(ctx, element, 2); },
  analog_mux_8to1(ctx, element) { drawAnalogMux(ctx, element, 3); },
  analog_mux_16to1(ctx, element) { drawAnalogMux(ctx, element, 4); },
  analog_mux_32to1(ctx, element) { drawAnalogMux(ctx, element, 5); },
  analog_mux_64to1(ctx, element) { drawAnalogMux(ctx, element, 6); },
  schmitt_trigger(ctx, element) { symbols.comparator(ctx, element); },
  switch(ctx, element) {
    const [x1, y1, x2, y2] = endpoints(element);
    const closed = element.params.closed === 1;
    line(ctx, x1, y1, (x1 + x2) / 2 - 8, y1, 2, COLORS.switch);
    line(ctx, (x1 + x2) / 2 - 8, y1, (x1 + x2) / 2 + 8, closed ? y1 : y1 - 14, 2, COLORS.switch);
    line(ctx, (x1 + x2) / 2 + 8, y1, x2, y2, 2, COLORS.switch);
    label(ctx, closed ? "closed" : "open", (x1 + x2) / 2, y1 - 22, COLORS.switch);
  },
  relay_coil(ctx, element) {
    const [a, b] = terminalPoints(element);
    drawWinding(ctx, a, b, { x: (a.x + b.x) / 2 + 20, y: (a.y + b.y) / 2 }, COLORS.relay_coil);
    label(ctx, "COIL", (a.x + b.x) / 2 + 20, (a.y + b.y) / 2, COLORS.relay_coil);
  },
  relay_contact(ctx, element) {
    const [common, normallyOpen, normallyClosed] = terminalPoints(element);
    line(ctx, common.x, common.y, (normallyOpen.x + normallyClosed.x) / 2, common.y, 2, COLORS.relay_contact);
    line(ctx, (normallyOpen.x + normallyClosed.x) / 2, common.y, normallyOpen.x, normallyOpen.y, 2, COLORS.relay_contact);
    line(ctx, (normallyOpen.x + normallyClosed.x) / 2, common.y, normallyClosed.x, normallyClosed.y, 2, COLORS.relay_contact);
    label(ctx, "SPDT NC/NO", (common.x + normallyOpen.x) / 2, common.y - 20, COLORS.relay_contact);
  },
  relay_spdt(ctx, element) {
    const [coilA, coilB, common, normallyOpen, normallyClosed] = terminalPoints(element);
    drawWinding(ctx, coilA, coilB, { x: coilA.x + 24, y: (coilA.y + coilB.y) / 2 }, COLORS.relay_spdt);
    line(ctx, common.x, common.y, (normallyOpen.x + normallyClosed.x) / 2, common.y, 2, COLORS.relay_spdt);
    line(ctx, (normallyOpen.x + normallyClosed.x) / 2, common.y, normallyOpen.x, normallyOpen.y, 2, COLORS.relay_spdt);
    line(ctx, (normallyOpen.x + normallyClosed.x) / 2, common.y, normallyClosed.x, normallyClosed.y, 2, COLORS.relay_spdt);
    label(ctx, "RELAY", (coilA.x + common.x) / 2, common.y - 28, COLORS.relay_spdt);
  },
  vactrol(ctx, element) {
    const [x1, y1, x2, y2] = endpoints(element);
    const cx = (x1 + x2) / 2;
    const cy = (y1 + y2) / 2;
    ctx.strokeStyle = COLORS.vactrol;
    ctx.lineWidth = 2;
    ctx.strokeRect(cx - 24, cy - 20, 48, 56);
    line(ctx, x1, y1, cx - 24, cy - 8, 2, COLORS.vactrol);
    line(ctx, x2, y2, cx + 24, cy - 8, 2, COLORS.vactrol);
    line(ctx, cx - 16, cy + 12, cx - 16, cy + 30, 2, COLORS.vactrol);
    line(ctx, cx + 16, cy + 12, cx + 16, cy + 30, 2, COLORS.vactrol);
    circle(ctx, cx - 8, cy - 8, 6, COLORS.vactrol);
    line(ctx, cx - 6, cy + 2, cx + 6, cy + 12, 2, COLORS.vactrol);
    label(ctx, "VTL", cx, cy + 22, COLORS.vactrol);
  },
  phototransistor_opto(ctx, element) {
    const [ledAnode, ledCathode, collector, emitter] = terminalPoints(element);
    const cx = (ledAnode.x + collector.x) / 2;
    const cy = (ledAnode.y + ledCathode.y) / 2;
    const c = "#d8b8ff";
    ctx.strokeStyle = c;
    ctx.lineWidth = 2;
    ctx.strokeRect(cx - 24, cy - 22, 48, 64);
    line(ctx, ledAnode.x, ledAnode.y, cx - 24, cy - 10, 2, c);
    line(ctx, ledCathode.x, ledCathode.y, cx - 24, cy + 10, 2, c);
    line(ctx, collector.x, collector.y, cx + 16, cy - 12, 2, c);
    line(ctx, emitter.x, emitter.y, cx + 16, cy + 16, 2, c);
    line(ctx, cx - 8, cy - 8, cx + 6, cy + 8, 2, c);
    line(ctx, cx + 2, cy + 4, cx + 6, cy + 8, 2, c);
    line(ctx, cx + 6, cy + 8, cx + 1, cy + 7, 2, c);
    line(ctx, cx - 16, cy + 18, cx - 8, cy + 12, 2, c);
    line(ctx, cx - 8, cy + 12, cx - 10, cy + 19, 2, c);
    label(ctx, "OPTO", cx, cy + 36, c);
  },
  transformer(ctx, element) {
    const posts = transformerPosts(element);
    const color = COLORS.transformer;
    const first = {
      x: (posts[0].x + posts[2].x) / 2,
      y: (posts[0].y + posts[2].y) / 2,
    };
    const second = {
      x: (posts[1].x + posts[3].x) / 2,
      y: (posts[1].y + posts[3].y) / 2,
    };
    drawWinding(ctx, posts[0], posts[2], second, color);
    drawWinding(ctx, posts[1], posts[3], first, color);
    const primaryDot = { x: posts[0].x * 0.8 + posts[2].x * 0.2, y: posts[0].y * 0.8 + posts[2].y * 0.2 };
    const fraction = element.params?.reverse_polarity === 1 ? 0.8 : 0.2;
    const secondaryDot = { x: posts[1].x * (1 - fraction) + posts[3].x * fraction, y: posts[1].y * (1 - fraction) + posts[3].y * fraction };
    circle(ctx, primaryDot.x + 7, primaryDot.y, 3, color);
    circle(ctx, secondaryDot.x - 7, secondaryDot.y, 3, color);

    const dx = second.x - first.x;
    const dy = second.y - first.y;
    const length = Math.hypot(dx, dy) || 1;
    const px = -dy / length * 3;
    const py = dx / length * 3;
    line(ctx, first.x + px, first.y + py, second.x + px, second.y + py, 2, color);
    line(ctx, first.x - px, first.y - py, second.x - px, second.y - py, 2, color);

    const ratio = formatValue(element.params.turns_ratio ?? 1);
    label(ctx, `1:${ratio}`, (first.x + second.x) / 2, (first.y + second.y) / 2 - 22, color);
  },
  tapped_transformer(ctx, element) {
    const [primaryA, primaryB, secondaryA, tap, secondaryB] = terminalPoints(element);
    const color = COLORS.tapped_transformer;
    drawWinding(ctx, primaryA, primaryB, secondaryA, color);
    drawWinding(ctx, secondaryA, tap, primaryA, color);
    drawWinding(ctx, tap, secondaryB, primaryA, color);
    line(ctx, (primaryA.x + primaryB.x) / 2 + 3, (primaryA.y + primaryB.y) / 2,
      (secondaryA.x + tap.x) / 2 + 3, (secondaryA.y + tap.y) / 2, 2, color);
    line(ctx, (primaryA.x + primaryB.x) / 2 - 3, (primaryA.y + primaryB.y) / 2,
      (secondaryA.x + tap.x) / 2 - 3, (secondaryA.y + tap.y) / 2, 2, color);
    label(ctx, `1:${formatValue(element.params.turns_ratio ?? 1)}`,
      (primaryA.x + secondaryA.x) / 2, (primaryA.y + secondaryA.y) / 2 - 22, color);
  },
  custom_transformer(ctx, element) {
    const parsed = parseCustomWindingDescription(element.winding_description || "1:1");
    const posts = terminalPoints(element);
    if (!parsed) return;
    const color = COLORS.custom_transformer;
    for (const winding of parsed.windings) {
      const start = posts[winding.node_a];
      const end = posts[winding.node_b];
      if (start && end) drawWinding(ctx, start, end, { x: element.x2, y: element.y }, color);
    }
    label(ctx, element.winding_description || "1:1", (element.x + element.x2) / 2,
      (element.y + element.y2) / 2 - 22, color);
  },
  transmission_line(ctx, element) {
    const [port1A, port2A, port1B, port2B] = terminalPoints(element);
    const color = COLORS.transmission_line;
    line(ctx, port1A.x, port1A.y, port2A.x, port2A.y, 2, color);
    line(ctx, port1B.x, port1B.y, port2B.x, port2B.y, 2, color);
    const length = Math.hypot(port2A.x - port1A.x, port2A.y - port1A.y) || 1;
    const ux = (port2A.x - port1A.x) / length;
    const uy = (port2A.y - port1A.y) / length;
    const middle = { x: (port1A.x + port2A.x) / 2, y: (port1A.y + port2A.y) / 2 };
    for (const offset of [-6, 0, 6]) {
      const x = middle.x + ux * offset;
      const y = middle.y + uy * offset;
      line(ctx, x - uy * 5, y + ux * 5, x + uy * 5, y - ux * 5, 1.5, color);
    }
    label(ctx, `${formatValue(element.params.delay_s ?? 0)}s`,
      middle.x + (port1B.x - port1A.x) * 0.1, middle.y + (port1B.y - port1A.y) * 0.1, color);
  },
  bjt(ctx, element) {
    const [x1, y1, x2, y2] = endpoints(element);
    const a = angle(element);
    const cx = (x1 + x2) / 2;
    const cy = (y1 + y2) / 2;
    ctx.save();
    ctx.translate(cx, cy);
    ctx.rotate(a);
    const isPnp = element.params.pnp === 1;
    line(ctx, -18, 0, -4, 0, 2, COLORS.bjt);
    line(ctx, -4, -12, -4, 12, 2, COLORS.bjt);
    const arrow = isPnp ? -1 : 1;
    line(ctx, -4, -7, 8, -7, 2, COLORS.bjt);
    line(ctx, -4, 7, 8, 7, 2, COLORS.bjt);
    ctx.beginPath();
    ctx.moveTo(8, 7);
    ctx.lineTo(8 - arrow * 5, 7 - 4 * arrow);
    ctx.lineTo(8 - arrow * 5, 7 + 4 * arrow);
    ctx.closePath();
    ctx.fillStyle = COLORS.bjt;
    ctx.fill();
    ctx.restore();
    line(ctx, x1, y1, cx - 18 * Math.cos(a), cy - 18 * Math.sin(a), 2, COLORS.bjt);
    line(ctx, cx + 18 * Math.cos(a), cy + 18 * Math.sin(a), x2, y2, 2, COLORS.bjt);
    const variant = element.params.pnp === 1 ? "PNP" : "NPN";
    label(ctx, variant, cx, cy - 24, COLORS.bjt);
  },
  darlington(ctx, element) {
    symbols.bjt(ctx, element);
    const cx = (element.x + element.x2) / 2;
    const cy = (element.y + element.y2) / 2;
    label(ctx, "DARL", cx, cy - 38, COLORS.darlington);
  },
  jfet(ctx, element) {
    const [x1, y1, x2, y2] = endpoints(element);
    const a = angle(element);
    const cx = (x1 + x2) / 2;
    const cy = (y1 + y2) / 2;
    const isP = element.params.p_channel === 1;
    const color = COLORS.jfet;
    ctx.save();
    ctx.translate(cx, cy);
    ctx.rotate(a);
    line(ctx, -18, 0, -6, 0, 2, color);
    line(ctx, -6, -12, -6, 12, 3, color);
    line(ctx, 6, -12, 6, 12, 2, color);
    line(ctx, 6, -10, 14, -10, 2, color);
    line(ctx, 6, 10, 14, 10, 2, color);
    const arrowDirection = isP ? -1 : 1;
    const arrowX = isP ? -2 : 2;
    ctx.beginPath();
    ctx.moveTo(arrowX, 0);
    ctx.lineTo(arrowX - arrowDirection * 7, -4);
    ctx.lineTo(arrowX - arrowDirection * 7, 4);
    ctx.closePath();
    ctx.fillStyle = color;
    ctx.fill();
    ctx.restore();
    line(ctx, x1, y1, cx - 18 * Math.cos(a), cy - 18 * Math.sin(a), 2, color);
    line(ctx, cx + 14 * Math.cos(a), cy + 10 * Math.sin(a), x2, y2, 2, color);
    const variant = isP ? "P-JFET" : "N-JFET";
    label(ctx, variant, cx, cy - 24, color);
  },
  mosfet(ctx, element) {
    const [x1, y1, x2, y2] = endpoints(element);
    const cx = (x1 + x2) / 2;
    const cy = (y1 + y2) / 2;
    const isPmos = element.params.pnp === 1;
    const color = COLORS.mosfet;
    const gateX = cx - 12;
    const channelX = cx - 5;
    const railX = cx + 12;
    const midY = cy + 10;
    line(ctx, x1, y1, gateX, y1, 2, color);
    line(ctx, gateX, y1, gateX, midY + 13, 2, color);
    line(ctx, gateX, midY - 13, gateX, midY + 13, 3, color);
    for (const offset of [-10, 0, 10]) {
      line(ctx, channelX, midY + offset - 3, channelX, midY + offset + 3, 3, color);
    }
    line(ctx, channelX, midY - 10, railX, midY - 10, 2, color);
    line(ctx, channelX, midY + 10, railX, midY + 10, 2, color);
    line(ctx, x2, y2, railX, y2, 2, color);
    line(ctx, railX, y2, railX, midY - 10, 2, color);
    line(ctx, railX, midY + 10, x2, midY + 10, 2, color);
    line(ctx, x2, midY + 10, x2, y2 + 40, 2, color);
    line(ctx, channelX, midY, railX, midY, 2, color);
    line(ctx, railX, midY, railX, midY + (isPmos ? -10 : 10), 2, color);
    const tip = isPmos ? railX - 3 : channelX + 3;
    const base = isPmos ? tip - 6 : tip + 6;
    ctx.beginPath();
    ctx.moveTo(tip, midY);
    ctx.lineTo(base, midY - 4);
    ctx.lineTo(base, midY + 4);
    ctx.closePath();
    ctx.fillStyle = color;
    ctx.fill();
    const variant = element.params.pnp === 1 ? "PMOS" : "NMOS";
    label(ctx, variant, cx, cy - 24, color);
  },
  ground(ctx, element) {
    const x = element.x;
    const y = element.y;
    line(ctx, x, y, x, y + 8, 2, COLORS.ground);
    for (let i = 0; i < 3; i += 1) {
      const width = 16 - i * 5;
      line(ctx, x - width, y + 8 + i * 5, x + width, y + 8 + i * 5, 2, COLORS.ground);
    }
  },
};

function drawRail(ctx, element, text) {
  const [x1, y1, x2, y2] = endpoints(element);
  const dx = x2 - x1;
  const dy = y2 - y1;
  const length = Math.hypot(dx, dy) || 1;
  const ux = dx / length;
  const uy = dy / length;
  const px = -uy;
  const py = ux;
  const leadLength = Math.max(0, length - 18);
  const lx = x1 + ux * leadLength;
  const ly = y1 + uy * leadLength;
  line(ctx, x1, y1, lx, ly, 2, COLORS.voltage_rail);
  line(ctx, lx - px * 10, ly - py * 10, lx + px * 10, ly + py * 10, 3, COLORS.voltage_rail);
  label(ctx, text, x2 + px * 18, y2 + py * 18, COLORS.voltage_rail);
}

export function formatValue(value) {
  if (value === undefined) return "?";
  const absolute = Math.abs(value);
  if (absolute >= 1e6) return `${(value / 1e6).toPrecision(3)}M`;
  if (absolute >= 1e3) return `${(value / 1e3).toPrecision(3)}k`;
  if (absolute > 0 && absolute < 1e-3) return `${(value * 1e6).toPrecision(3)}µ`;
  if (absolute > 0 && absolute < 1) return `${(value * 1e3).toPrecision(3)}m`;
  return String(Number(value).toPrecision(3));
}

function readVar(name, fallback) {
  if (typeof document === "undefined") return fallback;
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim() || fallback;
}

export function drawSymbol(ctx, element, style = {}) {
  const draw = symbols[element.kind] || (element.kind === "mosfet_body" ? symbols.mosfet : null);
  if (!draw) return;
  ctx.save();
  if (style.selected) {
    ctx.shadowColor = readVar("--accent", "#4f9dff");
    ctx.shadowBlur = 10;
  }
  draw(ctx, element, style);
  ctx.restore();
}

function terminalAnchorPoints(element) {
  return terminalPoints(element);
}

export function hitTest(element, x, y) {
  if (element.kind === "ground") {
    return Math.abs(x - element.x) <= 18 && y >= element.y - 4 && y <= element.y + 26;
  }
  for (const point of terminalAnchorPoints(element)) {
    if (Math.hypot(x - point.x, y - point.y) <= 9) return true;
  }
  const dx = element.x2 - element.x;
  const dy = element.y2 - element.y;
  const lengthSquared = dx * dx + dy * dy || 1;
  const t = Math.max(0, Math.min(1, ((x - element.x) * dx + (y - element.y) * dy) / lengthSquared));
  const px = element.x + t * dx;
  const py = element.y + t * dy;
  return Math.hypot(x - px, y - py) <= 12;
}

export { COLORS };
