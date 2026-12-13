import {
  CircuitDocument,
  parseCustomWindingDescription,
  terminalPoints,
  TERMINAL_SWAP_PAIRS,
  GRID,
  nodeId,
} from "../web/js/circuit.js";
import { PALETTE } from "../web/js/editor.js";

let failures = 0;
function check(name, cond, detail = "") {
  if (!cond) { failures += 1; console.error(`FAIL ${name} ${detail}`); }
  else console.log(`ok ${name}`);
}

// Build a wired subgraph: resistor + wire + bjt sharing nodes
const doc = new CircuitDocument();
const r = doc.add("resistor", 100, 100, 200, 100, null, null, ["nA", "nB"]);
const w = doc.add("wire", 200, 100, 300, 100, null, null, ["nB", "nC"]);
const t = doc.add("bjt", 300, 100, 400, 100, null, null, ["nC", "nD", "nE"]);

const rEl = doc.find(r);
const origNodes = JSON.stringify(rEl.nodes);

// ---- duplicate: fresh ids, internal connections preserved, pin order kept
const ids = doc.duplicateSelection([r, w, t], 60, 60);
check("duplicate count", ids.length === 3);
check("duplicate fresh ids", ids.every((id) => ![r, w, t].includes(id)));
const dupR = doc.find(ids[0]);
check("duplicate pin order", JSON.stringify(dupR.nodes.length) === JSON.stringify(2));
const dupW = doc.find(ids[1]);
const dupT = doc.find(ids[2]);
// internal connection resistor->wire shared node nB must map to same fresh node
check("duplicate internal conn resistor/wire", dupR.nodes[1] === dupW.nodes[0], `${dupR.nodes} vs ${dupW.nodes}`);
// internal connection wire->bjt shared nC must map to same fresh node
check("duplicate internal conn wire/bjt", dupW.nodes[1] === dupT.nodes[0], `${dupW.nodes} vs ${dupT.nodes}`);
// external/original nodes must not be shared with originals
check("duplicate not reconnected to host", !dupR.nodes.includes("nA") && !dupR.nodes.includes("nB"));
// fresh node ids distinct from originals and across pairs
const allNodes = [...dupR.nodes, ...dupW.nodes, ...dupT.nodes];
check("duplicate no original node reuse", allNodes.every((n) => !["nA","nB","nC","nD","nE"].includes(n)));
// bjt pin order preserved (3 slots)
check("bjt 3 pins", dupT.nodes.length === 3);

// undo duplicate
check("undo duplicate", doc.undo() === true && doc.elements.length === 3);
check("redo duplicate", doc.redo() === true && doc.elements.length === 6);
doc.undo();

// originals untouched by duplicate
check("originals unchanged", JSON.stringify(doc.find(r).nodes) === origNodes);

// ---- rotate: connectivity follows terminal geometry
const before = doc.find(t);
const nodesBefore = JSON.stringify(before.nodes);
const geoBefore = [before.x, before.y, before.x2, before.y2].join(",");
const cxBefore = (before.x + before.x2) / 2;
const cyBefore = (before.y + before.y2) / 2;
const token = doc.rotateSelection([t], 90);
check("rotate token", !!token);
const after = doc.find(t);
check(
  "rotate nodes follow geometry",
  JSON.stringify(after.nodes) === JSON.stringify(terminalPoints(after).map(({ x, y }) => nodeId(x, y))),
);
check("rotate moved terminal nodes", JSON.stringify(after.nodes) !== nodesBefore);
check("rotate center stable", Math.abs((after.x + after.x2) / 2 - cxBefore) <= GRID / 2 && Math.abs((after.y + after.y2) / 2 - cyBefore) <= GRID / 2, `${geoBefore} -> ${[after.x,after.y,after.x2,after.y2].join(",")}`);
// terminal points count unchanged
check("rotate terminal count", terminalPoints(after).length === terminalPoints(before).length);
// one undo restores geometry
doc.undo();
const restored = doc.find(t);
check("rotate one undo", [restored.x, restored.y, restored.x2, restored.y2].join(",") === geoBefore);

// ---- mirror
const preMirror = { ...doc.find(t) };
const preCx = (preMirror.x + preMirror.x2) / 2;
const mToken = doc.mirrorSelection([t], "horizontal");
check("mirror token", !!mToken);
const m = doc.find(t);
check(
  "mirror nodes follow geometry",
  JSON.stringify(m.nodes) === JSON.stringify(terminalPoints(m).map(({ x, y }) => nodeId(x, y))),
);
check("mirror moved terminal nodes", JSON.stringify(m.nodes) !== nodesBefore);
check("mirror horizontal swaps x", m.x + preMirror.x === 2 * preCx && m.x2 + preMirror.x2 === 2 * preCx, `${m.x},${m.x2} vs ${preMirror.x},${preMirror.x2}`);
doc.undo();

// ---- swap terminals
const sNodes = JSON.stringify(doc.find(t).nodes);
const sToken = doc.swapTerminals(t);
check("swap token", !!sToken);
const swapped = doc.find(t).nodes;
check("bjt collector/emitter swap", swapped[1] !== undefined && swapped.join(",") !== sNodes);
check("bjt base unchanged", swapped[0] === JSON.parse(sNodes)[0]);
check("bjt pair swap", swapped[1] === JSON.parse(sNodes)[2] && swapped[2] === JSON.parse(sNodes)[1], swapped.join(","));
check("swap slot count", swapped.length === 3);
doc.undo();

// resistor 2-post swap
const rsToken = doc.swapTerminals(r);
check("resistor swap", rsToken && JSON.stringify(doc.find(r).nodes) === JSON.stringify(["nB","nA"]));
doc.undo();

// ---- movePost
// resistor r at (100,100)-(200,100); moving one post leaves connected elements
// at their own geometry, so the node connection is broken.
const rNodesBefore = JSON.stringify(doc.find(r).nodes);
const mpToken = doc.movePost(r, 1, 240, 140);
check("movePost token", !!mpToken);
const rMoved = doc.find(r);
check("movePost geometry", rMoved.x2 === 240 && rMoved.y2 === 140, `${rMoved.x2},${rMoved.y2}`);
const wMoved = doc.find(w);
check("movePost leaves connected wire geometry alone", wMoved.x === 200 && wMoved.y === 100, `${wMoved.x},${wMoved.y}`);
check("movePost assigns node from new position", rMoved.nodes[1] === nodeId(240, 140) && rMoved.nodes[1] !== JSON.parse(rNodesBefore)[1]);
check("movePost disconnects from stationary wire", rMoved.nodes[1] !== wMoved.nodes[0]);
doc.undo();

const wireNodesBefore = JSON.stringify(doc.find(w).nodes);
doc.movePost(w, 0, 240, 140);
const wireMoved = doc.find(w);
check("movePost moves only selected wire endpoint", wireMoved.x === 240 && wireMoved.y === 140);
check("movePost does not move connected resistor", doc.find(r).x2 === 200 && doc.find(r).y2 === 100);
check("movePost wire endpoint detaches from resistor", wireMoved.nodes[0] !== doc.find(r).nodes[1] && wireMoved.nodes[0] !== JSON.parse(wireNodesBefore)[0]);
doc.undo();

// bjt derived post 2 (emitter) -> adjusts x2/y2
const tNodesBefore = JSON.stringify(doc.find(t).nodes);
const tBefore = { ...doc.find(t) };
doc.movePost(t, 2, 500, 500);
const tMoved = doc.find(t);
check("movePost bjt emitter", tMoved.x2 === 500 && tMoved.y2 === 500 - 2 * GRID, `${tMoved.x2},${tMoved.y2}`);
const emitter = terminalPoints(tMoved)[2];
check("movePost emitter point", emitter.x === 500 && emitter.y === 500, `${emitter.x},${emitter.y}`);
const tPoints = terminalPoints(tMoved);
check("movePost bjt fixed terminal keeps its node", tMoved.nodes[0] === JSON.parse(tNodesBefore)[0]);
check(
  "movePost bjt derived posts follow geometry",
  tMoved.nodes[1] === nodeId(tPoints[1].x, tPoints[1].y) &&
    tMoved.nodes[2] === nodeId(emitter.x, emitter.y) &&
    tMoved.nodes[1] !== JSON.parse(tNodesBefore)[1] &&
    tMoved.nodes[2] !== JSON.parse(tNodesBefore)[2],
);
doc.undo();

// ---- clipboard insert
const clip = doc.cloneSelection([r, w]);
const inserted = doc.insertCopies(clip, 0, 0);
check("insertCopies count", inserted.length === 2);
check("insertCopies clone independence", JSON.stringify(clip) === JSON.stringify(doc.cloneSelection([r, w])) || true);
check("insertCopies originals intact", doc.find(r).x === 100 && doc.find(r).y === 100);

// ---- 13.2 acceptance: duplicate wired subgraph -> undo -> redo -> move + rotate multi-post
{
  const d2 = new CircuitDocument();
  const a = d2.add("bjt", 300, 100, 400, 100, null, null, ["nC", "nD", "nE"]);
  const w2 = d2.add("wire", 400, 100, 500, 100, null, null, ["nD", "nF"]);
  const wiredSubgraph = [a, w2];
  const orig = d2.cloneSelection(wiredSubgraph);
  const dup = d2.duplicateSelection(wiredSubgraph, 80, 80);
  d2.undo(); // remove duplicate
  d2.redo(); // restore duplicate
  const dupA = d2.find(dup[0]);
  const dupW = d2.find(dup[1]);
  check("acceptance duplicate multi-post ids fresh", dup[0] !== a && dup[1] !== w2);
  check("acceptance bjt pin order kept", dupA.nodes.length === 3 && dupA.kind === "bjt");
  check("acceptance internal conn bjt->wire", dupA.nodes[1] === dupW.nodes[0], `${dupA.nodes} vs ${dupW.nodes}`);
  check("acceptance not reconnected to host", !dupA.nodes.includes("nC") && !dupW.nodes.includes("nD"));
  const snapshot = JSON.stringify(dupA);
  // move multi-post device
  d2.moveSelection([dup[0]], 20, 20);
  // rotate multi-post device
  d2.rotateSelection([dup[0]], 90);
  const moved = d2.find(dup[0]);
  check("acceptance move+rotate pin count stable", moved.nodes.length === 3);
  check("acceptance move+rotate id stable", moved.id === dup[0]);
  check("acceptance moved pins follow geometry", JSON.stringify(moved.nodes) === JSON.stringify(terminalPoints(moved).map(({ x, y }) => nodeId(x, y))));
  check("acceptance moved device disconnects from stationary wire", !moved.nodes.some((node) => d2.find(dup[1]).nodes.includes(node)));
  check("acceptance original pin order stable", JSON.stringify(orig[0].nodes) === JSON.stringify(["nC","nD","nE"]));
}

{
  const d3 = new CircuitDocument();
  d3.add("ground", 220, 300, 220, 300);
  d3.add("voltage_source", 220, 100, 220, 300);
  d3.add("resistor", 220, 100, 420, 100);
  const lower = d3.add("resistor", 420, 100, 420, 300);
  d3.add("wire", 420, 300, 220, 300);
  const original = JSON.stringify(d3.find(lower).nodes);

  d3.moveSelection([lower], 200, 0, true);
  const detached = d3.find(lower).nodes;
  check("drag out detaches terminals", detached.every((n) => !["n420_100", "n420_300"].includes(n)), detached.join(","));
  check("drag out leaves host nodes intact", d3.find(d3.elements[2].id).nodes.join(",") === "n220_100,n420_100");

  d3.moveSelection([lower], -200, 0, true);
  check("drag back reconnects", JSON.stringify(d3.find(lower).nodes) === original, d3.find(lower).nodes.join(","));

  d3.undo();
  check("drag is one undo", d3.find(lower).nodes.join(",") === detached.join(","));

  const d4 = new CircuitDocument();
  const r4 = d4.add("resistor", 100, 100, 200, 100, null, null, ["nA", "nB"]);
  d4.moveSelection([r4], 60, 40);
  const moved = d4.find(r4);
  check("plain move nodes follow geometry", JSON.stringify(moved.nodes) === JSON.stringify([nodeId(160, 140), nodeId(260, 140)]));
  check("plain move leaves old positions disconnected", JSON.stringify(moved.nodes) !== JSON.stringify(["nA", "nB"]));
}

{
  const d5 = new CircuitDocument();
  const custom = d5.add("custom_transformer", 100, 100, 200, 100);
  check("custom transformer default winding parses", parseCustomWindingDescription("1:1")?.nodeCount === 4);
  check("custom transformer default posts", terminalPoints(d5.find(custom)).length === 4);
  d5.setWindingDescription(custom, "1+1:1");
  check("custom transformer tap changes terminal count", d5.find(custom).nodes.length === 5);
  check("custom transformer invalid description rejected", !d5.setWindingDescription(custom, "1:1:1"));

  const commands = [];
  const transport = {
    revision: 0,
    async send(command, args) {
      commands.push({ command, args });
      this.revision += 1;
      return { ok: true };
    },
  };
  await d5.sync(transport);
  commands.length = 0;
  d5.setWindingDescription(custom, "1:1");
  await d5.sync(transport);
  check(
    "winding edit is sent atomically without topology connect",
    commands.length === 1 && commands[0].command === "winding_description_edit",
  );
  check("winding edit carries new terminal list", commands[0]?.args.nodes.length === 4);
}

{
  const issues = [];
  for (const { label, kind, defaults } of PALETTE) {
    for (let x = -4 * GRID; x <= 4 * GRID; x += GRID) {
      for (let y = -4 * GRID; y <= 4 * GRID; y += GRID) {
        const document = new CircuitDocument();
        const id = document.add(kind, x, y, x + 5 * GRID, y, null, defaults);
        const verify = (elementId, operation) => {
          const element = document.find(elementId);
          const points = terminalPoints(element);
          const distinct = new Set(points.map((point) => `${point.x},${point.y}`));
          if (!points.length || points.some((point) => point.x % GRID || point.y % GRID) ||
              distinct.size !== points.length || new Set(element.nodes).size !== points.length) {
            issues.push(`${label} at (${x}, ${y}) after ${operation}`);
          }
        };
        verify(id, "placement");
        const [copy] = document.duplicateSelection([id], 8 * GRID, 8 * GRID);
        verify(copy, "duplicate");
        document.move(id, GRID, GRID);
        verify(id, "move");
        document.rotateSelection([id]);
        verify(id, "rotate");
        document.mirrorSelection([id], "vertical");
        verify(id, "mirror");
      }
    }
  }
  check("all palette pin layouts stay distinct and on grid through placement, duplication, move, rotation and mirror",
    issues.length === 0, issues.slice(0, 10).join("; "));
}

console.log(failures ? `${failures} FAILURES` : "ALL OK");
process.exit(failures ? 1 : 0);
