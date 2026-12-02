# 002. Menubar null dereference in bindMenus

**Status:** fixed
**Area:** web/app.js

## Symptom
`bindMenus()` dereferenced `#menubar` unconditionally, and the Esc/click handlers inside it closed menus via `menubar.contains(...)`. If the markup ever drifts, the keydown handler would throw on every Escape.

## Evidence
`web/app.js` (`bindMenus`) assumed `#menubar` exists.

## Resolution
Early return when `#menubar` is missing.
