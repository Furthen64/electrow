# Browser file-open acceptance

## Status

Manual acceptance passed on Chrome on Ubuntu 26.04. The user confirmed `.txt` and Electrow `.json` open, import/confirmation/cancellation behavior, native picker cancellation, and matching File menu / Ctrl+O behavior. The page now stays at its current scroll position when a file is selected.

The File menu implementation now uses the File System Access API when available and retains the `<input type="file">` fallback. Recheck both paths after this change; the browser harness mocks the picker APIs and cannot verify the native dialog itself.

## Acceptance pass

In a real browser:

1. Open a supported `.txt` circuit and an Electrow `.json` file through File > Open and Ctrl+O.
2. Confirm the Import panel is revealed and the preview shows the selected file's contents and detected format.
3. Confirm an import replaces the circuit, and canceling an import leaves the current circuit unchanged.
4. With unsaved edits, verify the existing discard confirmation appears before applying an import.
5. Cancel the native picker and confirm the current circuit remains unchanged.

No browser/OS-specific problems were reported in the initial pass.
