# File menu Save/Open consistency

## Status

Implemented after the initial browser file-open acceptance pass. Recheck the native picker and save flows in Chrome after this change.

## Problem

File > Open now browses local files and previews them for import. File > Save still uses Electrow's named backend-file workflow, which requires a name in the Import/Export expert panel. The two menu actions therefore look like one file workflow but behave differently.

## Scope

Choose and implement a clear user-facing model for opening, saving, and saving as circuits. Prefer a browser-first local-file workflow for the File menu, with the existing named circuit library clearly distinguished as a separate feature. Define how Save behaves after opening or importing a file, and provide a fallback for browsers without save-file-picker support.

## Acceptance criteria

- File > Open, Save, and Save As are usable without first revealing Expert Panels or entering a hidden filename.
- The UI makes it clear whether a circuit is a local file or an entry in Electrow's saved circuit library.
- Opening a supported local file, editing it, saving, and reopening it preserves the circuit.
- Existing backend library actions remain available and are not confused with browser file actions.
- Browser tests cover the supported save path and the fallback.

## Implementation notes

File menu Open and Save As use the File System Access API where available. Opening an Electrow JSON file retains its file handle, so Ctrl+S writes edits back to that file. Opening text/XML files or using the file-input fallback makes Save open Save As, which writes Electrow JSON. Browsers without `showSaveFilePicker` download a JSON file instead. The current file location is shown in the header. Named backend circuits remain under the separately labeled Circuit library panel; the File menu has a shortcut to that panel.

The browser harness now covers opening through the native-picker API and file-input fallback, a local JSON edit/save/reopen round trip, and the download fallback. Native OS dialog behavior still needs a manual check.
