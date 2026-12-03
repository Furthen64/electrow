# Task 02 — Architecture and interface contracts

Status: complete (2026-11-26). Depends on [Task 01](reference-analysis.md). Machine-readable contract: [interface-schema.json](interface-schema.json). Verification script: [`tests/smoke.py`](../tests/smoke.py).

This document freezes the boundaries, transport and data contracts for the first implementation slice. Task 03 has since added a dense MNA solver (topology, stamping, LU, trapezoidal transients, diode iteration); see [solver-algorithms.md](solver-algorithms.md) and [numerical-validation.md](numerical-validation.md). The interface contract below is unchanged.

## 1. Decisions at a glance

| Decision | Choice | Alternative rejected |
|---|---|---|
| Rust/Python boundary | Persistent Rust worker process with newline-delimited JSON over stdin/stdout | PyO3/maturin extension (not implemented) |
| Python HTTP layer | `http.server.ThreadingHTTPServer`, stdlib only; loopback bind by default, explicit LAN opt-in | Third-party framework + WebSocket server |
| Browser | Static HTML/CSS/vanilla JS; snapshot pull via `POST /api/command` (`cmd: "snapshot"`) while running | Heavy frontend framework / persistent socket in MVP |
| Wire format | Versioned JSON envelopes, `v: 1` | Unversioned line protocol (previous scaffold) |
| Edit safety | Monotonic `revision`, `base_revision` required for edits, stale edits rejected | Last-write-wins mutation |
| Frame safety | Monotonic `sequence`, consumers drop `sequence <= last seen` | Applying every queued snapshot |
| Rust dependencies | None (small local JSON parser/serializer) | `serde`/`serde_json` (deferred) |

Only one bridge is implemented. PyO3 is documented as a rejected alternative, not partially built.

## 2. Ownership diagram

```mermaid
flowchart LR
    subgraph Browser["Browser (HTML/CSS/vanilla JS)"]
        UI["schematic presentation<br/>pointer/keyboard interactions<br/>display cache: last revision + sequence"]
    end
    subgraph Python["Python backend (stdlib http.server)"]
        HTTP["local HTTP host<br/>session lifecycle<br/>file operations<br/>transport + validation"]
    end
    subgraph Rust["Rust engine (worker process)"]
        ENGINE["circuit topology<br/>component parameters + state<br/>matrix assembly + solve<br/>simulation time<br/>measurement samples"]
    end
    UI -->|"POST /api/command (JSON envelope)"| HTTP
    HTTP -->|"NDJSON request on stdin"| ENGINE
    ENGINE -->|"NDJSON response on stdout"| HTTP
    HTTP -->|"JSON result / error"| UI
    UI -->|"GET /api/snapshot (pull)"| HTTP
    HTTP -.->|"static assets"| UI
```

```mermaid
sequenceDiagram
    participant B as Browser
    participant P as Python backend
    participant R as Rust worker
    B->>P: POST /api/command {v,id,cmd:topology_edit,args}
    P->>P: validate envelope, Host/Origin, size
    P->>R: one NDJSON line, lock held
    R->>R: apply edit at step boundary, revision++, sequence++
    R-->>P: {v,id,ok:true,result:ack}
    P-->>B: 200 {v,id,ok:true,result:ack}
    B->>P: GET /api/snapshot
    P->>R: NDJSON snapshot request
    R-->>P: snapshot with simulation_time_s, revision, sequence
    P-->>B: 200 snapshot
    B->>B: drop stale frames, display current snapshot
```

### Ownership rules

| State | Owner | Notes |
|---|---|---|
| Circuit topology, element IDs, node IDs, parameters, dynamic model state | Rust `Engine` | Single writable copy; Python/browser only hold IDs and display values |
| Matrix, RHS, LU factors, iteration counters, `t`, `timeStep` | Rust (dense solver implemented in Task 03) | Never serialized into Python state |
| Revision counter, snapshot sequence counter | Rust | Authoritative; Python/browser cache them only for validation |
| Session lifecycle, worker process, request ids, file paths | Python | One session per worker process |
| Last applied revision/sequence, camera/zoom, widget state | Browser | Display cache; never authoritative |
| Wall-clock frame cadence | Browser/Python | Python driver ticks every 16 ms while `running`, issuing bounded `step` commands; browser polls snapshots every 50 ms. Neither cadence is physics time. |

**No duplicate solver state.** Python does not recompute voltages or currents; JavaScript does not solve circuits. Task 01 showed the reference solvers own `nodeVoltages`, `circuitMatrix`, `circuitNonLinear` and `t` inside `CirSim`/`SimulationManager`; the Rust engine will own the equivalents.

## 3. Rust/Python boundary rationale

The Task 01 analysis found a coarse-grained seam: `SimulationManager.analyzeCircuit → preStampCircuit → stampCircuit → runCircuit → onTimeStep`. Those are whole-circuit operations, so a process boundary costs one message per user action or display snapshot, not one message per matrix stamp.

| Criterion | Persistent worker (chosen) | PyO3/maturin extension |
|---|---|---|
| GIL release | Not applicable; Python blocks on `readline` while Rust runs in its own process | Requires explicit `py.allow_threads` around every long call |
| Cancellation | Terminate the process; session dies cleanly and can be restarted | Hard to interrupt a running native call safely |
| Crash isolation | Worker crash becomes `503 engine_unavailable`; HTTP server survives | Native panic can take down the interpreter |
| Build complexity | `cargo build` produces one executable; no Python ABI matching | Needs maturin, per-version wheels, ABI management |
| Data copies | One JSON encode/decode per command and snapshot; payloads are small (IDs, scalars, bounded sample arrays) | Zero-copy possible in principle, but requires careful ownership/GIL discipline |
| Debuggability | Protocol is inspectable line-by-line; worker can be run standalone | Requires native debugging tooling |

Trade-off accepted: per-message JSON overhead and process startup. This is acceptable while snapshots are pulled at UI cadence and edits are rare. If profiling (Task 09) shows the boundary dominates, a PyO3 extension can replace the worker behind the same command schema; the schema, not the transport, is the stable contract.

## 4. Transport and concurrency

- Framing: one UTF-8 JSON object per line on worker stdin/stdout. Blank lines ignored.
- One request in flight per worker; `EngineClient` serializes access with an `RLock`, so HTTP handler threads cannot interleave writes.
- Request envelope: `{v:1, id, cmd, args}`; response: `{v:1, id, ok, result}` or `{v:1, id, ok:false, error:{code,message,retryable}}`.
- Request size ≤ 1 MiB; response size ≤ 4 MiB; command `id` ≤ 128 chars; `steps` ≤ 10,000; subscribed signals ≤ 64.
- Reliable messages: successful edits carry `id` and the new `revision`; errors carry `id`, `code`, `message` and `retryable` (no revision, since an error may occur before a circuit exists). Snapshots are replaceable and may be coalesced.
- Replaceable frames: snapshots carry `sequence`; clients drop frames with `sequence <= last seen`. In the MVP snapshots are pulled, so no queue can grow; a future streaming subscription will use a bounded ring buffer (planned 4096 samples/signal, latest wins).
- Safe edit boundaries: the worker handles one command at a time and applies edits only between simulation steps. `base_revision` is mandatory for `topology_edit`/`parameter_edit` and optional for control commands; mismatches return `stale_revision`.
- Time separation: `simulation_time_s` advances only via `step` (currently) or solver stepping (Task 03). Wall-clock timers in the browser drive display only.
- Shutdown: `shutdown` command returns an ack, then the worker exits; Python waits up to 2 s, then terminates/kills it.

## 5. Interface contract summary

Full schema, including per-command argument validation and examples, is in [interface-schema.json](interface-schema.json).

| Command | Required args | Result |
|---|---|---|
| `hello` | — | `engine_version`, `protocol`, `capabilities` |
| `create` | — (`circuit_id` optional) | `ack` with revision 1 |
| `load_circuit` | `dump`, `format` (`electrow-json`/`falstad-text`/`text`/`xml`), optional `base_revision` | `ack` |
| `topology_edit` | `base_revision`, `ops[]` (`add`/`remove`/`connect`/`disconnect`, `element_id`, optional `kind`/`node_ids`) | `ack` |
| `parameter_edit` | `base_revision`, `element_id`, `params` (SI-unit keys) | `ack` |
| `reset` | optional `base_revision` | `ack` |
| `run` / `pause` | optional `base_revision` | `ack` |
| `step` | `dt_s` in (0, 1], optional `steps` in [1, 10000] | `ack` |
| `subscribe` | `stream_id`, `signals[]` (`id`, `element_id`, `quantity`, `unit`, optional `node_id`/`reference_node_id`); at most 64 total across streams | `ack` |
| `unsubscribe` | `stream_id` | `ack` |
| `acquire` | optional `epoch`, `cursor`, `limit` (1–128) | `acquisition` page |
| `snapshot` | — | `snapshot` object |
| `shutdown` | — | `ack`, then worker exits |

Measurement quantities are `voltage` and `current` for an element, `node_voltage` for `node_id` relative to the ground reference, `differential_voltage` for `node_id - reference_node_id`, and signed `power` for element voltage × current. Two-terminal voltage and current follow the element's first-to-second node order; transistor voltage and current use collector-to-emitter or drain-to-source conventions. Positive power is absorbed and negative power is delivered. Snapshot measurements include an `available` boolean; unavailable readings keep `value: 0` so clients do not mistake them for a measured zero.

Acquisition records every accepted solver step with its simulated timestamp and the subscribed signal values. The engine retains the newest 4096 samples. Clients page forward with `epoch` and `cursor`, up to 128 samples per request; the stream is append-only within an epoch. If older samples have been overwritten, the response sets `gap` and marks the first returned sample with `gap_before`. An epoch change clears the client history: create, load, reset, topology edits, and subscription changes start a new epoch; parameter edits preserve it. Unavailable per-sample values are `null`. The browser draws min/max envelopes when many samples land in the same horizontal pixel, keeping narrow peaks visible without connecting across gaps. Snapshot polling remains in place for status, diagnostics, nodes, and measurements.

Error codes: `unsupported_version`, `bad_request`, `unknown_command`, `stale_revision`, `unknown_element`, `unknown_stream`, `bad_document`, `invalid_document`, `no_document`, `session_lost`, `host_not_allowed`, `not_found`, `invalid_request_size`, `bad_file`, `file_error`, `engine_unavailable`, `internal_error`.

### Browser UI (Task 07)

The browser is plain HTML/CSS/ES modules under `web/`. `web/js/transport.js` owns the versioned command stream, revision/sequence tracking, snapshot listeners and polling; `circuit.js` owns the editor document and its undo/redo snapshots plus diff-to-ops backend sync; `symbols.js` is the symbol registry; `renderer.js` is the Canvas 2D viewport (grid, camera transform, pointer capture, hit testing, current-flow animation); `scope.js` is a bounded 4096-sample oscilloscope; `editor.js` glues palette/tools/keyboard to the document and view. `web/app.js` owns the dashboard panels. Canvas 2D was chosen after a small spike: it handles grid, zoom/pan and animated current dots with one rendering path and no dependencies. `requestAnimationFrame` is display-only; simulated time still comes exclusively from engine snapshots. Geometry is edited locally; export currently carries electrical state (ids, kinds, nodes, parameters), and the editor auto-layouts imported circuits whose documents have no geometry.

### HTTP endpoints (Task 06)

| Endpoint | Purpose |
|---|---|
| `GET /` and static files | Serves `web/` with a path-traversal guard; loopback `Host` required unless LAN mode is enabled |
| `GET /api/health` | `hello` round trip; reports engine version and protocol |
| `GET /api/snapshot` | Pulls one snapshot from the worker |
| `POST /api/command` | Versioned engine command (see §5) |
| `GET /api/circuits` | Lists saved circuit names in `ELECTROW_CIRCUITS_DIR` (default `circuits/`) |
| `POST /api/circuit/save` | `{"v":1,"id","name"}` — exports the loaded document to `<name>.json` atomically |
| `POST /api/circuit/load` | `{"v":1,"id","name"}` — reads `<name>.json` and loads it as `electrow-json` |

Circuit names must match `[A-Za-z0-9_-]{1,64}`; files are capped at 1 MiB and the resolved path must stay inside the circuits directory. The directory is local data and is gitignored.

Measured Python↔Rust boundary overhead (`python tests/boundary_bench.py`, dev machine, debug worker): `snapshot` mean 0.104 ms / p95 0.219 ms over 500 calls; `step` (one step) mean 0.092 ms / p95 0.158 ms over 200 calls. Solver work is batched into one worker command per tick, so Python is never invoked per stamp or component.

Units: protocol values are SI base units with explicit suffixes in keys/fields — `dt_s`, `simulation_time_s`, `time_step_s`, `voltage_v`, `resistance_ohm`, `capacitance_f`, measurement `unit` of `V`/`A`. Display formatting (mV, µs, kΩ) belongs to the browser.

Example request/response:

```json
{"v":1,"id":"cmd-4","cmd":"step","args":{"dt_s":5e-6,"steps":100}}
```

```json
{"v":1,"id":"cmd-4","ok":true,"result":{"type":"ack","circuit_id":"circ-smoke","revision":3,"sequence":8}}
```

```json
{"v":1,"id":"cmd-5","cmd":"snapshot","args":{}}
```

```json
{"v":1,"id":"cmd-5","ok":true,"result":{"type":"snapshot","circuit_id":"circ-smoke","revision":3,"sequence":8,"simulation_time_s":0.0005,"time_step_s":0.000005,"running":false,"status":"ready","closed_loop":true,"nodes":[{"id":"n0","voltage_v":0.0},{"id":"n1","voltage_v":0.0}],"measurements":[{"id":"vout","element_id":"r1","quantity":"voltage","value":0.0,"unit":"V","available":true}],"diagnostics":[]}}
```

The engine computes `closed_loop` from topology: each non-wire element must lie on a closed path, a driving source and a ground reference must exist, and every referenced node must be reachable. `status` is `failed` when that verdict is false or a solver step fails. `run`, `step` and `dc` refuse an open circuit with error code `open_loop`, and snapshots report `open_loop`/`no_source`/`open_path` diagnostics; measurements are marked unavailable while the verdict is false. The browser disables Run and stops the current-flow animation from that verdict rather than inferring connectivity itself.

Stale edit example:

```json
{"v":1,"id":"cmd-6","ok":false,"error":{"code":"stale_revision","message":"expected revision 3, got 2","retryable":false}}
```

HTTP mapping: `/api/command` validates the envelope fields (`v`, `id`, `cmd`, `args`) and preserves its `id`; engine errors with client codes map to HTTP 400, engine failure and session loss to 503. `GET /api/health` calls `hello`; `GET /api/snapshot` returns a snapshot pulled from the worker. Static files are served from `web/` with a path-traversal guard. By default `Host` must be loopback; if `Origin` is present it must also be loopback HTTP. Binding a non-loopback address or passing `--allow-lan` enables LAN mode, which skips Host/Origin checks and prints a warning. Request bodies are capped at 1 MiB.

## 6. Project layout

```
Cargo.toml              workspace root (member: engine)
engine/
  Cargo.toml            electrow-engine crate (lib + worker binary, no dependencies)
  src/lib.rs            protocol version, Engine state machine, command handlers, tests
  src/json.rs           minimal JSON value, parser, serializer, tests
  src/main.rs           NDJSON worker loop
backend/
  __init__.py, __main__.py
  engine_client.py      worker lifecycle, NDJSON request/response, id correlation
  server.py             HTTP host, validation, static assets, optional LAN mode
web/
  index.html, app.js, style.css
tests/
  smoke.py              real Rust worker + HTTP round trip
Docs/
  reference-analysis.md, source-inventory.json
  architecture.md, interface-schema.json
ref_SEVA77/, ref_Vactrol/, ref_LVLabs/   read-only; never packaged or imported implicitly
```

Run commands:

```powershell
./checkreqs.ps1
cargo test --workspace
cargo build --workspace
python tests/smoke.py
python -m backend
```

The browser then opens at `http://127.0.0.1:8000/`. `ELECTROW_ENGINE` overrides the worker path (useful for release binaries).

## 7. Dependency choices

- **Rust: std only.** The protocol is small enough for a local JSON parser (~250 lines) and avoids a network-dependent build. `serde_json` is the likely future upgrade when schemas grow; it would not change the wire contract.
- **Python: stdlib `http.server`.** No pip dependencies; `ThreadingHTTPServer` isolates blocking `readline` per request while the `RLock` protects the single worker. Loopback is the default; a non-loopback bind or `--allow-lan` skips Host/Origin checks for trusted development LANs. Hardened host/origin policy is deferred.
- **No WebSocket yet.** Task 02 permits one if needed; pull snapshots at display cadence are sufficient for a contract spike and keep the surface small. A future `subscribe` stream can be exposed over WebSocket/SSE without changing command semantics.
- **JS: vanilla ES modules.** `app.js` and `web/js/` use ES modules and `fetch`; no build step or framework. Canvas 2D was chosen for the schematic viewport in Task 07.

## 8. Failure handling

| Failure | Behavior |
|---|---|
| Worker not built / wrong path | `/api/health` and commands return 503 with `engine_unavailable` text |
| Worker exits mid-request | Python raises `RuntimeError`; HTTP returns 503, session can be restarted |
| Malformed JSON line from worker | Python raises protocol error; HTTP 503 |
| Invalid HTTP envelope | HTTP 400 with error text; worker never sees it |
| Stale revision | Engine returns `stale_revision`; HTTP 400; browser must refresh revision before retrying |
| Foreign `Host`/`Origin` | HTTP 403 in loopback mode; accepted in LAN mode |
| Request > 1 MiB | HTTP 413 |
| `shutdown` | Ack, worker exits, Python waits then terminates/kills |

## 9. Verification evidence (2026-11-26)

| Check | Command | Result |
|---|---|---|
| Toolchain | `./checkreqs.ps1` | cargo 1.100.0, rustc 1.100.0, Python 3.12.6 OK |
| Rust protocol/state tests | `cargo test --workspace` | 91 passed, 0 failed (solver fixtures, circuit documents, Falstad/XML import, JSON protocol, revision enforcement, step/sequence, subscriptions, shutdown) |
| Rust binary | `cargo build --workspace` | built `target/debug/electrow-engine.exe` |
| Real worker + HTTP round trip | `python tests/smoke.py` | `SMOKE OK`: hello, create, edits, stale rejection, subscribe, step, snapshot, run/pause/reset, static assets, health, 400/403 mapping |
| Python syntax | `python -m compileall -q backend tests` | pass |
| Browser script syntax | `node --check web/app.js` | pass |
| Browser behavior | Manual UI check | Not automated (no headless browser in this environment); static assets and the same API calls were exercised over HTTP by the smoke test |

Known limitation: the solver supports resistors, ideal sources, switches, capacitors, inductors, diodes, wires and ground, plus simplified BJTs and MOSFETs with optional body diodes and explicit bulk terminals. BJT saturation, controlled sources, op-amps and digital models remain deferred. Circuit JSON, Falstad text and XML import are implemented (Task 05); browser schematic editing and scopes remain in Task 07.

## 10. Deferred decisions

1. Sparse strategy: dense MNA is implemented; choose a sparse path from measured circuit sizes (Task 09, informed by Task 01's `SPARSE_THRESHOLD = 150`).
2. Nonlinear convergence rule: global `subIterations` (SEVA77) vs per-element `localSubIters` (Vactrol/LVLabs).
3. Streaming measurements: bounded ring buffer and WebSocket/SSE delivery when scope UI needs continuous samples.
4. Persistence: `text` vs `xml` circuit loaders and fixture corpus (Task 05).
5. Session model: multiple concurrent circuits/workers, cancellation tokens and reconnection (Task 06).

## 11. Acceptance checklist

- [x] Ownership diagram and ownership table written.
- [x] API examples and machine-readable schema for all required commands, IDs, revisions, units, errors and snapshots.
- [x] Dependency choices and rationale, including rejected PyO3 alternative; only one bridge implemented.
- [x] Minimum Rust/Python/browser round trip verified with the real worker over HTTP.
- [x] No duplicate solver state; Python and browser own only transport/session/display data.
- [x] Reference folders untouched.
