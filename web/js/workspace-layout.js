const schematicRow = document.querySelector(".schematic-row");
const scopePanel = document.getElementById("scope-panel");
const expertPanels = document.getElementById("expert-panels");
const expertPanelsMenuItem = document.querySelector('[data-menu-action="toggle-expert-panels"]');

if (!schematicRow || !scopePanel || !expertPanels || !expertPanelsMenuItem) {
  throw new Error("Workspace layout elements are missing.");
}

schematicRow.after(scopePanel);

document.getElementById("menubar").addEventListener("click", (event) => {
  const menuItem = event.target.closest("[data-menu-action]");
  const action = menuItem?.dataset.menuAction;
  if (
    (action?.startsWith("focus-") && action !== "focus-schematic" && action !== "focus-scope") ||
    action === "toggle-export"
  ) {
    expertPanels.hidden = false;
    expertPanelsMenuItem.setAttribute("aria-checked", "true");
  }
}, true);
