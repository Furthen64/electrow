# 13. Schematic editing and geometry

## Current behavior

The browser has multi-selection (box + modifier), group drag, duplicate, cut/copy/paste, find, rotate/mirror/swap-terminal, drag-post, straight and routed wires, pan/zoom (Pan tool), fit-to-circuit and undo/redo. Space activates Select. The document parser reads geometry and the importers use it to resolve connectivity. Browser moves used to regenerate nodes from snapped coordinates, which could change connections in an imported schematic whose displayed positions came from auto-layout.

## Sub-tasks

### 13.1 Geometry preservation and shared terminal mapping

Preserve geometry and terminal identities through import, edits, JSON export and save/reopen. Define the shared mapping between symbol posts, displayed wire endpoints and circuit terminals. Keep older documents with omitted geometry usable.

Work:

- [x] Engine export passes loaded geometry through instead of emitting `geometry: None`.
- [x] Browser load paths prefer element geometry over the auto-layout fallback.
- [x] Element moves keep connectivity stable instead of re-deriving nodes from coordinates.
- [x] Browser sync sends `geometry` on add/connect ops; engine stores it and clears it on remove.
- [x] Define and document the shared mapping: symbol posts → displayed wire endpoints → circuit terminals (naming, order, orientation), for 2-post and multi-post devices ([Docs/circuit-format.md](../Docs/circuit-format.md#shared-terminal-and-geometry-mapping-task-131)).
- [x] Verify the save/reopen round trip for a browser-drawn circuit (positions and connectivity survive), and keep older documents with omitted geometry usable (HTTP save → create → load → export test).
- [x] Keep terminal identities stable across edits, rotate/mirror, and pasted duplicates.

Acceptance checks:

- [x] Import a drawn circuit, move a portion, save, and reopen it. Assert both the canvas positions and the expected node connectivity (engine export + file round trip).

### 13.2 Selection, group drag, clipboard and find

Add box and modifier selection, select all, group drag, duplicate, cut/copy/paste, and find by ID, kind or label. Give pasted elements fresh IDs and preserve their internal connections.

Work:

- [x] Box selection with modifier (shift/ctrl) selection and select-all from the menubar or keyboard.
- [x] Group drag: drag any selected element and move the full selection.
- [x] Duplicate: duplicate a selection (fresh IDs, fresh node ids, internal connections preserved); cut/copy/paste: copy a selection and paste with fresh IDs while preserving internal connection structure. Keyboard: Ctrl+X / Ctrl+C / Ctrl+V; Edit menu; context menu.
- [x] Find by ID, kind or label (find prompt; selects and focuses the match). Ctrl+F or Edit → Find. Matches element ID, kind, user-facing kind label, and an optional element `label`/`name`; per-element labels arrive with Task 22.
- [x] One gesture, one undo action, for any of these operations.

Acceptance checks:

- [x] Duplicate a wired subgraph, undo, redo, then move and rotate a multi-post device. Verify internal connections, pin order and IDs. (tests/test_circuit.mjs + tests/browser_ui.cjs; paste/duplicate keyboard + Edit menu; multi-post rotate keeps pin order/polarity.)

### 13.3 Post manipulation and terminal operations

Add drag-post, rotate, mirror and swap-terminal operations with stable polarity and named terminal mapping. Group a gesture into one undo action and keep selection and server state consistent on failure.

Work:

- [x] Drag a terminal post, re-rendering the wire endpoints; snap to existing posts where possible. Wire endpoints sharing the post's node id follow; connectivity (node ids) unchanged. `pointercancel` aborts without committing.
- [x] Rotate and mirror a selected element (2-post devices and multi-post devices), keeping named terminals and polarity stable. Rotate 90° around element center (R); mirror horizontal (M) / vertical (Shift+M). Node order and pin-to-slot mapping untouched; grid-snapped. Edit menu + context menu. (Note: rendering of rotated multi-post symbols keeps the existing simplified post derivation; terminal identity/connectivity is stable.)
- [x] Swap-terminal: swap the two terminals of a 2-post element (and the correct pairings for multi-post devices: BJT collector↔emitter, MOSFET source↔drain, Vactrol LED pair + cell pair). Pin slots/names unchanged.
- [x] Each gesture is one undo action; on rejected or stale sync, roll back and keep selection/server state consistent.

### 13.4 Wires: routing, junctions and splitting

Add routed wire segments, junctions, and wire splitting at a selected post. Define explicit behavior for a crossing without a junction. Follow up with row, column and whole-circuit drag modes.

Work:

- [x] Routed wire segments (orthogonal routing between posts). "Routed wire" tool / `addWireWithJunctions(..., routed=true)`; an L-route is synthesized as two straight segments sharing a junction node (straight wires unchanged). `routeOrthogonal`.
- [x] Junctions: a wire meeting another wire, passing through a post, becomes one node; crossings without a junction stay disconnected. Wire endpoints snapped to a post reuse that node; an endpoint on a wire body splits it and shares a node; interior×interior crossings stay disconnected. (Engine additionally canonicalizes wire-merged nodes.)
- [x] Split a wire at a selected post into two wires. `splitWireAtPoint`, context menu "Split wire here", `S` on a selected wire (midpoint); one undo; shared node id; rollback on rejected sync.
- [x] Row, column and whole-circuit drag modes. `moveRow` / `moveColumn` / `moveAll`, drag-mode selection (Edit menu); one undo.

Acceptance checks:

- [x] Compare a wire crossing without a junction to the same drawing with a junction using engine node voltages. (tests/browser_ui.cjs: no-junction v:r=0 vs junction v:r=5 on a 5 V divider; tests/test_circuit_13_4.mjs connectivity.)

### 13.5 View: fit/center and keyboard path

Fit and center on circuit bounds. Keep pan and zoom, with a keyboard path to common selection and placement operations.

Work:

- [x] Fit/center on the circuit bounds (Reset view is the starting point). View → Fit to circuit; margins; zoom-capped.
- [x] Keyboard path for common selection, placement and edit operations (select-all Ctrl+A, duplicate Ctrl+Shift+D, delete, find Ctrl+F, cut/copy/paste, rotate R, mirror M/Shift+M, Space = Select, undo/redo). Palette placement itself remains click-based.

Electrow entry points are [circuit.js](../web/js/circuit.js), [editor.js](../web/js/editor.js) and [renderer.js](../web/js/renderer.js). CircuitJS behavior references include `MouseManager.java`, `CommandManager.java`, `Menus.java` and `RoutedWireElm.java`.
