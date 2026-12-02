# 001. ID collision after loading a circuit

**Status:** fixed
**Area:** web/js/circuit.js

## Symptom
Loading a circuit file whose elements use ids past the loaded count (e.g. a single element `d9`) generated the next element id from `elements.length + 1` instead of the max numeric id. `add()` then silently returned `null` against the existing `d9` and the UI showed "Placement failed".

## Evidence
`web/js/circuit.js` (`loadElements`) used `this.nextId = Math.max(this.nextId, elements.length + 1)`.
Repro (node, CircuitDocument): load `d9`, then `add()` → `d2`…`d8` attempted, failed on the existing `d9`.

## Resolution
`loadElements` now parses `^d(\d+)$` ids and sets `nextId = max(maxId + 1, elements.length + 1)`. Repro now yields `d10`.
