# 13. Schematic editing and geometry

## Current behavior

The browser has single selection, whole-element drag, straight wires, pan/zoom and undo/redo. The document parser reads geometry and the importers use it to resolve connectivity. Engine export emits `geometry: None` for every element, and the editor auto-arranges all elements after loading. Browser moves regenerate nodes from snapped coordinates, which can change connections in an imported schematic whose displayed positions came from auto-layout.

## Work

- [ ] Preserve geometry and terminal identities through import, edits, JSON export and save/reopen. Define the shared mapping between symbol posts, displayed wire endpoints and circuit terminals. Keep older documents with omitted geometry usable.
- [ ] Add placement at the pointer with a preview, box and modifier selection, select all, group drag, duplicate, cut/copy/paste, and find by ID, kind or label. Give pasted elements fresh IDs and preserve their internal connections.
- [ ] Add drag-post, rotate, mirror and swap-terminal operations with stable polarity and named terminal mapping. Group a gesture into one undo action and keep selection and server state consistent on failure.
- [ ] Add routed wire segments, junctions, and wire splitting at a selected post. Define explicit behavior for a crossing without a junction. Follow up with row, column and whole-circuit drag modes.
- [ ] Fit and center on circuit bounds. Keep pan and zoom, with a keyboard path to common selection and placement operations.

## Acceptance checks

- [ ] Import a drawn circuit, move a portion, save, and reopen it. Assert both the canvas positions and the expected node connectivity.
- [ ] Duplicate a wired subgraph, undo, redo, then move and rotate a multi-post device. Verify internal connections, pin order and IDs.
- [ ] Compare a wire crossing without a junction to the same drawing with a junction using engine node voltages.

Electrow entry points are [circuit.js](../web/js/circuit.js), [editor.js](../web/js/editor.js), [renderer.js](../web/js/renderer.js) and [engine document export](../engine/src/lib.rs). CircuitJS behavior references include `MouseManager.java`, `CommandManager.java`, `Menus.java` and `RoutedWireElm.java`.
