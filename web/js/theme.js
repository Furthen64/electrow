// Theme system: CSS custom properties + canvas color sync.
import { COLORS } from "./symbols.js";

export const THEMES = ["dark", "light", "midnight", "midnight-ember", "midnight-frost", "high-contrast"];
export const DEFAULT_THEME = "dark";
const STORAGE_KEY = "electrow.theme";

export function cssVar(name, fallback = "") {
  if (typeof document === "undefined") return fallback;
  const value = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  return value || fallback;
}

// Canvas-oriented slice of the active theme.
export function canvasTheme() {
  return {
    bg: cssVar("--canvas-bg", "#0a0e13"),
    border: cssVar("--canvas-border", "#283444"),
    grid: cssVar("--grid", "#202a36"),
    accent: cssVar("--accent", "#4f9dff"),
    node: cssVar("--node", "#dbe6f4"),
    muted: cssVar("--muted", "#7f8fa4"),
    label: cssVar("--label", "#c7d3e2"),
    current: cssVar("--current", "#6ee7ff"),
    warn: cssVar("--warn", "#ffd166"),
    wire: cssVar("--wire", "#93a4bb"),
    lead: cssVar("--lead", "#8fa2b8"),
    selectionGlow: cssVar("--selection-glow", "rgba(79,157,255,0.12)"),
  };
}

export function currentTheme() {
  if (typeof document === "undefined") return DEFAULT_THEME;
  return document.documentElement.dataset.theme || DEFAULT_THEME;
}

export function applyTheme(name) {
  const theme = THEMES.includes(name) ? name : DEFAULT_THEME;
  if (typeof document !== "undefined") document.documentElement.dataset.theme = theme;
  try { localStorage.setItem(STORAGE_KEY, theme); } catch (_) {}
  syncCanvasColors();
  if (typeof window !== "undefined") {
    window.dispatchEvent(new CustomEvent("electrow:theme", { detail: { theme } }));
  }
  return theme;
}

// Reflect theme into symbols.js COLORS (wire + leads at minimum).
export function syncCanvasColors() {
  const t = canvasTheme();
  COLORS.wire = t.wire;
  COLORS.switch = cssVar("--symbol-switch", COLORS.switch);
  COLORS.ground = cssVar("--symbol-ground", COLORS.ground);
}

export function initTheme() {
  let stored = null;
  try { stored = localStorage.getItem(STORAGE_KEY); } catch (_) {}
  return applyTheme(stored || DEFAULT_THEME);
}

export function bindThemeSelector(selectId = "theme-select") {
  const select = typeof document !== "undefined" ? document.getElementById(selectId) : null;
  if (!select) return;
  select.value = currentTheme();
  select.addEventListener("change", () => applyTheme(select.value));
  window.addEventListener("electrow:theme", (event) => { select.value = event.detail.theme; });
}
