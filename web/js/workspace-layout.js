const schematicRow = document.querySelector(".schematic-row");
const scopePanel = document.getElementById("scope-panel");
const expertPanels = document.getElementById("expert-panels");
const expertPanelsMenuItem = document.querySelector('[data-menu-action="toggle-expert-panels"]');
const workspaceSidebar = document.querySelector(".workspace-sidebar");
const propertiesPanel = document.getElementById("properties-panel");
const menubar = document.getElementById("menubar");
const topbarMenus = document.getElementById("topbar-menus");
const workspaceControlsDock = document.getElementById("workspace-controls-dock");
const workspaceScopeDock = document.getElementById("workspace-scope-dock");
const controlsSize = document.getElementById("workspace-controls-size");
const controlsSizeLabel = document.getElementById("workspace-controls-size-label");
const scopeSize = document.getElementById("workspace-scope-size");
const templateList = document.getElementById("workspace-template-list");
const templateName = document.getElementById("workspace-template-name");
const templateLoad = document.getElementById("workspace-template-load");
const templateSave = document.getElementById("workspace-template-save");
const templateDelete = document.getElementById("workspace-template-delete");
const layoutStatus = document.getElementById("workspace-layout-status");
const main = document.querySelector("main.grid");

if (
  !schematicRow || !scopePanel || !expertPanels || !expertPanelsMenuItem ||
  !workspaceSidebar || !propertiesPanel || !menubar || !topbarMenus ||
  !workspaceControlsDock || !workspaceScopeDock || !controlsSize ||
  !controlsSizeLabel || !scopeSize || !templateList || !templateName ||
  !templateLoad || !templateSave || !templateDelete || !layoutStatus || !main
) {
  throw new Error("Workspace layout elements are missing.");
}

const STORAGE_KEY = "electrow.workspace-layouts.v1";
const MAX_TEMPLATES = 20;
const DEFAULT_LAYOUT = {
  controlsDock: "right",
  scopeDock: "bottom",
  sidebarWidth: 320,
  sidebarHeight: 320,
  scopeHeight: 280,
};
const workspaceBottomDock = document.createElement("div");
workspaceBottomDock.id = "workspace-bottom-dock";
workspaceBottomDock.className = "workspace-bottom-dock";
const scopeDivider = document.createElement("div");
scopeDivider.id = "circuit-scope-divider";
scopeDivider.tabIndex = 0;
scopeDivider.setAttribute("role", "separator");
scopeDivider.setAttribute("aria-label", "Oscilloscope height");
scopeDivider.setAttribute("aria-orientation", "horizontal");
scopeDivider.setAttribute("aria-controls", scopePanel.id);

schematicRow.after(scopeDivider, scopePanel);
workspaceSidebar.append(propertiesPanel);
topbarMenus.append(...menubar.querySelectorAll(".menu"));
menubar.hidden = true;

function ensureBottomDock() {
  if (!workspaceBottomDock.isConnected) scopeDivider.after(workspaceBottomDock);
}

function removeEmptyBottomDock() {
  if (!workspaceBottomDock.childElementCount) workspaceBottomDock.remove();
}

function setStatus(message) {
  layoutStatus.textContent = message;
}

function clamp(value, minimum, maximum) {
  return Math.min(Math.max(minimum, value), Math.max(minimum, maximum));
}

function clampToViewport(candidate) {
  const width = window.innerWidth || document.documentElement.clientWidth || 1024;
  const height = window.innerHeight || document.documentElement.clientHeight || 768;
  const minSidebarWidth = Math.min(260, Math.max(180, width - 420));
  const maxSidebarWidth = Math.max(minSidebarWidth, Math.min(540, width * 0.42, width - 420));
  const maxPanelHeight = Math.max(220, Math.min(600, height * 0.55));
  return {
    controlsDock: candidate.controlsDock,
    scopeDock: candidate.scopeDock,
    sidebarWidth: clamp(candidate.sidebarWidth, minSidebarWidth, maxSidebarWidth),
    sidebarHeight: clamp(candidate.sidebarHeight, 220, maxPanelHeight),
    scopeHeight: clamp(candidate.scopeHeight, 200, maxPanelHeight),
  };
}

function normalizeLayout(candidate) {
  if (!candidate || typeof candidate !== "object" || Array.isArray(candidate)) {
    return { ...DEFAULT_LAYOUT };
  }
  const numberOrDefault = (value, fallback) =>
    typeof value === "number" && Number.isFinite(value) ? value : fallback;
  return {
    controlsDock: candidate.controlsDock === "bottom" ? "bottom" : "right",
    scopeDock: candidate.scopeDock === "right" ? "right" : "bottom",
    sidebarWidth: clamp(numberOrDefault(candidate.sidebarWidth, DEFAULT_LAYOUT.sidebarWidth), 180, 1200),
    sidebarHeight: clamp(numberOrDefault(candidate.sidebarHeight, DEFAULT_LAYOUT.sidebarHeight), 220, 1200),
    scopeHeight: clamp(numberOrDefault(candidate.scopeHeight, DEFAULT_LAYOUT.scopeHeight), 200, 1200),
  };
}

function readStoredTemplates() {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return { templates: [], activeName: "" };
    const data = JSON.parse(raw);
    if (!data || data.version !== 1 || !Array.isArray(data.templates)) {
      setStatus("Saved workspace layouts are invalid; using the default layout.");
      return { templates: [], activeName: "" };
    }
    const templates = [];
    for (const entry of data.templates) {
      if (
        !entry || typeof entry.name !== "string" ||
        !entry.name.trim() || entry.name.trim().length > 48
      ) continue;
      templates.push({ name: entry.name.trim(), layout: normalizeLayout(entry.layout) });
      if (templates.length === MAX_TEMPLATES) break;
    }
    const activeName = templates.some((entry) => entry.name === data.activeName)
      ? data.activeName
      : "";
    return { templates, activeName };
  } catch (error) {
    const reason = error instanceof Error ? error.message : String(error);
    setStatus(`Saved workspace layouts could not be read: ${reason}`);
    return { templates: [], activeName: "" };
  }
}

let savedTemplates = readStoredTemplates();
let layout = { ...DEFAULT_LAYOUT };

function persistTemplates() {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify({
      version: 1,
      activeName: savedTemplates.activeName,
      templates: savedTemplates.templates,
    }));
    return true;
  } catch (error) {
    const reason = error instanceof Error ? error.message : String(error);
    setStatus(`Workspace layout could not be saved: ${reason}`);
    return false;
  }
}

function updateSizeControls(displayLayout = layout) {
  const controlsIsRight = layout.controlsDock === "right";
  controlsSizeLabel.firstChild.textContent = controlsIsRight ? "Controls width " : "Controls height ";
  controlsSize.min = controlsIsRight ? "260" : "220";
  controlsSize.max = controlsIsRight ? "520" : "600";
  controlsSize.value = String(Math.round(
    controlsIsRight ? displayLayout.sidebarWidth : displayLayout.sidebarHeight
  ));
  scopeSize.value = String(Math.round(displayLayout.scopeHeight));
}

function applyCssSizes() {
  const displayLayout = clampToViewport(layout);
  document.documentElement.style.setProperty(
    "--workspace-sidebar-width",
    `${Math.round(displayLayout.sidebarWidth)}px`
  );
  document.documentElement.style.setProperty(
    "--workspace-sidebar-height",
    `${Math.round(displayLayout.sidebarHeight)}px`
  );
  document.documentElement.style.setProperty(
    "--workspace-scope-height",
    `${Math.round(displayLayout.scopeHeight)}px`
  );
  scopeDivider.setAttribute("aria-valuemin", scopeSize.min);
  scopeDivider.setAttribute("aria-valuemax", String(Math.round(maxScopeHeight())));
  scopeDivider.setAttribute("aria-valuenow", String(Math.round(displayLayout.scopeHeight)));
  updateSizeControls(displayLayout);
}

function applyLayout(candidate) {
  layout = normalizeLayout(candidate);
  workspaceControlsDock.value = layout.controlsDock;
  workspaceScopeDock.value = layout.scopeDock;
  workspaceSidebar.classList.toggle("docked-bottom", layout.controlsDock === "bottom");
  if (layout.controlsDock === "right") {
    schematicRow.append(workspaceSidebar);
  } else {
    ensureBottomDock();
    workspaceBottomDock.prepend(workspaceSidebar);
  }
  if (layout.scopeDock === "right") {
    workspaceSidebar.append(scopePanel);
  } else if (layout.controlsDock === "bottom") {
    ensureBottomDock();
    workspaceBottomDock.append(scopePanel);
  } else {
    scopeDivider.after(scopePanel);
  }
  removeEmptyBottomDock();
  applyCssSizes();
}

function renderTemplateList(selectedName = savedTemplates.activeName) {
  templateList.replaceChildren();
  const prompt = document.createElement("option");
  prompt.value = "";
  prompt.textContent = savedTemplates.templates.length
    ? "Choose a saved layout…"
    : "No saved templates";
  templateList.append(prompt);
  for (const template of savedTemplates.templates) {
    const option = document.createElement("option");
    option.value = template.name;
    option.textContent = template.name;
    templateList.append(option);
  }
  templateList.value = selectedName;
  const hasSelection = Boolean(templateList.value);
  templateLoad.disabled = !hasSelection;
  templateDelete.disabled = !hasSelection;
}

function readCurrentLayout() {
  const updated = { ...layout };
  const sidebarRect = workspaceSidebar.getBoundingClientRect();
  const scopeRect = scopePanel.getBoundingClientRect();
  if (layout.controlsDock === "right") {
    updated.sidebarWidth = sidebarRect.width;
  } else {
    updated.sidebarHeight = sidebarRect.height;
  }
  // A hidden scope reports a zero rect; keep the previously saved height.
  if (!scopePanel.hidden) updated.scopeHeight = scopeRect.height;
  return normalizeLayout(updated);
}

function saveCurrentTemplate() {
  const name = templateName.value.trim().replace(/\s+/g, " ");
  if (!name) {
    setStatus("Enter a name for this workspace template.");
    templateName.focus();
    return;
  }
  if (name.length > 48) {
    setStatus("Template names must be 48 characters or fewer.");
    return;
  }
  const currentLayout = readCurrentLayout();
  const existingIndex = savedTemplates.templates.findIndex(
    (template) => template.name.toLowerCase() === name.toLowerCase()
  );
  if (existingIndex < 0 && savedTemplates.templates.length >= MAX_TEMPLATES) {
    setStatus(`You can save up to ${MAX_TEMPLATES} templates; delete one before adding another.`);
    return;
  }
  const template = { name, layout: currentLayout };
  if (existingIndex < 0) savedTemplates.templates.push(template);
  else savedTemplates.templates[existingIndex] = template;
  savedTemplates.activeName = name;
  renderTemplateList(name);
  if (persistTemplates()) setStatus(`Saved workspace template “${name}”.`);
}

function loadSelectedTemplate() {
  const name = templateList.value;
  const template = savedTemplates.templates.find((entry) => entry.name === name);
  if (!template) {
    setStatus("Choose a saved workspace template first.");
    return;
  }
  applyLayout(template.layout);
  savedTemplates.activeName = template.name;
  renderTemplateList(template.name);
  if (persistTemplates()) setStatus(`Loaded workspace template “${template.name}”.`);
}

function deleteSelectedTemplate() {
  const name = templateList.value;
  if (!name) {
    setStatus("Choose a saved workspace template to delete.");
    return;
  }
  savedTemplates.templates = savedTemplates.templates.filter((entry) => entry.name !== name);
  if (savedTemplates.activeName === name) savedTemplates.activeName = "";
  renderTemplateList();
  if (persistTemplates()) setStatus(`Deleted workspace template “${name}”.`);
}

function updateDockChoices() {
  const controlsDock = workspaceControlsDock.value;
  const scopeDock = workspaceScopeDock.value;
  layout = {
    ...layout,
    controlsDock,
    scopeDock,
    scopeHeight: Number(scopeSize.value),
  };
  applyLayout(layout);
  savedTemplates.activeName = "";
  renderTemplateList("");
  setStatus("Custom layout; save it as a template to keep it.");
}

function updateControlSize() {
  const size = Number(controlsSize.value);
  if (layout.controlsDock === "right") layout.sidebarWidth = size;
  else layout.sidebarHeight = size;
  applyCssSizes();
  setStatus("Resized layout; save it as a template to keep it.");
}

function updateScopeSize() {
  layout.scopeHeight = Number(scopeSize.value);
  applyCssSizes();
  setStatus("Resized layout; save it as a template to keep it.");
}

function maxScopeHeight() {
  const viewportLimit = clampToViewport({ ...layout, scopeHeight: Number(scopeSize.max) }).scopeHeight;
  if (!scopeDivider.getClientRects().length) return viewportLimit;
  const schematicMinimum = parseFloat(getComputedStyle(schematicRow).minHeight);
  const splitLimit = scopePanel.getBoundingClientRect().height +
    schematicRow.getBoundingClientRect().height - schematicMinimum;
  return Math.min(viewportLimit, splitLimit);
}

function resizeScopeFromDivider(height) {
  layout.scopeHeight = clamp(height, Number(scopeSize.min), maxScopeHeight());
  applyCssSizes();
}

let scopeDrag = null;
scopeDivider.addEventListener("pointerdown", (event) => {
  if (event.button !== 0 || scopeDrag) return;
  scopeDrag = {
    pointerId: event.pointerId,
    startY: event.clientY,
    startHeight: scopePanel.getBoundingClientRect().height,
  };
  scopeDivider.setPointerCapture(event.pointerId);
});
scopeDivider.addEventListener("pointermove", (event) => {
  if (event.pointerId !== scopeDrag?.pointerId) return;
  resizeScopeFromDivider(scopeDrag.startHeight + scopeDrag.startY - event.clientY);
});
scopeDivider.addEventListener("lostpointercapture", (event) => {
  if (event.pointerId !== scopeDrag?.pointerId) return;
  scopeDrag = null;
  setStatus("Resized layout; save it as a template to keep it.");
});
scopeDivider.addEventListener("keydown", (event) => {
  const height = scopePanel.getBoundingClientRect().height;
  const step = Number(scopeSize.step);
  const heights = {
    ArrowUp: height + step,
    ArrowDown: height - step,
    Home: Number(scopeSize.min),
    End: maxScopeHeight(),
  };
  if (!Object.hasOwn(heights, event.key)) return;
  event.preventDefault();
  event.stopPropagation();
  resizeScopeFromDivider(heights[event.key]);
  setStatus("Resized layout; save it as a template to keep it.");
});

function captureNativeResize() {
  const measured = readCurrentLayout();
  const changed = Math.abs(measured.sidebarWidth - layout.sidebarWidth) > 3 ||
    Math.abs(measured.sidebarHeight - layout.sidebarHeight) > 3 ||
    Math.abs(measured.scopeHeight - layout.scopeHeight) > 3;
  if (!changed) return;
  layout = measured;
  applyCssSizes();
  setStatus("Resized layout; save it as a template to keep it.");
}

templateList.addEventListener("change", () => {
  const selected = templateList.value;
  templateLoad.disabled = !selected;
  templateDelete.disabled = !selected;
});
workspaceControlsDock.addEventListener("change", updateDockChoices);
workspaceScopeDock.addEventListener("change", updateDockChoices);
controlsSize.addEventListener("input", updateControlSize);
scopeSize.addEventListener("input", updateScopeSize);
templateSave.addEventListener("click", saveCurrentTemplate);
templateLoad.addEventListener("click", loadSelectedTemplate);
templateDelete.addEventListener("click", deleteSelectedTemplate);
document.addEventListener("pointerup", () => requestAnimationFrame(captureNativeResize), true);

let resizeFrame = 0;
window.addEventListener("resize", () => {
  cancelAnimationFrame(resizeFrame);
  resizeFrame = requestAnimationFrame(applyCssSizes);
});

renderTemplateList();
const activeTemplate = savedTemplates.templates.find(
  (template) => template.name === savedTemplates.activeName
);
applyLayout(activeTemplate?.layout ?? DEFAULT_LAYOUT);

document.addEventListener("click", (event) => {
  if (!(event.target instanceof Element)) return;
  const action = event.target.closest("[data-menu-action]")?.dataset.menuAction;
  if (
    (action?.startsWith("focus-") && action !== "focus-schematic" && action !== "focus-scope") ||
    action === "toggle-export"
  ) {
    expertPanels.hidden = false;
    expertPanelsMenuItem.setAttribute("aria-checked", "true");
  }
}, true);
