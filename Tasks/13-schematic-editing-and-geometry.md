# 13. Schematic editing and geometry

## Current behavior

The browser has single selection, whole-element drag, straight wires, pan/zoom and undo/redo. The document parser reads geometry and the importers use it to resolve connectivity. Browser moves used to regenerate nodes from snapped coordinates, which could change connections in an imported schematic whose displayed positions came from auto-layout.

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
- [ ] Keep terminal identities stable across edits, rotate/mirror, and pasted duplicates.

Acceptance checks:

- [x] Import a drawn circuit, move a portion, save, and reopen it. Assert both the canvas positions and the expected node connectivity (engine export + file round trip).

### 13.2 Selection, group drag, clipboard and find

Add box and modifier selection, select all, group drag, duplicate, cut/copy/paste, and find by ID, kind or label. Give pasted elements fresh IDs and preserve their internal connections.

Work:

- [x] Box selection with modifier (shift/ctrl) selection and select-all from the menubar or keyboard.
- [x] Group drag: drag any selected element and move the full selection.
- [x] Duplicate: duplicate a selection (fresh IDs, fresh node ids, internal connections preserved); cut/copy/paste: copy a selection and paste with fresh IDs while preserving internal connection structure (duplicate covers paste semantics; cut/copy/paste not yet wired).
- [ ] Find by ID, kind or label (e.g. a find-by-ID prompt); select and focus the match.
- [x] One gesture, one undo action, for any of these operations.

Acceptance checks:

- [ ] Duplicate a wired subgraph, undo, redo, then move and rotate a multi-post device. Verify internal connections, pin order and IDs.

### 13.3 Post manipulation and terminal operations

Add drag-post, rotate, mirror and swap-terminal operations with stable polarity and named terminal mapping. Group a gesture into one undo action and keep selection and server state consistent on failure.

Work:

- [ ] Drag a terminal post, re-rendering the wire endpoints; snap to existing posts where possible.
- [ ] Rotate and mirror a selected element (2-post devices and multi-post devices), keeping named terminals and polarity stable.
- [ ] Swap-terminal: swap the two terminals of a 2-post element (and the correct pairings for multi-post devices).
- [ ] Each gesture is one undo action; on rejected or stale sync, roll back and keep selection/server state consistent.

### 13.4 Wires: routing, junctions and splitting

Add routed wire segments, junctions, and wire splitting at a selected post. Define explicit behavior for a crossing without a junction. Follow up with row, column and whole-circuit drag modes.

Work:

- [ ] Routed wire segments (orthogonal routing between posts).
- [ ] Junctions: a wire meeting another wire, passing through a post, becomes one node; crossings without a junction stay disconnected.
- [ ] Split a wire at a selected post into two wires.
- [ ] Row, column and whole-circuit drag modes.

Acceptance checks:

- [ ] Compare a wire crossing without a junction to the same drawing with a junction using engine node voltages.

### 13.5 View: fit/center and keyboard path

Fit and center on circuit bounds. Keep pan and zoom, with a keyboard path to common selection and placement operations.

Work:

- [ ] Fit/center on the circuit bounds (Reset view is the starting point).
- [ ] Keyboard path for common selection, placement and edit operations (e.g. select-all, duplicate, delete, find).

Electrow entry points are [circuit.js](../web/js/circuit.js), [editor.js](../web/js/editor.js) and [renderer.js](../web/js/renderer.js). CircuitJS behavior references include `MouseManager.java`, `CommandManager.java`, `Menus.java` and `RoutedWireElm.java`.
