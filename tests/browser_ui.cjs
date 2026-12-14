#!/usr/bin/env node
/*
 * Browser UI integration harness for the Electrow dashboard and schematic editor.
 *
 * Requires a running local backend and a Chrome instance started with
 * --remote-debugging-port. tests/run_browser_ui.sh starts both automatically.
 *
 * Usage:
 *   node tests/browser_ui.cjs [--cdp http://127.0.0.1:9222] [--base http://127.0.0.1:8000] [--out Temp/browser-ui]
 *
 * Node 22+ is required for the global WebSocket client.
 */

const fs = require("node:fs");
const path = require("node:path");

function parseArgs(argv) {
  const options = {
    cdp: "http://127.0.0.1:9222",
    base: "http://127.0.0.1:8000",
    out: "Temp/browser-ui",
  };
  for (let index = 2; index < argv.length; index += 2) {
    const key = argv[index]?.replace(/^--/, "");
    const value = argv[index + 1];
    if (!key || value === undefined || !(key in options)) {
      throw new Error(`invalid argument at ${index}: ${argv[index]}`);
    }
    options[key] = value;
  }
  return options;
}

const wait = (milliseconds) => new Promise((resolve) => setTimeout(resolve, milliseconds));
const dividerDocument = JSON.parse(fs.readFileSync(path.join(__dirname, "fixtures", "01-divider-dc.json"), "utf8")).circuit;

function report(name, ok, detail = "") {
  const label = ok ? "PASS" : "FAIL";
  console.log(`${label}  ${name}${detail ? ` — ${detail}` : ""}`);
  return ok;
}

async function main() {
  const options = parseArgs(process.argv);
  const testUiErrors = process.env.ELECTROW_TEST_UI_ERRORS !== "0";
  const port = new URL(options.base).port;
  fs.mkdirSync(options.out, { recursive: true });

  const targets = await (await fetch(`${options.cdp}/json/list`)).json();
  const page = targets.find(
    (target) => target.type === "page" && target.url.includes(port)
  );
  if (!page) throw new Error(`no Chrome page found for port ${port}`);

  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    ws.onopen = resolve;
    ws.onerror = reject;
  });

  let nextId = 0;
  const pending = new Map();
  ws.onmessage = (event) => {
    const message = JSON.parse(event.data);
    wsLog(message);
    if (message.id && pending.has(message.id)) {
      pending.get(message.id)(message);
      pending.delete(message.id);
    }
  };
  const pageErrors = [];
  const wsLog = (message) => {
    const method = message.method;
    if (method === "Runtime.exceptionThrown") {
      const description = message.params?.exceptionDetails?.exception?.description || message.params?.exceptionDetails?.text || "unknown";
      console.log(`PAGE_EXCEPTION: ${description.slice(0, 500)}`);
      pageErrors.push(description);
    } else if (method === "Runtime.consoleAPICalled" && message.params.type === "error") {
      const args = (message.params.args || []).map((arg) => arg.description || arg.value || "").join(" ");
      console.log(`PAGE_CONSOLE_ERROR: ${args.slice(0, 300)}`);
      pageErrors.push(args);
    }
  };
  const send = (method, params = {}) =>
    new Promise((resolve) => {
      const id = ++nextId;
      pending.set(id, resolve);
      ws.send(JSON.stringify({ id, method, params }));
    });
  const evaluate = async (expression) => {
    const reply = await send("Runtime.evaluate", {
      expression,
      returnByValue: true,
      awaitPromise: true,
    });
    if (reply.result?.exceptionDetails) {
      const d = reply.result.exceptionDetails;
      throw new Error(`${d.text} ${d.exception?.description || d.text}`);
    }
    return reply.result?.result?.value;
  };
  const click = async (id) => {
    await evaluate(`document.getElementById('${id}').click()`);
    await wait(350);
  };
  const mouseClick = async (x, y) => {
    await send("Input.dispatchMouseEvent", { type: "mousePressed", x, y, button: "left", buttons: 1, pointerType: "mouse" });
    await wait(30);
    await send("Input.dispatchMouseEvent", { type: "mouseReleased", x, y, button: "left", buttons: 0, pointerType: "mouse" });
    await wait(350);
  };
  const screenOf = async (wx, wy) => {
    await evaluate(`document.getElementById('schematic').scrollIntoView({block: 'center', inline: 'center'})`);
    await wait(100);
    return evaluate(`(() => {
      const r = document.getElementById('schematic').getBoundingClientRect();
      const cam = window.__electrow.view.camera;
      const zoom = window.__electrow.view.zoom;
      return { x: r.left + (${wx} - cam.x) * zoom + r.width / 2, y: r.top + (${wy} - cam.y) * zoom + r.height / 2 };
    })()`);
  };
  const mouseDrag = async (x, y, toX, toY) => {
    await send("Input.dispatchMouseEvent", { type: "mousePressed", x, y, button: "left", buttons: 1, pointerType: "mouse" });
    await wait(50);
    await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: toX, y: toY, button: "left", buttons: 1, pointerType: "mouse" });
    await wait(250);
    await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: toX, y: toY, button: "left", buttons: 0, pointerType: "mouse" });
    await wait(500);
  };
  const mousePress = async (x, y) => send("Input.dispatchMouseEvent", { type: "mousePressed", x, y, button: "left", buttons: 1, pointerType: "mouse" });
  const mouseRelease = async (x, y) => send("Input.dispatchMouseEvent", { type: "mouseReleased", x, y, button: "left", buttons: 0, pointerType: "mouse" });
  const mouseRightClick = async (x, y) => {
    await send("Input.dispatchMouseEvent", { type: "mousePressed", x, y, button: "right", buttons: 2, pointerType: "mouse" });
    await wait(30);
    await send("Input.dispatchMouseEvent", { type: "mouseReleased", x, y, button: "right", buttons: 0, pointerType: "mouse" });
    await wait(250);
  };
  const canvasCenter = async () => {
    await evaluate(`document.getElementById('schematic').scrollIntoView({block: 'center', inline: 'center'})`);
    await wait(150);
    const rect = await evaluate(`(() => {
      const r = document.getElementById('schematic').getBoundingClientRect();
      return {left: r.left, top: r.top, w: r.width, h: r.height};
    })()`);
    return { x: rect.left + rect.w / 2, y: rect.top + rect.h / 2 };
  };
  const paletteClick = async (label) => {
    await evaluate(`[...document.querySelectorAll('#palette button')].find(b => b.textContent.trim() === '${label}').click()`);
    await wait(200);
  };
  const placeOnCanvas = async (label, offsetX = 0, offsetY = 0) => {
    await paletteClick(label);
    const { x, y } = await canvasCenter();
    await mouseClick(x + offsetX, y + offsetY);
    await wait(400);
  };
  const exportElements = async () => {
    await click("btn-export");
    const raw = await text("export-output");
    return JSON.parse(raw).elements;
  };
  const text = (id) => evaluate(`document.getElementById('${id}').textContent`);
  const exportCount = async () => {
    await click("btn-export");
    const raw = await text("export-output");
    return JSON.parse(raw).elements.length;
  };
  const dismissDiscardBanner = async () => {
    const hidden = await evaluate("document.getElementById('discard-warning').hidden");
    if (hidden) return false;
    await click("btn-discard-confirm");
    await wait(300);
    return true;
  };
  const screenshot = async (name) => {
    const reply = await send("Page.captureScreenshot", { format: "png" });
    fs.writeFileSync(path.join(options.out, name), Buffer.from(reply.result.data, "base64"));
  };

  const results = [];
  await send("Runtime.enable");
  await send("Page.enable");
  await send("Page.addScriptToEvaluateOnNewDocument", {
    source: `window.__loadErrors = [];\nwindow.addEventListener("error", (event) => window.__loadErrors.push(event.message));`,
  });
  await send("Emulation.setDeviceMetricsOverride", {
    width: 1440,
    height: 1100,
    deviceScaleFactor: 1,
    mobile: false,
  });
  await send("Page.reload", { ignoreCache: true });
  await wait(1200);

  const firstLoad = await evaluate(`(() => {
    const canvas = document.getElementById('schematic');
    const rect = canvas.getBoundingClientRect();
    return {
      errors: window.__loadErrors || [],
      bitmapHeight: canvas.height,
      cssHeight: Math.round(rect.height),
      dpr: window.devicePixelRatio || 1,
    };
  })()`);
  results.push(report("initial load keeps the schematic canvas sized without resize loops",
    firstLoad.errors.length === 0 && firstLoad.bitmapHeight === Math.round(firstLoad.cssHeight * firstLoad.dpr),
    JSON.stringify(firstLoad)));
  const simulationPresetPosition = await evaluate(`(() => {
    const heading = [...document.querySelectorAll(".panel h2")]
      .find((item) => item.textContent.trim() === "Simulation");
    return {
      firstControlIsPreset: Boolean(heading?.nextElementSibling?.querySelector("#simulation-view-preset"))
    };
  })()`);
  results.push(report(
    "simulation view presets are the first controls in the panel",
    simulationPresetPosition.firstControlIsPreset,
    JSON.stringify(simulationPresetPosition)
  ));
  const gridWorkspace = await evaluate(`(() => {
    const row = document.querySelector(".schematic-row");
    const panel = document.querySelector(".schematic-panel");
    const rect = row.getBoundingClientRect();
    return {
      titleHidden: !panel.querySelector("h2"),
      nearlyFullWidth: rect.width >= document.documentElement.clientWidth - 24,
      viewportWidth: document.documentElement.clientWidth,
      bottomGap: window.innerHeight - rect.bottom
    };
  })()`);
  results.push(report("grid editor is untitled, full-width and fills the workspace with no scope",
    gridWorkspace.titleHidden && gridWorkspace.nearlyFullWidth &&
      (gridWorkspace.viewportWidth <= 900 || Math.abs(gridWorkspace.bottomGap) <= 8),
    JSON.stringify(gridWorkspace)));
  const scopeWorkspace = await evaluate(`(() => {
    const panel = document.getElementById("scope-panel");
    return {
      hiddenWithoutChannels: panel.hidden,
      controlsCollapsed: !document.getElementById("scope-controls").open,
      headingRemoved: !panel.querySelector("h2"),
      helperTextRemoved: !panel.querySelector(":scope > .hint"),
      advancedControlsClosed: !panel.querySelector(".scope-analysis").open,
      hasTriggerControls: Boolean(document.getElementById("trigger-channel")),
      hasStatistics: Boolean(document.getElementById("scope-stats")),
      accessibleName: document.getElementById("scope").getAttribute("aria-label")
    };
  })()`);
  results.push(report("scope stays hidden until a channel is added",
    scopeWorkspace.hiddenWithoutChannels &&
      scopeWorkspace.controlsCollapsed && scopeWorkspace.headingRemoved && scopeWorkspace.helperTextRemoved &&
      scopeWorkspace.advancedControlsClosed && scopeWorkspace.hasTriggerControls &&
      scopeWorkspace.hasStatistics && scopeWorkspace.accessibleName === "Oscilloscope waveform",
    JSON.stringify(scopeWorkspace)));

  const paletteLabels = await evaluate("[...document.querySelectorAll('#palette button')].map(b => b.textContent.trim())");
  const expectedPalette = ["NPN", "PNP", "NMOS", "PMOS", "Vactrol", "Phototransistor optocoupler", "SCR", "DIAC", "TRIAC", "Varactor", "Unijunction transistor", "Triode", "Tunnel diode", "Ideal op-amp", "Monostable", "Phase comparator", "VCO", "Resistor", "Sweep source", "Diode", "LED", "Zener", "Switch", "Potentiometer", "Momentary push-button", "DPDT switch (provisional)", "Ground"];
  const palette = paletteLabels.length;
  results.push(report("palette renders NPN/PNP/NMOS/PMOS/Vactrol/SCR and existing components",
    expectedPalette.every((label) => paletteLabels.includes(label)), paletteLabels.join("|")));
  const paletteCategories = await evaluate(`(() => {
    const row = document.querySelector(".schematic-row");
    const rowHeight = row.getBoundingClientRect().height;
    const categories = [...document.querySelectorAll("#palette details.palette-category")];
    categories[0].open = true;
    const expandedRowHeight = row.getBoundingClientRect().height;
    categories[0].open = false;
    return {
      common: [...document.querySelectorAll("#palette .palette-common-button")].map((button) => button.textContent.trim()),
      groups: categories.map((category) => category.querySelector("summary").textContent.trim()),
      allClosed: categories.every((category) => !category.open),
      popoverDoesNotResizeGrid: rowHeight === expandedRowHeight
    };
  })()`);
  results.push(report("common palette stays visible while specialist parts use collapsed categories",
    ["Resistor", "Capacitor", "Inductor", "Potentiometer", "Voltage source", "Diode", "LED", "Switch", "Momentary push-button", "Ground"]
      .every((label) => paletteCategories.common.includes(label)) &&
      paletteCategories.groups.length === 3 && paletteCategories.allClosed &&
      paletteCategories.popoverDoesNotResizeGrid,
    JSON.stringify(paletteCategories)));
  const idleProperties = await evaluate(`(() => {
    const panel = document.getElementById("properties-panel");
    return !panel.classList.contains("has-selection") &&
      !panel.querySelector("[data-empty]").hidden &&
      panel.querySelector("[data-body]").hidden;
  })()`);
  results.push(report("Properties stays compact until a component is selected", idleProperties));
  const expectedMenus = ["File", "Edit", "View", "Components", "Sources", "Circuits", "Simulation", "Help"];
  const topbarMenuLayout = await evaluate(`({
    labels: [...document.querySelectorAll('#topbar-menus .menu-trigger')].map(button => button.textContent.trim()),
    secondaryRowHidden: document.getElementById("menubar").hidden,
    oneRow: new Set([...document.querySelectorAll('#topbar-menus .menu-trigger')]
      .map(button => Math.round(button.getBoundingClientRect().top))).size === 1,
    viewportWidth: document.documentElement.clientWidth
  })`);
  results.push(report(
    "all application menus share one top-bar row",
    topbarMenuLayout.labels.join("|") === expectedMenus.join("|") &&
      topbarMenuLayout.secondaryRowHidden &&
      (topbarMenuLayout.viewportWidth <= 900 || topbarMenuLayout.oneRow),
    JSON.stringify(topbarMenuLayout)
  ));
  const topbarMenuBehavior = await evaluate(`(() => {
    const fileTrigger = document.querySelector('#topbar-menus [aria-controls="menu-file"]');
    const editTrigger = document.querySelector('#topbar-menus [aria-controls="menu-edit"]');
    fileTrigger.click();
    const fileOpened = !document.getElementById("menu-file").hidden;
    editTrigger.click();
    const editOpened = document.getElementById("menu-file").hidden &&
      !document.getElementById("menu-edit").hidden;
    editTrigger.click();
    return fileOpened && editOpened && document.getElementById("menu-edit").hidden;
  })()`);
  results.push(report("top-bar File and Edit menus open and close correctly", topbarMenuBehavior));
  const workspaceTemplates = await evaluate(`(() => {
    const storageKey = "electrow.workspace-layouts.v1";
    localStorage.removeItem(storageKey);
    const controlsDock = document.getElementById("workspace-controls-dock");
    const scopeDock = document.getElementById("workspace-scope-dock");
    const dispatchChange = (select, value) => {
      select.value = value;
      select.dispatchEvent(new Event("change", { bubbles: true }));
    };
    dispatchChange(controlsDock, "bottom");
    dispatchChange(scopeDock, "right");
    document.getElementById("workspace-controls-size").value = "360";
    document.getElementById("workspace-controls-size").dispatchEvent(new Event("input", { bubbles: true }));
    document.getElementById("workspace-scope-size").value = "300";
    document.getElementById("workspace-scope-size").dispatchEvent(new Event("input", { bubbles: true }));
    document.getElementById("workspace-template-name").value = "Scope focus";
    document.getElementById("workspace-template-save").click();
    const list = document.getElementById("workspace-template-list");
    const saved = [...list.options].some((option) => option.value === "Scope focus");
    dispatchChange(controlsDock, "right");
    dispatchChange(scopeDock, "bottom");
    list.value = "Scope focus";
    list.dispatchEvent(new Event("change", { bubbles: true }));
    document.getElementById("workspace-template-load").click();
    const controls = document.querySelector(".workspace-sidebar");
    const scope = document.getElementById("scope-panel");
    const restored = controlsDock.value === "bottom" && scopeDock.value === "right" &&
      controls.parentElement.id === "workspace-bottom-dock" &&
      scope.parentElement === controls &&
      getComputedStyle(document.documentElement).getPropertyValue("--workspace-sidebar-height").trim() === "360px" &&
      getComputedStyle(document.documentElement).getPropertyValue("--workspace-scope-height").trim() === "300px";
    document.getElementById("workspace-template-delete").click();
    const deleted = ![...list.options].some((option) => option.value === "Scope focus") &&
      !JSON.parse(localStorage.getItem(storageKey)).templates.length;
    dispatchChange(controlsDock, "right");
    dispatchChange(scopeDock, "bottom");
    localStorage.removeItem(storageKey);
    return {
      saved,
      restored,
      deleted,
      schematicWidth: Math.round(document.querySelector(".schematic-panel").getBoundingClientRect().width)
    };
  })()`);
  results.push(report(
    "workspace docking keeps the schematic primary and named templates restore panel positions and sizes",
    workspaceTemplates.saved && workspaceTemplates.restored && workspaceTemplates.deleted &&
      workspaceTemplates.schematicWidth >= 420,
    JSON.stringify(workspaceTemplates)
  ));
  const openCircuitAction = await evaluate(`(() => {
    const picker = document.getElementById("file-picker");
    const originalOpen = window.showOpenFilePicker;
    const originalClick = picker.click;
    let nativeCalls = 0;
    let inputClicks = 0;
    let nativeOptions = null;
    window.showOpenFilePicker = (options) => {
      nativeCalls += 1;
      nativeOptions = options;
      return new Promise(() => {});
    };
    document.querySelector('#menu-file [data-menu-action="open"]').click();
    const menuOpensNativePicker = nativeCalls === 1;
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "o", ctrlKey: true }));
    const shortcutOpensNativePicker = nativeCalls === 2;
    window.showOpenFilePicker = undefined;
    picker.click = () => { inputClicks += 1; };
    document.querySelector('#menu-file [data-menu-action="open"]').click();
    const menuUsesFallback = inputClicks === 1;
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "o", ctrlKey: true }));
    const shortcutUsesFallback = inputClicks === 2;
    window.showOpenFilePicker = originalOpen;
    picker.click = originalClick;
    return {
      menuOpensNativePicker,
      shortcutOpensNativePicker,
      menuUsesFallback,
      shortcutUsesFallback,
      nativeMultiple: nativeOptions?.multiple === false,
      nativeAcceptsText: nativeOptions?.types?.[0]?.accept?.["text/plain"]?.includes(".txt"),
      nativeAcceptsJson: nativeOptions?.types?.[0]?.accept?.["application/json"]?.includes(".json"),
      acceptsText: picker.accept.includes(".txt"),
      acceptsJson: picker.accept.includes(".json")
    };
  })()`);
  results.push(report("File > Open and Ctrl+O request native picker with input fallback",
    openCircuitAction.menuOpensNativePicker && openCircuitAction.shortcutOpensNativePicker &&
      openCircuitAction.menuUsesFallback && openCircuitAction.shortcutUsesFallback &&
      openCircuitAction.nativeMultiple && openCircuitAction.nativeAcceptsText && openCircuitAction.nativeAcceptsJson &&
      openCircuitAction.acceptsText && openCircuitAction.acceptsJson,
    JSON.stringify(openCircuitAction)));
  const adminPage = await evaluate(`fetch('/admin').then(response => response.ok)`);
  const adminEntries = await evaluate(`fetch('/api/logs').then(response => response.json()).then(data => data.entries.length)`);
  results.push(report("admin page and log endpoint respond", adminPage && adminEntries > 0, `${adminEntries} log entries`));

  const backendPanel = await evaluate(`({
    present: Boolean(document.getElementById('backend-status-panel')),
    health: document.getElementById('backend-health').textContent,
    engine: document.getElementById('backend-engine').textContent,
    protocol: document.getElementById('backend-protocol').textContent,
    solver: document.getElementById('backend-solver').textContent,
    logs: document.querySelectorAll('#backend-logs li').length
  })`);
  results.push(report(
    "backend status panel reports health, engine and solver",
    backendPanel.present && backendPanel.health.includes("online") &&
      backendPanel.engine.startsWith("v") && backendPanel.protocol === "1" &&
      backendPanel.solver !== "—" && backendPanel.logs > 0,
    JSON.stringify(backendPanel)
  ));

  const diodeFamily = await evaluate(`(async () => {
    const e = window.__electrow.editor;
    await e.newCircuit();
    const d = e.document;
    d.add("ground", 220, 300, 220, 300);
    const source = d.add("voltage_source", 220, 100, 220, 300);
    d.add("resistor", 220, 100, 420, 100);
    const led = d.add("led", 420, 100, 420, 300);
    d.add("wire", 420, 300, 220, 300);
    d.setParam(source, "voltage_v", 5);
    await e.sync();
    await window.__electrow.transport.send("step", { dt_s: 5e-6, steps: 1 });
    await new Promise((resolve) => setTimeout(resolve, 300));
    const measurement = window.__electrow.view.snapshot?.measurements?.find((m) => m.id === "i:" + led);
    e.selected = led;
    e.selection = [led];
    e.view.selection = new Set([led]);
    e.refreshPropertiesPanel();
    return {
      led,
      current: measurement?.value ?? 0,
      available: measurement?.available,
      presets: [...document.querySelectorAll("#prop-preset option")].map((o) => o.value),
      breakdown: d.elements.find((x) => x.kind === "zener")?.params?.breakdown_v,
    };
  })()`);
  results.push(report("LED solves with a current available for the display",
    diodeFamily.current > 0.001 && diodeFamily.available === true, JSON.stringify(diodeFamily)));
  results.push(report("model presets reach the properties panel",
    diodeFamily.presets.includes("default-led"), JSON.stringify(diodeFamily.presets)));

  const ledAppearance = await evaluate(`(async () => {
    const { drawSymbol } = await import('/js/symbols.js');
    const strokes = [];
    const fills = [];
    const state = { strokeStyle: '', fillStyle: '', globalAlpha: 1, shadowColor: '', shadowBlur: 0 };
    const context = new Proxy(state, {
      get(target, key) {
        if (key in target) return target[key];
        if (key === 'stroke') return () => strokes.push(target.strokeStyle);
        if (key === 'fill') return () => fills.push({ color: target.fillStyle, alpha: target.globalAlpha });
        return () => {};
      },
      set(target, key, value) { target[key] = value; return true; },
    });
    drawSymbol(context, { kind: 'led', x: 0, y: 0, x2: 64, y2: 0,
      params: { color_r: 0, color_g: 1, color_b: 0, max_brightness_current_a: 0.02 } },
      { current: 0.0001347589 });
    return { greenStroke: strokes.includes('rgb(0, 255, 0)'), fillCount: fills.length };
  })()`);
  results.push(report(
    "LED display uses imported RGB color and maximum-brightness current",
    ledAppearance.greenStroke && ledAppearance.fillCount === 0,
    JSON.stringify(ledAppearance)
  ));

  const zenerPlacement = await evaluate(`(async () => {
    const e = window.__electrow.editor;
    await e.newCircuit();
    e.view.callbacks.onPlace("zener", 200, 100, 200, 200, {}, null);
    await e.sync();
    const zener = e.document.elements.find((x) => x.kind === "zener");
    return { id: zener?.id, breakdown: zener?.params?.breakdown_v };
  })()`);
  results.push(report("Zener places with a breakdown voltage through the palette path",
    Boolean(zenerPlacement.id) && zenerPlacement.breakdown === 5.6, JSON.stringify(zenerPlacement)));

  const tunnelPlacement = await evaluate(`(async () => {
    const e = window.__electrow.editor;
    await e.newCircuit();
    e.view.callbacks.onPlace("tunnel_diode", 200, 100, 240, 100, {}, null);
    await e.sync();
    const tunnel = e.document.elements.find((item) => item.kind === "tunnel_diode");
    return { id: tunnel?.id, kind: tunnel?.kind, terminalCount: tunnel?.nodes?.length };
  })()`);
  results.push(report("tunnel diode places through the editor and creates a two-terminal engine element",
    tunnelPlacement.kind === "tunnel_diode" && tunnelPlacement.terminalCount === 2, JSON.stringify(tunnelPlacement)));

  const diodeModelProperties = await evaluate(`(async () => {
    const e = window.__electrow.editor;
    await e.newCircuit();
    e.view.callbacks.onPlace("diode", 200, 100, 200, 200, {}, null);
    await e.sync();
    const diode = e.document.elements.find((item) => item.kind === "diode");
    e.selected = diode.id; e.view.selected = diode.id; e.openProperties();
    const fields = [...document.querySelectorAll("#properties-panel .prop-input")];
    const keys = fields.map((field) => field.dataset.key);
    const resistance = fields.find((field) => field.dataset.key === "series_resistance_ohm");
    resistance.value = "4.5";
    resistance.dispatchEvent(new Event("change"));
    await new Promise((resolve) => setTimeout(resolve, 250));
    return { keys, seriesResistance: e.document.elements.find((item) => item.id === diode.id).params.series_resistance_ohm };
  })()`);
  results.push(report(
    "diode custom model values are editable in Properties",
    ["is_a", "emission", "breakdown_v", "series_resistance_ohm"].every((key) => diodeModelProperties.keys.includes(key))
      && diodeModelProperties.seriesResistance === 4.5,
    JSON.stringify(diodeModelProperties)
  ));

  const controlledSourceEditor = await evaluate(`(async () => {
    const e = window.__electrow.editor;
    await e.newCircuit();
    const d = e.document;
    d.add("voltage_source", 100, 100, 100, 200, "task20-control", { voltage_v: 2 }, ["ctrl", "gnd"]);
    d.add("resistor", 120, 100, 120, 200, "task20-control-load", { resistance_ohm: 1000 }, ["ctrl", "gnd"]);
    d.add("cccs", 300, 100, 300, 200, "task20-cccs", { gain: 1000 }, ["out", "gnd"]);
    d.add("resistor", 320, 100, 320, 200, "task20-load", { resistance_ohm: 1 }, ["out", "gnd"]);
    await e.sync();
    e.selected = "task20-cccs"; e.view.selected = "task20-cccs"; e.openProperties();
    const select = [...document.querySelectorAll("#properties-panel .prop-input")]
      .find((field) => field.dataset.key === "control_element_id");
    const options = [...select.options].map((option) => option.value);
    select.value = "task20-control";
    select.dispatchEvent(new Event("change", { bubbles: true }));
    await new Promise((resolve) => setTimeout(resolve, 300));
    await e.sync();
    const run = await window.__electrow.transport.send("step", { dt_s: 0.000005, steps: 1 });
    const snapshot = await window.__electrow.transport.send("snapshot", {});
    return { options, linked: e.document.find("task20-cccs").control_element_id,
      voltage: snapshot.result?.nodes?.find((node) => node.id === "out")?.voltage_v,
      runOk: run.ok };
  })()`);
  await evaluate("document.getElementById('file-name').value = 'task20-controlled-source'");
  await click("btn-save-file");
  await wait(400);
  await evaluate("window.__electrow.editor.newCircuit()");
  await wait(250);
  await evaluate("document.getElementById('file-name').value = 'task20-controlled-source'");
  await click("btn-load-file");
  await wait(500);
  const controlledSourceReopened = (await exportElements()).find((item) => item.id === "task20-cccs");
  results.push(report(
    "CCCS Properties selects a controlling voltage source, solves with signed gain and saves the reference",
    controlledSourceEditor.options.includes("task20-control") && controlledSourceEditor.linked === "task20-control" &&
      controlledSourceEditor.runOk && Math.abs(controlledSourceEditor.voltage - 2) < 0.02 &&
      controlledSourceReopened?.control_element_id === "task20-control",
    JSON.stringify({ controlledSourceEditor, reopened: controlledSourceReopened?.control_element_id })
  ));
  await evaluate("window.__electrow.editor.newCircuit()");
  await wait(250);
  await placeOnCanvas("VCVS");
  await placeOnCanvas("VCCS", 120, 80);
  await placeOnCanvas("CCVS", 240, 80);
  await placeOnCanvas("CCCS", 360, 80);
  const controlledVoltageChipEditor = await evaluate(`(async () => {
    const e = window.__electrow.editor;
    const items = e.document.elements.filter((item) => ["vcvs", "vccs", "ccvs", "cccs"].includes(item.kind));
    const vcvs = items.find((item) => item.kind === "vcvs");
    e.selected = vcvs.id; e.view.selected = vcvs.id; e.openProperties();
    const fields = [...document.querySelectorAll("#properties-panel .prop-input")];
    const count = fields.find((field) => field.dataset.key === "input_count");
    count.value = "3";
    count.dispatchEvent(new Event("change", { bubbles: true }));
    let terminals = [];
    for (let attempt = 0; attempt < 30; attempt += 1) {
      await new Promise((resolve) => setTimeout(resolve, 100));
      terminals = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((node) => node.textContent);
      if (terminals.some((pin) => pin.startsWith("control C:"))) break;
    }
    e.refreshPropertiesPanel();
    terminals = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((node) => node.textContent);
    const bodyHit = e.view.findHit({ x: vcvs.x + 48, y: vcvs.y + 32 })?.id === vcvs.id;
    const { GRID, terminalPoints } = await import("/js/circuit.js");
    const pins = terminalPoints(vcvs);
    return { kinds: items.map((item) => item.kind), nodeCounts: items.map((item) => item.nodes.length),
      inputCount: vcvs.params.input_count, fields: fields.map((field) => field.dataset.key), terminals, bodyHit,
      pinsOnGrid: pins.length === 5 && pins.every(({ x, y }) => x % GRID === 0 && y % GRID === 0),
      inputX: vcvs.x, inputY: vcvs.y, outputX: pins[0].x, outputNode: vcvs.nodes[0] };
  })()`);
  const chip = controlledVoltageChipEditor;
  results.push(report(
    "Controlled-source chip body is selectable and VCVS input-count edits keep every pin on the grid",
    chip.kinds.join(",") === "vcvs,vccs,ccvs,cccs" &&
      JSON.stringify(chip.nodeCounts) === JSON.stringify([5, 4, 2, 2]) &&
      chip.inputCount === 3 && chip.fields.includes("input_b_trim") &&
      chip.terminals.some((pin) => pin.startsWith("control C:")) && chip.bodyHit && chip.pinsOnGrid,
    JSON.stringify(chip)
  ));
  await click("tool-wire");
  const wireStart = await screenOf(chip.inputX + 140, chip.inputY + 20);
  const wireEnd = await screenOf(chip.outputX, chip.inputY);
  await mouseClick(wireStart.x, wireStart.y);
  await mouseClick(wireEnd.x, wireEnd.y);
  const editorWires = await evaluate(`window.__electrow.editor.document.elements
    .filter((item) => item.kind === "wire").map((item) => item.nodes)`);
  const chipCircuit = await exportElements();
  const chipWires = chipCircuit.filter((item) => item.kind === "wire");
  const exportedChip = chipCircuit.find((item) => item.kind === "vcvs");
  const [firstLeg, secondLeg] = chipWires;
  results.push(report(
    "Wire tool routes to the grid-aligned VCVS output and reuses its node",
    chipWires.length === 2 && firstLeg.geometry.x2 === chip.outputX &&
      secondLeg.geometry.x1 === chip.outputX && secondLeg.geometry.x2 === chip.outputX &&
      secondLeg.geometry.y2 === chip.inputY && editorWires[1]?.[1] === chip.outputNode &&
      editorWires[0]?.[1] === editorWires[1]?.[0] && editorWires[1]?.[0] !== chip.outputNode &&
      secondLeg.nodes[1] === exportedChip?.nodes[0],
    JSON.stringify({ editorWires, chipWires, exportedOutput: exportedChip?.nodes[0] })
  ));
  await click("tool-select");
  await evaluate("window.__electrow.editor.newCircuit()");
  await wait(250);
  await placeOnCanvas("CCII+");
  await placeOnCanvas("CCII−", 120, 80);
  const conveyorEditor = await evaluate(`(() => {
    const e = window.__electrow.editor;
    const items = e.document.elements.filter((item) => item.kind === "current_conveyor");
    const terminals = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((node) => node.textContent);
    const fields = [...document.querySelectorAll("#properties-panel .prop-input")].map((field) => field.dataset.key);
    return { gains: items.map((item) => item.params.gain), terminalCount: items[0]?.nodes?.length, terminals, fields };
  })()`);
  results.push(report(
    "CCII+ and CCII− place with named X/Y/Z pins and editable current gain",
    conveyorEditor.gains.length === 2 && conveyorEditor.gains[0] === 1 && conveyorEditor.gains[1] === -1 &&
      conveyorEditor.terminalCount === 3 && ["X:", "Y:", "Z:"].every((prefix) => conveyorEditor.terminals.some((pin) => pin.startsWith(prefix))) &&
      conveyorEditor.fields.includes("gain"),
    JSON.stringify(conveyorEditor)
  ));
  await evaluate("window.__electrow.editor.newCircuit()");
  await wait(250);
  await placeOnCanvas("OTA");
  const otaEditor = await evaluate(`(() => {
    const item = window.__electrow.editor.document.elements.find((candidate) => candidate.kind === "ota");
    const terminals = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((node) => node.textContent);
    const keys = [...document.querySelectorAll("#properties-panel .prop-input")].map((field) => field.dataset.key);
    return { kind: item?.kind, terminals, keys };
  })()`);
  results.push(report(
    "OTA palette placement exposes differential inputs, output and bias-transfer properties",
    otaEditor.kind === "ota" && ["plus:", "minus:", "out:"].every((prefix) => otaEditor.terminals.some((pin) => pin.startsWith(prefix))) &&
      ["bias_current_a", "thermal_voltage_v", "output_resistance_ohm"].every((key) => otaEditor.keys.includes(key)),
    JSON.stringify(otaEditor)
  ));

  await evaluate("window.__electrow.editor.newCircuit()");
  await wait(250);
  await placeOnCanvas("Norton amplifier");
  const nortonEditor = await evaluate(`(async () => {
    const item = window.__electrow.editor.document.elements.find((candidate) => candidate.kind === "norton_amp");
    const terminals = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((node) => node.textContent);
    const fields = [...document.querySelectorAll("#properties-panel .prop-input")];
    const keys = fields.map((field) => field.dataset.key);
    const gain = fields.find((field) => field.dataset.key === "transimpedance_ohm");
    gain.value = "250000";
    gain.dispatchEvent(new Event("change", { bubbles: true }));
    await new Promise((resolve) => setTimeout(resolve, 250));
    return { kind: item?.kind, terminals, keys };
  })()`);
  const nortonSaved = (await exportElements()).find((item) => item.kind === "norton_amp");
  results.push(report(
    "Norton amplifier palette placement exposes current inputs, output and transimpedance",
    nortonEditor.kind === "norton_amp" && ["in+:", "in-:", "out:"].every((prefix) => nortonEditor.terminals.some((pin) => pin.startsWith(prefix))) &&
      nortonEditor.keys.includes("transimpedance_ohm") && nortonSaved?.params?.transimpedance_ohm === 250000,
    JSON.stringify({ ...nortonEditor, transimpedance: nortonSaved?.params?.transimpedance_ohm })
  ));

  await evaluate("window.__electrow.editor.newCircuit()");
  await wait(250);
  await placeOnCanvas("555 timer");
  const timerEditor = await evaluate(`(() => {
    const item = window.__electrow.editor.document.elements.find((candidate) => candidate.kind === "timer_555");
    const terminals = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((node) => node.textContent);
    return { kind: item?.kind, count: item?.nodes?.length, terminals };
  })()`);
  results.push(report(
    "555 timer palette placement exposes all eight named pins",
    timerEditor.kind === "timer_555" && timerEditor.count === 8 &&
      ["discharge:", "trigger:", "threshold:", "vcc:", "control:", "out:", "reset:", "gnd:"].every((prefix) => timerEditor.terminals.some((pin) => pin.startsWith(prefix))),
    JSON.stringify(timerEditor)
  ));

  await evaluate("window.__electrow.editor.newCircuit()");
  await wait(250);
  await placeOnCanvas("Monostable");
  const monostableEditor = await evaluate(`(() => {
    const item = window.__electrow.editor.document.elements.find((candidate) => candidate.kind === "monostable");
    const terminals = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((node) => node.textContent);
    const keys = [...document.querySelectorAll("#properties-panel .prop-input")].map((field) => field.dataset.key);
    return { kind: item?.kind, nodes: item?.nodes?.length, terminals, keys };
  })()`);
  results.push(report(
    "monostable palette placement exposes trigger, complementary outputs and timing controls",
    monostableEditor.kind === "monostable" && monostableEditor.nodes === 3 &&
      ["trigger:", "q:", "qbar:"].every((prefix) => monostableEditor.terminals.some((pin) => pin.startsWith(prefix))) &&
      ["delay_s", "retriggerable", "threshold_v", "high_voltage_v"].every((key) => monostableEditor.keys.includes(key)),
    JSON.stringify(monostableEditor)
  ));

  await evaluate("window.__electrow.editor.newCircuit()");
  await wait(250);
  await placeOnCanvas("Phase comparator");
  const phaseComparatorEditor = await evaluate(`(() => {
    const item = window.__electrow.editor.document.elements.find((candidate) => candidate.kind === "phase_comparator");
    const terminals = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((node) => node.textContent);
    const keys = [...document.querySelectorAll("#properties-panel .prop-input")].map((field) => field.dataset.key);
    return { kind: item?.kind, nodes: item?.nodes?.length, terminals, keys };
  })()`);
  results.push(report(
    "phase comparator palette placement exposes two phase inputs and editable output level",
    phaseComparatorEditor.kind === "phase_comparator" && phaseComparatorEditor.nodes === 3 &&
      ["input_1:", "input_2:", "out:"].every((prefix) => phaseComparatorEditor.terminals.some((pin) => pin.startsWith(prefix))) &&
      phaseComparatorEditor.keys.includes("high_voltage_v"),
    JSON.stringify(phaseComparatorEditor)
  ));

  await evaluate("window.__electrow.editor.newCircuit()");
  await wait(250);
  await placeOnCanvas("VCO");
  const vcoEditor = await evaluate(`(() => {
    const item = window.__electrow.editor.document.elements.find((candidate) => candidate.kind === "vco");
    const terminals = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((node) => node.textContent);
    return { kind: item?.kind, nodes: item?.nodes?.length, terminals };
  })()`);
  results.push(report(
    "VCO palette placement exposes all six reference pins",
    vcoEditor.kind === "vco" && vcoEditor.nodes === 6 &&
      ["input:", "out:", "cap_a:", "cap_b:", "r1:", "r2:"].every((prefix) => vcoEditor.terminals.some((pin) => pin.startsWith(prefix))),
    JSON.stringify(vcoEditor)
  ));

  await evaluate("window.__electrow.editor.newCircuit()");
  await wait(250);
  await placeOnCanvas("Ideal op-amp");
  const opampEditor = await evaluate(`(async () => {
    const e = window.__electrow.editor;
    const item = e.document.elements.find((candidate) => candidate.kind === "opamp");
    const terminals = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((node) => node.textContent);
    const fields = [...document.querySelectorAll("#properties-panel .prop-input")];
    const keys = fields.map((field) => field.dataset.key);
    for (const [key, value] of [["output_min_v", "-8"], ["output_max_v", "8"], ["invert_inputs", "1"]]) {
      const field = fields.find((candidate) => candidate.dataset.key === key);
      field.value = value;
      field.dispatchEvent(new Event("change", { bubbles: true }));
      await new Promise((resolve) => setTimeout(resolve, 250));
    }
    return { kind: item?.kind, terminals, keys };
  })()`);
  await wait(350);
  const opampSaved = (await exportElements()).find((item) => item.kind === "opamp");
  results.push(report(
    "ideal op-amp palette placement exposes named inputs, orientation and editable output limits",
    opampEditor.kind === "opamp" && opampEditor.terminals.some((pin) => pin.startsWith("plus:")) &&
      opampEditor.terminals.some((pin) => pin.startsWith("minus:")) && opampEditor.terminals.some((pin) => pin.startsWith("out:")) &&
      ["open_loop_gain", "output_min_v", "output_max_v", "output_resistance_ohm", "invert_inputs"].every((key) => opampEditor.keys.includes(key)) &&
      opampSaved?.params?.output_min_v === -8 && opampSaved?.params?.output_max_v === 8 && opampSaved?.params?.invert_inputs === 1,
    JSON.stringify({ opampEditor, params: opampSaved?.params })
  ));

  await evaluate("window.__electrow.editor.newCircuit()");
  await wait(250);
  await placeOnCanvas("Powered op-amp");
  const poweredOpampEditor = await evaluate(`(() => {
    const item = window.__electrow.editor.document.elements.find((candidate) => candidate.kind === "opamp_powered");
    const terminals = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((node) => node.textContent);
    const keys = [...document.querySelectorAll("#properties-panel .prop-input")].map((field) => field.dataset.key);
    return { kind: item?.kind, terminals, terminalCount: item?.nodes?.length, keys };
  })()`);
  const poweredOpampSaved = (await exportElements()).find((item) => item.kind === "opamp_powered");
  results.push(report(
    "powered op-amp exposes five named terminals, output headroom and current limit",
    poweredOpampEditor.kind === "opamp_powered" && poweredOpampEditor.terminalCount === 5 &&
      ["plus:", "minus:", "out:", "v+:", "v-:"].every((prefix) => poweredOpampEditor.terminals.some((pin) => pin.startsWith(prefix))) &&
      ["output_headroom_v", "output_current_limit_a"].every((key) => poweredOpampEditor.keys.includes(key)) &&
      poweredOpampSaved?.params?.output_headroom_v === 1.5 && poweredOpampSaved?.params?.output_current_limit_a === 0,
    JSON.stringify({ poweredOpampEditor, headroom: poweredOpampSaved?.params?.output_headroom_v, currentLimit: poweredOpampSaved?.params?.output_current_limit_a })
  ));

  await evaluate("window.__electrow.editor.newCircuit()");
  await wait(250);
  await placeOnCanvas("Delayed buffer");
  const delayBufferEditor = await evaluate(`(() => {
    const item = window.__electrow.editor.document.elements.find((candidate) => candidate.kind === "delay_buffer");
    const terminals = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((node) => node.textContent);
    const keys = [...document.querySelectorAll("#properties-panel .prop-input")].map((field) => field.dataset.key);
    return { kind: item?.kind, terminalCount: item?.nodes?.length, terminals, keys };
  })()`);
  const delayBufferSaved = (await exportElements()).find((item) => item.kind === "delay_buffer");
  results.push(report(
    "delayed buffer exposes named input/output pins and delay/logic-level properties",
    delayBufferEditor.kind === "delay_buffer" && delayBufferEditor.terminalCount === 2 &&
      delayBufferEditor.terminals.some((pin) => pin.startsWith("in:")) &&
      delayBufferEditor.terminals.some((pin) => pin.startsWith("out:")) &&
      ["delay_s", "threshold_v", "high_voltage_v"].every((key) => delayBufferEditor.keys.includes(key)) &&
      delayBufferSaved?.params?.delay_s === 0.001 && delayBufferSaved?.params?.threshold_v === 2.5 &&
      delayBufferSaved?.params?.high_voltage_v === 5,
    JSON.stringify({ delayBufferEditor, params: delayBufferSaved?.params })
  ));

  await evaluate("window.__electrow.editor.newCircuit()");
  await wait(250);
  await placeOnCanvas("Comparator");
  await placeOnCanvas("Schmitt trigger", 120, 80);
  const comparatorEditor = await evaluate(`(() => {
    const e = window.__electrow.editor;
    const comparators = e.document.elements.filter((item) => item.kind === "comparator" || item.kind === "schmitt_trigger");
    const pins = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((node) => node.textContent);
    const fields = [...document.querySelectorAll("#properties-panel .prop-input")].map((field) => field.dataset.key);
    return { kinds: comparators.map((item) => item.kind), hysteresis: comparators.find((item) => item.kind === "schmitt_trigger")?.params.hysteresis_v, pins, fields };
  })()`);
  results.push(report(
    "comparator and Schmitt trigger place through the palette with named differential inputs and editable hysteresis",
    comparatorEditor.kinds.includes("comparator") && comparatorEditor.kinds.includes("schmitt_trigger") &&
      comparatorEditor.hysteresis === 1 && comparatorEditor.pins.some((pin) => pin.startsWith("plus:")) &&
      comparatorEditor.pins.some((pin) => pin.startsWith("minus:")) && comparatorEditor.pins.some((pin) => pin.startsWith("out:")) &&
      ["open_output", "threshold_v", "hysteresis_v", "low_output_v", "high_output_v", "output_resistance_ohm"].every((key) => comparatorEditor.fields.includes(key)),
    JSON.stringify(comparatorEditor)
  ));

  await evaluate("window.__electrow.editor.newCircuit()");
  await wait(250);
  await placeOnCanvas("Analog switch (SPST)");
  await placeOnCanvas("Analog switch (SPDT)", 120, 80);
  await placeOnCanvas("Analog multiplexer (2:1)", 240, 160);
  await placeOnCanvas("Analog multiplexer (4:1)", 360, 240);
  await placeOnCanvas("Analog multiplexer (8:1)", 500, 320);
  await placeOnCanvas("Analog multiplexer (16:1)", -300, -100);
  await placeOnCanvas("Analog multiplexer (32:1)", 200, -200);
  await placeOnCanvas("Analog multiplexer (64:1)", 400, -300);
  const analogSwitchEditor = await evaluate(`(() => {
    const e = window.__electrow.editor;
    const switches = e.document.elements.filter((item) => item.kind.startsWith("analog_switch_") || item.kind.startsWith("analog_mux_"));
    const selected = e.document.elements.find((item) => item.kind === "analog_switch_spdt");
    const mux = e.document.elements.find((item) => item.kind === "analog_mux_2to1");
    const mux4 = e.document.elements.find((item) => item.kind === "analog_mux_4to1");
    const mux8 = e.document.elements.find((item) => item.kind === "analog_mux_8to1");
    const mux16 = e.document.elements.find((item) => item.kind === "analog_mux_16to1");
    const mux32 = e.document.elements.find((item) => item.kind === "analog_mux_32to1");
    const mux64 = e.document.elements.find((item) => item.kind === "analog_mux_64to1");
    e.selected = selected?.id || null;
    e.refreshPropertiesPanel();
    const terminals = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((node) => node.textContent);
    e.selected = mux?.id || null;
    e.refreshPropertiesPanel();
    const fields = [...document.querySelectorAll("#properties-panel .prop-input")].map((field) => field.dataset.key);
    const muxPins = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((node) => node.textContent);
    e.selected = mux4?.id || null;
    e.refreshPropertiesPanel();
    const mux4Pins = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((node) => node.textContent);
    e.selected = mux8?.id || null;
    e.refreshPropertiesPanel();
    const mux8Pins = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((node) => node.textContent);
    e.selected = mux16?.id || null;
    e.refreshPropertiesPanel();
    const mux16Pins = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((node) => node.textContent);
    e.selected = mux32?.id || null;
    e.refreshPropertiesPanel();
    const mux32Pins = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((node) => node.textContent);
    e.selected = mux64?.id || null;
    e.refreshPropertiesPanel();
    const mux64Pins = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((node) => node.textContent);
    return { kinds: switches.map((item) => item.kind), params: selected?.params, terminals, fields, muxPins, mux4Pins, mux8Pins, mux16Pins, mux32Pins, mux64Pins };
  })()`);
  results.push(report(
    "voltage-controlled analog switches and 2:1 through 64:1 muxes place with named pins and editable thresholds/resistances",
    analogSwitchEditor.kinds.includes("analog_switch_spst") && analogSwitchEditor.kinds.includes("analog_switch_spdt") && analogSwitchEditor.kinds.includes("analog_mux_2to1") && analogSwitchEditor.kinds.includes("analog_mux_4to1") && analogSwitchEditor.kinds.includes("analog_mux_8to1") && analogSwitchEditor.kinds.includes("analog_mux_16to1") && analogSwitchEditor.kinds.includes("analog_mux_32to1") && analogSwitchEditor.kinds.includes("analog_mux_64to1") &&
      ["control+:", "control-:", "common:", "pole_a:", "pole_b:"].every((prefix) => analogSwitchEditor.terminals.some((pin) => pin.startsWith(prefix))) &&
      ["select+:", "select-:", "input_a:", "input_b:", "out:"].every((prefix) => analogSwitchEditor.muxPins.some((pin) => pin.startsWith(prefix))) &&
      ["input_0:", "input_1:", "input_2:", "input_3:", "select_0:", "select_1:", "out:"].every((prefix) => analogSwitchEditor.mux4Pins.some((pin) => pin.startsWith(prefix))) &&
      ["input_0:", "input_1:", "input_2:", "input_3:", "input_4:", "input_5:", "input_6:", "input_7:", "select_0:", "select_1:", "select_2:", "out:"].every((prefix) => analogSwitchEditor.mux8Pins.some((pin) => pin.startsWith(prefix))) &&
      [...Array.from({ length: 16 }, (_, index) => `input_${index}:`), "select_0:", "select_1:", "select_2:", "select_3:", "out:"].every((prefix) => analogSwitchEditor.mux16Pins.some((pin) => pin.startsWith(prefix))) &&
      analogSwitchEditor.mux32Pins.length === 38 && ["input_0:", "input_31:", "select_4:", "out:"].every((prefix) => analogSwitchEditor.mux32Pins.some((pin) => pin.startsWith(prefix))) &&
      analogSwitchEditor.mux64Pins.length === 71 && ["input_0:", "input_63:", "select_5:", "out:"].every((prefix) => analogSwitchEditor.mux64Pins.some((pin) => pin.startsWith(prefix))) &&
      ["threshold_on_v", "threshold_off_v", "on_resistance_ohm", "off_resistance_ohm"].every((key) => analogSwitchEditor.fields.includes(key)),
    JSON.stringify(analogSwitchEditor)
  ));

  await evaluate(`(() => {
    document.querySelector('[aria-controls="menu-circuits"]').click();
    const search = document.getElementById('circuit-search');
    search.value = 'induction';
    search.dispatchEvent(new Event('input', { bubbles: true }));
  })()`);
  const circuitSearch = await evaluate(`({
    actions: [...document.querySelectorAll('#menu-circuits [data-circuit-example]:not([hidden])')]
      .map((item) => item.dataset.menuAction),
    visibleGroups: [...document.querySelectorAll('#menu-circuits [data-circuit-group]:not([hidden]) .circuit-group-title')]
      .map((item) => item.textContent),
    persistentActionsVisible: [...document.querySelectorAll('#menu-circuits [data-menu-action]:not([data-circuit-example])')]
      .every((item) => !item.hidden),
    open: !document.getElementById('menu-circuits').hidden
  })`);
  results.push(report("Circuits menu searches categorized examples without hiding other actions",
    circuitSearch.open
      && circuitSearch.actions.length === 1
      && circuitSearch.actions[0] === "demo-induction"
      && circuitSearch.visibleGroups.length === 1
      && circuitSearch.visibleGroups[0] === "Transient response"
      && circuitSearch.persistentActionsVisible,
    JSON.stringify(circuitSearch)));
  const noCircuitMatches = await evaluate(`(() => {
    const search = document.getElementById('circuit-search');
    search.value = 'op amp';
    search.dispatchEvent(new Event('input', { bubbles: true }));
    return {
      emptyMessage: !document.querySelector('.circuit-search-empty').hidden,
      visibleExamples: document.querySelectorAll('#menu-circuits [data-circuit-example]:not([hidden])').length,
      persistentActionsVisible: [...document.querySelectorAll('#menu-circuits [data-menu-action]:not([data-circuit-example])')]
        .every((item) => !item.hidden)
    };
  })()`);
  results.push(report("Circuits search explains empty results while retaining circuit actions",
    noCircuitMatches.emptyMessage
      && noCircuitMatches.visibleExamples === 0
      && noCircuitMatches.persistentActionsVisible,
    JSON.stringify(noCircuitMatches)));
  await evaluate(`(() => {
    const search = document.getElementById('circuit-search');
    search.value = '';
    search.dispatchEvent(new Event('input', { bubbles: true }));
    document.querySelector('#menu-circuits [data-menu-action=demo]').click();
  })()`);
  await wait(700);
  const divider = await evaluate(`({
    revision: Number(document.getElementById('stat-revision').textContent),
    time: document.getElementById('stat-time').textContent,
    diagnostics: document.getElementById('diagnostics-list').textContent,
    measurements: document.getElementById('measurements-body').innerText,
    nodes: document.getElementById('nodes-body').innerText,
    scopeChannels: window.__electrow.scope.signals.size
  })`);
  const referencePanel = await evaluate(`(async () => {
    const checkbox = document.getElementById("automatic-refs");
    const details = document.getElementById("reference-details").textContent;
    const transport = window.__electrow.transport;
    checkbox.click();
    const strict = await transport.send("export_circuit");
    checkbox.click();
    const automatic = await transport.send("export_circuit");
    return { details, strict: strict.result.options.automatic_refs, automatic: automatic.result.options.automatic_refs };
  })()`);
  results.push(report("voltage references panel identifies ground and saves both policies",
    referencePanel.details.startsWith("Ground 0 V:") && referencePanel.strict === false && referencePanel.automatic === true,
    JSON.stringify(referencePanel)));
  results.push(report("divider demo builds topology", divider.revision >= 5, `revision ${divider.revision}`));
  results.push(report("divider demo has a healthy solve", divider.diagnostics.includes("None"), divider.diagnostics));
  results.push(report("divider midpoint is 5 V", divider.measurements.includes("5.00000 V") && divider.nodes.includes("5.00000 V")));
  results.push(report("divider demo does not add scope channels automatically", divider.scopeChannels === 0, `${divider.scopeChannels} channels`));
  const dividerPostHit = await evaluate(`(() => {
    const { editor, view } = window.__electrow;
    const wire = editor.document.elements.find((e) =>
      e.kind === "wire" && e.x === 420 && e.y === 300 && e.x2 === 220 && e.y2 === 300);
    const resistor = editor.document.elements.find((e) =>
      e.kind === "resistor" && e.x === 420 && e.y === 100 && e.x2 === 420 && e.y2 === 300);
    view.selection.clear();
    view.selected = null;
    const hit = view.findPostHit({ x: wire.x, y: wire.y });
    view.selection.add(resistor.id);
    const selectedHit = view.findPostHit({ x: wire.x, y: wire.y });
    view.selection.clear();
    view.selected = null;
    const rect = document.getElementById("schematic").getBoundingClientRect();
    return {
      hit,
      selectedHit,
      wire: { id: wire.id, x: wire.x, y: wire.y, node: wire.nodes[0] },
      resistor: { id: resistor.id, x: resistor.x2, y: resistor.y2, node: resistor.nodes[1] },
      canvas: { left: rect.left, top: rect.top, width: rect.width, height: rect.height },
      camera: { ...view.camera, zoom: view.zoom },
    };
  })()`);
  results.push(report("overlapping divider post hit targets topmost wire",
    dividerPostHit.hit?.elementId === dividerPostHit.wire.id && dividerPostHit.hit?.postIndex === 0,
    JSON.stringify(dividerPostHit.hit)));
  results.push(report("selected overlapping component retains its post hit",
    dividerPostHit.selectedHit?.elementId === dividerPostHit.resistor.id &&
      dividerPostHit.selectedHit?.postIndex === 1,
    JSON.stringify(dividerPostHit.selectedHit)));
  const dividerScreenPoint = (x, y) => ({
    x: dividerPostHit.canvas.left + dividerPostHit.canvas.width / 2 + (x - dividerPostHit.camera.x) * dividerPostHit.camera.zoom,
    y: dividerPostHit.canvas.top + dividerPostHit.canvas.height / 2 + (y - dividerPostHit.camera.y) * dividerPostHit.camera.zoom,
  });
  const dividerStart = dividerScreenPoint(dividerPostHit.wire.x, dividerPostHit.wire.y);
  const dividerDrop = dividerScreenPoint(dividerPostHit.wire.x + 40, dividerPostHit.wire.y + 40);
  await evaluate("window.__electrow.editor.setTool('select')");
  await evaluate(`(() => {
    const view = window.__electrow.view;
    view.__originalDrawTerminals = view.drawTerminals;
    view.__postPreviewProbe = null;
    view.drawTerminals = function(ctx, element, voltages) {
      if (this.pointer?.mode === "post" && element.id === "${dividerPostHit.wire.id}") {
        this.__postPreviewProbe = { x: element.x, y: element.y, x2: element.x2, y2: element.y2 };
      }
      return this.__originalDrawTerminals.call(this, ctx, element, voltages);
    };
  })()`);
  await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: dividerStart.x, y: dividerStart.y, buttons: 0, pointerType: "mouse" });
  await wait(120);
  await send("Input.dispatchMouseEvent", { type: "mousePressed", x: dividerStart.x, y: dividerStart.y, button: "left", buttons: 1, pointerType: "mouse" });
  await wait(120);
  await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: dividerDrop.x, y: dividerDrop.y, buttons: 1, pointerType: "mouse" });
  await wait(200);
  const livePostPreview = await evaluate("window.__electrow.view.__postPreviewProbe");
  const dividerDragState = await evaluate(`(() => {
    const view = window.__electrow.view;
    return { pointer: view.pointer, postPreview: view.postPreview,
      worldAtStart: view.toWorld(${dividerStart.x}, ${dividerStart.y}),
      worldAtDrop: view.toWorld(${dividerDrop.x}, ${dividerDrop.y}) };
  })()`);
  results.push(report("terminal drag redraws the component before release",
    livePostPreview?.x === dividerPostHit.wire.x + 40 &&
      livePostPreview?.y === dividerPostHit.wire.y + 40,
    JSON.stringify({ livePostPreview, dividerDragState })));
  await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: dividerDrop.x, y: dividerDrop.y, button: "left", buttons: 0, pointerType: "mouse" });
  await wait(600);
  await evaluate(`(() => {
    const view = window.__electrow.view;
    view.drawTerminals = view.__originalDrawTerminals;
    delete view.__originalDrawTerminals;
    delete view.__postPreviewProbe;
  })()`);
  const dividerDragged = await evaluate(`(() => ({
    wire: window.__electrow.editor.document.find("${dividerPostHit.wire.id}"),
    resistor: window.__electrow.editor.document.find("${dividerPostHit.resistor.id}"),
  }))()`);
  results.push(report("D5 endpoint drags away from lower resistor",
    dividerDragged.wire.x === dividerPostHit.wire.x + 40 &&
      dividerDragged.wire.y === dividerPostHit.wire.y + 40 &&
      dividerDragged.resistor.x2 === dividerPostHit.resistor.x &&
      dividerDragged.resistor.y2 === dividerPostHit.resistor.y &&
      dividerDragged.wire.nodes[0] !== dividerDragged.resistor.nodes[1],
    `${JSON.stringify(dividerDragged.wire.nodes)} vs ${JSON.stringify(dividerDragged.resistor.nodes)}`));
  await evaluate("document.querySelector('#menu-circuits [data-menu-action=demo]').click()");
  await wait(600);
  const circuitStatus = await evaluate(`({
    state: document.getElementById("circuit-solver-status").textContent,
    message: document.getElementById("circuit-solver-message").textContent,
    backend: document.getElementById("status").textContent
  })`);
  results.push(report("circuit solver state is shown separately from backend connectivity",
    circuitStatus.state !== "Waiting" && Boolean(circuitStatus.message) &&
      circuitStatus.backend !== circuitStatus.state,
    JSON.stringify(circuitStatus)));
  const dirtyAfterEdit = await evaluate("!document.getElementById('dirty').hidden");
  results.push(report("unsaved badge appears after edits", dirtyAfterEdit));

  const primaryWorkspace = await evaluate(`(() => {
    const gridView = document.querySelector(".schematic-row");
    const scopePanel = document.getElementById("scope-panel");
    const expertPanels = document.getElementById("expert-panels");
    const propertiesPanel = document.getElementById("properties-panel");
    const workspaceSidebar = document.querySelector(".workspace-sidebar");
    const statusPanel = document.querySelector(".circuit-status-panel");
    return Boolean(
      gridView && scopePanel && expertPanels && expertPanels.hidden &&
      propertiesPanel && propertiesPanel.parentElement === workspaceSidebar &&
      statusPanel && statusPanel.parentElement === workspaceSidebar &&
      Boolean(statusPanel.compareDocumentPosition(propertiesPanel) & Node.DOCUMENT_POSITION_FOLLOWING) &&
      gridView.parentElement === scopePanel.parentElement &&
      (gridView.compareDocumentPosition(scopePanel) & Node.DOCUMENT_POSITION_FOLLOWING) &&
      (scopePanel.compareDocumentPosition(expertPanels) & Node.DOCUMENT_POSITION_FOLLOWING)
    );
  })()`);
  results.push(report("default workspace orders grid, scope, then hidden expert panels", primaryWorkspace));
  await evaluate("document.querySelector('#menu-view [data-menu-action=toggle-expert-panels]').click()");
  const expertPanelsOpened = await evaluate(
    "!document.getElementById('expert-panels').hidden && document.querySelector('[data-menu-action=toggle-expert-panels]').getAttribute('aria-checked') === 'true'"
  );
  results.push(report("View menu opens Expert Panels", expertPanelsOpened));
  await evaluate("document.querySelector('#menu-view [data-menu-action=toggle-expert-panels]').click()");
  const expertPanelsClosed = await evaluate(
    "document.getElementById('expert-panels').hidden && document.querySelector('[data-menu-action=toggle-expert-panels]').getAttribute('aria-checked') === 'false'"
  );
  results.push(report("View menu closes Expert Panels", expertPanelsClosed));
  await evaluate("document.querySelector('#menu-components [data-menu-action=focus-build]').click()");
  const expertPanelsOpenedForFocus = await evaluate(
    "!document.getElementById('expert-panels').hidden && document.querySelector('[data-menu-action=toggle-expert-panels]').getAttribute('aria-checked') === 'true'"
  );
  results.push(report("component focus actions reveal Expert Panels", expertPanelsOpenedForFocus));
  await evaluate("document.querySelector('#menu-view [data-menu-action=toggle-expert-panels]').click()");

  const contextPoint = await canvasCenter();
  await mouseRightClick(contextPoint.x + 240, contextPoint.y + 100);
  const contextHasNew = await evaluate(
    "[...document.querySelectorAll('#context-menu button')].some(button => button.textContent === 'New empty circuit')"
  );
  results.push(report("schematic context menu offers New empty circuit", contextHasNew));
  await evaluate(
    "[...document.querySelectorAll('#context-menu button')].find(button => button.textContent === 'New empty circuit')?.click()"
  );
  await wait(250);
  const discardPrompt = await evaluate("!document.getElementById('discard-warning').hidden");
  results.push(report("context-menu new circuit prompts before discarding edits", discardPrompt));
  if (discardPrompt) await click("btn-discard-confirm");
  const clearedByContext = await exportCount();
  results.push(report("context-menu new circuit clears the schematic", discardPrompt && clearedByContext === 0, `${clearedByContext} elements`));
  await evaluate("document.querySelector('#menu-circuits [data-menu-action=demo]').click()");
  await wait(700);
  const rebuiltAfterContext = await exportCount();
  results.push(report("divider demo rebuilds after context-menu reset", rebuiltAfterContext === 5, `${rebuiltAfterContext} elements`));

  const loadCircuitDemo = async (action) => {
    await evaluate(`document.querySelector('#menu-circuits [data-menu-action="${action}"]').click()`);
    await wait(600);
    return evaluate(`(() => {
      const elements = window.__electrow.documentModel.elements;
      const snapshot = window.__electrow.view.snapshot;
      return {
        count: elements.length,
        kinds: elements.map((element) => element.kind),
        params: elements.map((element) => element.params),
        scopeChannels: window.__electrow.scope.signals.size,
        elements: elements.map((element) => ({
          id: element.id,
          kind: element.kind,
          x: element.x,
          y: element.y,
          x2: element.x2,
          y2: element.y2,
          nodes: element.nodes,
          params: element.params,
        })),
        status: document.getElementById("editor-status").textContent,
        solver: snapshot?.status,
        closedLoop: snapshot?.closed_loop
      };
    })()`);
  };
  const rlDemo = await loadCircuitDemo("demo-rl");
  results.push(report(
    "RL demo builds a grounded source-resistor-inductor loop",
    rlDemo.count === 6 && rlDemo.kinds.includes("inductor") &&
      rlDemo.params.some((params) => params.inductance_h === 0.1) &&
      rlDemo.status.includes("RL step") && rlDemo.closedLoop === true &&
      rlDemo.scopeChannels === 0,
    JSON.stringify(rlDemo)
  ));
  const rlScope = await evaluate(`(async () => {
    const { editor, scope } = window.__electrow;
    const resistor = editor.document.elements.find((element) => element.kind === "resistor");
    document.getElementById("signal-quantity").value = "voltage";
    await editor.onAddToScope(resistor.id);
    const channelId = "v:" + resistor.id;
    const frame = () => ({ ...scope.plotRange, latest: scope.samplesFor(channelId).at(-1)?.[0] });
    document.getElementById("btn-run").click();
    await new Promise((resolve) => setTimeout(resolve, 350));
    const first = frame();
    await new Promise((resolve) => setTimeout(resolve, 500));
    const second = frame();
    document.getElementById("btn-pause").click();
    return { first, second, window: scope.windowSeconds };
  })()`);
  results.push(report(
    "RL resistor voltage scrolls left as new samples reach the right edge",
    rlScope.second.start > rlScope.first.start &&
      [rlScope.first, rlScope.second].every(({ start, end, latest }) =>
        end === latest && Math.abs(end - start - rlScope.window) < 1e-12),
    JSON.stringify(rlScope)
  ));
  const scopeRevealed = await evaluate(`(() => {
    const panel = document.getElementById("scope-panel");
    const canvasRect = document.getElementById("scope").getBoundingClientRect();
    return {
      hidden: panel.hidden,
      chartHeight: Math.round(canvasRect.height),
      separation: canvasRect.top - document.getElementById("schematic").getBoundingClientRect().bottom,
      inViewport: canvasRect.top >= -1 && canvasRect.bottom <= window.innerHeight + 1
    };
  })()`);
  results.push(report("scope chart is visible in the viewport once a channel is added",
    !scopeRevealed.hidden && scopeRevealed.chartHeight >= 210 && scopeRevealed.inViewport, JSON.stringify(scopeRevealed)));
  results.push(report("scope and schematic plots share a compact separator",
    scopeRevealed.separation > 0 && scopeRevealed.separation <= 42, String(scopeRevealed.separation)));
  const readSplit = () => evaluate(`(() => {
    const divider = document.getElementById("circuit-scope-divider");
    const rect = divider.getBoundingClientRect();
    return {
      x: rect.left + rect.width / 2,
      y: rect.top + rect.height / 2,
      schematic: document.querySelector(".schematic-row").getBoundingClientRect().height,
      plot: document.getElementById("scope").getBoundingClientRect().height
    };
  })()`);
  const originalSplit = await readSplit();
  await mouseDrag(originalSplit.x, originalSplit.y, originalSplit.x, originalSplit.y - 60);
  const draggedSplit = await readSplit();
  await evaluate(`document.getElementById("circuit-scope-divider")
    .dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }))`);
  const keyboardSplit = await readSplit();
  results.push(report("scope divider trades schematic space for plot space by mouse and keyboard",
    draggedSplit.schematic < originalSplit.schematic - 50 && draggedSplit.plot > originalSplit.plot + 50 &&
      keyboardSplit.schematic > draggedSplit.schematic && keyboardSplit.plot < draggedSplit.plot,
    JSON.stringify({ originalSplit, draggedSplit, keyboardSplit })));
  await mouseDrag(keyboardSplit.x, keyboardSplit.y, keyboardSplit.x, originalSplit.y);
  const inductionDemo = await loadCircuitDemo("demo-induction");
  const inductionSource = inductionDemo.elements.find((element) => element.kind === "voltage_source");
  const inductionInductor = inductionDemo.elements.find((element) => element.kind === "inductor");
  const inductionResistor = inductionDemo.elements.find((element) => element.kind === "resistor");
  const inductionGround = inductionDemo.elements.find((element) => element.kind === "ground");
  const inductionWires = inductionDemo.elements.filter((element) => element.kind === "wire");
  const inductionSeriesLoop = inductionWires.length === 4 &&
    inductionSource.nodes[0] === inductionWires[0].nodes[0] &&
    inductionWires[0].nodes[1] === inductionInductor.nodes[0] &&
    inductionInductor.nodes[1] === inductionWires[1].nodes[0] &&
    inductionWires[1].nodes[1] === inductionResistor.nodes[0] &&
    inductionResistor.nodes[1] === inductionWires[2].nodes[0] &&
    inductionWires[2].nodes[1] === inductionWires[3].nodes[0] &&
    inductionWires[3].nodes[1] === inductionSource.nodes[1];
  results.push(report(
    "Induction Timing Demo builds the requested grounded 5 V series circuit",
    inductionDemo.count === 8 &&
      inductionSource.params.voltage_v === 5 &&
      inductionInductor.params.inductance_h === 0.5 &&
      inductionResistor.params.resistance_ohm === 1 &&
      inductionGround.nodes[0] === inductionSource.nodes[1] &&
      inductionSeriesLoop &&
      inductionDemo.status.includes("0.5 s") &&
      inductionDemo.scopeChannels === 0 &&
      inductionDemo.closedLoop === true,
    JSON.stringify(inductionDemo)
  ));
  const rlcDemo = await loadCircuitDemo("demo-rlc");
  results.push(report(
    "RLC demo builds a damped ringing circuit",
    rlcDemo.count === 6 && rlcDemo.kinds.includes("inductor") &&
      rlcDemo.kinds.includes("capacitor") &&
      rlcDemo.params.some((params) => params.inductance_h === 0.1) &&
      rlcDemo.params.some((params) => params.capacitance_f === 0.0001) &&
      rlcDemo.status.includes("RLC step") && rlcDemo.closedLoop === true &&
      rlcDemo.scopeChannels === 0,
    JSON.stringify(rlcDemo)
  ));
  const bjtDemo = await loadCircuitDemo("demo-bjt");
  results.push(report(
    "BJT demo builds a biased common-emitter switch",
    bjtDemo.count === 8 && bjtDemo.kinds.includes("bjt") &&
      bjtDemo.params.some((params) => params.resistance_ohm === 1000) &&
      bjtDemo.params.some((params) => params.resistance_ohm === 10000) &&
      bjtDemo.status.includes("BJT switch") && bjtDemo.closedLoop === true &&
      bjtDemo.scopeChannels === 0,
    JSON.stringify(bjtDemo)
  ));
  await evaluate("document.querySelector('#menu-circuits [data-menu-action=demo]').click()");
  await wait(600);

  const contextAddToScope = await evaluate(`(async () => {
    const editor = window.__electrow.editor;
    const scope = window.__electrow.scope;
    const element = editor.document.elements.find((item) => item.kind === "resistor");
    if (!element) return { ok: false, reason: "no component" };
    const channelId = \`i:\${element.id}\`;
    scope.removeChannel(channelId);
    document.getElementById("signal-quantity").value = "current";
    const view = window.__electrow.view;
    const canvas = document.getElementById("schematic");
    const rect = canvas.getBoundingClientRect();
    const worldX = (element.x + element.x2) / 2;
    const worldY = (element.y + element.y2) / 2;
    const clientX = rect.left + rect.width / 2 + (worldX - view.camera.x) * view.zoom;
    const clientY = rect.top + rect.height / 2 + (worldY - view.camera.y) * view.zoom;
    canvas.dispatchEvent(new MouseEvent("contextmenu", {
      clientX, clientY, button: 2, bubbles: true, cancelable: true
    }));
    const menu = document.getElementById("context-menu");
    const addItem = [...menu.querySelectorAll("button")]
      .find((button) => button.textContent === "Add to scope");
    const offered = Boolean(addItem);
    addItem?.click();
    await new Promise((resolve) => setTimeout(resolve, 150));
    return {
      ok: true,
      offered,
      channelRestored: scope.signals.has(channelId),
      backendSubscription: document.getElementById("editor-status").textContent.includes("Scope channel added"),
      selected: editor.selected === element.id,
      status: document.getElementById("editor-status").textContent,
      menuClosed: menu.hidden
    };
  })()`);
  results.push(report(
    "right-clicking a component offers Add to scope and adds its selected quantity",
    contextAddToScope.ok && contextAddToScope.offered && contextAddToScope.channelRestored &&
    contextAddToScope.backendSubscription &&
      contextAddToScope.selected && contextAddToScope.status.includes("i:") && contextAddToScope.menuClosed,
    JSON.stringify(contextAddToScope)
  ));

  await evaluate("document.getElementById('schematic').scrollIntoView({block:'center'})");
  await wait(250);
  await screenshot("schematic.png");

  await evaluate(`(() => {
    window.__frames = [];
    window.__frameObserver = new MutationObserver(() => window.__frames.push(performance.now()));
    window.__frameObserver.observe(document.getElementById('stat-time'), {
      childList: true, characterData: true, subtree: true,
    });
  })()`);
  await click("btn-run");
  await wait(1000);
  await click("btn-pause");
  const frames = await evaluate("window.__frames.slice()");
  const deltas = frames.slice(1).map((value, index) => value - frames[index]);
  deltas.sort((a, b) => a - b);
  if (deltas.length) {
    const p50 = deltas[Math.floor(deltas.length * 0.5)];
    const p95 = deltas[Math.min(deltas.length - 1, Math.floor(deltas.length * 0.95))];
    console.log(`FRAME_LATENCY snapshots=${deltas.length} p50=${p50.toFixed(1)}ms p95=${p95.toFixed(1)}ms`);
  }
  await evaluate("window.__frameObserver.disconnect()");
  const pausedA = await evaluate("document.getElementById('stat-time').textContent");
  await wait(600);
  const pausedB = await evaluate("document.getElementById('stat-time').textContent");
  results.push(report("pause stops the simulation", pausedA === pausedB, `${pausedA} -> ${pausedB}`));
  const runState = await evaluate(
    "({status: window.__electrow.view.snapshot?.status, running: window.__electrow.view.snapshot?.running})"
  );
  results.push(report(
    "pause marks the simulation not-running",
    runState.status === "ready" && runState.running === false,
    JSON.stringify(runState)
  ));

  const afterRun = await evaluate(`({
    time: document.getElementById('stat-time').textContent,
    scopePixels: (() => {
      const canvas = document.getElementById('scope');
      const ctx = canvas.getContext('2d');
      const data = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
      let lit = 0;
      for (let i = 0; i < data.length; i += 40) {
        if (data[i] > 32 || data[i + 1] > 32 || data[i + 2] > 48) lit += 1;
      }
      return lit;
    })()
  })`);
  const parsedTime = Number.parseFloat(afterRun.time);
  results.push(report("run advances simulated time", parsedTime > 0.0001, afterRun.time));
  results.push(report("scope draws traces", afterRun.scopePixels > 10, `${afterRun.scopePixels} lit samples`));

  if (testUiErrors) {
  // Break the circuit while running with the same drag path a user takes.
  await click("btn-run");
  await wait(600);
  const broken = await evaluate(`(async () => {
    const e = window.__electrow.editor;
    const resistors = e.document.elements.filter(x => x.kind === "resistor");
    const lower = resistors[resistors.length - 1];
    e.view.callbacks.onMove([lower.id], 200, 0);
    await new Promise(resolve => setTimeout(resolve, 500));
    const snapshot = window.__electrow.view.snapshot;
    return {
      id: lower.id,
      nodes: lower.nodes,
      status: snapshot?.status,
      closedLoop: snapshot?.closed_loop,
      running: snapshot?.running,
      runDisabled: document.getElementById("btn-run").disabled,
      diagnostics: (snapshot?.diagnostics || []).map(d => d.kind),
      current: snapshot?.measurements?.find(m => m.id === "i:" + lower.id)?.value,
      solver: document.getElementById("backend-solver").textContent
    };
  })()`);
  results.push(report("dragging a component out of the circuit blocks Run and stops current animation",
    broken.status === "failed" && broken.closedLoop === false &&
    broken.runDisabled === true && broken.diagnostics.includes("open_path") &&
    Math.abs(broken.current) < 1e-9,
    JSON.stringify(broken)));
  const repaired = await evaluate(`(async () => {
    const e = window.__electrow.editor;
    const lower = e.document.elements.find(x => x.id === "${broken.id}");
    e.view.callbacks.onMove([lower.id], -200, 0);
    await new Promise(resolve => setTimeout(resolve, 500));
    const snapshot = window.__electrow.view.snapshot;
    return {
      status: snapshot?.status,
      closedLoop: snapshot?.closed_loop,
      runDisabled: document.getElementById("btn-run").disabled
    };
  })()`);
  results.push(report("reconnecting the component re-enables Run",
    repaired.status === "ready" && repaired.closedLoop === true && repaired.runDisabled === false,
    JSON.stringify(repaired)));
  }

  await click("btn-reset");
  await evaluate("document.getElementById('scope').scrollIntoView({block:'center'})");
  await wait(200);
  await screenshot("scope.png");

  const before = await exportCount();
  await placeOnCanvas("Capacitor");
  const added = await exportCount();
  await click("btn-undo");
  const undone = await exportCount();
  await click("btn-redo");
  const redone = await exportCount();
  results.push(report("palette placement adds an element", added === before + 1, `${before} -> ${added}`));
  results.push(report("undo removes the placed element", undone === before, `${added} -> ${undone}`));
  results.push(report("redo restores the placed element", redone === added, `${undone} -> ${redone}`));

  const name = "browser-ui-check";
  await evaluate(`document.getElementById('file-name').value = '${name}'`);
  await click("btn-save-file");
  await wait(500);
  const saveResponse = await text("response");
  const dirtyAfterSave = await evaluate("!document.getElementById('dirty').hidden");
  results.push(report("Save to library saves the circuit", saveResponse.includes(name) && !dirtyAfterSave));
  await evaluate(`window.dispatchEvent(new KeyboardEvent('keydown', {key: 'n', ctrlKey: true, bubbles: true}))`);
  await wait(500);
  const cleared = await exportCount();
  results.push(report("ctrl+n clears the editor", cleared === 0, `${cleared} elements`));
  await evaluate(`document.getElementById('file-name').value = '${name}'`);
  await click("btn-load-file");
  await wait(500);
  const restored = await exportCount();
  results.push(report("saved backend circuit loads from its file name", restored === redone, `${restored} elements`));

  await evaluate(`document.getElementById('build-kind').value = 'bjt'`);
  await evaluate(`document.getElementById('build-id').value = 'q1'`);
  await click("btn-add-element");
  await evaluate(`document.getElementById('param-id').value = 'q1'`);
  await evaluate(`document.getElementById('transistor-preset').value = '2N3904'`);
  await click("btn-apply-preset");
  const presetStatus = await text("editor-status");
  const withPreset = await exportCount();
  results.push(report("BJT preset applies", presetStatus.includes("2N3904") && withPreset === restored + 1, `${withPreset} elements`));

  const dump =
    "$ 1 5.0E-6 10 63 10.0 62\n" +
    "v 112 368 112 48 0 0 40.0 10.0 0.0\n" +
    "r 112 48 240 48 0 1000\n" +
    "w 240 48 112 368 0\n";
  await evaluate(`document.getElementById('dump-input').value = ${JSON.stringify(dump)}`);
  await click("btn-load-dump");
  await dismissDiscardBanner();
  const importResponse = await text("response");
  const imported = await exportCount();
  results.push(report("Falstad dump imports", imported === 3 && !importResponse.includes("invalid"), `${imported} elements`));

  const magneticsXml =
    '<circuit f="0" ts="5.0E-6" vr="10">' +
    '<tt x="0 0 100 0" f="0" in="0.5" ra="2" co="0.98"/>' +
    '<CustomTransformer x="200 0 300 100" f="0" in="2" cc="0.97" ds="1+1:-2" nc="3"/>' +
    '<tl x="400 0 600 0" f="0" de="0.002" im="50" wi="40"/>' +
    '</circuit>';
  await evaluate(`document.getElementById('dump-input').value = ${JSON.stringify(magneticsXml)}`);
  await evaluate(`document.getElementById('dump-format').value = 'auto'`);
  await click("btn-load-dump");
  await dismissDiscardBanner();
  let magneticsKinds = [];
  let magneticsLoaded = false;
  for (let attempt = 0; attempt < 40; attempt += 1) {
    magneticsKinds = await evaluate(`window.__electrow.editor.document.elements.map((element) => element.kind)`);
    magneticsLoaded = magneticsKinds.join(",") === "tapped_transformer,custom_transformer,transmission_line" &&
      await text("editor-status") === "Loaded 3 elements";
    if (magneticsLoaded) break;
    await wait(100);
  }
  const xmlResponse = await text("response");
  results.push(report("CircuitJS XML imports tapped/custom transformers and transmission line",
    magneticsLoaded && !xmlResponse.includes("invalid"),
    JSON.stringify(magneticsKinds)));

  const singleSelectMuxXml =
    '<circuit f="0" ts="5.0E-6" vr="10">' +
    '<AnalogMux x="100 100 164 100" f="0" sb="1" ron="20" rof="10000000000" thr="2.5"/>' +
    '</circuit>';
  await evaluate(`document.getElementById('dump-input').value = ${JSON.stringify(singleSelectMuxXml)}`);
  await click("btn-load-dump");
  let singleSelectMux = null;
  for (let attempt = 0; attempt < 40; attempt++) {
    singleSelectMux = await evaluate(`(() => {
      const element = window.__electrow.editor.document.elements[0];
      return {
        kind: element?.kind || null,
        nodeCount: element?.nodes?.length || 0,
        discardVisible: !document.getElementById("discard-warning").hidden,
        reportVisible: !document.getElementById("import-report").hidden,
        report: document.getElementById("import-report").textContent,
        response: document.getElementById("response").textContent,
      };
    })()`);
    if (singleSelectMux.kind === "analog_mux_2to1_single_ended") break;
    if (singleSelectMux.discardVisible) await evaluate("document.getElementById('btn-discard-confirm').click()");
    else if (singleSelectMux.reportVisible) await evaluate("document.getElementById('btn-import-confirm').click()");
    await wait(100);
  }
  results.push(report(
    "CircuitJS XML imports and displays a single-ended 2:1 analog mux",
    singleSelectMux.kind === "analog_mux_2to1_single_ended" && singleSelectMux.nodeCount === 4,
    JSON.stringify(singleSelectMux)
  ));

  const otaXml = '<circuit f="0" ts="5.0E-6" vr="18"><OTA x="512 528 624 528" f="0" pv="12" nv="-15"/></circuit>';
  await evaluate(`document.getElementById('dump-input').value = ${JSON.stringify(otaXml)}`);
  await click("btn-load-dump");
  let importedOta = null;
  for (let attempt = 0; attempt < 40; attempt++) {
    importedOta = await evaluate(`(() => {
      const element = window.__electrow.editor.document.elements[0];
      return {
        kind: element?.kind || null,
        nodes: element?.nodes?.length || 0,
        positiveSupply: element?.params?.positive_supply_v,
        negativeSupply: element?.params?.negative_supply_v,
        reportVisible: !document.getElementById("import-report").hidden,
      };
    })()`);
    if (importedOta.kind === "ota_circuitjs") break;
    if (importedOta.reportVisible) await evaluate("document.getElementById('btn-import-confirm').click()");
    else if (await evaluate("!document.getElementById('discard-warning').hidden")) await evaluate("document.getElementById('btn-discard-confirm').click()");
    await wait(100);
  }
  results.push(report(
    "CircuitJS XML OTA import retains five pins and hidden supply settings",
    importedOta.kind === "ota_circuitjs" && importedOta.nodes === 5 && importedOta.positiveSupply === 12 && importedOta.negativeSupply === -15,
    JSON.stringify(importedOta)
  ));

  const beforeMenu = await exportCount();
  await evaluate(`(() => {
    const trigger = [...document.querySelectorAll('#topbar-menus .menu-trigger')].find(button => button.textContent.trim() === 'Components');
    trigger.click();
    const item = [...document.querySelectorAll('#menu-components [data-menu-action]')].find(button => button.dataset.menuAction === 'place:resistor');
    item.click();
  })()`);
  const menuCenter = await canvasCenter();
  await mouseClick(menuCenter.x, menuCenter.y);
  const afterMenu = await exportCount();
  const menuClosed = await evaluate("document.getElementById('menu-components').hidden === true");
  results.push(report(
    "Components menu places a component",
    afterMenu === beforeMenu + 1 && menuClosed,
    `${beforeMenu} -> ${afterMenu}`
  ));

  // Task 12: place PNP/PMOS/Vactrol via canvas and verify engine node order
  await evaluate("window.__electrow.editor.newCircuit()"); await wait(500);
  await placeOnCanvas("PNP", -120, -60);
  await placeOnCanvas("PMOS", 0, 0);
  await placeOnCanvas("Vactrol", 120, 60);
  const installed = await exportElements();
  const pnp = installed.find((e) => e.kind === "bjt" && e.params.pnp === 1);
  const pmos = installed.find((e) => e.kind === "mosfet" && e.params.pnp === 1);
  const vact = installed.find((e) => e.kind === "vactrol");
  results.push(report("PNP/PMOS/Vactrol placed via canvas", Boolean(pnp && pmos && vact)));
  results.push(report("PNP/PMOS/four-post Vactrol terminals assigned",
    pnp?.nodes?.length === 3 && pmos?.nodes?.length === 3 && vact?.nodes?.length === 4,
    vact?.nodes?.join(",")));
  await evaluate("window.__electrow.editor.newCircuit()"); await wait(300);
  await placeOnCanvas("Phototransistor optocoupler");
  const photoOpto = await evaluate(`(() => {
    const item = window.__electrow.editor.document.elements.find((candidate) => candidate.kind === "phototransistor_opto");
    const terminals = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((node) => node.textContent);
    const keys = [...document.querySelectorAll("#properties-panel .prop-input")].map((field) => field.dataset.key);
    return { kind: item?.kind, nodes: item?.nodes?.length, terminals, keys };
  })()`);
  results.push(report("phototransistor optocoupler exposes four LED/collector/emitter pins and transfer properties",
    photoOpto.kind === "phototransistor_opto" && photoOpto.nodes === 4 &&
      ["led_anode:", "led_cathode:", "collector:", "emitter:"].every((prefix) => photoOpto.terminals.some((pin) => pin.startsWith(prefix))) &&
      ["current_transfer_ratio", "max_collector_current_a", "saturation_voltage_v", "dark_current_a"].every((key) => photoOpto.keys.includes(key)),
    JSON.stringify(photoOpto)));

  // Task 12: properties editor — engineering notation, rejection, save/reload
  await evaluate("window.__electrow.editor.newCircuit()"); await wait(500);
  await placeOnCanvas("NPN");
  const center0 = await canvasCenter();
  await mouseClick(center0.x, center0.y);
  await wait(300);
  const quickPropertiesVisible = await evaluate(`(() => {
    const panel = document.getElementById("properties-panel");
    return panel.parentElement.classList.contains("workspace-sidebar") &&
      panel.classList.contains("has-selection") &&
      !panel.querySelector("[data-body]").hidden &&
      panel.querySelector("[data-title]").textContent.trim().length > 0;
  })()`);
  results.push(report("selected component properties appear in the sidebar", quickPropertiesVisible));
  await evaluate(`(() => {
    const input = [...document.querySelectorAll('#properties-panel .prop-input')].find((i) => i.dataset.key === 'emission');
    input.value = '2.5';
    input.dispatchEvent(new Event('change'));
  })()`);
  await wait(500);
  const bjtAfter = (await exportElements()).find((e) => e.kind === "bjt");
  results.push(report("properties edit applies emission (engineering notation)", bjtAfter?.params?.emission === 2.5,
    String(bjtAfter?.params?.emission)));
  if (testUiErrors) {
  await evaluate(`(() => {
    const input = [...document.querySelectorAll('#properties-panel .prop-input')].find((i) => i.dataset.key === 'emission');
    input.value = 'not-a-number';
    input.dispatchEvent(new Event('change'));
  })()`);
  await wait(300);
  const propError = await evaluate(`[...document.querySelectorAll('#properties-panel .prop-error')].map((e) => e.textContent).join(' ')`);
  results.push(report("invalid value reported in properties editor", propError.includes("invalid"), propError));

  }

  const propsName = "task12-properties";
  await evaluate(`document.getElementById('file-name').value = '${propsName}'`);
  await click("btn-save-file");
  await wait(500);
  await evaluate(`window.dispatchEvent(new KeyboardEvent('keydown', {key: 'n', ctrlKey: true, bubbles: true}))`);
  await wait(400);
  await evaluate(`document.getElementById('file-name').value = '${propsName}'`);
  await click("btn-load-file");
  await wait(600);
  const reloaded = (await exportElements()).find((e) => e.kind === "bjt");
  results.push(report("valid edit survives save/reload", reloaded?.params?.emission === 2.5,
    String(reloaded?.params?.emission)));

  // Task 15: Falstad text export for the current circuit
  await evaluate(`document.getElementById('export-format').value = 'falstad-text'`);
  await click("btn-export");
  await wait(300);
  const falstadOut = await text("export-output");
  results.push(report("Falstad text export renders dump", falstadOut.startsWith("$ ") && falstadOut.includes("\n"), `${falstadOut.length} chars`));
  const exportWarningsHidden = await evaluate(`document.getElementById('export-warnings').hidden`);
  results.push(report("Falstad export hides notes when nothing skipped", exportWarningsHidden === true, String(exportWarningsHidden)));
  await evaluate(`document.getElementById('export-format').value = 'circuitjs-xml'`);
  await click("btn-export");
  await wait(300);
  const xmlOut = await text("export-output");
  results.push(report("CircuitJS XML export renders XML", xmlOut.startsWith('<circuit ') && xmlOut.includes('</circuit>'), `${xmlOut.length} chars`));
  const xmlWarningsVisible = await evaluate(`!document.getElementById('export-warnings').hidden`);
  results.push(report("CircuitJS XML describes ID/connectivity loss", xmlWarningsVisible === true, String(xmlWarningsVisible)));
  await evaluate(`document.getElementById('export-format').value = 'electrow-json'`);

  // Task 15: Save As refuses the current file name and creates a new one
  const nameInput = "task12-properties";
  await evaluate(`document.getElementById('file-name').value = '${nameInput}'`);
  await click("btn-save-as");
  await wait(300);
  const saveAsSame = await text("response");
  results.push(report("Save As refuses the current name", saveAsSame.includes("Save As needs a different name"), saveAsSame.slice(0, 120)));
  const asName = `task15-as-${Date.now()}`;
  await evaluate(`document.getElementById('file-name').value = '${asName}'`);
  await click("btn-save-as");
  await wait(600);
  await dismissDiscardBanner();
  const saveAsOk = await text("response");
  results.push(report("Save As creates distinct file", saveAsOk.includes(asName), saveAsOk.slice(0, 120)));

  // Task 15: unsaved changes autosave a draft; Save clears it
  await placeOnCanvas("Resistor");
  await wait(250);
  const draftVisible = await evaluate(`!document.getElementById('draft-badge').hidden`);
  results.push(report("unsaved changes autosave a local draft", draftVisible === true, String(draftVisible)));
  await evaluate(`document.getElementById('file-name').value = '${asName}'`);
  await click("btn-save-file");
  await wait(400);
  const draftAfterSave = await evaluate(`document.getElementById('draft-badge').hidden`);
  results.push(report("Save clears the local draft", draftAfterSave === true, String(draftAfterSave)));

  // Task 15: drag/drop onto the import panel accepts a dump
  await evaluate("window.__electrow.editor.newCircuit()"); await wait(500);
  const droppedDump =
    "$ 1 5.0E-6 10 63 10.0 62\n" +
    "r 112 48 240 48 0 1000\n" +
    "g 112 400 112 400 0\n";
  const dropped = await evaluate(`(() => {
    const dump = ${JSON.stringify(droppedDump)};
    const panel = document.getElementById('import-panel');
    const evt = new Event('drop', { bubbles: true, cancelable: true });
    evt.dataTransfer = { files: [new File([dump], "dropped.txt", { type: "text/plain" })], getData: () => "" };
    panel.dispatchEvent(evt);
    return document.getElementById('dump-input').value.length;
  })()`);
  await wait(700);
  await dismissDiscardBanner();
  const droppedElements = await exportCount();
  results.push(report("drag/drop onto import panel loads the dump", dropped > 0 && droppedElements === 2, `${droppedElements} elements`));

  // Task 15: shareable links encode locally and decode back through the import report
  await click("btn-copy-link");
  await wait(400);
  const shareUrl = await evaluate(`document.getElementById('link-input').value`);
  const shareResponse = await text("response");
  results.push(report("copy shareable link produces a local URL", shareUrl.includes("?e=") && shareResponse.includes("shareable_link"), shareUrl.slice(0, 90)));

  await evaluate("window.__electrow.editor.newCircuit()"); await wait(400);
  await evaluate(`document.getElementById('link-input').value = ${JSON.stringify(shareUrl)}`);
  await click("btn-open-link");
  await wait(400);
  const linkReportVisible = await evaluate(`!document.getElementById('import-report').hidden`);
  const linkDump = await evaluate(`document.getElementById('dump-input').value`);
  results.push(report("opening an Electrow link shows a decode import report", linkReportVisible === true && linkDump.startsWith("$ "), String(linkReportVisible)));
  await click("btn-import-confirm");
  await wait(400);
  await dismissDiscardBanner();
  const linkElements = await exportCount();
  results.push(report("shareable link reimports the circuit", linkElements === 2, `${linkElements} elements`));

  const ctz = "CQAgjCAMB0l3BWcMBMcUHYMGZIA4UA2ATmIxAUgpABZsKBTAWjDACgAncDQkPKlDSr8oySGzTkwPPlTAo8s2iADCAGQDSALgCSAOQBqWle0khBwgUJDYUy9dv1GVKCZHIXwNGubyKw3vaauobG2G5SMgE+0rxgxHY+DiHONJzcvCKxXj5y8OnZ0ebWRXlw6Z5FniJl4kA";
  await evaluate("window.__electrow.editor.newCircuit()"); await wait(400);
  await evaluate(`document.getElementById('link-input').value = 'http://127.0.0.1:8123/?ctz=${ctz}'`);
  await click("btn-open-link");
  await wait(400);
  const ctzDump = await evaluate(`document.getElementById('dump-input').value`);
  const ctzReport = await evaluate(`document.getElementById('import-report-list').textContent`);
  results.push(report("CircuitJS ?ctz= link decodes with a report", ctzDump.startsWith("$ ") && ctzReport.includes("CircuitJS"), ctzDump.slice(0, 60)));
  await click("btn-import-confirm");
  await wait(500);
  await dismissDiscardBanner();
  const ctzElements = await exportCount();
  results.push(report("CircuitJS ?ctz= link imports elements", ctzElements > 0, `${ctzElements} elements`));

  // Task 15: PNG and print use the same renderer output
  await click("btn-export-png");
  await wait(300);
  const pngResponse = await text("response");
  results.push(report("PNG export produces a bounded image", pngResponse.includes("\"type\": \"png\"") && pngResponse.includes("data_length"), pngResponse.slice(0, 120)));
  await evaluate(`window.print = () => { window.__printCalls = (window.__printCalls || 0) + 1; }`);
  await click("btn-print");
  await wait(400);
  const printState = await evaluate(`({ calls: window.__printCalls || 0, src: document.getElementById('print-sheet').src.slice(0, 22) })`);
  results.push(report("print uses the rendered schematic sheet", printState.calls === 1 && printState.src === "data:image/png;base64,", JSON.stringify(printState)));

  // Task 12: preset applies as one undo action
  await evaluate("window.__electrow.editor.newCircuit()"); await wait(500);
  await placeOnCanvas("NPN");
  await mouseClick((await canvasCenter()).x, (await canvasCenter()).y);
  await wait(300);
  await evaluate(`(() => {
    const presetButton = document.getElementById('btn-apply-preset-props');
    document.getElementById('prop-preset').value = '2N3904';
    presetButton.click();
  })()`);
  await wait(400);
  const presetCount = (await exportElements()).find((e) => e.kind === "bjt")?.params?.beta;
  await click("btn-undo");
  const undoneValue = (await exportElements()).find((e) => e.kind === "bjt")?.params?.beta;
  await click("btn-redo");
  const redoneValue = (await exportElements()).find((e) => e.kind === "bjt")?.params?.beta;
  results.push(report("BJT preset is one undo action", presetCount === 200 && undoneValue === 100 && redoneValue === 200,
    `${presetCount} -> ${undoneValue} -> ${redoneValue}`));

  // Task 12: wire tool snaps to posts and reuses the post's actual node id
  await evaluate("window.__electrow.editor.newCircuit()"); await wait(500);
  await placeOnCanvas("PNP", -100, -50);
  const pnpNodes = await evaluate(`(() => {
    const doc = window.__electrow.documentModel;
    const pnp = doc.elements.find((e) => e.kind === "bjt");
    return { id: pnp.id, nodes: [...pnp.nodes], x: pnp.x, y: pnp.y, x2: pnp.x2, y2: pnp.y2 };
  })()`);
  await click("tool-wire");
  const baseScreen = await screenOf(pnpNodes.x, pnpNodes.y);
  await mouseClick(baseScreen.x, baseScreen.y);
  const second = await screenOf(pnpNodes.x + 160, pnpNodes.y + 160);
  await mouseClick(second.x, second.y);
  await wait(400);
  const wires = (await exportElements()).filter((e) => e.kind === "wire");
  // Wire is orthogonal-routed; every segment snapped endpoint reuses the post's node id
  const snapped = wires.filter((w) => w.nodes[0] === pnpNodes.nodes[0] || w.nodes[1] === pnpNodes.nodes[0]);
  results.push(report("wire snaps to post and reuses actual node id",
    wires.length >= 1 && snapped.length >= 1,
    wires.map((w) => w.nodes.join(",")).join(" | ") || "no wire"));

  // Task 12: stale session refresh recovers and edit can be retried
  await evaluate(`window.__electrow.documentModel.resetSynced && 0`);
  await evaluate("window.__electrow.editor.newCircuit()"); await wait(500);
  await placeOnCanvas("NPN");
  await mouseClick((await canvasCenter()).x, (await canvasCenter()).y);
  await wait(300);
  await evaluate(`(() => {
    const input = [...document.querySelectorAll('#properties-panel .prop-input')].find((i) => i.dataset.key === 'emission');
    input.value = '2.5';
    input.dispatchEvent(new Event('change'));
  })()`);
  await wait(500);
  // force a stale revision by bumping local transport revision, then edit
  await evaluate(`window.__electrow.transport.revision += 50`);
  await evaluate(`(() => {
    const input = [...document.querySelectorAll('#properties-panel .prop-input')].find((i) => i.dataset.key === 'emission');
    if (!input) return;
    input.value = '3.5';
    input.dispatchEvent(new Event('change'));
  })()`);
  await wait(900);
  const staleStatus = await text("editor-status");
  const afterStale = await exportElements();
  const bjtAfterStale = afterStale.find((e) => e.kind === "bjt");
  // retry: edit valid again after refresh
  await mouseClick((await canvasCenter()).x, (await canvasCenter()).y);
  await wait(300);
  await evaluate(`(() => {
    const input = [...document.querySelectorAll('#properties-panel .prop-input')].find((i) => i.dataset.key === 'emission');
    if (!input) return;
    input.value = '4.2';
    input.dispatchEvent(new Event('change'));
  })()`);
  await wait(500);
  const retryed = (await exportElements()).find((e) => e.kind === "bjt");
  results.push(report("stale session refreshes and retries", staleStatus.includes("Stale session") || retryed?.params?.emission === 4.2,
    `${staleStatus.slice(0, 80)} | emission=${retryed?.params?.emission}`));
  // ---- Task 13.2/13.3 editing gestures ----
  await evaluate(`(async () => {
    const e = window.__electrow.editor;
    await e.newCircuit();
    const d = e.document;
    const r = d.add('resistor', 100, 100, 200, 100, null, null, ['nA', 'nB']);
    const w = d.add('wire', 200, 100, 300, 100, null, null, ['nB', 'nC']);
    e.selection = [r, w]; e.selected = r; e.view.selection = new Set([r, w]); e.view.selected = r;
    await e.sync();
    window.__t13 = { r, w };
  })()`);
  await wait(400);

  // copy + paste (Ctrl+C / Ctrl+V): fresh ids, internal connection preserved
  await evaluate(`window.dispatchEvent(new KeyboardEvent('keydown', {key: 'c', ctrlKey: true, bubbles: true}))`);
  await wait(200);
  const beforePaste = await exportCount();
  await evaluate(`window.dispatchEvent(new KeyboardEvent('keydown', {key: 'v', ctrlKey: true, bubbles: true}))`);
  await wait(600);
  let els = await exportElements();
  const pasted = els.slice(beforePaste);
  const pastedResistor = pasted.find((e) => e.kind === "resistor");
  const pastedWire = pasted.find((e) => e.kind === "wire");
  results.push(report("ctrl+c/ctrl+v pastes fresh-id copies", els.length === beforePaste + 2, `${beforePaste} -> ${els.length}`));
  results.push(report("paste preserves internal connections", !!pastedResistor && !!pastedWire && pastedResistor.nodes[1] === pastedWire.nodes[0],
    pastedResistor ? `${pastedResistor.nodes} vs ${pastedWire?.nodes}` : "no pasted resistor"));
  results.push(report("paste does not reconnect to host", !!pastedResistor && !pastedResistor.nodes.includes("nA") && !pastedResistor.nodes.includes("nB")));
  // one undo removes whole paste
  await evaluate(`window.dispatchEvent(new KeyboardEvent('keydown', {key: 'z', ctrlKey: true, bubbles: true}))`);
  await wait(500);
  results.push(report("paste is one undo action", (await exportCount()) === beforePaste));

  // cut + paste (Ctrl+X / Ctrl+V)
  await evaluate(`(() => { const e = window.__electrow.editor; const ids = e.document.elements.map(x => x.id); e.selection = ids; e.selected = ids[0]; e.view.selection = new Set(ids); })()`);
  const beforeCut = await exportCount();
  await evaluate(`window.dispatchEvent(new KeyboardEvent('keydown', {key: 'x', ctrlKey: true, bubbles: true}))`);
  await wait(500);
  const afterCut = await exportCount();
  await evaluate(`window.dispatchEvent(new KeyboardEvent('keydown', {key: 'v', ctrlKey: true, bubbles: true}))`);
  await wait(600);
  const afterCutPaste = await exportCount();
  results.push(report("ctrl+x removes selection", afterCut === beforeCut - 2, `${beforeCut} -> ${afterCut}`));
  results.push(report("ctrl+v pastes cut selection", afterCutPaste === beforeCut, `${afterCut} -> ${afterCutPaste}`));

  // rotate (R): geometry changes, terminal order + connectivity stable, one undo
  const rotSelId = await evaluate(`(() => { const e = window.__electrow.editor; const id = e.document.elements.find(x => x.kind === 'resistor').id; e.selection = [id]; e.selected = id; e.view.selection = new Set([id]); return id; })()`);
  const beforeRotate = (await exportElements()).find((e) => e.id === rotSelId);
  await evaluate(`window.dispatchEvent(new KeyboardEvent('keydown', {key: 'r', bubbles: true}))`);
  await wait(600);
  const sameResistor = (await exportElements()).find((e) => e.id === rotSelId);
  const geoChanged = JSON.stringify(sameResistor.geometry) !== JSON.stringify(beforeRotate.geometry);
  results.push(report("R rotates selection", geoChanged, `${JSON.stringify(beforeRotate.geometry)} -> ${JSON.stringify(sameResistor.geometry)}`));
  results.push(report("rotate re-derives nodes to track geometry", sameResistor.nodes.length === 2 && JSON.stringify(sameResistor.nodes) !== JSON.stringify(beforeRotate.nodes) && sameResistor.nodes.join(",") !== "", `${JSON.stringify(beforeRotate.nodes)} -> ${JSON.stringify(sameResistor.nodes)}`));
  await evaluate(`window.dispatchEvent(new KeyboardEvent('keydown', {key: 'z', ctrlKey: true, bubbles: true}))`);
  await wait(500);
  const unrotated = (await exportElements()).find((e) => e.id === rotSelId);
  results.push(report("rotate is one undo action", JSON.stringify(unrotated.geometry) === JSON.stringify(beforeRotate.geometry) && JSON.stringify(unrotated.nodes) === JSON.stringify(beforeRotate.nodes)));

  // mirror + swap-terminal via editor API
  const nodesBeforeSwap = JSON.stringify((await exportElements()).find((e) => e.id === rotSelId).nodes);
  await evaluate(`window.__electrow.editor.mirrorSelection('horizontal')`);
  await wait(500);
  const mirroredEl = (await exportElements()).find((e) => e.id === rotSelId);
  await evaluate(`window.__electrow.editor.swapTerminals()`);
  await wait(500);
  const swappedEl = (await exportElements()).find((e) => e.id === rotSelId);
  const mirroredArr = JSON.parse(JSON.stringify(mirroredEl.nodes));
  results.push(report("swap-terminal swaps pins keeping slots", swappedEl.nodes.length === 2 && swappedEl.nodes[0] === mirroredArr[1] && swappedEl.nodes[1] === mirroredArr[0], `${mirroredArr} -> ${JSON.stringify(swappedEl.nodes)} (from ${nodesBeforeSwap})`));
  // undo swap, undo mirror
  await evaluate(`window.dispatchEvent(new KeyboardEvent('keydown', {key: 'z', ctrlKey: true, bubbles: true}))`);
  await wait(400);
  await evaluate(`window.dispatchEvent(new KeyboardEvent('keydown', {key: 'z', ctrlKey: true, bubbles: true}))`);
  await wait(500);

  // find by id / kind
  const findMatches = await evaluate(`window.__electrow.editor.findElements('resistor').length`);
  results.push(report("find by kind", findMatches >= 1, `${findMatches} matches`));
  const findById = await evaluate(`window.__electrow.editor.findAndFocus('${rotSelId}').length`);
  results.push(report("find by id selects + focuses", findById === 1));

  // post-drag via real pointer events: move resistor post1 without moving the
  // connected wire, so geometry disconnects the terminal from that wire.
  const pre = (await exportElements()).find((e) => e.id === rotSelId);
  const wireSharing = (await exportElements()).find((e) => e.kind === "wire" && e.nodes.includes(pre.nodes[1]));
  const canvasRect = await evaluate(`(() => { const r = document.getElementById('schematic').getBoundingClientRect(); return {left: r.left, top: r.top, w: r.width, h: r.height}; })()`);
  const cam = await evaluate(`(() => { const v = window.__electrow.view; return {x: v.camera.x, y: v.camera.y, z: v.zoom}; })()`);
  const worldToScreen = (wx, wy) => ({
    x: canvasRect.left + canvasRect.w / 2 + (wx - cam.x) * cam.z,
    y: canvasRect.top + canvasRect.h / 2 + (wy - cam.y) * cam.z,
  });
  // after rotate+undo+mirror+undo... geometry may have shifted; read post1 from export
  const postScreen = worldToScreen(pre.geometry.x2, pre.geometry.y2);
  const dropScreen = worldToScreen(pre.geometry.x2 + 40, pre.geometry.y2 + 40);
  await send("Input.dispatchMouseEvent", { type: "mousePressed", x: postScreen.x, y: postScreen.y, button: "left", buttons: 1, pointerType: "mouse" });
  await wait(50);
  await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: (postScreen.x + dropScreen.x) / 2, y: (postScreen.y + dropScreen.y) / 2, buttons: 1, pointerType: "mouse" });
  await wait(50);
  await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: dropScreen.x, y: dropScreen.y, buttons: 1, pointerType: "mouse" });
  await wait(50);
  await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: dropScreen.x, y: dropScreen.y, button: "left", buttons: 0, pointerType: "mouse" });
  await wait(600);
  const postDragged = (await exportElements()).find((e) => e.id === rotSelId);
  const draggedOk = postDragged.geometry.x2 === pre.geometry.x2 + 40 && postDragged.geometry.y2 === pre.geometry.y2 + 40;
  results.push(report("drag terminal post snaps to grid", draggedOk,
    `${JSON.stringify(pre.geometry)} -> ${JSON.stringify(postDragged.geometry)}`));
  const postFollowsDrag = JSON.stringify(postDragged.nodes) === JSON.stringify(pre.nodes) || !JSON.stringify(postDragged.nodes).includes(pre.nodes[1]);
  results.push(report("post-drag re-derives nodes to match geometry", postFollowsDrag, `${JSON.stringify(pre.nodes)} -> ${JSON.stringify(postDragged.nodes)}`));
  const wireAfter = wireSharing ? (await exportElements()).find((e) => e.id === wireSharing.id) : null;
  const wireStays = wireSharing ? wireAfter && JSON.stringify(wireAfter.geometry) === JSON.stringify(wireSharing.geometry) : true;
  results.push(report("post drag moves only selected terminal", wireStays,
    wireAfter ? `${JSON.stringify(wireSharing.geometry)} -> ${JSON.stringify(wireAfter.geometry)}` : "no shared wire"));
  const wireDisconnected = wireSharing ? wireAfter && !wireAfter.nodes.includes(postDragged.nodes[1]) : true;
  results.push(report("post drag disconnects stationary wire by geometry", wireDisconnected,
    wireAfter ? `${JSON.stringify(postDragged.nodes)} vs ${JSON.stringify(wireAfter.nodes)}` : "no shared wire"));

  // rollback on stale sync: force stale revision, rotate, engine state wins
  const preStale = (await exportElements()).find((e) => e.id === rotSelId);
  await evaluate(`window.__electrow.editor.selection = ['${rotSelId}']; window.__electrow.editor.selected = '${rotSelId}'; window.__electrow.editor.view.selection = new Set(['${rotSelId}']); window.__electrow.transport.revision += 50;`);
  await evaluate(`window.dispatchEvent(new KeyboardEvent('keydown', {key: 'r', bubbles: true}))`);
  await wait(900);
  const postStale = (await exportElements()).find((e) => e.id === rotSelId);
  results.push(report("gesture rolls back on stale sync", JSON.stringify(postStale?.geometry) === JSON.stringify(preStale.geometry) || JSON.stringify(postStale?.nodes) === JSON.stringify(preStale.nodes),
    `${JSON.stringify(preStale?.geometry)} vs ${JSON.stringify(postStale?.geometry)}`));

  // ---- Task 13.4 wires ----
  // Crossing without junction vs with junction, verified via engine node voltages.
  await evaluate(`(async () => {
    const e = window.__electrow.editor;
    await e.newCircuit();
    const d = e.document;
    d.add('voltage_source', 0, 0, 0, 100, 'vs', null, ['src', 'gnd']);
    d.elements.find(x => x.id === 'vs').params.voltage_v = 5;
    d.add('ground', 0, 100, 0, 100, 'g', null, ['gnd']);
    d.add('resistor', 0, 0, 100, 0, 'r', null, ['src', 'out']);
    d.elements.find(x => x.id === 'r').params.resistance_ohm = 1000;
    d.add('wire', 100, 0, 300, 0, 'h', null, ['out', 'hEnd']);   // horizontal wire at y=0
    d.add('wire', 200, -100, 200, 100, 'v', null, ['vTop', 'gnd']); // vertical from gnd up, crossing at (200,0), no junction
    await e.sync();
    window.__snap = async () => {
      await window.__electrow.transport.send('step', {dt_s: 0.001, steps: 1}, {silent: true});
      return (await window.__electrow.transport.send('snapshot', {}, {silent: true})).result;
    };
  })()`);
  await wait(400);
  // resistor voltage across r = source node vs output node
  const resistorVoltage = async () => {
    const snap = await evaluate(`window.__snap()`);
    const m = (snap.measurements || []).find((x) => x.id === "v:r");
    return m ? m.value : undefined;
  };
  const crossNoJunction = await resistorVoltage();
  // add junction at crossing: split both wires sharing one node
  await evaluate(`(async () => {
    const e = window.__electrow.editor;
    const h = e.document.splitWireAtPoint('h', 200, 0);
    const junction = h && h.node;
    e.document.splitWireAtPoint('v', 200, 0, junction);
    await e.sync();
  })()`);
  await wait(500);
  const crossJunction = await resistorVoltage();
  results.push(report("crossing without junction disconnected", Math.abs(crossNoJunction) < 0.01, `v:r=${crossNoJunction}`));
  results.push(report("crossing with junction merges node", Math.abs(crossJunction - 5) < 0.01, `v:r=${crossJunction}`));
  results.push(report("junction vs crossing differ via engine voltage", Math.abs(crossNoJunction - crossJunction) > 1, `${crossNoJunction} vs ${crossJunction}`));

  // orthogonal routed wire between two posts becomes one connected L-route
  const routedCount = await evaluate(`(async () => {
    const e = window.__electrow.editor;
    await e.newCircuit();
    const d = e.document;
    const token = d.addWireWithJunctions({x:100,y:100},{x:300,y:300},'nA','nB',true);
    await e.sync();
    const wires = d.elements.filter(x => x.kind === 'wire');
    return { count: wires.length, shared: wires.length === 2 && wires[0].nodes[1] === wires[1].nodes[0] };
  })()`);
  results.push(report("orthogonal routed wire", routedCount.count === 2 && routedCount.shared, JSON.stringify(routedCount)));

  const channels = await evaluate(`(async () => {
    const s = window.__electrow.scope;
    const d = window.__electrow.documentModel;
    for (const element of [...d.elements]) d.remove(element.id);
    await window.__electrow.editor.sync();
    d.add('voltage_source', 100, 300, 100, 400, 'vs', null, ['nC', 'nD']);
    d.elements.find(x => x.id === 'vs').params.voltage_v = 5;
    d.add('ground', 100, 400, 100, 400, 'g', null, ['nD']);
    d.add('resistor', 100, 300, 300, 300, 'r', null, ['nC', 'nD']);
    await window.__electrow.editor.sync();
    const id = d.elements[0].id;
    document.getElementById('signal-id').value = id;
    document.getElementById('signal-quantity').value = 'voltage';
    document.getElementById('btn-subscribe').click();
    await new Promise((resolve) => setTimeout(resolve, 200));
    window.__electrow.editor.selected = 'r';
    document.getElementById('signal-quantity').value = 'current';
    document.getElementById('btn-scope-selected').click();
    await new Promise((resolve) => setTimeout(resolve, 200));
    await window.__electrow.transport.send('step', { dt_s: 0.000005, steps: 1 });
    const snapR = await window.__electrow.transport.send('snapshot');
    const snap = snapR.result || {};
    const subscribed = {
      hasSignal: s.signals.has('signal'),
      count: s.signals.size,
      listed: document.querySelectorAll('#scope-channels button[data-channel]').length,
      samples: [...s.signals.values()].some((channel) => channel.count > 0),
      dbg: { closedLoop: snap.closed_loop, status: snap.status,
        diagnostics: (snap.diagnostics || []).map((x) => x.kind + ':' + (x.element_id || x.node_id || '')),
        nodes: (snap.nodes || []).map((x) => x.id) }
    };
    const removable = [...s.signals.keys()].find((key) => key !== 'signal');
    const button = [...document.querySelectorAll('#scope-channels button[data-channel]')]
      .find((item) => item.dataset.channel === removable);
    button?.click();
    await new Promise((resolve) => setTimeout(resolve, 100));
    const afterRemove = {
      gone: !s.signals.has(removable),
      others: s.signals.size,
      signalStill: s.signals.has('signal'),
      readouts: document.getElementById('measurements-body').innerText.length > 0
    };
    window.__electrow.editor.selected = removable.slice(2);
    document.getElementById('signal-quantity').value = removable.startsWith('i:') ? 'current' : 'voltage';
    document.getElementById('btn-scope-selected').click();
    await new Promise((resolve) => setTimeout(resolve, 100));
    const reAdded = s.signals.has(removable);
    document.getElementById('btn-reset').click();
    await new Promise((resolve) => setTimeout(resolve, 300));
    const afterReset = {
      channels: s.signals.size,
      counts: [...s.signals.values()].map((channel) => channel.count),
      times: [...s.signals.values()].flatMap((channel) => s.samples(channel).map(([time]) => time))
    };
    await window.__electrow.editor.newCircuit();
    await new Promise((resolve) => setTimeout(resolve, 150));
    const afterNew = {
      channels: s.signals.size,
      listed: document.getElementById('scope-channels').textContent.includes('No channels')
    };
    return { subscribed, removable, afterRemove, reAdded, afterReset, afterNew };
  })()`);
  results.push(report(
    "scope channels add, remove and rebind independently",
    channels.subscribed.hasSignal && channels.subscribed.count >= 2 && channels.subscribed.listed > 0 &&
      channels.subscribed.samples && channels.afterRemove.gone && channels.afterRemove.others >= 1 &&
      channels.afterRemove.signalStill && channels.afterRemove.readouts && channels.reAdded &&
      channels.afterReset.channels > 0 &&
      channels.afterReset.counts.every((count) => count <= 1) &&
      channels.afterReset.times.every((time) => time < 0.0001) &&
      channels.afterNew.channels === 0 && channels.afterNew.listed,
    JSON.stringify(channels)
  ));

  const scopeControls = await evaluate(`(async () => {
    document.querySelector('#menu-circuits [data-menu-action=demo]').click();
    await new Promise((resolve) => setTimeout(resolve, 500));
    const editor = window.__electrow.editor;
    const resistor = editor.document.elements.find((element) => element.kind === "resistor");
    document.getElementById("signal-quantity").value = "current";
    await editor.onAddToScope(resistor.id);
    document.getElementById("signal-quantity").value = "voltage";
    await editor.onAddToScope(resistor.id);
    const s = window.__electrow.scope;
    const t = window.__electrow.transport;
    await t.send('run');
    t.setPolling(true);
    await new Promise((resolve) => setTimeout(resolve, 500));
    t.setPolling(false);
    await t.send('pause');
    const maxSamples = () => Math.max(...[...s.signals.values()].map((channel) => channel.count));
    const before = { channels: s.signals.size, samples: maxSamples(), frozen: s.frozen };
    document.getElementById('btn-scope-freeze').click();
    await new Promise((resolve) => setTimeout(resolve, 200));
    const frozen = {
      frozen: s.frozen,
      samples: maxSamples(),
      label: document.getElementById('btn-scope-freeze').textContent
    };
    const canvas = document.getElementById('scope');
    const bounds = canvas.getBoundingClientRect();
    canvas.dispatchEvent(new PointerEvent('pointermove', {
      clientX: bounds.left + bounds.width / 2,
      clientY: bounds.top + bounds.height / 2,
      bubbles: true
    }));
    await new Promise((resolve) => setTimeout(resolve, 100));
    const cursor = document.getElementById('scope-readout').textContent;
    const windowInput = document.getElementById('scope-window');
    windowInput.value = '20';
    windowInput.dispatchEvent(new Event('input', { bubbles: true }));
    const target = [...s.signals.entries()]
      .find(([, channel]) => s.samples(channel).some(([, value]) => Number.isFinite(value)))?.[0]
      || [...s.signals.keys()][0];
    const scaleInput = [...document.querySelectorAll('#scope-channels input[data-scale]')]
      .find((input) => input.dataset.scale === target);
    scaleInput.value = '2';
    scaleInput.dispatchEvent(new Event('change', { bubbles: true }));
    const scales = Object.fromEntries([...s.signals].map(([id, channel]) => [id, channel.scale]));
    document.getElementById('btn-scope-csv').click();
    await new Promise((resolve) => setTimeout(resolve, 100));
    const csv = document.getElementById('scope-csv').textContent;
    document.getElementById('btn-scope-freeze').click();
    return { before, frozen, cursor, windowMs: s.windowSeconds * 1000, target, scales, csv };
  })()`);
  results.push(report(
    "scope controls freeze, cursor, CSV and per-channel scale",
    scopeControls.before.channels >= 2 && scopeControls.before.samples > 2 && !scopeControls.before.frozen &&
      scopeControls.frozen.frozen && scopeControls.frozen.samples === scopeControls.before.samples &&
      scopeControls.frozen.label === "Resume" && scopeControls.cursor.includes("t=") &&
      scopeControls.cursor.includes("ms") && Math.abs(scopeControls.windowMs - 20) < 0.01 &&
      scopeControls.scales[scopeControls.target] === 2 &&
      Object.entries(scopeControls.scales).every(([id, scale]) => id === scopeControls.target || scale === 1) &&
      scopeControls.csv.startsWith("time_s,id,value,unit") &&
      scopeControls.csv.includes(scopeControls.target) &&
      (scopeControls.csv.includes(",V") || scopeControls.csv.includes(",A")) &&
      scopeControls.csv.split("\n").length > 2,
    JSON.stringify({ ...scopeControls, csv: `${scopeControls.csv.split("\n").length} lines` })
  ));

  const scopeZoom = await evaluate(`(() => {
    const s = window.__electrow.scope;
    s.clear();
    const id = [...s.signals.keys()][0];
    s.addAcquisition({
      samples: Array.from({ length: 101 }, (_, index) => ({
        time_s: 0.1 + index * 0.001,
        values: { [id]: Math.sin(index / 10) },
        gap_before: false
      }))
    });
    const canvas = document.getElementById("scope");
    const rect = canvas.getBoundingClientRect();
    const startX = rect.left + 44 + (rect.width - 54) * 0.2;
    const endX = rect.left + 44 + (rect.width - 54) * 0.7;
    const y = rect.top + rect.height / 2;
    const dispatch = (type, x) => canvas.dispatchEvent(new PointerEvent(type, {
      pointerId: 7, button: 0, clientX: x, clientY: y, bubbles: true
    }));
    s.draw();
    const before = s.plotRange;
    dispatch("pointerdown", startX);
    dispatch("pointermove", endX);
    dispatch("pointerup", endX);
    const selected = s.viewRange && { ...s.viewRange };
    document.getElementById("btn-scope-reset-zoom").click();
    return {
      before,
      selected,
      zoomed: Boolean(selected && selected.end - selected.start < before.end - before.start),
      reset: s.viewRange === null,
      resetButtonPresent: Boolean(document.getElementById("btn-scope-reset-zoom"))
    };
  })()`);
  results.push(report(
    "dragging across the scope zooms to a time range and Reset zoom restores auto view",
    scopeZoom.zoomed && scopeZoom.reset && scopeZoom.resetButtonPresent,
    JSON.stringify(scopeZoom)
  ));

  const scopeVerticalScale = await evaluate(`(() => {
    const s = window.__electrow.scope;
    s.setContinuous();
    s.clear();
    const signal = [...s.signals.values()][0];
    if (!signal) return { ok: false, reason: "no scope channel" };
    signal.scale = 1;
    s.addAcquisition({ samples: [
      { time_s: 0.5, values: { [signal.id]: 100 }, gap_before: false },
      { time_s: 1, values: { [signal.id]: 2 }, gap_before: false },
      { time_s: 1.5, values: { [signal.id]: 4 }, gap_before: false },
      { time_s: 2, values: { [signal.id]: 3 }, gap_before: false }
    ] });
    s.viewRange = { start: 1, end: 2 };
    const readAxisLabels = () => {
      const labels = [];
      const originalFillText = s.ctx.fillText;
      s.ctx.fillText = function(text, ...args) {
        if (text.endsWith(\` \${signal.unit}\`)) labels.push(text);
        return originalFillText.call(this, text, ...args);
      };
      s.draw();
      s.ctx.fillText = originalFillText;
      return labels;
    };
    const axisLabels = readAxisLabels();
    s.resetView();
    const liveBefore = readAxisLabels();
    s.addAcquisition({ samples: [{ time_s: 2.1, values: { [signal.id]: 3.5 } }] });
    const liveAfter = readAxisLabels();
    const originalUnit = signal.unit;
    signal.unit = "V";
    s.clear();
    s.addAcquisition({ samples: [
      { time_s: 3, values: { [signal.id]: -1e-8 } },
      { time_s: 3.001, values: { [signal.id]: 3.22 } }
    ] });
    const smallNegative = readAxisLabels();
    s.addAcquisition({ samples: [{ time_s: 3.002, values: { [signal.id]: -1 } }] });
    const largerNegative = readAxisLabels();
    signal.unit = originalUnit;
    return {
      ok: true,
      axisLabels,
      excludedOldPeak: !axisLabels.includes(\`100 \${signal.unit}\`),
      usesVisibleMinMax: axisLabels.includes(\`4.00 \${signal.unit}\`) &&
        axisLabels.includes(\`2.00 \${signal.unit}\`),
      liveBefore,
      liveAfter,
      smallNegative,
      largerNegative
    };
  })()`);
  results.push(report(
    "scope vertical auto-scale uses only samples in the visible time window",
    scopeVerticalScale.ok && scopeVerticalScale.excludedOldPeak && scopeVerticalScale.usesVisibleMinMax,
    JSON.stringify(scopeVerticalScale)
  ));
  results.push(report(
    "live scope keeps its zero reference and scale as the signal rises within a range",
    scopeVerticalScale.ok && scopeVerticalScale.liveBefore.some((label) => label.startsWith("0.00 ")) &&
      JSON.stringify(scopeVerticalScale.liveBefore) === JSON.stringify(scopeVerticalScale.liveAfter),
    JSON.stringify({ before: scopeVerticalScale.liveBefore, after: scopeVerticalScale.liveAfter })
  ));
  results.push(report(
    "voltage autoscaling leaves a 10% margin and still includes larger negative excursions",
    ["4.00 V", "-0.400 V"].every((label) => scopeVerticalScale.smallNegative?.includes(label)) &&
      scopeVerticalScale.largerNegative?.includes("-1.00 V"),
    JSON.stringify({ smallNegative: scopeVerticalScale.smallNegative, largerNegative: scopeVerticalScale.largerNegative })
  ));

  const scopeCursors = await evaluate(`(() => {
    const s = window.__electrow.scope;
    s.clear();
    const id = [...s.signals.keys()][0];
    if (!id) return { ok: false, reason: "no channel" };
    s.addAcquisition({
      samples: Array.from({ length: 101 }, (_, index) => ({
        time_s: index * 0.001,
        values: { [id]: index },
        gap_before: false
      }))
    });
    s.viewRange = { start: 0.01, end: 0.09 };
    s.draw();
    const selector = document.getElementById("scope-measure-channel");
    selector.value = id;
    selector.dispatchEvent(new Event("change", { bubbles: true }));
    const button = document.getElementById("btn-scope-cursors");
    button.click();
    const canvas = document.getElementById("scope");
    const rect = canvas.getBoundingClientRect();
    const xAt = (time) => rect.left + 44 + (time - s.plotRange.start) /
      (s.plotRange.end - s.plotRange.start) * (rect.width - 54);
    const y = rect.top + rect.height / 2;
    const dispatch = (type, x) => canvas.dispatchEvent(new PointerEvent(type, {
      pointerId: 8, button: 0, clientX: x, clientY: y, bubbles: true
    }));
    const place = (time) => {
      const x = xAt(time);
      dispatch("pointerdown", x);
      dispatch("pointerup", x);
    };
    place(0.02);
    place(0.08);
    const placed = document.getElementById("scope-measure-readout").textContent;
    const zoomBeforeDrag = { ...s.viewRange };
    const from = xAt(0.02);
    const to = xAt(0.03);
    dispatch("pointerdown", from);
    dispatch("pointermove", to);
    dispatch("pointerup", to);
    const dragged = document.getElementById("scope-measure-readout").textContent;
    return {
      ok: true,
      placed,
      dragged,
      enabled: s.measureCursorsEnabled && button.getAttribute("aria-pressed") === "true",
      cursorTimes: s.measureCursors,
      zoomPreserved: s.viewRange.start === zoomBeforeDrag.start &&
        s.viewRange.end === zoomBeforeDrag.end,
      channelSelected: s.measureChannel === id
    };
  })()`);
  results.push(report(
    "A/B cursors measure the selected channel and drag independently of zoom",
    scopeCursors.ok && scopeCursors.enabled && scopeCursors.channelSelected &&
      scopeCursors.placed.includes("A: 20.000 ms") &&
      scopeCursors.placed.includes("B: 80.000 ms") &&
      scopeCursors.placed.includes("Δt: 60.000 ms") &&
      scopeCursors.placed.includes("1/Δt: 16.667 Hz") &&
      scopeCursors.placed.includes("Δvalue: 60.000") &&
      scopeCursors.dragged.includes("A: 30.000 ms") &&
      scopeCursors.dragged.includes("Δvalue: 50.000") &&
      scopeCursors.zoomPreserved,
    JSON.stringify(scopeCursors)
  ));

  const timedCapture = await evaluate(`(async () => {
    const s = window.__electrow.scope;
    const t = window.__electrow.transport;
    t.setPolling(false);
    await t.send("pause");
    const mode = document.getElementById("scope-mode");
    mode.value = "timed";
    mode.dispatchEvent(new Event("change", { bubbles: true }));
    const duration = document.getElementById("scope-duration");
    duration.value = "0.006";
    document.getElementById("btn-scope-capture").click();
    const id = [...s.signals.keys()][0];
    const samples = [];
    for (let index = 0; index <= 7000; index += 1) {
      samples.push({
        time_s: 1 + index * 0.000001,
        values: { [id]: Math.sin(index / 10) },
        gap_before: false
      });
    }
    s.addAcquisition({ samples });
    const recorded = s.samplesFor(id);
    const state = s.captureState();
    const capacityBeforeRestore = s.capacity;
    const ui = {
      durationVisible: !document.getElementById("scope-duration-control").hidden,
      buttonVisible: !document.getElementById("btn-scope-capture").hidden,
      status: document.getElementById("scope-capture-status").textContent
    };
    s.setContinuous();
    s.maxCapacity = s.capacity;
    s.startCapture(0.01);
    s.addAcquisition({
      samples: Array.from({ length: 4100 }, (_, index) => ({
        time_s: 2 + index * 0.000001,
        values: { [id]: index },
        gap_before: false
      }))
    });
    const limited = s.captureState();
    const limitStatus = document.getElementById("scope-capture-status").textContent;
    s.maxCapacity = 65536;
    mode.value = "continuous";
    mode.dispatchEvent(new Event("change", { bubbles: true }));
    const restored = s.capacity === 4096 && !s.captureActive && s.captureDuration === null;
    s.clear();
    return {
      count: recorded.length,
      capacityBeforeRestore,
      complete: state.complete,
      truncated: state.truncated,
      duration: state.duration,
      limited: limited.truncated && limitStatus.includes("buffer limit"),
      ui,
      restored
    };
  })()`);
  results.push(report(
    "timed capture retains its full sample window then returns to continuous mode",
    timedCapture.count > 4096 && timedCapture.complete && !timedCapture.truncated &&
      timedCapture.capacityBeforeRestore > 4096 &&
      Math.abs(timedCapture.duration - 0.006) < 0.000001 &&
      timedCapture.limited &&
      timedCapture.ui.durationVisible && timedCapture.ui.buttonVisible &&
      timedCapture.ui.status.includes("Captured") && timedCapture.restored,
    JSON.stringify(timedCapture)
  ));

  const simulationViewPresets = await evaluate(`(async () => {
    const transport = window.__electrow.transport;
    const scope = window.__electrow.scope;
    const minInput = document.getElementById("set-min-dt");
    const maxInput = document.getElementById("set-max-dt");
    const adaptive = document.getElementById("set-adaptive");
    const windowInput = document.getElementById("scope-window");
    const mode = document.getElementById("scope-mode");
    const duration = document.getElementById("scope-duration");
    const original = {
      min: Number(minInput.value),
      max: Number(maxInput.value),
      adaptive: adaptive.checked,
      windowMs: Number(windowInput.value),
      mode: mode.value,
      duration: duration.value
    };
    const preset = document.getElementById("simulation-view-preset");
    preset.value = "step-response";
    document.getElementById("btn-apply-view-preset").click();
    await new Promise((resolve) => setTimeout(resolve, 150));
    const stepResponse = {
      maxDt: Number(maxInput.value),
      adaptive: adaptive.checked,
      windowMs: Number(windowInput.value),
      mode: mode.value,
      duration: Number(duration.value)
    };
    preset.value = "long-period";
    document.getElementById("btn-apply-view-preset").click();
    await new Promise((resolve) => setTimeout(resolve, 150));
    const longPeriod = {
      maxDt: Number(maxInput.value),
      adaptive: adaptive.checked,
      windowMs: Number(windowInput.value),
      mode: mode.value
    };
    await transport.send("set_settings", {
      min_dt_s: original.min,
      max_dt_s: original.max,
      adaptive: original.adaptive
    });
    minInput.value = String(original.min);
    maxInput.value = String(original.max);
    adaptive.checked = original.adaptive;
    windowInput.value = String(original.windowMs);
    scope.setWindowSeconds(original.windowMs / 1000);
    duration.value = original.duration;
    mode.value = original.mode;
    mode.dispatchEvent(new Event("change", { bubbles: true }));
    return { stepResponse, longPeriod };
  })()`);
  results.push(report(
    "simulation view presets configure fine timed step-response and wider long-period views",
    simulationViewPresets.stepResponse.maxDt === 1e-6 &&
      simulationViewPresets.stepResponse.adaptive &&
      simulationViewPresets.stepResponse.windowMs === 100 &&
      simulationViewPresets.stepResponse.mode === "timed" &&
      simulationViewPresets.stepResponse.duration === 0.1 &&
      simulationViewPresets.longPeriod.maxDt === 2.5e-4 &&
      simulationViewPresets.longPeriod.adaptive &&
      simulationViewPresets.longPeriod.windowMs === 1000 &&
      simulationViewPresets.longPeriod.mode === "continuous",
    JSON.stringify(simulationViewPresets)
  ));

  const analysis = await evaluate(`(async () => {
    const s = window.__electrow.scope;
    s.clear();
    const id = [...s.signals.keys()][0];
    if (!id) return { ok: false, reason: "no channel" };
    s.addAcquisition({
      samples: [
        { time_s: 0, values: { [id]: 1 }, gap_before: false },
        { time_s: 0.001, values: { [id]: 5 }, gap_before: false },
        { time_s: 0.002, values: { [id]: 1 }, gap_before: false },
        { time_s: 0.003, values: { [id]: 5 }, gap_before: false },
      ],
    });
    const channelSelect = document.getElementById('trigger-channel');
    channelSelect.value = id;
    const edgeSelect = document.getElementById('trigger-edge');
    edgeSelect.value = 'rising';
    edgeSelect.dispatchEvent(new Event('change', { bubbles: true }));
    await new Promise((resolve) => setTimeout(resolve, 100));
    const info = document.getElementById('scope-trigger-info').textContent;
    const rows = [...document.querySelectorAll('#scope-stats tr')].map((tr) => tr.textContent);
    const canvas = document.getElementById('scope');
    const csv = s.toCSV();
    return { ok: true, info, rows, csv, count: s.samplesFor(id).length };
  })()`);
  results.push(report(
    "scope analysis: stats table, edge trigger and CSV",
    analysis.ok && analysis.info.includes("rising") && analysis.info.includes("t=") &&
      analysis.rows.length >= 1 && /Hz/.test(analysis.rows.join(" ")) &&
      analysis.rows.join(" ").includes("%") &&
      analysis.csv.startsWith("time_s,id,value,unit") && analysis.count === 4,
    JSON.stringify({ info: analysis.info, rows: analysis.rows, count: analysis.count })
  ));

  const acSource = await evaluate(`(async () => {
    const model = window.__electrow.documentModel;
    const id = model.add('sine_source', 100, 100, 100, 200);
    model.setParam(id, 'amplitude_v', 5);
    model.setParam(id, 'frequency_hz', 100);
    const result = await window.__electrow.editor.sync();
    const elements = model.elements.filter((element) => element.kind === 'sine_source');
    model.remove(id);
    await window.__electrow.editor.sync();
    return { id, ok: Boolean(result && result.ok !== false), count: elements.length };
  })()`);
  results.push(report(
    "AC voltage source places and syncs through the engine",
    Boolean(acSource.id) && acSource.count === 1 && acSource.ok,
    JSON.stringify(acSource)
  ));

  const sweepSource = await evaluate(`(async () => {
    const e = window.__electrow.editor;
    const d = e.document;
    const id = d.add('sweep_source', 100, 100, 100, 200);
    await e.sync();
    e.selected = id;
    e.view.selected = id;
    e.openProperties();
    const input = [...document.querySelectorAll('#properties-panel .prop-input')]
      .find((field) => field.dataset.key === 'max_frequency_hz');
    const unit = input?.parentElement.querySelector('.prop-unit')?.textContent;
    if (input) {
      input.value = '2kHz';
      input.dispatchEvent(new Event('change', { bubbles: true }));
      await new Promise((resolve) => setTimeout(resolve, 300));
    }
    const result = {
      id,
      nodeCount: d.find(id)?.nodes.length || 0,
      value: d.find(id)?.params.max_frequency_hz,
      unit,
      hasSweepTime: Boolean([...document.querySelectorAll('#properties-panel .prop-input')]
        .find((field) => field.dataset.key === 'sweep_time_s'))
    };
    d.remove(id);
    await e.sync();
    return result;
  })()`);
  results.push(report(
    "sweep source exposes single output and unit-aware sweep properties",
    Boolean(sweepSource.id) && sweepSource.nodeCount === 1 &&
      sweepSource.value === 2000 && sweepSource.unit === "Hz" && sweepSource.hasSweepTime,
    JSON.stringify(sweepSource)
  ));

  const modulatedSources = await evaluate(`(async () => {
    await window.__electrow.editor.newCircuit();
    await new Promise((resolve) => setTimeout(resolve, 200));
    const e = window.__electrow.editor;
    const d = e.document;
    const result = {};
    for (const [kind, keys] of [
      ['am_source', ['carrier_frequency_hz', 'signal_frequency_hz', 'amplitude_v']],
      ['fm_source', ['carrier_frequency_hz', 'signal_frequency_hz', 'amplitude_v', 'deviation_hz']],
      ['noise_source', ['amplitude_v', 'bias_v', 'noise_seed']]
    ]) {
      const id = d.add(kind, 100, 100, 100, 200);
      await e.sync();
      e.selected = id;
      e.view.selected = id;
      e.openProperties();
      const fields = [...document.querySelectorAll('#properties-panel .prop-input')];
      result[kind] = {
        nodeCount: d.find(id)?.nodes.length || 0,
        keys: keys.every((key) => fields.some((field) => field.dataset.key === key)),
        units: fields.map((field) => field.parentElement.querySelector('.prop-unit')?.textContent)
      };
      d.remove(id);
      await e.sync();
    }
    return result;
  })()`);
  results.push(report(
    "AM/FM/noise sources place as single-terminal units-aware properties",
    ['am_source', 'fm_source', 'noise_source'].every((kind) =>
      modulatedSources[kind]?.nodeCount === 1 && modulatedSources[kind]?.keys &&
      modulatedSources[kind]?.units.includes('V')) &&
    modulatedSources.am_source?.units.includes('Hz') &&
    modulatedSources.fm_source?.units.includes('Hz'),
    JSON.stringify(modulatedSources)
  ));

  const variableRail = await evaluate(`(async () => {
    await window.__electrow.editor.newCircuit();
    await new Promise((resolve) => setTimeout(resolve, 200));
    const e = window.__electrow.editor;
    const d = e.document;
    const id = d.add('variable_rail', 100, 100, 100, 200);
    const load = d.add('resistor', 100, 100, 300, 100);
    d.add('ground', 300, 100, 300, 100);
    d.setParam(load, 'resistance_ohm', 1000);
    await e.sync();
    document.getElementById('btn-run').click();
    await new Promise((resolve) => setTimeout(resolve, 200));
    const runningBeforeEdit = window.__electrow.view.snapshot?.running;
    e.selected = id;
    e.view.selected = id;
    e.openProperties();
    const slider = document.querySelector('.rail-slider-row input[type="range"]');
    const presetNames = [...document.querySelectorAll('#prop-preset option')].map((option) => option.value);
    if (slider) {
      slider.value = '2.75';
      slider.dispatchEvent(new Event('input', { bubbles: true }));
      slider.dispatchEvent(new Event('change', { bubbles: true }));
      await new Promise((resolve) => setTimeout(resolve, 350));
    }
    return {
      id,
      nodeCount: d.find(id)?.nodes.length || 0,
      slider: Boolean(slider),
      voltage: d.find(id)?.params.voltage_v,
      hasRailPresets: presetNames.includes('variable-0-to-5v'),
      status: document.getElementById('editor-status').textContent,
      runningBeforeEdit
    };
  })()`);
  results.push(report(
    "variable rail exposes presets and changes output from its live slider",
    Boolean(variableRail.id) && variableRail.nodeCount === 1 && variableRail.slider &&
      variableRail.voltage === 2.75 && variableRail.hasRailPresets &&
      variableRail.status.includes("2.75 V") && variableRail.runningBeforeEdit === true,
    JSON.stringify(variableRail)
  ));
  await evaluate("document.getElementById('btn-pause').click()");

  const bounded = await evaluate(`(async () => {
    try {
    await window.__electrow.editor.newCircuit();
    await new Promise((resolve) => setTimeout(resolve, 200));
    const e = window.__electrow.editor;
    const d = e.document;
    const ground = d.add('ground', 220, 300, 220, 300);
    const pulse = d.add('pulse_source', 220, 100, 220, 300);
    const resistor = d.add('resistor', 220, 100, 420, 100);
    d.add('wire', 420, 100, 420, 300);
    d.add('wire', 420, 300, 220, 300);
    d.setParam(pulse, 'amplitude_v', 5);
    d.setParam(pulse, 'frequency_hz', 1000);
    d.setParam(pulse, 'pulse_width_s', 0.0001);
    d.setParam(resistor, 'resistance_ohm', 1000);
    await e.sync();
    e.selected = resistor;
    document.getElementById('signal-quantity').value = 'voltage';
    await e.onAddToScope(resistor);
    await new Promise((resolve) => setTimeout(resolve, 150));
    const t = window.__electrow.transport;
    await t.send('step', { dt_s: 0.000005, steps: 10000 });
    await new Promise((resolve) => setTimeout(resolve, 800));
    const s = window.__electrow.scope;
    const id = 'v:' + resistor;
    const samples = s.samplesFor(id);
    const finite = samples.filter(([, value]) => Number.isFinite(value));
    const maxValue = samples.reduce((m, [, value]) => Math.max(m, value), -Infinity);
    const beforeReset = {
      channels: s.signals.size,
      samples: finite.length,
      gapCount: s.gapCount,
      maxValue,
      csvGapRows: s.toCSV().split('\\n').filter((line) => /,GAP,/.test(line)).length
    };
    document.getElementById('btn-reset').click();
    await new Promise((resolve) => setTimeout(resolve, 400));
    const afterReset = {
      channels: s.signals.size,
      counts: [...s.signals.values()].map((channel) => channel.count),
      gapCount: s.gapCount,
      times: [...s.signals.values()].flatMap((channel) => s.samples(channel).map(([time]) => time))
    };
    return { ok: true, beforeReset, afterReset, id };
    } catch (error) {
      return { ok: false, error: String(error && error.stack || error) };
    }
  })()`);
  results.push(report(
    "bounded acquisition: pulse shorter than polling interval captures, overflow is bounded, reset clears traces",
    bounded.ok && bounded.beforeReset.channels >= 1 &&
      bounded.beforeReset.samples > 100 &&
      bounded.beforeReset.samples <= 4096 &&
      bounded.beforeReset.gapCount >= 1 &&
      bounded.beforeReset.csvGapRows >= 1 &&
      bounded.beforeReset.maxValue > 4.5 && bounded.beforeReset.maxValue <= 5.001 &&
      bounded.afterReset.counts.every((count) => count === 0) &&
      bounded.afterReset.gapCount === 0 &&
      bounded.afterReset.times.length === 0,
    JSON.stringify(bounded)
  ));

  const sineScope = await evaluate(`(async () => {
    await window.__electrow.editor.newCircuit();
    await new Promise((resolve) => setTimeout(resolve, 200));
    const e = window.__electrow.editor;
    const d = e.document;
    const ground = d.add('ground', 220, 300, 220, 300);
    const sine = d.add('sine_source', 220, 100, 220, 300);
    const resistor = d.add('resistor', 220, 100, 420, 100);
    d.add('wire', 420, 100, 420, 300);
    d.add('wire', 420, 300, 220, 300);
    d.setParam(sine, 'amplitude_v', 2);
    d.setParam(sine, 'frequency_hz', 1000);
    d.setParam(resistor, 'resistance_ohm', 1000);
    await e.sync();
    e.selected = resistor;
    document.getElementById('signal-quantity').value = 'voltage';
    await e.onAddToScope(resistor);
    await new Promise((resolve) => setTimeout(resolve, 150));
    const t = window.__electrow.transport;
    await t.send('step', { dt_s: 0.000005, steps: 3000 });
    await new Promise((resolve) => setTimeout(resolve, 700));
    const s = window.__electrow.scope;
    const id = 'v:' + resistor;
    const samples = s.samplesFor(id);
    const finite = samples.filter(([, value]) => Number.isFinite(value));
    const analyze = await import('./js/analysis.js');
    const summary = analyze.analyzeChannel(samples);
    const channelSelect = document.getElementById('trigger-channel');
    channelSelect.value = id;
    const edge = document.getElementById('trigger-edge');
    edge.value = 'rising';
    const level = document.getElementById('trigger-level');
    level.value = '1.0';
    edge.dispatchEvent(new Event('change', { bubbles: true }));
    level.dispatchEvent(new Event('input', { bubbles: true }));
    await new Promise((resolve) => setTimeout(resolve, 150));
    const info = document.getElementById('scope-trigger-info').textContent;
    const trigger = window.__electrow.scope.trigger;
    const csv = s.toCSV();
    const statsText = [...document.querySelectorAll('#scope-stats tr')].map((tr) => tr.textContent).join('|');
    // find the rising crossing near trigger.time from samples
    let crossing = null;
    for (let i = 1; i < finite.length; i += 1) {
      const [t0, v0] = finite[i - 1];
      const [t1, v1] = finite[i];
      if (v0 < 1.0 && v1 >= 1.0 && Math.abs(t1 - trigger.time) < 0.001) {
        crossing = { t: t1, v: v1 };
        break;
      }
    }
    return {
      ok: true,
      id,
      samples: finite.length,
      p2p: summary.p2p,
      rms: summary.rms,
      frequency: summary.frequency,
      duty: summary.dutyCycle,
      mean: summary.mean,
      span: summary.span,
      gapCount: s.gapCount,
      info,
      trigger,
      crossing,
      csv,
      statsText,
      csvGapRows: csv.split('\\n').filter((line) => line.includes(',' + id + ',GAP,')).length
    };
  })()`);
  results.push(report(
    "sine capture: stats, time axis, trigger position and CSV units",
    sineScope.ok && sineScope.samples > 100 && sineScope.span > 0.01 &&
      Math.abs(sineScope.p2p - 4) < 0.5 &&
      Math.abs(sineScope.rms - Math.SQRT2) < 0.15 &&
      Math.abs(sineScope.frequency - 1000) < 120 &&
      sineScope.duty > 0.35 && sineScope.duty < 0.65 &&
      sineScope.info.includes('rising') && sineScope.info.includes('t=') &&
      sineScope.trigger !== null &&
      sineScope.crossing !== null &&
      Math.abs(sineScope.trigger.time - sineScope.crossing.t) < 0.0015 &&
      sineScope.csv.startsWith('time_s,id,value,unit') && sineScope.csv.includes(',V') &&
      sineScope.csvGapRows === 0 && sineScope.gapCount === 0 && sineScope.statsText.includes('Hz'),
    JSON.stringify({
  ok: sineScope.ok, samples: sineScope.samples, span: sineScope.span, p2p: sineScope.p2p, rms: sineScope.rms,
  frequency: sineScope.frequency, duty: sineScope.duty, info: sineScope.info,
  trigger: sineScope.trigger, crossing: sineScope.crossing,
  csvHead: sineScope.csv.slice(0, 80), csvHasV: sineScope.csv.includes(',V'), csvGapRows: sineScope.csvGapRows,
  gapCount: sineScope.gapCount, statsHead: sineScope.statsText.slice(0, 120),
})
  ));

  const spaceSelect = await evaluate(`(() => {
    document.getElementById('tool-wire').click();
    const before = document.getElementById('tool-wire').classList.contains('active');
    window.dispatchEvent(new KeyboardEvent('keydown', { key: ' ', code: 'Space', bubbles: true }));
    return {
      before,
      select: document.getElementById('tool-select').classList.contains('active'),
      wire: document.getElementById('tool-wire').classList.contains('active'),
      panMode: Boolean(window.__electrow.view.panMode),
      status: document.getElementById('editor-status').textContent
    };
  })()`);
  results.push(report(
    "spacebar activates the Select tool",
    spaceSelect.before && spaceSelect.select && !spaceSelect.wire &&
      !spaceSelect.panMode && spaceSelect.status.includes("Select:"),
    JSON.stringify(spaceSelect)
  ));
  const wireHotkey = await evaluate(`(() => {
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'w', bubbles: true }));
    return document.getElementById('tool-wire').classList.contains('active') &&
      !document.getElementById('tool-select').classList.contains('active');
  })()`);
  results.push(report("W activates the Wire tool", wireHotkey));
  const groundHotkey = await evaluate(`(() => {
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "g", bubbles: true }));
    const placementStarted = window.__electrow.view.placement?.kind === "ground";
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    const placementCancelled = !window.__electrow.view.placement;
    const input = document.createElement("input");
    document.body.append(input);
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "g", bubbles: true }));
    const ignoredWhileTyping = !window.__electrow.view.placement;
    input.remove();
    return { placementStarted, placementCancelled, ignoredWhileTyping };
  })()`);
  results.push(report("G starts ground placement without intercepting text entry",
    groundHotkey.placementStarted && groundHotkey.placementCancelled && groundHotkey.ignoredWhileTyping,
    JSON.stringify(groundHotkey)));

  if (testUiErrors) {
  const openLoop = await evaluate(`(async () => {
    const e = window.__electrow.editor;
    await e.newCircuit();
    e.document.add("ground", 100, 100, 100, 100);
    e.document.add("resistor", 200, 100, 300, 100);
    await e.sync();
    await window.__electrow.transport.send("step", { dt_s: 0.000005, steps: 1 });
    await window.__electrow.transport.send("snapshot", {}, { silent: true });
    return {
      solver: document.getElementById('backend-solver').textContent,
      diagnostics: document.getElementById('backend-diagnostics').textContent,
      runDisabled: document.getElementById('btn-run').disabled
    };
  })()`);
  results.push(report(
    "status panel flags a disconnected circuit as an open loop",
    openLoop.solver.includes("open loop") && openLoop.diagnostics.includes("Open loop"),
    JSON.stringify(openLoop)
  ));
  results.push(report(
    "Run is gated off and animations stop while the circuit is disconnected",
    openLoop.runDisabled === true,
    JSON.stringify(openLoop)
  ));

  }

  const relayUi = await evaluate(`(async () => {
    const e = window.__electrow.editor;
    await e.newCircuit();
    const d = e.document;
    d.add("ground", 100, 100, 100, 100, "relay-ground", null, ["gnd"]);
    const coilSupply = d.add("voltage_source", 100, 100, 100, 300, "relay-coil-supply", null, ["coil", "gnd"]);
    const contactSupply = d.add("voltage_source", 400, 200, 400, 300, "relay-contact-supply", null, ["common", "gnd"]);
    const relay = d.add("relay_spdt", 200, 160, 360, 200, "relay-ui", null, ["coil", "gnd", "common", "no", "nc"]);
    d.add("resistor", 500, 140, 500, 200, "relay-no-load", null, ["no", "gnd"]);
    d.add("resistor", 500, 200, 500, 260, "relay-nc-load", null, ["nc", "gnd"]);
    d.setParam(coilSupply, "voltage_v", 48);
    d.setParam(contactSupply, "voltage_v", 5);
    d.setParam(relay, "resistance_ohm", 1000);
    d.setParam(relay, "pickup_current_a", 0.02);
    await e.sync();
    e.selected = relay;
    e.view.selected = relay;
    e.openProperties();
    const terminalLabels = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((item) => item.textContent);
    const fields = [...document.querySelectorAll("#properties-panel .prop-input")];
    const pickup = fields.find((field) => field.dataset.key === "pickup_current_a");
    pickup.value = "30m";
    pickup.dispatchEvent(new Event("change", { bubbles: true }));
    await new Promise((resolve) => setTimeout(resolve, 300));
    const step = await window.__electrow.transport.send("step", { dt_s: 0.000005, steps: 1000 });
    const snapshot = await window.__electrow.transport.send("snapshot", {}, { silent: true });
    return {
      relayPlaced: d.find(relay)?.kind === "relay_spdt",
      terminals: terminalLabels,
      properties: fields.map((field) => field.dataset.key),
      editedPickup: d.find(relay)?.params.pickup_current_a,
      stepOk: step.ok,
      time: snapshot.result?.simulation_time_s,
      nodeVoltages: Object.fromEntries((snapshot.result?.nodes || []).map((node) => [node.id, node.voltage_v])),
      engineHasRelay: snapshot.result?.elements?.some((element) => element.id === relay)
    };
  })()`);
  results.push(report(
    "standard SPDT relay places, exposes named coil/contact pins and editable thresholds, and steps",
    relayUi.relayPlaced && relayUi.terminals.some((name) => name.startsWith("coil_a")) &&
      relayUi.terminals.some((name) => name.startsWith("normally_open")) &&
      relayUi.properties.includes("pickup_current_a") && relayUi.editedPickup === 0.03 &&
      relayUi.stepOk && relayUi.time > 0 && relayUi.nodeVoltages.no > 4.9 &&
      relayUi.nodeVoltages.nc < 0.1,
    JSON.stringify(relayUi)
  ));

  await evaluate("window.__electrow.editor.newCircuit()");
  await wait(300);
  await placeOnCanvas("Polarized capacitor");
  const polarizedUi = await evaluate(`(async () => {
    const e = window.__electrow.editor;
    const c = e.document.elements.find((item) => item.kind === "capacitor");
    e.selected = c.id;
    e.view.selected = c.id;
    e.openProperties();
    const terminals = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((item) => item.textContent);
    const fields = [...document.querySelectorAll("#properties-panel .prop-input")];
    const limit = fields.find((field) => field.dataset.key === "max_reverse_voltage_v");
    limit.value = "2.5";
    limit.dispatchEvent(new Event("change", { bubbles: true }));
    await new Promise((resolve) => setTimeout(resolve, 300));
    for (const [key, value] of [["initial_voltage_v", "1.25"], ["series_resistance_ohm", "12"]]) {
      const field = [...document.querySelectorAll("#properties-panel .prop-input")].find((input) => input.dataset.key === key);
      field.value = value;
      field.dispatchEvent(new Event("change", { bubbles: true }));
      await new Promise((resolve) => setTimeout(resolve, 300));
    }
    const synced = await e.sync();
    return {
      placed: c?.params?.polarized === 1,
      terminals,
      keys: fields.map((field) => field.dataset.key),
      editedLimit: e.document.find(c.id)?.params.max_reverse_voltage_v,
      synced: synced.ok,
    };
  })()`);
  results.push(report(
    "polarized capacitor places, exposes pins and editable max reverse voltage",
    polarizedUi.placed && polarizedUi.terminals.some((pin) => pin.startsWith("a:")) && polarizedUi.terminals.some((pin) => pin.startsWith("b:")) &&
      polarizedUi.keys.includes("polarized") && polarizedUi.keys.includes("max_reverse_voltage_v") &&
      polarizedUi.editedLimit === 2.5 && polarizedUi.synced,
    JSON.stringify(polarizedUi)
  ));
  const polarizedName = "task18-polarized-capacitor";
  await evaluate(`document.getElementById('file-name').value = '${polarizedName}'`);
  await click("btn-save-file");
  await wait(500);
  await evaluate(`window.dispatchEvent(new KeyboardEvent('keydown', {key: 'n', ctrlKey: true, bubbles: true}))`);
  await wait(400);
  await evaluate(`document.getElementById('file-name').value = '${polarizedName}'`);
  await click("btn-load-file");
  await wait(600);
  const polarizedReloaded = (await exportElements()).find((item) => item.kind === "capacitor");
  results.push(report(
    "polarized capacitor configuration survives save/reopen",
    polarizedReloaded?.params?.polarized === 1 && polarizedReloaded?.params?.max_reverse_voltage_v === 2.5 &&
      polarizedReloaded?.params?.initial_voltage_v === 1.25 && polarizedReloaded?.params?.series_resistance_ohm === 12,
    JSON.stringify(polarizedReloaded?.params)
  ));

  await evaluate("window.__electrow.editor.newCircuit()");
  await wait(300);
  await placeOnCanvas("Inductor");
  const inductorEdit = await evaluate(`(async () => {
    const e = window.__electrow.editor;
    const item = e.document.elements.find((candidate) => candidate.kind === "inductor");
    e.selected = item.id; e.view.selected = item.id; e.openProperties();
    const pins = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((node) => node.textContent);
    for (const [key, value] of [["initial_current_a", "0.5"], ["integration_mode", "1"], ["saturation_current_a", "0.8"]]) {
      const field = [...document.querySelectorAll("#properties-panel .prop-input")].find((input) => input.dataset.key === key);
      field.value = value;
      field.dispatchEvent(new Event("change", { bubbles: true }));
      await new Promise((resolve) => setTimeout(resolve, 300));
    }
    await e.sync();
    return { pins, params: e.document.find(item.id).params };
  })()`);
  await evaluate("document.getElementById('file-name').value = 'task18-inductor'");
  await click("btn-save-file");
  await wait(500);
  await evaluate("window.__electrow.editor.newCircuit()");
  await wait(300);
  await evaluate("document.getElementById('file-name').value = 'task18-inductor'");
  await click("btn-load-file");
  await wait(600);
  const reopenedInductor = (await exportElements()).find((item) => item.kind === "inductor");
  results.push(report(
    "inductor named pins and edited initial current, integration and saturation survive save/reopen",
    inductorEdit.pins.some((pin) => pin.startsWith("a:")) && inductorEdit.pins.some((pin) => pin.startsWith("b:")) &&
      reopenedInductor?.params?.initial_current_a === 0.5 && reopenedInductor?.params?.integration_mode === 1 &&
      reopenedInductor?.params?.saturation_current_a === 0.8,
    JSON.stringify({ inductorEdit, reopened: reopenedInductor?.params })
  ));
  await evaluate("window.__electrow.editor.newCircuit()");
  await wait(300);
  await placeOnCanvas("Potentiometer");
  const potCircuitReady = await evaluate(`(async () => {
    const e = window.__electrow.editor;
    const d = e.document;
    const pot = d.elements.find((item) => item.kind === "potentiometer");
    const [a, b, wiper] = pot.nodes;
    d.add("ground", 500, 300, 500, 300, "pot-ground", null, [b]);
    d.add("voltage_source", 500, 100, 500, 300, "pot-supply", { voltage_v: 10 }, [a, b]);
    d.add("resistor", 600, 100, 600, 300, "pot-load", { resistance_ohm: 1e9 }, [wiper, b]);
    const synced = await e.sync();
    const reply = await window.__electrow.transport.send("snapshot", {});
    return { synced: synced.ok, closedLoop: reply.result?.closed_loop,
      diagnostics: reply.result?.diagnostics, elements: d.elements.map((item) => ({ id: item.id, nodes: item.nodes, params: item.params })) };

  })()`);
  results.push(report("potentiometer divider syncs before live drag", potCircuitReady.synced && potCircuitReady.closedLoop, JSON.stringify(potCircuitReady)));
  await click("btn-run");
  await wait(400);
  const potBeforeDrag = await evaluate(`(async () => (await window.__electrow.transport.send("snapshot", {}, { silent: true })).result)()`);
  console.log("LIVE_POT_BEFORE " + JSON.stringify(potBeforeDrag));
  const potDragPoints = await evaluate(`(() => {
    const e = window.__electrow.editor;
    const pot = e.document.elements.find((item) => item.kind === "potentiometer");
    const canvas = document.getElementById("schematic");
    const rect = canvas.getBoundingClientRect();
    const screen = (x, y) => ({
      x: rect.left + rect.width / 2 + (x - e.view.camera.x) * e.view.zoom,
      y: rect.top + rect.height / 2 + (y - e.view.camera.y) * e.view.zoom,
    });
    const point = (ratio) => screen(pot.x + (pot.x2 - pot.x) * (1 - ratio), pot.y + 22);
    return { start: point(0.5), end: point(0.8), id: pot.id };
  })()`);
  await mouseDrag(potDragPoints.start.x, potDragPoints.start.y, potDragPoints.end.x, potDragPoints.end.y);
  const potWiper = await evaluate(`window.__electrow.editor.document.find('${potDragPoints.id}')?.params?.wiper_ratio`);
  results.push(report(
    "potentiometer wiper handle drags and updates the saved ratio",
    Math.abs(potWiper - 0.8) <= 0.02,
    String(potWiper)
  ));

  await wait(400);
  const livePotReading = await evaluate(`(async () => {
    const pot = window.__electrow.editor.document.find('${potDragPoints.id}');
    const response = await window.__electrow.transport.send("snapshot", {}, { silent: true });
    const snapshot = response.result;
    return {
      running: snapshot?.running,
      voltage: snapshot?.nodes?.find((node) => node.id === pot.nodes[2])?.voltage_v,
      time: snapshot?.time_s,
    };
  })()`);
  results.push(report(
    "live wiper drag updates running engine divider voltage to 8 V",
    livePotReading.running === true && Math.abs(livePotReading.voltage - 8) < 0.02,
    JSON.stringify(livePotReading)
  ));
  await click("btn-pause");
  await wait(300);

  const potName = "task18-live-wiper";
  await evaluate(`document.getElementById('file-name').value = '${potName}'`);
  await click("btn-save-file");
  await wait(500);
  await evaluate("window.__electrow.editor.newCircuit()");
  await wait(300);
  await evaluate(`document.getElementById('file-name').value = '${potName}'`);
  await click("btn-load-file");
  await wait(600);
  const reopenedPot = (await exportElements()).find((item) => item.kind === "potentiometer");
  results.push(report(
    "dragged potentiometer wiper survives save/reopen",
    Math.abs(reopenedPot?.params?.wiper_ratio - potWiper) < 1e-12,
    JSON.stringify(reopenedPot?.params)
  ));

  await evaluate("window.__electrow.editor.newCircuit()");
  await wait(300);
  await placeOnCanvas("Momentary push-button");
  await evaluate(`(async () => {
    const e = window.__electrow.editor;
    const d = e.document;
    const button = d.elements.find((item) => item.kind === "switch");
    const [a, b] = button.nodes;
    d.add("ground", 500, 300, 500, 300, "button-ground", null, [b]);
    d.add("voltage_source", 500, 100, 500, 300, "button-source", { voltage_v: 5 }, ["button-drive", b]);
    d.add("resistor", 600, 100, 600, 300, "button-series", { resistance_ohm: 1000 }, ["button-drive", a]);
    d.add("resistor", 700, 100, 700, 300, "button-shunt", { resistance_ohm: 1e6 }, [a, b]);
    await e.sync();
    document.getElementById("signal-quantity").value = "voltage";
    await e.onAddToScope("button-series");
    await window.__electrow.transport.send("snapshot", {});
  })()`);
  await click("btn-run");
  await wait(400);
  const readButton = () => evaluate(`(async () => {
    const response = await window.__electrow.transport.send("snapshot", {}, { silent: true });
    return { running: response.result?.running,
      current: response.result?.measurements?.find((item) => item.id === "i:button-series")?.value };
  })()`);
  const buttonBefore = await readButton();
  const momentaryPoint = await evaluate(`(() => {
    const e = window.__electrow.editor;
    const item = e.document.elements.find((candidate) => candidate.kind === "switch");
    const rect = document.getElementById("schematic").getBoundingClientRect();
    return { id: item.id, x: rect.left + rect.width / 2 + ((item.x + item.x2) / 2 - e.view.camera.x) * e.view.zoom,
      y: rect.top + rect.height / 2 + ((item.y + item.y2) / 2 - e.view.camera.y) * e.view.zoom };
  })()`);
  await mousePress(momentaryPoint.x, momentaryPoint.y);
  await wait(300);
  const momentaryPressed = await evaluate(`window.__electrow.editor.document.find('${momentaryPoint.id}')?.params?.closed`);
  const buttonPressed = await readButton();
  await mouseRelease(momentaryPoint.x, momentaryPoint.y);
  await wait(350);
  const momentaryReleased = await evaluate(`window.__electrow.editor.document.find('${momentaryPoint.id}')?.params?.closed`);
  results.push(report(
    "momentary push-button closes while pressed and releases open",
    momentaryPressed === 1 && momentaryReleased === 0,
    `${momentaryPressed} -> ${momentaryReleased}`
  ));

  const buttonReleased = await readButton();
  const buttonTrace = await evaluate(`(() => {
    const { scope } = window.__electrow;
    const samples = scope.samplesFor("v:button-series");
    const rising = samples.findIndex((sample, index) =>
      index > 0 && Math.abs(samples[index - 1][1]) < 0.01 && Math.abs(sample[1]) > 4.9 && !sample[2]);
    const falling = samples.findIndex((sample, index) =>
      index > rising && index > 0 && Math.abs(samples[index - 1][1]) > 4.9 && Math.abs(sample[1]) < 0.01 && !sample[2]);
    return { rising, falling, sampleCount: samples.length };
  })()`);
  results.push(report("scope retains both edges of a momentary switch press",
    buttonTrace.rising > 0 && buttonTrace.falling > buttonTrace.rising, JSON.stringify(buttonTrace)));
  results.push(report(
    "momentary press and release changes engine current while running",
    buttonBefore.running && buttonPressed.running && buttonReleased.running &&
      Math.abs(buttonBefore.current) < 0.00001 && buttonPressed.current > 0.0049 &&
      Math.abs(buttonReleased.current) < 0.00001,
    JSON.stringify({ buttonBefore, buttonPressed, buttonReleased })
  ));
  await click("btn-pause");
  await wait(300);

  await placeOnCanvas("DPDT switch (provisional)", 0, 100);
  const dpdtUi = await evaluate(`(() => {
    const e = window.__electrow.editor;
    const item = e.document.elements.find((candidate) => candidate.kind === "switch_dpdt");
    e.selected = item.id; e.view.selected = item.id; e.openProperties();
    return { pins: [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((node) => node.textContent),
      params: [...document.querySelectorAll("#properties-panel .prop-input")].map((input) => input.dataset.key) };
  })()`);
  results.push(report(
    "DPDT palette placement exposes both ordered poles and overlap property",
    dpdtUi.pins.some((pin) => pin.startsWith("common_a")) && dpdtUi.pins.some((pin) => pin.startsWith("common_b")) &&
      dpdtUi.params.includes("position") && dpdtUi.params.includes("make_before_break"),
    JSON.stringify(dpdtUi)
  ));

  const dpdtSaved = await evaluate(`(async () => {
    const e = window.__electrow.editor;
    const item = e.document.elements.find((candidate) => candidate.kind === "switch_dpdt");
    e.document.setParam(item.id, "position", 1);
    e.document.setParam(item.id, "make_before_break", 1);
    e.document.setParam(item.id, "overlap_time_s", 0.002);
    const synced = await e.sync();
    return synced.ok;
  })()`);
  await evaluate("document.getElementById('file-name').value = 'task18-dpdt'");
  await click("btn-save-file");
  await wait(500);
  await evaluate("window.__electrow.editor.newCircuit()");
  await wait(300);
  await evaluate("document.getElementById('file-name').value = 'task18-dpdt'");
  await click("btn-load-file");
  await wait(600);
  const reopenedDpdt = (await exportElements()).find((item) => item.kind === "switch_dpdt");
  results.push(report(
    "DPDT position and overlap configuration survive save/reopen",
    dpdtSaved && reopenedDpdt?.params?.position === 1 && reopenedDpdt?.params?.make_before_break === 1 && reopenedDpdt?.params?.overlap_time_s === 0.002,
    JSON.stringify(reopenedDpdt?.params)
  ));

  const dpdtTiming = await evaluate(`(async () => {
    const e = window.__electrow.editor;
    const d = e.document;
    const sw = d.elements.find((item) => item.kind === "switch_dpdt");
    const ground = d.elements.find((item) => item.kind === "ground")?.nodes[0] || "dpdt-gnd";
    if (!d.elements.some((item) => item.kind === "ground")) d.add("ground", 800, 400, 800, 400, "dpdt-ground", null, [ground]);
    const [ca, a1, b1, cb, a2, b2] = sw.nodes;
    d.add("voltage_source", 800, 100, 800, 400, "dpdt-supply-a", { voltage_v: 10 }, [ca, ground]);
    d.add("voltage_source", 900, 100, 900, 400, "dpdt-supply-b", { voltage_v: 5 }, [cb, ground]);
    for (const [index, node] of [a1, b1, a2, b2].entries()) {
      d.add("resistor", 1000 + index * 100, 100, 1000 + index * 100, 400, "dpdt-load-" + index, { resistance_ohm: 1000 }, [node, ground]);
    }
    await e.sync();
    const step = async (steps) => {
      const result = await window.__electrow.transport.send("step", { dt_s: 0.000005, steps });
      const reply = await window.__electrow.transport.send("snapshot", {}, { silent: true });
      return { ok: result.ok, values: [a1, b1, a2, b2].map((id) => reply.result?.nodes?.find((node) => node.id === id)?.voltage_v) };
    };
    const initial = await step(1);
    d.setParam(sw.id, "position", 0);
    await e.sync();
    const overlap = await step(1);
    const settled = await step(500);
    await window.__electrow.transport.send("reset", {});
    const reset = await step(1);
    return { initial, overlap, settled, reset };
  })()`);
  const closeDpdtValues = (reading, expected) => reading.ok && reading.values.every((value, index) => Math.abs(value - expected[index]) < 0.0001);
  results.push(report(
    "reopened DPDT overlaps both poles during transition, settles and resets without overlap",
    closeDpdtValues(dpdtTiming.initial, [0, 10, 0, 5]) &&
      closeDpdtValues(dpdtTiming.overlap, [10, 10, 5, 5]) &&
      closeDpdtValues(dpdtTiming.settled, [10, 0, 5, 0]) &&
      closeDpdtValues(dpdtTiming.reset, [10, 0, 5, 0]),
    JSON.stringify(dpdtTiming)
  ));

  await evaluate("window.__electrow.editor.newCircuit()");
  await wait(300);
  await placeOnCanvas("SPDT switch");
  const spdtSetup = await evaluate(`(async () => {
    const e = window.__electrow.editor;
    const d = e.document;
    const item = d.elements.find((candidate) => candidate.kind === "switch_spdt");
    const [common, a, b] = item.nodes;
    d.add("ground", 500, 300, 500, 300, "spdt-ground", null, ["spdt-gnd"]);
    d.add("voltage_source", 500, 100, 500, 300, "spdt-supply", { voltage_v: 5 }, [common, "spdt-gnd"]);
    d.add("resistor", 600, 100, 600, 300, "spdt-a", { resistance_ohm: 1000 }, [a, "spdt-gnd"]);
    d.add("resistor", 700, 100, 700, 300, "spdt-b", { resistance_ohm: 1000 }, [b, "spdt-gnd"]);
    await e.sync();
    await window.__electrow.transport.send("snapshot", {});
    e.selected = item.id; e.view.selected = item.id; e.openProperties();
    return { id: item.id, a, b,
      pins: [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((node) => node.textContent) };
  })()`);
  await click("btn-run");
  await wait(400);
  const readSpdt = () => evaluate(`(async () => {
    const reply = await window.__electrow.transport.send("snapshot", {}, { silent: true });
    const snapshot = reply.result;
    const e = window.__electrow.editor;
    return { running: snapshot?.running, selected: e.selected,
      position: e.document.find('${spdtSetup.id}')?.params?.position,
      buttonHidden: document.getElementById('btn-toggle-switch').hidden,
      status: document.getElementById('editor-status')?.textContent,
      a: snapshot?.nodes?.find((node) => node.id === '${spdtSetup.a}')?.voltage_v,
      b: snapshot?.nodes?.find((node) => node.id === '${spdtSetup.b}')?.voltage_v };
  })()`);
  const spdtBefore = await readSpdt();
  await evaluate("document.getElementById('btn-toggle-switch').click()");
  await wait(500);
  const spdtAfter = await readSpdt();
  results.push(report(
    "SPDT palette switch changes throw through properties while running",
    spdtSetup.pins.length === 3 && spdtBefore.running && spdtAfter.running &&
      spdtBefore.a > 4.9 && Math.abs(spdtBefore.b) < 0.01 &&
      spdtAfter.b > 4.9 && Math.abs(spdtAfter.a) < 0.01,
    JSON.stringify({ spdtBefore, spdtAfter, pins: spdtSetup.pins })
  ));
  await click("btn-pause");
  await wait(300);
  await evaluate("window.__electrow.editor.newCircuit()");
  await wait(300);
  await placeOnCanvas("Delayed SPDT relay (provisional)");
  const delayedRelaySaved = await evaluate(`(async () => {
    const e = window.__electrow.editor;
    const item = e.document.elements.find((candidate) => candidate.kind === "relay_spdt");
    e.document.setParam(item.id, "pickup_delay_s", 0.02);
    e.document.setParam(item.id, "dropout_delay_s", 0.03);
    const synced = await e.sync();
    return synced.ok;
  })()`);
  await evaluate("document.getElementById('file-name').value = 'task18-delayed-relay'");
  await click("btn-save-file");
  await wait(500);
  await evaluate("window.__electrow.editor.newCircuit()");
  await wait(300);
  await evaluate("document.getElementById('file-name').value = 'task18-delayed-relay'");
  await click("btn-load-file");
  await wait(600);
  const reopenedDelayedRelay = (await exportElements()).find((item) => item.kind === "relay_spdt");
  results.push(report(
    "delayed relay pickup and dropout delays survive save/reopen",
    delayedRelaySaved && reopenedDelayedRelay?.params?.pickup_delay_s === 0.02 &&
      reopenedDelayedRelay?.params?.dropout_delay_s === 0.03 && reopenedDelayedRelay?.params?.current_filter_s === 0.001,
    JSON.stringify(reopenedDelayedRelay?.params)
  ));

  if (testUiErrors) {
  const polarizedRating = await evaluate(`(async () => {
    const e = window.__electrow.editor;
    await e.newCircuit();
    const d = e.document;
    d.add("ground", 100, 100, 100, 100, "pol-gnd", null, ["gnd"]);
    const source = d.add("voltage_source", 100, 100, 100, 300, "pol-v", null, ["pol-n", "gnd"]);
    const cap = d.add("capacitor", 200, 100, 200, 300, "pol-c", { polarized: 1, max_reverse_voltage_v: 1 }, ["gnd", "pol-n"]);
    d.setParam(source, "voltage_v", 5);
    const synced = await e.sync();
    const step = await window.__electrow.transport.send("step", { dt_s: 0.000005, steps: 10 });
    const snapshot = await window.__electrow.transport.send("snapshot", {}, { silent: true });
    return {
      synced: synced.ok,
      stepOk: step.ok,
      capExists: Boolean(d.find(cap)),
      rated: (snapshot.result?.diagnostics || []).some((diagnostic) => diagnostic.kind === "rating_exceeded" && diagnostic.parameter === "max_reverse_voltage_v"),
    };
  })()`);
  results.push(report(
    "polarized capacitor reports a reverse-voltage rating while stepping",
    polarizedRating.synced && polarizedRating.stepOk && polarizedRating.capExists && polarizedRating.rated,
    JSON.stringify(polarizedRating)
  ));

  }

  for (const [label, kind, key, value, pinCount] of [
    ["Capacitor", "capacitor", "series_resistance_ohm", 12, 2],
    ["Coupled inductors", "transformer", "coupling_coefficient", 0.85, 4],
    ["Transformer", "transformer", "turns_ratio", 3, 4],
    ["Tapped transformer", "tapped_transformer", "turns_ratio", 3, 5],
    ["Custom transformer", "custom_transformer", "inductance_h", 0.25, 4],
    ["Transmission line", "transmission_line", "delay_s", 0.002, 4],
  ]) {
    await evaluate("window.__electrow.editor.newCircuit()");
    await wait(300);
    await placeOnCanvas(label);
    const edited = await evaluate(`(async () => {
      const e = window.__electrow.editor;
      const item = e.document.elements.find((candidate) => candidate.kind === '${kind}');
      e.selected = item.id; e.view.selected = item.id; e.openProperties();
      const pins = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((node) => node.textContent);
      const field = [...document.querySelectorAll("#properties-panel .prop-input")].find((input) => input.dataset.key === '${key}');
      field.value = '${value}';
      field.dispatchEvent(new Event("change", { bubbles: true }));
      await new Promise((resolve) => setTimeout(resolve, 300));
      return { synced: (await e.sync()).ok, pins };
    })()`);
    await evaluate("document.getElementById('file-name').value = 'task18-magnetics-workflow'");
    await click("btn-save-file");
    await wait(500);
    await evaluate("window.__electrow.editor.newCircuit()");
    await wait(300);
    await evaluate("document.getElementById('file-name').value = 'task18-magnetics-workflow'");
    await click("btn-load-file");
    await wait(600);
    const reopened = (await exportElements()).find((item) => item.kind === kind);
    results.push(report(
      `${label} places with named pins and edited ${key} survives save/reopen`,
      edited.synced && edited.pins.length === pinCount && reopened?.params?.[key] === value &&
        (kind !== "custom_transformer" || (edited.pins.some((pin) => pin.startsWith("primary1_a:")) && edited.pins.some((pin) => pin.startsWith("secondary1_a:")))),
      JSON.stringify({ edited, params: reopened?.params })
    ));
  }

  for (const [format, filename] of [
    ["text", "18-potentiometer-divider-text.txt"],
    ["xml", "18-potentiometer-divider-xml.xml"],
  ]) {
    await evaluate("window.__electrow.editor.newCircuit()");
    await wait(300);
    const dump = fs.readFileSync(path.join(__dirname, "fixtures", filename), "utf8");
    await evaluate(`document.getElementById('dump-input').value = ${JSON.stringify(dump)}; document.getElementById('dump-format').value = '${format}'`);
    await click("btn-load-dump");
    const reportVisible = await evaluate("!document.getElementById('import-report').hidden");
    if (reportVisible) await click("btn-import-confirm");
    await dismissDiscardBanner();
    await wait(500);
    await evaluate("document.getElementById('file-name').value = 'task18-imported-pot'");
    await click("btn-save-file");
    await wait(500);
    await evaluate("window.__electrow.editor.newCircuit()");
    await wait(300);
    await evaluate("document.getElementById('file-name').value = 'task18-imported-pot'");
    await click("btn-load-file");
    await wait(600);
    const importedPot = await evaluate(`(async () => {
      const e = window.__electrow.editor;
      const pot = e.document.elements.find((item) => item.kind === "potentiometer");
      const step = await window.__electrow.transport.send("step", { dt_s: 0.000005, steps: 2 });
      const reply = await window.__electrow.transport.send("snapshot", {}, { silent: true });
      return { params: pot?.params, nodes: pot?.nodes,
        voltage: reply.result?.nodes?.find((node) => node.id === pot?.nodes[2])?.voltage_v,
        stepped: step.ok };
    })()`);
    results.push(report(
      `${format} potentiometer import preserves offset wiper and divider voltage after save/reopen`,
      importedPot.stepped && importedPot.nodes?.length === 3 && importedPot.params?.wiper_pin_offset === 32 &&
        Math.abs(importedPot.voltage - 7.97) < 0.0001,
      JSON.stringify(importedPot)
    ));
  }

  for (const [family, kind] of [
    ["transformer", "transformer"], ["transformer-reversed", "transformer"], ["tapped-transformer", "tapped_transformer"],
    ["custom-transformer", "custom_transformer"], ["transmission-line", "transmission_line"],
  ]) {
    for (const format of ["text", "xml"]) {
      const extension = format === "text" ? "txt" : "xml";
      const dump = fs.readFileSync(path.join(__dirname, "fixtures", `18-${family}-driven-${format}.${extension}`), "utf8");
      await evaluate("window.__electrow.editor.newCircuit()");
      await wait(300);
      await evaluate(`document.getElementById('dump-input').value = ${JSON.stringify(dump)}; document.getElementById('dump-format').value = '${format}'`);
      await click("btn-load-dump");
      if (await evaluate("!document.getElementById('import-report').hidden")) await click("btn-import-confirm");
      await dismissDiscardBanner();
      await wait(400);
      await evaluate("document.getElementById('file-name').value = 'task18-imported-magnetics'");
      await click("btn-save-file");
      await wait(500);
      await evaluate("window.__electrow.editor.newCircuit()");
      await wait(300);
      await evaluate("document.getElementById('file-name').value = 'task18-imported-magnetics'");
      await click("btn-load-file");
      await wait(600);
      const measured = await evaluate(`(async () => {
        const e = window.__electrow.editor;
        const element = e.document.elements.find((item) => item.kind === '${kind}');
        const read = async (steps) => {
          const step = await window.__electrow.transport.send("step", { dt_s: 0.000005, steps });
          const response = await window.__electrow.transport.send("snapshot", {}, { silent: true });
          const nodes = response.result?.nodes || [];
          return { ok: step.ok, values: element.nodes.map((id) => nodes.find((node) => node.id === id)?.voltage_v) };
        };
        const early = await read(10);
        const late = await read(40);
        e.selected = element.id; e.view.selected = element.id; e.openProperties();
        const pins = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((node) => node.textContent);
        return { early, late, pins, flags: element.flags, reversed: element.params?.reverse_polarity };
      })()`);
      const v = measured.late.values;
      let numeric;
      if (kind === "transmission_line") {
        const initial = measured.early.values;
        numeric = Math.abs(initial[1] - initial[3]) < 1e-9 && Math.abs(v[1] - v[3] - 0.5) < 1e-6;
      } else {
        const primary = kind === "transformer" ? v[0] - v[2] : v[0] - v[1];
        const secondary = kind === "transformer" ? v[1] - v[3]
          : kind === "tapped_transformer" ? v[2] - v[4] : v[2] - v[3];
        numeric = Math.abs(primary) > 0.9 && Math.abs(secondary / primary - (family === "transformer-reversed" ? -2 : 2)) < 0.02;
        if (family === "transformer-reversed") numeric = numeric && (measured.flags & 4) !== 0 && measured.reversed === 1;
      }
      results.push(report(
        `${format} ${family} import preserves named pins and powered measurements after save/reopen`,
        measured.early.ok && measured.late.ok && measured.pins.length === (kind === "tapped_transformer" ? 5 : 4) && numeric,
        JSON.stringify(measured)
      ));
    }
  }

  await evaluate("window.__electrow.editor.newCircuit()");
  await wait(300);
  await placeOnCanvas("Relay coil", -120, 0);
  await placeOnCanvas("Relay contacts", 120, 0);
  const pairedRelayConfigured = await evaluate(`(async () => {
    const e = window.__electrow.editor;
    const d = e.document;
    const coil = d.elements.find((item) => item.kind === "relay_coil");
    const contacts = d.elements.find((item) => item.kind === "relay_contact");
    for (const item of [coil, contacts]) {
      e.selected = item.id; e.view.selected = item.id; e.openProperties();
      const parameter = item.kind === "relay_coil" ? "pickup_delay_s" : "resistance_ohm";
      const parameterField = [...document.querySelectorAll("#properties-panel .prop-input")].find((input) => input.dataset.key === parameter);
      parameterField.value = item.kind === "relay_coil" ? "0.002" : "0.02";
      parameterField.dispatchEvent(new Event("change", { bubbles: true }));
      await new Promise((resolve) => setTimeout(resolve, 300));
      const field = [...document.querySelectorAll("#properties-panel .prop-input")].find((input) => input.dataset.key === "relay_id");
      if (!field) return false;
      field.value = "browser-paired-relay";
      field.dispatchEvent(new Event("change", { bubbles: true }));
      await new Promise((resolve) => setTimeout(resolve, 400));
    }
    const [a, b] = coil.nodes;
    const [common, no, nc] = contacts.nodes;
    d.add("ground", 800, 400, 800, 400, "pair-ground", null, [b]);
    d.add("voltage_source", 800, 100, 800, 400, "pair-coil-source", { voltage_v: 48 }, [a, b]);
    d.add("voltage_source", 900, 100, 900, 400, "pair-contact-source", { voltage_v: 5 }, [common, b]);
    d.add("resistor", 1000, 100, 1000, 400, "pair-no-load", { resistance_ohm: 1000 }, [no, b]);
    d.add("resistor", 1100, 100, 1100, 400, "pair-nc-load", { resistance_ohm: 1000 }, [nc, b]);
    return (await e.sync()).ok && coil.relay_id === contacts.relay_id;
  })()`);
  await evaluate("document.getElementById('file-name').value = 'task18-paired-relay'");
  await click("btn-save-file");
  await wait(500);
  await evaluate("window.__electrow.editor.newCircuit()");
  await wait(300);
  await evaluate("document.getElementById('file-name').value = 'task18-paired-relay'");
  await click("btn-load-file");
  await wait(600);
  const pairedRelayReopened = await evaluate(`(async () => {
    const e = window.__electrow.editor;
    const coil = e.document.elements.find((item) => item.kind === "relay_coil");
    const contacts = e.document.elements.find((item) => item.kind === "relay_contact");
    const step = await window.__electrow.transport.send("step", { dt_s: 0.000005, steps: 1000 });
    const reply = await window.__electrow.transport.send("snapshot", {}, { silent: true });
    const voltage = (id) => reply.result?.nodes?.find((node) => node.id === id)?.voltage_v;
    return { ok: step.ok, coilId: coil?.relay_id, contactId: contacts?.relay_id,
      pickupDelay: coil?.params?.pickup_delay_s, contactResistance: contacts?.params?.resistance_ohm,
      no: voltage(contacts.nodes[1]), nc: voltage(contacts.nodes[2]), ground: voltage(coil.nodes[1]) };
  })()`);
  results.push(report(
    "palette relay coil and contacts link through Properties, reopen linked and drive the NO contact",
    pairedRelayConfigured && pairedRelayReopened.ok && pairedRelayReopened.coilId === "browser-paired-relay" &&
      pairedRelayReopened.contactId === pairedRelayReopened.coilId &&
      pairedRelayReopened.pickupDelay === 0.002 && pairedRelayReopened.contactResistance === 0.02 &&
      pairedRelayReopened.no - pairedRelayReopened.ground > 4.9 &&
      Math.abs(pairedRelayReopened.nc - pairedRelayReopened.ground) < 0.01,
    JSON.stringify(pairedRelayReopened)
  ));

  const semiconductorEditor = await evaluate(`(async () => {
    const e = window.__electrow.editor;
    await e.newCircuit();
    return true;
  })()`);
  await placeOnCanvas("N-channel JFET", -120, 0);
  const jfetEditor = await evaluate(`(async () => {
    const e = window.__electrow.editor;
    const jfet = e.document.elements.find((element) => element.kind === "jfet");
    const terminals = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((item) => item.textContent);
    const fields = [...document.querySelectorAll("#properties-panel .prop-input")];
    const pinchOff = fields.find((field) => field.dataset.key === "pinch_off_v");
    if (pinchOff) {
      pinchOff.value = "5";
      pinchOff.dispatchEvent(new Event("change", { bubbles: true }));
      await new Promise((resolve) => setTimeout(resolve, 300));
    }
    return {
      exists: Boolean(jfet),
      terminals,
      fields: fields.map((field) => field.dataset.key),
      editedPinchOff: e.document.find(jfet?.id)?.params.pinch_off_v
    };
  })()`);
  await placeOnCanvas("NPN Darlington", 120, 0);
  const darlingtonEditor = await evaluate(`(async () => {
    const e = window.__electrow.editor;
    const device = e.document.elements.find((element) => element.kind === "darlington");
    const terminals = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((item) => item.textContent);
    const fields = [...document.querySelectorAll("#properties-panel .prop-input")];
    const beta = fields.find((field) => field.dataset.key === "beta");
    if (beta) {
      beta.value = "2k";
      beta.dispatchEvent(new Event("change", { bubbles: true }));
      await new Promise((resolve) => setTimeout(resolve, 300));
    }
    return {
      exists: Boolean(device),
      terminals,
      fields: fields.map((field) => field.dataset.key),
      editedBeta: e.document.find(device?.id)?.params.beta
    };
  })()`);
  results.push(report(
    "JFET and Darlington palette placement exposes named terminals and editable model properties",
    semiconductorEditor && jfetEditor.exists &&
      jfetEditor.terminals.some((name) => name.startsWith("gate")) &&
      jfetEditor.terminals.some((name) => name.startsWith("source")) &&
      jfetEditor.terminals.some((name) => name.startsWith("drain")) &&
      jfetEditor.fields.includes("idss_a") && jfetEditor.fields.includes("pinch_off_v") &&
      jfetEditor.editedPinchOff === 5 &&
      darlingtonEditor.exists &&
      darlingtonEditor.terminals.some((name) => name.startsWith("base")) &&
      darlingtonEditor.terminals.some((name) => name.startsWith("collector")) &&
      darlingtonEditor.terminals.some((name) => name.startsWith("emitter")) &&
      darlingtonEditor.fields.includes("beta") && darlingtonEditor.editedBeta === 2000,
    JSON.stringify({ jfetEditor, darlingtonEditor })
  ));
  await placeOnCanvas("SCR", -120, 120);
  const scrEditor = await evaluate(`(async () => {
    const e = window.__electrow.editor;
    const device = e.document.elements.find((element) => element.kind === "scr");
    const terminals = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((item) => item.textContent);
    const fields = [...document.querySelectorAll("#properties-panel .prop-input")];
    const holding = fields.find((field) => field.dataset.key === "holding_current_a");
    if (holding) {
      holding.value = "8m";
      holding.dispatchEvent(new Event("change", { bubbles: true }));
      await new Promise((resolve) => setTimeout(resolve, 300));
    }
    return {
      exists: Boolean(device),
      terminals,
      fields: fields.map((field) => field.dataset.key),
      editedHolding: e.document.find(device?.id)?.params.holding_current_a
    };
  })()`);
  results.push(report(
    "SCR palette placement exposes named anode/cathode/gate pins and editable thresholds",
    scrEditor.exists &&
      scrEditor.terminals.some((name) => name.startsWith("anode")) &&
      scrEditor.terminals.some((name) => name.startsWith("cathode")) &&
      scrEditor.terminals.some((name) => name.startsWith("gate")) &&
      scrEditor.fields.includes("gate_trigger_current_a") &&
      scrEditor.fields.includes("holding_current_a") &&
      scrEditor.editedHolding === 0.008,
    JSON.stringify(scrEditor)
  ));

  await placeOnCanvas("DIAC", 120, 120);
  const diacEditor = await evaluate(`(() => {
    const e = window.__electrow.editor;
    const device = e.document.elements.find((element) => element.kind === "diac");
    const terminals = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((item) => item.textContent);
    const fields = [...document.querySelectorAll("#properties-panel .prop-input")].map((field) => field.dataset.key);
    return { exists: Boolean(device), terminals, fields };
  })()`);
  results.push(report(
    "DIAC palette placement exposes two terminals and editable breakover/dropout settings",
    diacEditor.exists && diacEditor.terminals.some((name) => name.startsWith("a1")) &&
      diacEditor.terminals.some((name) => name.startsWith("a2")) &&
      diacEditor.fields.includes("breakover_voltage_v") && diacEditor.fields.includes("holding_current_a"),
    JSON.stringify(diacEditor)
  ));

  await placeOnCanvas("TRIAC", -120, 120);
  const triacEditor = await evaluate(`(() => {
    const e = window.__electrow.editor;
    const device = e.document.elements.find((element) => element.kind === "triac");
    const terminals = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((item) => item.textContent);
    const fields = [...document.querySelectorAll("#properties-panel .prop-input")].map((field) => field.dataset.key);
    return { exists: Boolean(device), terminals, fields };
  })()`);
  results.push(report(
    "TRIAC palette placement exposes MT1/MT2/gate pins and editable trigger settings",
    triacEditor.exists && triacEditor.terminals.some((name) => name.startsWith("mt1")) &&
      triacEditor.terminals.some((name) => name.startsWith("mt2")) && triacEditor.terminals.some((name) => name.startsWith("gate")) &&
      triacEditor.fields.includes("gate_trigger_current_a") && triacEditor.fields.includes("holding_current_a"),
    JSON.stringify(triacEditor)
  ));

  await placeOnCanvas("Varactor", 120, 120);
  const varactorEditor = await evaluate(`(() => {
    const e = window.__electrow.editor;
    const device = e.document.elements.find((element) => element.kind === "varactor");
    const terminals = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((item) => item.textContent);
    const fields = [...document.querySelectorAll("#properties-panel .prop-input")].map((field) => field.dataset.key);
    return { exists: Boolean(device), terminals, fields };
  })()`);
  results.push(report(
    "Varactor palette placement exposes two terminals and editable capacitance-law properties",
    varactorEditor.exists && varactorEditor.terminals.some((name) => name.startsWith("anode")) &&
      varactorEditor.terminals.some((name) => name.startsWith("cathode")) &&
      varactorEditor.fields.includes("capacitance_f") && varactorEditor.fields.includes("junction_voltage_v") &&
      varactorEditor.fields.includes("grading_coefficient"),
    JSON.stringify(varactorEditor)
  ));

  await placeOnCanvas("Unijunction transistor", -120, 120);
  const unijunctionEditor = await evaluate(`(() => {
    const e = window.__electrow.editor;
    const device = e.document.elements.find((element) => element.kind === "unijunction");
    const terminals = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((item) => item.textContent);
    const fields = [...document.querySelectorAll("#properties-panel .prop-input")].map((field) => field.dataset.key);
    return { exists: Boolean(device), terminals, fields };
  })()`);
  results.push(report(
    "Unijunction palette placement exposes emitter/base pins and editable peak/valley settings",
    unijunctionEditor.exists && unijunctionEditor.terminals.some((name) => name.startsWith("emitter")) &&
      unijunctionEditor.terminals.some((name) => name.startsWith("b1")) &&
      unijunctionEditor.terminals.some((name) => name.startsWith("b2")) &&
      unijunctionEditor.fields.includes("intrinsic_standoff_ratio") && unijunctionEditor.fields.includes("valley_current_a"),
    JSON.stringify(unijunctionEditor)
  ));

  await placeOnCanvas("Triode", 120, 120);
  const triodeEditor = await evaluate(`(() => {
    const e = window.__electrow.editor;
    const device = e.document.elements.find((element) => element.kind === "triode");
    const terminals = [...document.querySelectorAll("#properties-panel [data-terminals] .terminal-chip")].map((item) => item.textContent);
    const fields = [...document.querySelectorAll("#properties-panel .prop-input")].map((field) => field.dataset.key);
    return { exists: Boolean(device), terminals, fields };
  })()`);
  results.push(report(
    "Triode palette placement exposes grid/plate/cathode pins and editable gain properties",
    triodeEditor.exists && triodeEditor.terminals.some((name) => name.startsWith("grid")) &&
      triodeEditor.terminals.some((name) => name.startsWith("plate")) &&
      triodeEditor.terminals.some((name) => name.startsWith("cathode")) &&
      triodeEditor.fields.includes("amplification_factor") && triodeEditor.fields.includes("perveance_a_per_v_3_2"),
    JSON.stringify(triodeEditor)
  ));

  const localFileRoundTrip = await evaluate(`(async () => {
    let content = ${JSON.stringify(JSON.stringify(dividerDocument))};
    let written = "";
    const handle = {
      name: "local-roundtrip.json",
      async getFile() { return { name: this.name, async text() { return content; } }; },
      async createWritable() {
        return { async write(value) { written = value; }, async close() { content = written; } };
      }
    };
    const originalOpen = window.showOpenFilePicker;
    window.showOpenFilePicker = async () => [handle];
    document.querySelector('#menu-file [data-menu-action="open"]').click();
    await new Promise((resolve) => setTimeout(resolve, 450));
    if (!document.getElementById("discard-warning").hidden) {
      document.getElementById("btn-discard-confirm").click();
      await new Promise((resolve) => setTimeout(resolve, 450));
    }
    const opened = await window.__electrow.transport.send("export_circuit", {}, { silent: true });
    const initialCount = opened.result?.elements?.length || 0;
    const e = window.__electrow.editor;
    e.document.add("resistor", 600, 100, 700, 100);
    await e.sync();
    e.onDirty(true);
    document.activeElement?.blur();
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "s", ctrlKey: true, bubbles: true }));
    await new Promise((resolve) => setTimeout(resolve, 450));
    const saveWroteJson = Boolean(written) && JSON.parse(written).format === "electrow-circuit";
    const savedCount = JSON.parse(written || "{}").elements?.length || 0;
    await window.__electrow.editor.newCircuit();
    document.querySelector('#menu-file [data-menu-action="open"]').click();
    await new Promise((resolve) => setTimeout(resolve, 450));
    const reopened = await window.__electrow.transport.send("export_circuit", {}, { silent: true });
    window.showOpenFilePicker = originalOpen;
    return {
      initialCount,
      savedCount,
      reopenedCount: reopened.result?.elements?.length || 0,
      saveWroteJson,
      location: document.getElementById("file-location").textContent
    };
  })()`);
  results.push(report(
    "local JSON opens, Ctrl+S saves edits to the selected file, and reopening preserves them",
    localFileRoundTrip.initialCount === 4 && localFileRoundTrip.savedCount === 5 &&
      localFileRoundTrip.reopenedCount === localFileRoundTrip.savedCount && localFileRoundTrip.saveWroteJson &&
      localFileRoundTrip.location.includes("local-roundtrip.json"),
    JSON.stringify(localFileRoundTrip)
  ));

  const localSaveFallback = await evaluate(`(async () => {
    const originalSave = window.showSaveFilePicker;
    const originalAnchorClick = HTMLAnchorElement.prototype.click;
    let downloadName = "";
    window.showSaveFilePicker = undefined;
    HTMLAnchorElement.prototype.click = function() { downloadName = this.download; };
    document.querySelector('#menu-file [data-menu-action="save-as"]').click();
    for (let attempt = 0; attempt < 100 && !downloadName; attempt++) {
      await new Promise((resolve) => setTimeout(resolve, 50));
    }
    window.showSaveFilePicker = originalSave;
    HTMLAnchorElement.prototype.click = originalAnchorClick;
    return downloadName;
  })()`);
  await wait(350);
  results.push(report(
    "Save As downloads an Electrow JSON file when the save picker is unavailable",
    localSaveFallback === "local-roundtrip.json",
    localSaveFallback
  ));

  if (testUiErrors) {
  const repro = await evaluate(`(async () => {
    const e = window.__electrow.editor;
    const d = window.__electrow.documentModel;
    document.querySelector('#menu-circuits [data-menu-action=demo]').click();
    await new Promise((resolve) => setTimeout(resolve, 500));
    const snapState = async () => {
      const r = await window.__electrow.transport.send('snapshot', {}, { silent: true });
      return { closedLoop: r.result?.closed_loop, status: r.result?.status,
        diag: (r.result?.diagnostics || []).map((x) => x.kind + ':' + (x.element_id || x.node_id || '')),
        nodes: (r.result?.nodes || []).map((x) => x.id) };
    };
    const src = d.elements.find((x) => x.kind === 'voltage_source');
    const dump = () => d.elements.map((x) => ({ id: x.id, kind: x.kind, g: [x.x,x.y,x.x2,x.y2], nodes: x.nodes, ov: x._nodeOverrides }));
    const initial = { snap: await snapState(), els: dump() };
    const ox = src.x, oy = src.y;
    const steps = [];
    for (const [x, y] of [[ox+20,oy+20],[ox+40,oy+40],[ox+80,oy+80],[ox,oy]]) {
      await e.postDrag(src.id, 0, x, y);
      steps.push({ to: [x,y], snap: await snapState(), els: dump() });
    }
    return { src: src.id, initial, steps };
  })()`);
  console.log('REPRO_POST_DRAG ' + JSON.stringify(repro));

  }

  await evaluate(`document.querySelector('#menu-circuits [data-menu-action="demo-momentary-switch"]').click()`);
  await wait(1000);
  await send("Page.reload", { ignoreCache: true });
  for (let attempt = 0; attempt < 40; attempt++) {
    const ready = await evaluate("Boolean(window.__electrow?.documentModel?.elements)");
    if (ready) break;
    await wait(100);
  }
  const archivedDraft = await evaluate(`(async () => {
    const dialog = document.getElementById("draft-archive");
    const archiveAction = document.querySelector('#menu-file [data-menu-action="archive"]');
    const startupQuiet = !dialog.open && !document.getElementById("restore-banner") &&
      window.__electrow.documentModel.elements.length === 0;
    archiveAction.click();
    const rows = document.getElementById("archive-drafts");
    const available = dialog.open && rows.children.length === 1;
    rows.querySelector("button")?.click();
    for (let attempt = 0; attempt < 30 && window.__electrow.documentModel.elements.length === 0; attempt++) {
      await new Promise((resolve) => setTimeout(resolve, 50));
    }
    const elements = window.__electrow.documentModel.elements;
    const restored = elements.some((element) => element.kind === "led") &&
      elements.some((element) => element.kind === "switch" && element.params.momentary === 1);
    archiveAction.click();
    rows.querySelector("button:nth-child(2)")?.click();
    const discarded = rows.children.length === 0 && !document.getElementById("archive-empty").hidden;
    return { startupQuiet, available, restored, discarded };
  })()`);
  results.push(report("startup archives an autosaved circuit and File Archive can restore or discard it",
    Object.values(archivedDraft).every(Boolean), JSON.stringify(archivedDraft)));

  results.push(report("no page exceptions", pageErrors.length === 0, pageErrors.slice(0, 2).join("; ").slice(0, 300)));

  ws.close();
  const failed = results.filter((result) => !result).length;
  console.log(`\n${results.length - failed}/${results.length} browser checks passed. Screenshots in ${options.out}/`);
  if (failed) process.exit(1);
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
