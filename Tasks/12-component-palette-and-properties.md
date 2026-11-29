# 12. Component palette and properties

## Current behavior

The Rust registry defines 12 models with named terminals, defaults and validation. The canvas palette offers nine. BJT, MOSFET and Vactrol already have symbols and can be added from the manual Build circuit form, whose two node inputs cannot specify their full terminal assignments. The generic parameter editor omits diode `is_a` and `emission`, BJT `is_a`, `emission` and `pnp`, MOSFET `pnp`, and all six Vactrol parameters. The existing BJT presets already apply `beta` and `is_a`.

## Work

- [x] Expose Rust model metadata to the browser. Use it for terminal count and order, editable parameters, defaults and validation rules. Supply user-facing labels and units for each field.
- [x] Put NPN, PNP, NMOS, PMOS and Vactrol in the normal placement workflow. The polarity variants should select defaults on the existing models. Add terminal labels to placement previews and make all posts wireable.
- [x] Open a properties editor from a selected component, double-click or the schematic context menu. Show current values and support engineering units such as `4.7k` and `100 nF` with field-level validation. Retain the existing BJT presets and apply each preset as one edit.
- [x] Surface SPST state and on-resistance and support toggling the existing switch on the schematic. Keep press-and-hold behavior and new switch topologies in [Task 18](18-passive-components-switches-and-magnetics.md).
- [x] Make manual placement accept all terminal assignments or route it through the same placement workflow. Reflect acknowledged values in the UI and recover cleanly from stale revisions or rejected edits.

## Acceptance checks

- [x] Place and wire a PNP, a PMOS and a four-post Vactrol through the canvas. Verify terminal identity against the engine connections.
- [x] Set a diode emission coefficient and Vactrol time constant through properties. Check that invalid values are reported, valid edits survive save/reload, and a preset is one undo action.
- [x] Toggle an SPST while running and verify the engine current changes.

Electrow entry points are [models.rs](../engine/src/models.rs), [circuit.js](../web/js/circuit.js), [editor.js](../web/js/editor.js) and [index.html](../web/index.html). CircuitJS behavior references include `Menus.java`, `EditDialog.java`, `EditInfo.java` and `VactrolElm.java`.
