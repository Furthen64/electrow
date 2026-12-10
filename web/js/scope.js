function readVar(name, fallback) {
  if (typeof document === "undefined") return fallback;
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim() || fallback;
}

const COLORS = ["#6ee7ff", "#f6c86e", "#a8e6a1", "#ff9ecb", "#c3a6ff", "#9fb0c3"];
const TIME_DIVISIONS = 4;

export class Scope {
  constructor(canvas, capacity = 4096) {
    this.canvas = canvas;
    this.ctx = canvas.getContext("2d");
    this.capacity = capacity;
    this.baseCapacity = capacity;
    this.maxCapacity = 65536;
    this.signals = new Map();
    this.suppressed = new Set();
    this.gapCount = 0;
    this.paletteIndex = 0;
    this.windowSeconds = 0.01;
    this.frozen = false;
    this.captureActive = false;
    this.captureComplete = false;
    this.captureTruncated = false;
    this.captureDuration = null;
    this.captureStartTime = null;
    this.captureEndTime = null;
    this.onCaptureChange = null;
    this.cursorX = null;
    this.selectionStartX = null;
    this.selectionCurrentX = null;
    this.measureCursors = [null, null];
    this.nextMeasureCursor = 0;
    this.measureCursorsEnabled = false;
    this.draggingMeasureCursor = null;
    this.measureChannel = null;
    this.viewRange = null;
    this.plotRange = { start: 0, end: 0 };
    this.onCursor = null;
    this.onMeasure = null;
    this.dpr = 1;
    this.trigger = null;
    this.onDraw = null;
    this.resize();
    new ResizeObserver(() => this.resize()).observe(canvas);
    canvas.addEventListener("pointermove", (event) => {
      const rect = canvas.getBoundingClientRect();
      this.cursorX = Math.min(rect.width - 10, Math.max(44, event.clientX - rect.left));
      if (this.draggingMeasureCursor !== null) {
        this.measureCursors[this.draggingMeasureCursor] = this.timeAtX(this.cursorX, rect);
      } else if (this.selectionStartX !== null) {
        this.selectionCurrentX = this.cursorX;
      }
      this.draw();
    });
    canvas.addEventListener("pointerdown", (event) => {
      if (event.button !== 0) return;
      const rect = canvas.getBoundingClientRect();
      const x = Math.min(rect.width - 10, Math.max(44, event.clientX - rect.left));
      if (this.measureCursorsEnabled) {
        const nearest = this.measureCursors.reduce((best, time, index) => {
          if (time === null) return best;
          const distance = Math.abs(this.timeToX(time, rect) - x);
          return distance <= 12 && (!best || distance < best.distance) ? { index, distance } : best;
        }, null);
        if (nearest) {
          this.draggingMeasureCursor = nearest.index;
        } else {
          this.draggingMeasureCursor = this.nextMeasureCursor;
          this.nextMeasureCursor = 1 - this.nextMeasureCursor;
        }
        this.measureCursors[this.draggingMeasureCursor] = this.timeAtX(x, rect);
        if (event.isTrusted && canvas.setPointerCapture) canvas.setPointerCapture(event.pointerId);
        this.draw();
        event.preventDefault();
        return;
      }
      this.selectionStartX = x;
      this.selectionCurrentX = x;
      if (event.isTrusted && canvas.setPointerCapture) canvas.setPointerCapture(event.pointerId);
      event.preventDefault();
    });
    canvas.addEventListener("pointerup", (event) => {
      if (this.draggingMeasureCursor !== null) {
        this.draggingMeasureCursor = null;
        this.draw();
        return;
      }
      if (this.selectionStartX === null) return;
      const rect = canvas.getBoundingClientRect();
      const endX = Math.min(rect.width - 10, Math.max(44, event.clientX - rect.left));
      const startX = this.selectionStartX;
      this.selectionStartX = null;
      this.selectionCurrentX = null;
      this.cursorX = endX;
      if (Math.abs(endX - startX) >= 8) {
        const left = 44;
        const right = rect.width - 10;
        const span = this.plotRange.end - this.plotRange.start;
        const timeAt = (x) => this.plotRange.start + ((x - left) / Math.max(1, right - left)) * span;
        const first = timeAt(Math.min(startX, endX));
        const last = timeAt(Math.max(startX, endX));
        if (last > first) this.viewRange = { start: first, end: last };
      }
      this.draw();
    });
    canvas.addEventListener("pointercancel", () => {
      this.draggingMeasureCursor = null;
      this.selectionStartX = null;
      this.selectionCurrentX = null;
      this.draw();
    });
    canvas.addEventListener("pointerleave", () => {
      if (this.selectionStartX === null) this.cursorX = null;
      this.draw();
    });
  }

  addChannel({ id, unit = "", label = id, source = "schematic", nodeId = null }) {
    if (!id) return false;
    this.suppressed.delete(id);
    const existing = this.signals.get(id);
    if (existing) {
      existing.unit = unit || existing.unit;
      existing.label = label || existing.label;
      existing.source = source || existing.source;
      existing.nodeId = nodeId || existing.nodeId;
      return false;
    }
    this.signals.set(id, {
      id,
      unit,
      label,
      source,
      nodeId,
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
      if (["schematic", "probe"].includes(signal.source) && !ids.has(id)) this.signals.delete(id);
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
    this.viewRange = null;
    this.draw();
    return true;
  }

  resetView() {
    this.viewRange = null;
    this.draw();
  }

  setFrozen(frozen) {
    this.frozen = Boolean(frozen);
    this.draw();
  }

  startCapture(durationSeconds) {
    if (!Number.isFinite(durationSeconds) || durationSeconds <= 0) return false;
    this.setCapacity(this.baseCapacity);
    this.clear();
    this.frozen = false;
    this.captureDuration = durationSeconds;
    this.captureStartTime = null;
    this.captureEndTime = null;
    this.viewRange = null;
    this.captureActive = true;
    this.captureComplete = false;
    this.captureTruncated = false;
    this.notifyCaptureChange();
    this.draw();
    return true;
  }

  setContinuous() {
    const changed = this.captureActive || this.captureComplete || this.captureDuration !== null;
    this.captureActive = false;
    this.captureComplete = false;
    this.captureTruncated = false;
    this.captureDuration = null;
    this.captureStartTime = null;
    this.captureEndTime = null;
    this.viewRange = null;
    this.frozen = false;
    this.setCapacity(this.baseCapacity);
    if (changed) this.notifyCaptureChange();
    this.draw();
  }

  captureState() {
    const latest = Math.max(0, ...[...this.signals.values()].map((signal) => {
      if (!signal.count) return 0;
      const index = (signal.head - 1 + this.capacity) % this.capacity;
      return signal.times[index];
    }));
    const elapsed = this.captureStartTime === null
      ? 0
      : Math.max(0, Math.min(this.captureDuration || 0, latest - this.captureStartTime));
    return {
      active: this.captureActive,
      complete: this.captureComplete,
      truncated: this.captureTruncated,
      duration: this.captureDuration,
      elapsed,
    };
  }

  notifyCaptureChange() {
    if (this.onCaptureChange) this.onCaptureChange(this.captureState());
  }

  setTrigger(trigger) {
    this.trigger = trigger;
    this.draw();
  }

  setMeasureCursorsEnabled(enabled) {
    this.measureCursorsEnabled = Boolean(enabled);
    this.canvas.style.cursor = this.measureCursorsEnabled ? "ew-resize" : "crosshair";
    this.draw();
  }

  setMeasureChannel(id) {
    this.measureChannel = this.signals.has(id) ? id : null;
    this.draw();
  }

  timeAtX(position, rect = this.canvas.getBoundingClientRect()) {
    const left = 44;
    const right = rect.width - 10;
    const ratio = Math.min(1, Math.max(0, (position - left) / Math.max(1, right - left)));
    return this.plotRange.start + ratio * (this.plotRange.end - this.plotRange.start);
  }

  timeToX(time, rect = this.canvas.getBoundingClientRect()) {
    const left = 44;
    const right = rect.width - 10;
    const span = Math.max(1e-12, this.plotRange.end - this.plotRange.start);
    return left + ((time - this.plotRange.start) / span) * (right - left);
  }

  measureReadout() {
    const channelId = this.measureChannel && this.signals.has(this.measureChannel)
      ? this.measureChannel
      : this.signals.keys().next().value;
    const signal = channelId ? this.signals.get(channelId) : null;
    const read = (time) => {
      if (time === null) return null;
      let best = null;
      let difference = Infinity;
      for (const sample of this.samplesFor(channelId)) {
        if (!Number.isFinite(sample[1])) continue;
        const delta = Math.abs(sample[0] - time);
        if (delta < difference) {
          difference = delta;
          best = sample;
        }
      }
      return best;
    };
    const a = read(this.measureCursors[0]);
    const b = read(this.measureCursors[1]);
    const timeLabel = (time) => time === null ? "—" : `${(time * 1000).toFixed(3)} ms`;
    const valueLabel = (sample) => sample
      ? `${sample[1].toPrecision(5)} ${signal.unit}`.trim()
      : "no sample";
    const parts = [
      `A: ${timeLabel(this.measureCursors[0])} · ${valueLabel(a)}`,
      `B: ${timeLabel(this.measureCursors[1])} · ${valueLabel(b)}`,
    ];
    if (this.measureCursors[0] !== null && this.measureCursors[1] !== null) {
      const deltaTime = this.measureCursors[1] - this.measureCursors[0];
      parts.push(`Δt: ${(deltaTime * 1000).toFixed(3)} ms`);
      parts.push(`1/Δt: ${deltaTime === 0 ? "n/a" : `${(1 / Math.abs(deltaTime)).toPrecision(5)} Hz`}`);
      parts.push(`Δvalue: ${a && b ? `${(b[1] - a[1]).toPrecision(5)} ${signal.unit}`.trim() : "n/a"}`);
    } else {
      parts.push("Place both cursors to measure");
    }
    return signal ? parts.join(" · ") : "";
  }

  addSample(time, values) {
    if (this.frozen) return;
    if (this.captureDuration !== null && !this.captureActive) return;
    if (this.captureActive && this.captureStartTime === null) {
      this.captureStartTime = time;
      this.captureEndTime = time + this.captureDuration;
    }
    if (this.captureActive && time > this.captureEndTime) {
      this.finishCapture(false);
      return;
    }
    if (this.captureActive && !this.ensureCaptureCapacity()) {
      this.finishCapture(true);
      return;
    }
    for (const [id, value] of Object.entries(values)) {
      const signal = this.signals.get(id);
      if (!signal || !Number.isFinite(value)) continue;
      this.storeSample(signal, time, value, false);
    }
    if (this.captureActive && time >= this.captureEndTime) this.finishCapture(false);
  }

  addAcquisition(page) {
    if (page.reset) {
      this.clear();
      if (this.captureActive) {
        this.captureStartTime = null;
        this.captureEndTime = null;
      }
    }
    if (page.gap) {
      this.gapCount += 1;
      for (const signal of this.signals.values()) signal.pendingBreak = true;
    }
    if (this.frozen || (this.captureDuration !== null && !this.captureActive)) {
      this.draw();
      return;
    }
    for (const sample of page.samples || []) {
      if (this.captureActive && this.captureStartTime === null) {
        this.captureStartTime = sample.time_s;
        this.captureEndTime = sample.time_s + this.captureDuration;
      }
      if (this.captureActive && sample.time_s > this.captureEndTime) {
        this.finishCapture(false);
        break;
      }
      if (this.captureActive && !this.ensureCaptureCapacity()) {
        this.finishCapture(true);
        break;
      }
      for (const signal of this.signals.values()) {
        const value = sample.values?.[signal.id];
        this.storeSample(signal, sample.time_s, value, Boolean(sample.gap_before));
      }
      if (this.captureActive && sample.time_s >= this.captureEndTime) {
        this.finishCapture(false);
        break;
      }
    }
    this.draw();
    if (this.captureActive) this.notifyCaptureChange();
  }

  finishCapture(truncated) {
    if (!this.captureActive) return;
    this.captureActive = false;
    this.captureComplete = !truncated;
    this.captureTruncated = truncated;
    this.notifyCaptureChange();
  }

  ensureCaptureCapacity() {
    if ([...this.signals.values()].every((signal) => signal.count < this.capacity)) return true;
    if (this.capacity >= this.maxCapacity) return false;
    this.setCapacity(Math.min(this.capacity * 2, this.maxCapacity));
    return true;
  }

  setCapacity(capacity) {
    if (capacity === this.capacity) return;
    for (const signal of this.signals.values()) {
      const samples = this.samples(signal);
      signal.times = new Float64Array(capacity);
      signal.values = new Float64Array(capacity);
      signal.breaks = new Uint8Array(capacity);
      signal.count = Math.min(samples.length, capacity);
      signal.head = signal.count % capacity;
      const retained = samples.slice(-capacity);
      retained.forEach(([time, value, breakBefore], index) => {
        signal.times[index] = time;
        signal.values[index] = value;
        signal.breaks[index] = breakBefore ? 1 : 0;
      });
    }
    this.capacity = capacity;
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
    this.viewRange = null;
    this.selectionStartX = null;
    this.selectionCurrentX = null;
    this.measureCursors = [null, null];
    this.nextMeasureCursor = 0;
    this.draggingMeasureCursor = null;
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
    this.measureCursors = [null, null];
    this.nextMeasureCursor = 0;
    this.measureChannel = null;
    this.draggingMeasureCursor = null;
  }

  resize() {
    const rect = this.canvas.getBoundingClientRect();
    this.dpr = window.devicePixelRatio || 1;
    this.canvas.width = Math.max(1, Math.round(rect.width * this.dpr));
    this.canvas.height = Math.max(1, Math.round(rect.height * this.dpr));
    this.draw();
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
    if (this.cursorX === null) return "";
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

    const plotted = new Map();
    let latest = 0;
    for (const signal of this.signals.values()) {
      const samples = this.samples(signal);
      plotted.set(signal.id, samples);
      for (const [time] of samples) {
        latest = Math.max(latest, time);
      }
    }
    const rolling = this.captureDuration === null && this.viewRange === null;
    const defaultStart = this.captureStartTime ?? latest - this.windowSeconds;
    const defaultEnd = this.captureComplete && this.captureEndTime !== null
      ? this.captureEndTime
      : latest;
    const start = this.viewRange?.start ?? defaultStart;
    const plotEnd = this.viewRange?.end ?? defaultEnd;
    this.plotRange = { start, end: plotEnd };
    const groups = new Map();
    for (const signal of this.signals.values()) {
      const unit = signal.unit || "V";
      if (!groups.has(unit)) groups.set(unit, { min: Infinity, max: -Infinity });
      const group = groups.get(unit);
      for (const [time, value] of plotted.get(signal.id)) {
        if (time < start || time > plotEnd) continue;
        const scaled = value * signal.scale;
        if (Number.isFinite(scaled)) {
          group.min = Math.min(group.min, scaled);
          group.max = Math.max(group.max, scaled);
        }
      }
    }
    for (const [unit, group] of groups) {
      if (!Number.isFinite(group.min)) {
        group.min = -1;
        group.max = 1;
      } else if (rolling) {
        // Keep the zero reference and use power-of-two ranges so gradual changes
        // in a signal move its trace instead of continually rescaling it.
        if (unit === "V") {
          group.min = group.min < 0 ? -(2 ** Math.ceil(Math.log2(-group.min))) : 0;
          group.max = group.max > 0 ? 2 ** Math.ceil(Math.log2(group.max)) : 0;
          if (group.min === 0 && group.max === 0) group.max = 1e-6;
        } else {
          const peak = Math.max(1e-6, Math.abs(group.min), Math.abs(group.max));
          const limit = 2 ** Math.ceil(Math.log2(peak));
          group.min = group.min < 0 ? -limit : 0;
          group.max = group.max > 0 || group.min === 0 ? limit : 0;
        }
      } else if (group.max - group.min < 1e-12) {
        const pad = Math.max(1e-6, Math.abs(group.max) * 0.1);
        group.min -= pad;
        group.max += pad;
      }
      if (unit === "V") {
        const margin = Math.max(-group.min, group.max) * 0.1;
        group.min = Math.min(group.min, -margin);
        group.max = Math.max(group.max, margin);
      }
    }
    const x = (time) => left + ((time - start) / Math.max(1e-12, plotEnd - start)) * (right - left);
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
    const division = (rolling ? this.windowSeconds : plotEnd - start) / TIME_DIVISIONS;
    const gridOffset = rolling ? (plotEnd % division) / division : 0;
    for (let i = 0; i + gridOffset <= TIME_DIVISIONS; i += 1) {
      const gx = right - ((right - left) * (i + gridOffset)) / TIME_DIVISIONS;
      ctx.moveTo(gx, top);
      ctx.lineTo(gx, bottom);
    }
    ctx.stroke();

    if (groups.has("V")) {
      const zeroY = y(0, "V");
      ctx.strokeStyle = readVar("--label", "#c7d3e2");
      ctx.lineWidth = 1;
      ctx.setLineDash([4, 4]);
      ctx.beginPath();
      ctx.moveTo(left, zeroY);
      ctx.lineTo(right, zeroY);
      ctx.stroke();
      ctx.setLineDash([]);
    }

    ctx.fillStyle = readVar("--muted", "#7f8fa4");
    const timeLabelFont = "10px ui-monospace, monospace";
    const voltageLabelFont = "12px system-ui, -apple-system, 'Segoe UI', sans-serif";
    ctx.font = timeLabelFont;
    for (const [unit, group] of groups) {
      const axis = unit === "A" ? right + 4 : unit === "W" ? right - 34 : left - 5;
      ctx.textAlign = unit === "A" ? "left" : "right";
      ctx.font = voltageLabelFont;
      ctx.fillText(`${group.max.toPrecision(3)} ${unit}`, axis, top + 8);
      ctx.fillText(`${group.min.toPrecision(3)} ${unit}`, axis, bottom - 2);
      const zeroY = y(0, unit);
      // Skip when the line hugs an edge: the end label already shows 0.00 V.
      if (unit === "V" && zeroY - top > 12 && bottom - zeroY > 12) {
        ctx.fillText("0.00 V", axis, zeroY - 4);
      }
      ctx.font = timeLabelFont;
    }
    const timeLabelY = bottom + 15;
    const timeLabelWidth = Math.max(1, (right - left) / 3 - 4);
    ctx.textAlign = "left";
    ctx.fillText(`${(start * 1000).toFixed(2)} ms`, left, timeLabelY, timeLabelWidth);
    ctx.textAlign = "right";
    ctx.fillText(`${(plotEnd * 1000).toFixed(2)} ms`, right, timeLabelY, timeLabelWidth);
    if (division > 0) {
      ctx.textAlign = "center";
      const milliseconds = Number((division * 1000).toPrecision(4));
      ctx.fillText(`${milliseconds} ms/div`, (left + right) / 2, timeLabelY, timeLabelWidth);
    }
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
        if (time > plotEnd) break;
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

    if (this.selectionStartX !== null && this.selectionCurrentX !== null) {
      const selectionLeft = Math.min(this.selectionStartX, this.selectionCurrentX);
      const selectionWidth = Math.abs(this.selectionCurrentX - this.selectionStartX);
      ctx.fillStyle = "rgba(79, 157, 255, 0.18)";
      ctx.fillRect(selectionLeft, top, selectionWidth, bottom - top);
      ctx.strokeStyle = readVar("--accent", "#4f9dff");
      ctx.lineWidth = 1;
      ctx.strokeRect(selectionLeft, top, selectionWidth, bottom - top);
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
    for (let index = 0; index < this.measureCursors.length; index += 1) {
      const time = this.measureCursors[index];
      if (time === null || time < start || time > plotEnd) continue;
      const position = x(time);
      const color = index === 0 ? "#70e1a1" : "#ffbf69";
      ctx.strokeStyle = color;
      ctx.fillStyle = color;
      ctx.lineWidth = 1.5;
      ctx.setLineDash([5, 3]);
      ctx.beginPath();
      ctx.moveTo(position, top);
      ctx.lineTo(position, bottom);
      ctx.stroke();
      ctx.setLineDash([]);
      ctx.textAlign = "center";
      ctx.fillText(index === 0 ? "A" : "B", position, top + 23);
    }
    if (this.trigger && this.trigger.time >= start && this.trigger.time <= plotEnd) {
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
    if (this.onCursor) this.onCursor(this.cursorReadout(start, plotEnd, rect));
    if (this.onMeasure) this.onMeasure(this.measureReadout());
    if (this.onDraw) this.onDraw();
  }
}
