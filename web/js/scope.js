function readVar(name, fallback) {
  if (typeof document === "undefined") return fallback;
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim() || fallback;
}

const COLORS = ["#6ee7ff", "#f6c86e", "#a8e6a1", "#ff9ecb", "#c3a6ff", "#9fb0c3"];

export class Scope {
  constructor(canvas, capacity = 4096) {
    this.canvas = canvas;
    this.ctx = canvas.getContext("2d");
    this.capacity = capacity;
    this.signals = new Map();
    this.suppressed = new Set();
    this.gapCount = 0;
    this.paletteIndex = 0;
    this.windowSeconds = 0.01;
    this.frozen = false;
    this.cursorX = null;
    this.onCursor = null;
    this.dpr = 1;
    this.trigger = null;
    this.onDraw = null;
    this.resize();
    new ResizeObserver(() => this.resize()).observe(canvas);
    canvas.addEventListener("pointermove", (event) => {
      const rect = canvas.getBoundingClientRect();
      this.cursorX = Math.min(rect.width - 10, Math.max(44, event.clientX - rect.left));
      this.draw();
    });
    canvas.addEventListener("pointerleave", () => {
      this.cursorX = null;
      this.draw();
    });
  }

  addChannel({ id, unit = "", label = id, source = "schematic" }) {
    if (!id) return false;
    this.suppressed.delete(id);
    const existing = this.signals.get(id);
    if (existing) {
      existing.unit = unit || existing.unit;
      existing.label = label || existing.label;
      return false;
    }
    this.signals.set(id, {
      id,
      unit,
      label,
      source,
      scale: 1,
      color: COLORS[this.paletteIndex % COLORS.length],
      times: new Float64Array(this.capacity),
      values: new Float64Array(this.capacity),
      breaks: new Uint8Array(this.capacity),
      head: 0,
      count: 0,
      pendingBreak: false,
    });
    this.paletteIndex += 1;
    return true;
  }

  removeChannel(id) {
    this.suppressed.add(id);
    return this.signals.delete(id);
  }

  setSignals(signals) {
    const ids = new Set(signals.filter((signal) => !this.suppressed.has(signal.id)).map((signal) => signal.id));
    for (const [id, signal] of [...this.signals]) {
      if (signal.source === "schematic" && !ids.has(id)) this.signals.delete(id);
    }
    for (const signal of signals) {
      if (!this.suppressed.has(signal.id)) this.addChannel(signal);
    }
  }

  samplesFor(id) {
    const signal = this.signals.get(id);
    return signal ? this.samples(signal) : [];
  }

  channelList() {
    return [...this.signals.values()].map((signal) => ({
      id: signal.id,
      unit: signal.unit,
      label: signal.label,
      color: signal.color,
      count: signal.count,
      scale: signal.scale,
    }));
  }

  setChannelScale(id, scale) {
    const signal = this.signals.get(id);
    if (!signal || !Number.isFinite(scale) || scale <= 0) return false;
    signal.scale = scale;
    this.draw();
    return true;
  }

  setWindowSeconds(seconds) {
    if (!Number.isFinite(seconds) || seconds <= 0) return false;
    this.windowSeconds = Math.min(10, Math.max(0.0001, seconds));
    this.draw();
    return true;
  }

  setFrozen(frozen) {
    this.frozen = Boolean(frozen);
    this.draw();
  }

  setTrigger(trigger) {
    this.trigger = trigger;
    this.draw();
  }

  addSample(time, values) {
    if (this.frozen) return;
    for (const [id, value] of Object.entries(values)) {
      const signal = this.signals.get(id);
      if (!signal || !Number.isFinite(value)) continue;
      this.storeSample(signal, time, value, false);
    }
  }

  addAcquisition(page) {
    if (page.reset) this.clear();
    if (page.gap) {
      this.gapCount += 1;
      for (const signal of this.signals.values()) signal.pendingBreak = true;
    }
    if (this.frozen) {
      this.draw();
      return;
    }
    for (const sample of page.samples || []) {
      for (const signal of this.signals.values()) {
        const value = sample.values?.[signal.id];
        this.storeSample(signal, sample.time_s, value, Boolean(sample.gap_before));
      }
    }
    this.draw();
  }

  storeSample(signal, time, value, gapBefore) {
    const available = Number.isFinite(value);
    signal.times[signal.head] = time;
    signal.values[signal.head] = available ? value : Number.NaN;
    signal.breaks[signal.head] = gapBefore || signal.pendingBreak || !available ? 1 : 0;
    signal.pendingBreak = !available;
    signal.head = (signal.head + 1) % this.capacity;
    signal.count = Math.min(signal.count + 1, this.capacity);
  }

  clear() {
    this.gapCount = 0;
    for (const signal of this.signals.values()) {
      signal.head = 0;
      signal.count = 0;
      signal.pendingBreak = false;
    }
  }

  reset() {
    this.signals.clear();
    this.suppressed.clear();
    this.paletteIndex = 0;
  }

  resize() {
    const rect = this.canvas.getBoundingClientRect();
    this.dpr = window.devicePixelRatio || 1;
    this.canvas.width = Math.max(1, Math.round(rect.width * this.dpr));
    this.canvas.height = Math.max(1, Math.round(rect.height * this.dpr));
  }

  samples(signal) {
    const start = (signal.head - signal.count + this.capacity) % this.capacity;
    const result = [];
    for (let i = 0; i < signal.count; i += 1) {
      const index = (start + i) % this.capacity;
      result.push([signal.times[index], signal.values[index], signal.breaks[index] === 1]);
    }
    return result;
  }

  toCSV() {
    const lines = ["time_s,id,value,unit"];
    for (const signal of this.signals.values()) {
      for (const [time, value, breakBefore] of this.samples(signal)) {
        if (breakBefore) lines.push(`${time},${signal.id},GAP,${signal.unit}`);
        if (!Number.isFinite(value)) continue;
        lines.push(`${time},${signal.id},${value},${signal.unit}`);
      }
    }
    return lines.join("\n");
  }

  cursorReadout(start, latest, rect) {
    if (this.cursorX === null) return "Move the cursor over the scope to read values.";
    const left = 44;
    const right = rect.width - 10;
    const ratio = Math.min(1, Math.max(0, (this.cursorX - left) / Math.max(1e-12, right - left)));
    const time = start + ratio * Math.max(1e-12, latest - start);
    const parts = [`t=${(time * 1000).toFixed(3)} ms`];
    for (const signal of this.signals.values()) {
      let best = null;
      let difference = Infinity;
      for (const sample of this.samples(signal)) {
        if (!Number.isFinite(sample[1])) continue;
        const delta = Math.abs(sample[0] - time);
        if (delta < difference) {
          difference = delta;
          best = sample;
        }
      }
      if (best) parts.push(`${signal.label}=${best[1].toPrecision(5)} ${signal.unit}`.trim());
    }
    return parts.join(" · ");
  }

  draw() {
    const ctx = this.ctx;
    const rect = this.canvas.getBoundingClientRect();
    ctx.setTransform(this.dpr, 0, 0, this.dpr, 0, 0);
    ctx.clearRect(0, 0, rect.width, rect.height);
    ctx.fillStyle = readVar("--canvas-bg", "#0a0e13");
    ctx.fillRect(0, 0, rect.width, rect.height);
    const left = 44;
    const right = rect.width - 10;
    const top = 10;
    const bottom = rect.height - 24;

    const groups = new Map();
    const plotted = new Map();
    let latest = 0;
    for (const signal of this.signals.values()) {
      const samples = this.samples(signal);
      plotted.set(signal.id, samples);
      const unit = signal.unit || "V";
      if (!groups.has(unit)) groups.set(unit, { min: Infinity, max: -Infinity });
      const group = groups.get(unit);
      for (const [time, value] of samples) {
        latest = Math.max(latest, time);
        const scaled = value * signal.scale;
        if (Number.isFinite(scaled)) {
          group.min = Math.min(group.min, scaled);
          group.max = Math.max(group.max, scaled);
        }
      }
    }
    for (const group of groups.values()) {
      if (!Number.isFinite(group.min)) {
        group.min = -1;
        group.max = 1;
      }
      if (group.max - group.min < 1e-12) {
        const pad = Math.max(1e-6, Math.abs(group.max) * 0.1);
        group.min -= pad;
        group.max += pad;
      }
    }
    const start = Math.max(0, latest - this.windowSeconds);
    const x = (time) => left + ((time - start) / Math.max(1e-12, latest - start)) * (right - left);
    const y = (value, unit) => {
      const group = groups.get(unit || "V");
      return bottom - ((value - group.min) / (group.max - group.min)) * (bottom - top);
    };

    ctx.strokeStyle = readVar("--grid", "#243040");
    ctx.lineWidth = 1;
    ctx.beginPath();
    for (let i = 0; i <= 4; i += 1) {
      const gy = top + ((bottom - top) * i) / 4;
      ctx.moveTo(left, gy);
      ctx.lineTo(right, gy);
    }
    for (let i = 0; i <= 4; i += 1) {
      const gx = left + ((right - left) * i) / 4;
      ctx.moveTo(gx, top);
      ctx.lineTo(gx, bottom);
    }
    ctx.stroke();

    ctx.fillStyle = readVar("--muted", "#7f8fa4");
    ctx.font = "10px ui-monospace, monospace";
    for (const [unit, group] of groups) {
      const axis = unit === "A" ? right + 4 : unit === "W" ? right - 34 : left - 5;
      ctx.textAlign = unit === "A" ? "left" : "right";
      ctx.fillText(`${group.max.toPrecision(3)} ${unit}`, axis, top + 8);
      ctx.fillText(`${group.min.toPrecision(3)} ${unit}`, axis, bottom - 2);
    }
    ctx.textAlign = "center";
    ctx.fillText(`${(start * 1000).toFixed(2)} ms`, left + 20, bottom + 15);
    ctx.fillText(`${(latest * 1000).toFixed(2)} ms`, right - 20, bottom + 15);
    if (this.gapCount) {
      ctx.fillStyle = "#ff9b72";
      ctx.textAlign = "right";
      ctx.fillText(`data gap ×${this.gapCount}`, right - 6, top + 14);
    }

    let legend = 0;
    for (const signal of this.signals.values()) {
      ctx.beginPath();
      let segment = [];
      const drawSegment = () => {
        if (!segment.length) return;
        const buckets = new Map();
        for (const [time, value] of segment) {
          const px = Math.floor(x(time));
          const scaled = value * signal.scale;
          const bucket = buckets.get(px) || { min: Infinity, max: -Infinity };
          bucket.min = Math.min(bucket.min, scaled);
          bucket.max = Math.max(bucket.max, scaled);
          buckets.set(px, bucket);
        }
        let first = true;
        for (const [px, bucket] of buckets) {
          const low = y(bucket.min, signal.unit);
          const high = y(bucket.max, signal.unit);
          if (first) {
            ctx.moveTo(px, low);
            first = false;
          } else {
            ctx.lineTo(px, low);
          }
          ctx.lineTo(px, high);
        }
        segment = [];
      };
      for (const [time, value, breakBefore] of plotted.get(signal.id)) {
        if (time < start) continue;
        if (!Number.isFinite(value)) {
          drawSegment();
          continue;
        }
        if (breakBefore) drawSegment();
        segment.push([time, value]);
      }
      drawSegment();
      ctx.strokeStyle = signal.color;
      ctx.lineWidth = 1.8;
      ctx.stroke();
      ctx.fillStyle = signal.color;
      ctx.textAlign = "left";
      const suffix = signal.scale === 1 ? "" : ` ×${signal.scale}`;
      ctx.fillText(`${signal.label} (${signal.unit})${suffix}`, left + 8 + legend, top + 12);
      legend += 100;
    }

    if (this.cursorX !== null) {
      ctx.strokeStyle = readVar("--muted", "#7f8fa4");
      ctx.lineWidth = 1;
      ctx.setLineDash([3, 3]);
      ctx.beginPath();
      ctx.moveTo(this.cursorX, top);
      ctx.lineTo(this.cursorX, bottom);
      ctx.stroke();
      ctx.setLineDash([]);
    }
    if (this.trigger && this.trigger.time >= start && this.trigger.time <= latest) {
      ctx.strokeStyle = "#ff9ecb";
      ctx.setLineDash([6, 4]);
      ctx.lineWidth = 1.5;
      ctx.beginPath();
      ctx.moveTo(x(this.trigger.time), top);
      ctx.lineTo(x(this.trigger.time), bottom);
      ctx.stroke();
      ctx.setLineDash([]);
      ctx.fillStyle = "#ff9ecb";
      ctx.textAlign = "center";
      ctx.fillText(this.trigger.edge === "falling" ? "falling" : "rising", x(this.trigger.time), top - 1);
    }
    if (this.onCursor) this.onCursor(this.cursorReadout(start, latest, rect));
    if (this.onDraw) this.onDraw();
  }
}
