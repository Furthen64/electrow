import { GRID, snap, nodeId, terminalPoints, elementBox, routeOrthogonal, movePostGeometry, placementFlags } from "./circuit.js";
import { drawSymbol, hitTest, COLORS } from "./symbols.js";
import { canvasTheme } from "./theme.js";

export class SchematicView {
  constructor(canvas, callbacks = {}) {
    this.canvas = canvas;
    this.ctx = canvas.getContext("2d");
    this.callbacks = callbacks;
    this.document = null;
    this.snapshot = null;
    this.tool = "select";
    this.camera = { x: 200, y: 160 };
    this.zoom = 1;
    this.selected = null;
    this.selection = new Set();
    this.anchor = null;
    this.box = null;
    this.hover = null;
    this.pointer = null;
    this.wireStart = null;
    this.preview = null;
    this.postPreview = null;
    this.phase = 0;
    this.lastFrame = 0;
    this.dragMode = "element";
    this.probeNodes = new Set();
    this.diagnosticNodeIds = new Set();
    this.display = this.loadDisplaySettings();
    this.printView = false;
    this.dpr = 1;
    this.lastClickTime = 0;

    canvas.addEventListener("pointerdown", (event) => this.onDown(event));
    canvas.addEventListener("pointermove", (event) => this.onMove(event));
    canvas.addEventListener("pointerup", (event) => this.onUp(event));
    canvas.addEventListener("pointercancel", (event) => this.onCancel(event));
    canvas.addEventListener("wheel", (event) => this.onWheel(event), { passive: false });
    canvas.addEventListener("contextmenu", (event) => {
      event.preventDefault();
      const world = this.toWorld(event.clientX, event.clientY);
      const hit = this.findHit(world);
      this.callbacks.onContextMenu?.(event.clientX, event.clientY, world, hit);
    });
    this.resize();
    this.bindDisplaySettings();
    new ResizeObserver(() => this.resize()).observe(canvas);
    requestAnimationFrame((time) => this.frame(time));
  }

  setDocument(document) {
    this.document = document;
  }

  loadDisplaySettings() {
    const defaults = { values: true, current: true, electronFlow: false, voltageColor: false, powerColor: false, grid: true, gridSpacing: "auto", crosshair: false };
    try {
      const stored = JSON.parse(localStorage.getItem("electrow.display") || "{}");
      delete stored.print; // Print view is URL-driven, not a saved display preference.
      return { ...defaults, ...stored };
    } catch { return defaults; }
  }

  bindDisplaySettings() {
    const controls = {
      "display-values": "values", "display-current": "current",
      "display-electron-flow": "electronFlow", "display-voltage-color": "voltageColor",
      "display-power-color": "powerColor", "display-grid": "grid", "display-crosshair": "crosshair",
    };
    for (const [id, key] of Object.entries(controls)) {
      const input = document.getElementById(id);
      if (!input) continue;
      input.checked = Boolean(this.display[key]);
      input.addEventListener("change", () => {
        this.display[key] = input.checked;
        this.saveDisplaySettings();
      });
    }
    const gridSpacing = document.getElementById("display-grid-spacing");
    if (gridSpacing) {
      gridSpacing.value = ["auto", "10", "20", "40", "80"].includes(String(this.display.gridSpacing)) ? String(this.display.gridSpacing) : "auto";
      gridSpacing.addEventListener("change", () => {
        this.display.gridSpacing = gridSpacing.value;
        this.saveDisplaySettings();
      });
    }
    const printButton = document.getElementById("display-print");
    if (printButton) {
      printButton.addEventListener("click", () => this.callbacks.onOpenPrintView?.());
    }
    document.getElementById("exit-print-view")?.addEventListener("click", () => this.callbacks.onClosePrintView?.());
    this.canvas.classList.toggle("crosshair-cursor", this.display.crosshair);
  }

  setPrintView(enabled) {
    this.printView = Boolean(enabled);
    const printButton = document.getElementById("display-print");
    if (printButton) {
      printButton.setAttribute("aria-pressed", String(this.printView));
      printButton.classList.toggle("active", this.printView);
    }
    document.body.classList.toggle("print-presentation", this.printView);
    this.draw();
  }

  saveDisplaySettings() {
    try { localStorage.setItem("electrow.display", JSON.stringify(this.display)); } catch (_) {}
    this.canvas.classList.toggle("crosshair-cursor", this.display.crosshair);
    this.draw();
  }

  setSnapshot(snapshot) {
    this.snapshot = snapshot;
  }

  startPlacement(kind, defaults = null) {
    this.tool = "select";
    this.wireStart = null;
    this.placement = { kind, defaults };
    this.canvas.style.cursor = "crosshair";
  }

  cancelPlacement() {
    this.placement = null;
    this.canvas.style.cursor = "default";
  }

  setTool(tool) {
    this.tool = tool;
    this.wireStart = null;
    this.placement = null;
    this.canvas.style.cursor = tool.startsWith("wire") || tool === "probe" ? "crosshair" : tool === "pan" ? "grab" : "default";
  }

  setProbeNodes(nodeIds) {
    this.probeNodes = new Set(nodeIds || []);
    this.draw();
  }

  resize() {
    const rect = this.canvas.getBoundingClientRect();
    this.dpr = window.devicePixelRatio || 1;
    this.canvas.width = Math.max(1, Math.round(rect.width * this.dpr));
    this.canvas.height = Math.max(1, Math.round(rect.height * this.dpr));
  }

  toWorld(clientX, clientY) {
    const rect = this.canvas.getBoundingClientRect();
    return {
      x: (clientX - rect.left - rect.width / 2) / this.zoom + this.camera.x,
      y: (clientY - rect.top - rect.height / 2) / this.zoom + this.camera.y,
    };
  }

  onDown(event) {
    this.canvas.setPointerCapture(event.pointerId);
    const now = performance.now();
    if (now - this.lastClickTime < 300 && !this.tool.startsWith("wire") && this.tool !== "probe") {
      const world = this.toWorld(event.clientX, event.clientY);
      const hit = this.findHit(world);
      this.callbacks.onDoubleClick?.(hit ? hit.id : null);
    }
    this.lastClickTime = now;
    const world = this.toWorld(event.clientX, event.clientY);
    if (event.button === 1 || event.button === 2 || this.tool === "pan") {
      this.pointer = { mode: "pan", x: event.clientX, y: event.clientY, camera: { ...this.camera } };
      return;
    }
    if (this.tool === "probe") {
      const target = this.findProbeTarget(world);
      if (target) this.callbacks.onProbe?.(target);
      else this.callbacks.onProbe?.(null);
      return;
    }
    if (this.tool === "wire") {
      this.pointerWorld = world;
      const point = this.snapToTerminal(world, null, true);
      if (!this.wireStart) {
        this.wireStart = point;
      } else {
        this.callbacks.onWire?.(this.wireStart, point, true);
        this.wireStart = null;
      }
      return;
    }
    if (this.tool === "select" && !this.placement && event.button === 0) {
      const wiper = this.findWiperHit(world);
      if (wiper) {
        this.anchor = wiper.id;
        this.selected = wiper.id;
        this.selection = new Set([wiper.id]);
        this.callbacks.onSelect?.({ anchor: wiper.id, ids: [wiper.id] });
        this.pointer = { mode: "wiper", id: wiper.id, start: wiper.start, end: wiper.end };
        this.wiperPreview = wiper.ratio;
        this.wiperSent = wiper.ratio;
        return;
      }
      const post = this.findPostHit(world);
      if (post) {
        this.anchor = post.elementId;
        this.pointer = { mode: "post", id: post.elementId, postIndex: post.postIndex, originX: post.x, originY: post.y };
        this.postPreview = { x: post.x, y: post.y };
        if (!this.selection.has(post.elementId)) {
          this.selection = new Set([post.elementId]);
          this.selected = post.elementId;
          this.callbacks.onSelect?.({ anchor: post.elementId, ids: [...this.selection] });
        }
        return;
      }
    }
    if (this.placement) {
      const point = this.snapToTerminal(world, null, true);
      const kind = this.placement.kind;
      const defaults = this.placement.defaults ? { ...this.placement.defaults } : null;
      this.placement = null;
      this.callbacks.onPlace?.(kind, point.x, point.y, point.x + GRID * 5, point.y, defaults, point);
      return;
    }
    const hit = this.findHit(world);
    if (hit?.kind === "switch" && hit.params?.momentary === 1) {
      this.pointer = { mode: "momentary", id: hit.id };
      this.selected = hit.id;
      this.selection = new Set([hit.id]);
      this.callbacks.onSelect?.({ anchor: hit.id, ids: [hit.id] });
      this.callbacks.onMomentary?.(hit.id, true);
      return;
    }
    const modifier = event.shiftKey || event.ctrlKey || event.metaKey;
    if (hit) {
      this.anchor = hit.id;
      if (modifier) {
        if (this.selection.has(hit.id)) this.selection.delete(hit.id);
        else this.selection.add(hit.id);
      } else if (!this.selection.has(hit.id)) {
        this.selection = new Set([hit.id]);
      }
      this.selected = this.anchor;
      this.callbacks.onSelect?.({ anchor: this.anchor, ids: [...this.selection] });
      if (this.selection.has(hit.id)) {
        this.pointer = {
          mode: "drag",
          ids: [...this.selection],
          start: world,
        };
        this.preview = { ids: [...this.selection], dx: 0, dy: 0 };
      }
      return;
    }
    if (!modifier) this.selection = new Set();
    this.anchor = null;
    this.selected = null;
    this.callbacks.onSelect?.({ anchor: null, ids: [...this.selection] });
    this.pointer = { mode: "box", start: world, modifier };
    this.preview = null;
  }

  onMove(event) {
    const world = this.toWorld(event.clientX, event.clientY);
    this.pointerWorld = world;
    this.hover = this.findHit(world)?.id || null;
    if (!this.pointer) return;
    if (this.pointer.mode === "pan") {
      this.camera.x = this.pointer.camera.x - (event.clientX - this.pointer.x) / this.zoom;
      this.camera.y = this.pointer.camera.y - (event.clientY - this.pointer.y) / this.zoom;
    } else if (this.pointer.mode === "post") {
      const point = this.snapToTerminal(world, this.pointer.id);
      this.postPreview = { x: point.x, y: point.y };
    } else if (this.pointer.mode === "wiper") {
      this.wiperPreview = this.projectWiper(world, this.pointer.start, this.pointer.end);
      const ratio = Math.round(this.wiperPreview * 100) / 100;
      if (ratio !== this.wiperSent) {
        this.wiperSent = ratio;
        this.callbacks.onWiperDrag?.(this.pointer.id, ratio);
      }
    } else if (this.pointer.mode === "drag") {
      this.preview = {
        ids: this.pointer.ids,
        dx: snap(world.x - this.pointer.start.x),
        dy: snap(world.y - this.pointer.start.y),
      };
    } else if (this.pointer.mode === "box") {
      this.box = {
        x0: this.pointer.start.x,
        y0: this.pointer.start.y,
        x1: world.x,
        y1: world.y,
      };
    }
  }

  onUp(event) {
    if (this.canvas.hasPointerCapture(event.pointerId)) {
      this.canvas.releasePointerCapture(event.pointerId);
    }
    if (this.pointer?.mode === "post") {
      const point = this.postPreview || { x: this.pointer.originX, y: this.pointer.originY };
      if (point.x !== this.pointer.originX || point.y !== this.pointer.originY) {
        this.callbacks.onPostDrag?.(this.pointer.id, this.pointer.postIndex, point.x, point.y);
      }
    } else if (this.pointer?.mode === "wiper") {
      this.callbacks.onWiperDrag?.(this.pointer.id, this.wiperPreview ?? 0.5);
    } else if (this.pointer?.mode === "momentary") {
      this.callbacks.onMomentary?.(this.pointer.id, false);
    } else if (this.pointer?.mode === "drag" && this.preview) {
      const { dx, dy } = this.preview;
      if (dx || dy) this.callbacks.onMove?.(this.pointer.ids, dx, dy);
    } else if (this.pointer?.mode === "box" && this.box) {
      const ids = this.elementsInBox(this.box);
      if (this.pointer.modifier) {
        this.selection = new Set([...this.selection, ...ids]);
      } else {
        this.selection = new Set(ids);
      }
      this.anchor = ids.length ? ids[ids.length - 1] : null;
      this.selected = this.anchor;
      this.callbacks.onSelect?.({ anchor: this.anchor, ids: [...this.selection] });
    }
    this.pointer = null;
    this.preview = null;
    this.postPreview = null;
    this.wiperPreview = null;
    this.box = null;
  }

  findPostHit(world, radius = 8) {
    let best = null;
    if (!this.document) return null;
    for (let elementIndex = 0; elementIndex < this.document.elements.length; elementIndex += 1) {
      const element = this.document.elements[elementIndex];
      const selected = this.selection.has(element.id);
      const posts = terminalPoints(element);
      posts.forEach((point, postIndex) => {
        const distance = Math.hypot(world.x - point.x, world.y - point.y);
        const tiedWithBest = distance === best?.distance;
        const winsTie = tiedWithBest && (
          (selected && !best.selected) ||
          (selected === best.selected && elementIndex > best.elementIndex)
        );
        if (distance <= radius && (!best || distance < best.distance || winsTie)) {
          best = { elementId: element.id, postIndex, x: point.x, y: point.y, distance, selected, elementIndex };
        }
      });
    }
    if (!best) return null;
    return {
      elementId: best.elementId,
      postIndex: best.postIndex,
      x: best.x,
      y: best.y,
      distance: best.distance,
    };
  }

  findProbeTarget(world) {
    if (!this.document) return null;
    const radius = 12 / this.zoom;
    let best = null;
    for (const element of this.document.elements) {
      const points = terminalPoints(element);
      points.forEach((point, index) => {
        const nodeId = element.nodes?.[index];
        const distance = Math.hypot(world.x - point.x, world.y - point.y);
        if (nodeId && distance <= radius && (!best || distance < best.distance)) {
          best = { nodeId, x: point.x, y: point.y, distance };
        }
      });
      if (element.kind !== "wire" || points.length < 2) continue;
      const [start, end] = points;
      const dx = end.x - start.x;
      const dy = end.y - start.y;
      const lengthSquared = dx * dx + dy * dy;
      const ratio = lengthSquared === 0
        ? 0
        : Math.max(0, Math.min(1, ((world.x - start.x) * dx + (world.y - start.y) * dy) / lengthSquared));
      const x = start.x + ratio * dx;
      const y = start.y + ratio * dy;
      const distance = Math.hypot(world.x - x, world.y - y);
      if (distance <= radius && (!best || distance < best.distance)) {
        const index = ratio < 0.5 ? 0 : 1;
        const nodeId = element.nodes?.[index];
        if (nodeId) best = { nodeId, x, y, distance };
      }
    }
    return best;
  }

  // Abort an in-flight gesture without committing anything.
  onCancel(event) {
    if (event && this.canvas.hasPointerCapture(event.pointerId)) {
      this.canvas.releasePointerCapture(event.pointerId);
    }
    if (this.pointer?.mode === "momentary") this.callbacks.onMomentary?.(this.pointer.id, false);
    this.pointer = null;
    this.preview = null;
    this.postPreview = null;
    this.box = null;
  }

  snapToTerminal(world, excludeElementId = null, exact = false) {
    let best = null;
    if (this.document) {
      for (const element of this.document.elements) {
        if (element.id === excludeElementId) continue;
        const posts = terminalPoints(element);
        posts.forEach((point, postIndex) => {
          const distance = Math.hypot(world.x - point.x, world.y - point.y);
          if (distance <= 14 && (!best || distance < best.distance)) {
            best = {
              x: exact ? point.x : snap(point.x),
              y: exact ? point.y : snap(point.y),
              elementId: element.id,
              postIndex,
              nodeId: element.nodes?.[postIndex] || null,
              distance,
            };
          }
        });
      }
    }
    if (best) {
      const { elementId, postIndex, nodeId, ...rest } = best;
      return { ...rest, elementId, postIndex, nodeId };
    }
    return { x: snap(world.x), y: snap(world.y), elementId: null, postIndex: null, nodeId: null };
  }

  onWheel(event) {
    event.preventDefault();
    const before = this.toWorld(event.clientX, event.clientY);
    this.zoom = Math.max(0.35, Math.min(3, this.zoom * (event.deltaY < 0 ? 1.12 : 0.89)));
    const after = this.toWorld(event.clientX, event.clientY);
    this.camera.x += before.x - after.x;
    this.camera.y += before.y - after.y;
  }

  elementsInBox(box) {
    const minX = Math.min(box.x0, box.x1);
    const maxX = Math.max(box.x0, box.x1);
    const minY = Math.min(box.y0, box.y1);
    const maxY = Math.max(box.y0, box.y1);
    if (maxX - minX < 4 && maxY - minY < 4) return [];
    const ids = [];
    for (const element of this.document?.elements || []) {
      const bounds = elementBox(element);
      if (bounds.maxX >= minX && bounds.minX <= maxX && bounds.maxY >= minY && bounds.minY <= maxY) {
        ids.push(element.id);
      }
    }
    return ids;
  }

  findHit(world) {
    if (!this.document) return null;
    for (let index = this.document.elements.length - 1; index >= 0; index -= 1) {
      const element = this.document.elements[index];
      if (hitTest(element, world.x, world.y)) return element;
    }
    return null;
  }

  projectWiper(world, start, end) {
    const dx = end.x - start.x;
    const dy = end.y - start.y;
    const length = Math.hypot(dx, dy) || 1;
    const axisX = world.x + dy / length * 22;
    const axisY = world.y - dx / length * 22;
    const position = Math.max(0, Math.min(1, ((axisX - start.x) * dx + (axisY - start.y) * dy) / (dx * dx + dy * dy || 1)));
    return 1 - position;
  }

  findWiperHit(world) {
    for (let index = (this.document?.elements.length || 0) - 1; index >= 0; index -= 1) {
      const element = this.document.elements[index];
      if (element.kind !== "potentiometer") continue;
      const ratio = Math.max(0, Math.min(1, Number(element.params?.wiper_ratio ?? 0.5)));
      const start = { x: element.x, y: element.y };
      const end = { x: element.x2, y: element.y2 };
      const length = Math.hypot(end.x - start.x, end.y - start.y) || 1;
      const knob = {
        x: start.x + (end.x - start.x) * (1 - ratio) - (end.y - start.y) / length * 22,
        y: start.y + (end.y - start.y) * (1 - ratio) + (end.x - start.x) / length * 22,
      };
      if (Math.hypot(world.x - knob.x, world.y - knob.y) <= 12 / this.zoom) return { id: element.id, start, end, ratio };
    }
    return null;
  }

  frame(time) {
    const dt = Math.min(0.05, (time - this.lastFrame) / 1000 || 0);
    this.lastFrame = time;
    this.phase += dt;
    this.draw();
    requestAnimationFrame((next) => this.frame(next));
  }

  draw() {
    const rect = this.canvas.getBoundingClientRect();
    this.renderTo(this.ctx, rect.width, rect.height);
  }

  // Render the schematic into any 2D context. Image export uses this with an
  // offscreen canvas so the live view, selection and gesture state stay intact.
  renderTo(ctx, width, height) {
    this.t = this.printView
      ? { ...canvasTheme(), bg: "#ffffff", grid: "#e2e8f0", node: "#111827", muted: "#475569", label: "#111827", wire: "#334155", lead: "#334155" }
      : canvasTheme();
    ctx.setTransform(this.dpr, 0, 0, this.dpr, 0, 0);
    ctx.clearRect(0, 0, width, height);
    ctx.fillStyle = this.t.bg;
    ctx.fillRect(0, 0, width, height);
    ctx.save();
    ctx.translate(
      width / 2 - this.camera.x * this.zoom,
      height / 2 - this.camera.y * this.zoom
    );
    ctx.scale(this.zoom, this.zoom);
    this.drawGrid(ctx, { width, height });
    if (!this.document) {
      ctx.restore();
      return;
    }

    const voltages = new Map((this.snapshot?.nodes || []).map((node) => [node.id, node.voltage_v]));
    const currents =
      this.snapshot?.status === "running" && this.snapshot?.closed_loop !== false
        ? new Map(
            (this.snapshot?.measurements || []).map((measurement) => [measurement.id, measurement.value])
          )
        : new Map();
    const powers = new Map((this.snapshot?.measurements || []).map((measurement) => [measurement.id, measurement.value]));

    for (const element of this.document.elements) {
      const preview = this.preview?.ids?.includes(element.id) ? this.preview : null;
      let shifted = preview
        ? { ...element, x: element.x + preview.dx, y: element.y + preview.dy,
            x2: element.x2 + preview.dx, y2: element.y2 + preview.dy }
        : element;
      const postPreview =
        this.pointer?.mode === "post" &&
        this.pointer.id === element.id &&
        this.postPreview;
      if (postPreview) {
        shifted = { ...shifted };
        movePostGeometry(shifted, this.pointer.postIndex, postPreview.x, postPreview.y);
      }
      if (this.pointer?.mode === "wiper" && this.pointer.id === element.id && this.wiperPreview !== null) {
        shifted = { ...shifted, params: { ...shifted.params, wiper_ratio: this.wiperPreview } };
      }
      const current = currents.get(`i:${element.id}`) || 0;
      drawSymbol(ctx, shifted, { selected: this.selection.has(element.id), current });
      this.drawMeasurementColor(ctx, shifted, voltages, powers.get(`p:${element.id}`));
      this.drawTerminals(ctx, shifted, postPreview ? new Map() : voltages);
      this.drawCurrent(ctx, shifted, current);
    }

    this.drawProbeMarkers(ctx);
    this.drawDiagnosticMarkers(ctx);

    if (this.pointer?.mode === "post" && this.postPreview) {
      ctx.save();
      ctx.strokeStyle = this.t.warn;
      ctx.lineWidth = 2 / this.zoom;
      ctx.beginPath();
      ctx.arc(this.postPreview.x, this.postPreview.y, 6 / this.zoom, 0, Math.PI * 2);
      ctx.stroke();
      ctx.restore();
    }
    if (this.placement && this.pointerWorld) {
      const terminal = this.snapToTerminal(this.pointerWorld, null, true);
      const point = { x: snap(terminal.x), y: snap(terminal.y) };
      const kind = this.placement.kind;
      const ghost = {
        id: "__placement",
        kind,
        flags: placementFlags(kind),
        x: point.x,
        y: point.y,
        x2: point.x + GRID * 5,
        y2: point.y,
        nodes: [],
        params: { ...(this.placement.defaults || {}) },
      };
      this.drawPlacementGhost(ctx, ghost);
    }
    if (this.box) {
      const minX = Math.min(this.box.x0, this.box.x1);
      const minY = Math.min(this.box.y0, this.box.y1);
      const width = Math.abs(this.box.x1 - this.box.x0);
      const height = Math.abs(this.box.y1 - this.box.y0);
      ctx.save();
      ctx.strokeStyle = this.t.accent;
      ctx.setLineDash([5 / this.zoom, 4 / this.zoom]);
      ctx.lineWidth = 1.5 / this.zoom;
      ctx.fillStyle = this.t.selectionGlow;
      ctx.fillRect(minX, minY, width, height);
      ctx.strokeRect(minX, minY, width, height);
      ctx.restore();
    }
    if (this.wireStart) {
      const rawEnd = this.pointerWorld || this.wireStart;
      const end = this.snapToTerminal(rawEnd, null, true);
      const points = routeOrthogonal(
        this.wireStart.x,
        this.wireStart.y,
        end.x,
        end.y,
        this.wireStart.postIndex !== null,
        end.postIndex !== null,
      );
      ctx.save();
      ctx.setLineDash([6 / this.zoom, 5 / this.zoom]);
      ctx.strokeStyle = COLORS.wire || this.t.wire;
      ctx.lineWidth = 2 / this.zoom;
      ctx.beginPath();
      ctx.moveTo(points[0].x, points[0].y);
      for (let i = 1; i < points.length; i += 1) ctx.lineTo(points[i].x, points[i].y);
      ctx.stroke();
      // junction marker at endpoint
      ctx.setLineDash([]);
      ctx.beginPath();
      ctx.arc(end.x, end.y, 3 / this.zoom, 0, Math.PI * 2);
      ctx.stroke();
      ctx.restore();
    }
    ctx.restore();
  }

  drawGrid(ctx, rect) {
    if (!this.display.grid) return;
    const spacing = this.display.gridSpacing === "auto"
      ? GRID * (this.zoom < 0.6 ? 2 : 1)
      : Number(this.display.gridSpacing);
    if (!Number.isFinite(spacing) || spacing * this.zoom < 4) return;
    const left = this.camera.x - rect.width / (2 * this.zoom);
    const top = this.camera.y - rect.height / (2 * this.zoom);
    const right = this.camera.x + rect.width / (2 * this.zoom);
    const bottom = this.camera.y + rect.height / (2 * this.zoom);
    ctx.lineWidth = 1 / this.zoom;
    ctx.strokeStyle = this.t.grid;
    ctx.beginPath();
    for (let x = Math.ceil(left / spacing) * spacing; x <= right; x += spacing) {
      ctx.moveTo(x, top);
      ctx.lineTo(x, bottom);
    }
    for (let y = Math.ceil(top / spacing) * spacing; y <= bottom; y += spacing) {
      ctx.moveTo(left, y);
      ctx.lineTo(right, y);
    }
    ctx.stroke();
  }

  drawTerminals(ctx, element, voltages) {
    const points = terminalPoints(element);
    this.drawLeads(ctx, element);
    const names = this.terminalNames(element.kind);
    element.nodes.forEach((node, index) => {
      const point = points[index];
      if (!point) return;
      ctx.beginPath();
      ctx.arc(point.x, point.y, 3.5 / this.zoom, 0, Math.PI * 2);
      ctx.fillStyle = this.t.node;
      ctx.fill();
      const voltage = voltages.get(node);
      if (this.display.values && voltage !== undefined && Math.abs(voltage) > 1e-9) {
        ctx.fillStyle = this.t.muted;
        ctx.font = `${10 / this.zoom}px ui-monospace, monospace`;
        ctx.textAlign = "left";
        ctx.fillText(`${voltage.toFixed(2)}V`, point.x + 6 / this.zoom, point.y - 8 / this.zoom);
      }
      if (names[index]) {
        ctx.fillStyle = this.t.muted;
        ctx.font = `${9 / this.zoom}px ui-monospace, monospace`;
        ctx.textAlign = "left";
        ctx.fillText(names[index], point.x + 5 / this.zoom, point.y + 12 / this.zoom);
      }
    });
  }

  drawProbeMarkers(ctx) {
    if (!this.probeNodes.size || !this.document) return;
    ctx.save();
    ctx.strokeStyle = this.t.accent;
    ctx.fillStyle = this.t.accent;
    ctx.lineWidth = 2 / this.zoom;
    for (const element of this.document.elements) {
      const points = terminalPoints(element);
      points.forEach((point, index) => {
        if (!this.probeNodes.has(element.nodes?.[index])) return;
        ctx.beginPath();
        ctx.arc(point.x, point.y, 7 / this.zoom, 0, Math.PI * 2);
        ctx.stroke();
        ctx.font = `${9 / this.zoom}px ui-monospace, monospace`;
        ctx.textAlign = "left";
        ctx.fillText("V", point.x + 8 / this.zoom, point.y - 7 / this.zoom);
      });
    }
    ctx.restore();
  }

  drawDiagnosticMarkers(ctx) {
    if (!this.diagnosticNodeIds.size || !this.document) return;
    ctx.save();
    ctx.strokeStyle = this.t.warn;
    ctx.lineWidth = 2.5 / this.zoom;
    ctx.setLineDash([4 / this.zoom, 3 / this.zoom]);
    for (const element of this.document.elements) {
      terminalPoints(element).forEach((point, index) => {
        if (!this.diagnosticNodeIds.has(element.nodes?.[index])) return;
        ctx.beginPath();
        ctx.arc(point.x, point.y, 11 / this.zoom, 0, Math.PI * 2);
        ctx.stroke();
      });
    }
    ctx.restore();
  }

  drawLeads(ctx, element) {
    const { kind } = element;
    if (kind === "bjt" || kind === "darlington") {
      const cx = (element.x + element.x2) / 2;
      const cy = (element.y + element.y2) / 2;
      ctx.beginPath();
      ctx.moveTo(element.x2, element.y2 + GRID * 2);
      ctx.lineTo(element.x2, cy + 10);
      ctx.lineTo(cx + 18, cy + 10);
      ctx.strokeStyle = this.t.lead;
      ctx.lineWidth = 2;
      ctx.stroke();
    } else if (kind === "scr") {
      const cx = (element.x + element.x2) / 2;
      const cy = (element.y + element.y2) / 2;
      ctx.beginPath();
      ctx.moveTo(element.x2, element.y2 + GRID * 2);
      ctx.lineTo(element.x2, cy + 10);
      ctx.lineTo(cx + 2, cy + 10);
      ctx.strokeStyle = this.t.lead;
      ctx.lineWidth = 2;
      ctx.stroke();
    } else if (kind === "jfet") {
      const cx = (element.x + element.x2) / 2;
      const cy = (element.y + element.y2) / 2;
      ctx.beginPath();
      ctx.moveTo(element.x2, element.y2 + GRID * 2);
      ctx.lineTo(element.x2, cy + 10);
      ctx.lineTo(cx + 18, cy + 10);
      ctx.strokeStyle = this.t.lead;
      ctx.lineWidth = 2;
      ctx.stroke();
    } else if (kind === "vactrol" || kind === "phototransistor_opto") {
      const cx = (element.x + element.x2) / 2;
      const cy = (element.y + element.y2) / 2;
      ctx.beginPath();
      ctx.moveTo(element.x, element.y + GRID * 2);
      ctx.lineTo(element.x, cy + 30);
      ctx.lineTo(cx - 16, cy + 30);
      ctx.moveTo(element.x2, element.y2 + GRID * 2);
      ctx.lineTo(element.x2, cy + 30);
      ctx.lineTo(cx + 16, cy + 30);
      ctx.strokeStyle = this.t.lead;
      ctx.lineWidth = 2;
      ctx.stroke();
    } else if (kind === "mosfet_body") {
      const cx = (element.x + element.x2) / 2;
      const cy = (element.y + element.y2) / 2;
      ctx.beginPath();
      ctx.moveTo(element.x2 + GRID, element.y2 + GRID);
      ctx.lineTo(cx + 12, cy + 10);
      ctx.strokeStyle = this.t.lead;
      ctx.lineWidth = 2;
      ctx.stroke();
    }
  }

  terminalNames(kind) {
    const registry = this.registry?.get(kind);
    if (registry) return registry.terminals || [];
    const table = {
      bjt: ["base", "collector", "emitter"],
      darlington: ["base", "collector", "emitter"],
      jfet: ["gate", "source", "drain"],
      scr: ["anode", "cathode", "gate"],
      mosfet: ["gate", "source", "drain"],
      mosfet_body: ["gate", "source", "drain", "body"],
      vactrol: ["led_anode", "led_cathode", "cell_a", "cell_b"],
      phototransistor_opto: ["led_anode", "led_cathode", "collector", "emitter"],
    };
    return table[kind] || [];
  }

  drawPlacementGhost(ctx, element) {
    ctx.save();
    ctx.globalAlpha = 0.55;
    this.drawLeads(ctx, element);
    drawSymbol(ctx, element, {});
    const points = terminalPoints(element);
    const names = this.terminalNames(element.kind);
    const voltages = new Map();
    element.nodes = names.map((_, i) => `__p${i}`);
    names.forEach((name, index) => {
      const point = points[index];
      if (!point) return;
      ctx.beginPath();
      ctx.arc(point.x, point.y, 3.5 / this.zoom, 0, Math.PI * 2);
      ctx.fillStyle = this.t.node;
      ctx.fill();
      ctx.fillStyle = this.t.warn;
      ctx.font = `${10 / this.zoom}px ui-monospace, monospace`;
      ctx.textAlign = "left";
      ctx.fillText(name, point.x + 6 / this.zoom, point.y - 6 / this.zoom);
    });
    ctx.restore();
  }

  drawCurrent(ctx, element, current) {
    if (!this.display.current) return;
    const magnitude = Math.abs(current);
    if (magnitude < 1e-9 || element.kind === "ground") return;
    const speed = Math.min(2, 0.2 + magnitude * 200);
    const phase = (this.phase * speed) % 1;
    const direction = Math.sign(current) * (this.display.electronFlow ? -1 : 1);
    for (let i = 0; i < 3; i += 1) {
      let t = (phase + i / 3) % 1;
      if (direction < 0) t = 1 - t;
      const x = element.x + (element.x2 - element.x) * t;
      const y = element.y + (element.y2 - element.y) * t;
      ctx.beginPath();
      ctx.arc(x, y, 2.6 / this.zoom, 0, Math.PI * 2);
      ctx.fillStyle = this.t.current;
      ctx.fill();
    }
  }

  drawMeasurementColor(ctx, element, voltages, enginePower) {
    if ((!this.display.voltageColor && !this.display.powerColor) || element.kind === "ground") return;
    const nodes = element.nodes || [];
    const delta = (voltages.get(nodes[0]) ?? 0) - (voltages.get(nodes[1]) ?? 0);
    const power = enginePower;
    let color = null;
    if (this.display.voltageColor && Math.abs(delta) > 1e-9) {
      const strength = Math.min(1, Math.abs(delta) / 10);
      color = delta >= 0 ? `rgba(255, ${Math.round(210 - 150 * strength)}, 70, 0.72)` : `rgba(80, ${Math.round(150 + 70 * strength)}, 255, 0.72)`;
    }
    if (this.display.powerColor && Number.isFinite(power) && Math.abs(power) > 1e-9) {
      const strength = Math.min(1, Math.log10(1 + Math.abs(power) * 1000) / 3);
      color = power >= 0 ? `rgba(255, ${Math.round(190 - 120 * strength)}, 90, 0.78)` : `rgba(90, ${Math.round(150 + 80 * strength)}, 255, 0.78)`;
    }
    if (!color) return;
    ctx.save();
    ctx.strokeStyle = color;
    ctx.lineWidth = 3 / this.zoom;
    ctx.beginPath();
    ctx.moveTo(element.x, element.y);
    ctx.lineTo(element.x2, element.y2);
    ctx.stroke();
    ctx.restore();
  }

  // Fit the whole circuit into the viewport, keeping margins; resets zoom caps.
  fitToCircuit(padding = 48) {
    const rect = this.canvas.getBoundingClientRect();
    const elements = this.document?.elements || [];
    if (!elements.length || rect.width < 2 || rect.height < 2) {
      this.resetView();
      return;
    }
    let minX = Infinity;
    let minY = Infinity;
    let maxX = -Infinity;
    let maxY = -Infinity;
    for (const element of elements) {
      const bounds = elementBox(element);
      minX = Math.min(minX, bounds.minX);
      minY = Math.min(minY, bounds.minY);
      maxX = Math.max(maxX, bounds.maxX);
      maxY = Math.max(maxY, bounds.maxY);
    }
    const width = Math.max(1, maxX - minX);
    const height = Math.max(1, maxY - minY);
    const zoom = Math.max(0.35, Math.min(3, Math.min(
      (rect.width - padding * 2) / width,
      (rect.height - padding * 2) / height,
    )));
    this.zoom = Number.isFinite(zoom) ? zoom : 1;
    this.camera = { x: (minX + maxX) / 2, y: (minY + maxY) / 2 };
  }

  exportImage(padding = 48, maxSize = 2400) {
    const elements = this.document?.elements || [];
    let minX = Infinity;
    let minY = Infinity;
    let maxX = -Infinity;
    let maxY = -Infinity;
    for (const element of elements) {
      const bounds = elementBox(element);
      minX = Math.min(minX, bounds.minX);
      minY = Math.min(minY, bounds.minY);
      maxX = Math.max(maxX, bounds.maxX);
      maxY = Math.max(maxY, bounds.maxY);
    }
    if (!elements.length) {
      minX = this.camera.x - 200;
      maxX = this.camera.x + 200;
      minY = this.camera.y - 140;
      maxY = this.camera.y + 140;
    }
    const worldWidth = Math.max(1, maxX - minX);
    const worldHeight = Math.max(1, maxY - minY);
    const zoom = Math.max(0.35, Math.min(3, Math.min(
      (maxSize - padding * 2) / worldWidth,
      (maxSize - padding * 2) / worldHeight,
    )));
    const width = Math.max(64, Math.min(maxSize, Math.round(worldWidth * zoom + padding * 2)));
    const height = Math.max(64, Math.min(maxSize, Math.round(worldHeight * zoom + padding * 2)));
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    const ctx = canvas.getContext("2d");
    if (!ctx) return null;

    const saved = {
      canvas: this.canvas,
      ctx: this.ctx,
      dpr: this.dpr,
      camera: { ...this.camera },
      zoom: this.zoom,
      t: this.t,
      selection: this.selection,
      preview: this.preview,
      box: this.box,
      wireStart: this.wireStart,
      placement: this.placement,
      pointer: this.pointer,
      postPreview: this.postPreview,
      pointerWorld: this.pointerWorld,
    };
    try {
      this.canvas = canvas;
      this.ctx = ctx;
      this.dpr = 1;
      this.selection = new Set();
      this.preview = null;
      this.box = null;
      this.wireStart = null;
      this.placement = null;
      this.pointer = null;
      this.postPreview = null;
      this.pointerWorld = null;
      this.camera = { x: (minX + maxX) / 2, y: (minY + maxY) / 2 };
      this.zoom = Number.isFinite(zoom) ? zoom : 1;
      this.t = canvasTheme();
      ctx.fillStyle = this.t.bg;
      ctx.fillRect(0, 0, width, height);
      this.renderTo(ctx, width, height);
      return canvas.toDataURL("image/png");
    } finally {
      Object.assign(this, saved);
    }
  }

  resetView() {
    this.camera = { x: 200, y: 160 };
    this.zoom = 1;
    this.selected = null;
    this.selection = new Set();
    this.anchor = null;
    this.box = null;
  }
}
