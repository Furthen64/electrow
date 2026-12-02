# 003. Concurrent sync drops edits silently

**Status:** fixed
**Area:** web/js/editor.js, web/js/circuit.js

## Symptom
`onMove`/`onWire`/`onPlace` fire `document.sync()` without awaiting it. `sync()` early-returns `null` when `this.busy` is already true, so a back-to-back edit is dropped — the engine never sees it, `onDirty`/properties refresh is skipped, and there is no retry.

## Evidence
`web/js/editor.js` (`view.callbacks.onMove`, undo/redo, `onWire`, `onPlace`) call `this.sync()` without awaiting; `web/js/editor.js` (`sync`) bails out with `return null` while `this.busy`; `web/js/circuit.js` (`sync`) chains the second half asynchronously.

## Resolution
`Editor.sync()` now queues on a serial `_syncTail` (no edit is dropped; a missed edit re-runs the flush) instead of bailing when busy. Re-entrant calls (e.g. stale-recovery via `recoverFromStale()` → `loadFromDocument()` → `sync()`) run directly on the depth counter instead of chaining, so they cannot deadlock. Fire-and-forget callers get the real promise; errors are wrapped into a `{ok:false,error:{code:"sync_failed"}}` result so they can never become unhandled rejections. Gestures that refuse a second edit with "Another edit is in progress" (applyGeometryEdit, splitWireAt, postDrag, toggleSwitch, applyPropertyField, applyPreset) keep that behavior.

## Suggested fix (was)
Coalesce in-flight syncs (queue the latest document state and sync once busy clears) or await the sync chain; never silently drop an edit.

## Acceptance
Two rapid edits (e.g. drag then drop) leave the engine and the UI consistent; every edit is either synced or surfaced as a failure.
