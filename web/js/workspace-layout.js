const schematicRow = document.querySelector(".schematic-row");
const scopePanel = document.getElementById("scope-panel");
const expertPanels = document.getElementById("expert-panels");
const expertPanelsMenuItem = document.querySelector('[data-menu-action="toggle-expert-panels"]');
const workspaceSidebar = document.querySelector(".workspace-sidebar");
const propertiesPanel = document.getElementById("properties-panel");
const menubar = document.getElementById("menubar");
const topbarMenus = document.getElementById("topbar-menus");

if (
  !schematicRow || !scopePanel || !expertPanels || !expertPanelsMenuItem ||
  !workspaceSidebar || !propertiesPanel || !menubar || !topbarMenus
) {
  throw new Error("Workspace layout elements are missing.");
}

schematicRow.after(scopePanel);
workspaceSidebar.append(propertiesPanel);
topbarMenus.append(...menubar.querySelectorAll(".menu"));
menubar.hidden = true;

document.addEventListener("click", (event) => {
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
