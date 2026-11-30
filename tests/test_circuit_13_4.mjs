import { CircuitDocument, routeOrthogonal, pointOnWireBody, GRID } from "../web/js/circuit.js";

let failures = 0;
function check(name, cond, detail = "") {
  if (!cond) { failures += 1; console.error(`FAIL ${name} ${detail}`); }
  else console.log(`ok ${name}`);
}

// ---- orthogonal routing
check("route straight h", JSON.stringify(routeOrthogonal(0, 0, 100, 0)) === JSON.stringify([{x:0,y:0},{x:100,y:0}]));
check("route straight v", JSON.stringify(routeOrthogonal(0, 0, 0, 100)) === JSON.stringify([{x:0,y:0},{x:0,y:100}]));
const l = routeOrthogonal(0, 0, 100, 100);
check("route L", l.length === 3 && l[1].x === 100 && l[1].y === 0, JSON.stringify(l));
check("route snapped", routeOrthogonal(3, 7, 103, 87).every((p) => p.x % GRID === 0 && p.y % GRID === 0));

// pointOnWireBody
const a = { x: 0, y: 0 }; const b = { x: 100, y: 0 };
check("on body", pointOnWireBody(50, 0, a, b));
check("not on body end", !pointOnWireBody(0, 0, a, b) && !pointOnWireBody(100, 0, a, b));
check("not on body off", !pointOnWireBody(50, 5, a, b) && !pointOnWireBody(150, 0, a, b));

// ---- routed wire: two segments share a junction node
{
  const d = new CircuitDocument();
  const token = d.addWireWithJunctions({ x: 0, y: 0 }, { x: 100, y: 100 }, "nA", "nB", true);
  check("routed token", !!token);
  const wires = d.elements.filter((e) => e.kind === "wire");
  check("routed two segments", wires.length === 2, `${wires.length}`);
  const w1 = wires[0]; const w2 = wires[1];
  check("routed L corner", w1.x2 === 100 && w1.y2 === 0 && w2.x === 100 && w2.y === 0, JSON.stringify(wires));
  check("routed endpoints nodes", w1.nodes[0] === "nA" && w2.nodes[1] === "nB");
  check("routed shared junction", w1.nodes[1] === w2.nodes[0], `${w1.nodes} vs ${w2.nodes}`);
  check("routed one undo", d.undo() && d.elements.length === 0);
}

// ---- straight wire default unchanged
{
  const d = new CircuitDocument();
  d.addWireWithJunctions({ x: 0, y: 0 }, { x: 100, y: 100 }, "nA", "nB", false);
  check("straight single segment", d.elements.length === 1 && d.elements[0].nodes.join(",") === "nA,nB");
}

// ---- junction: wire endpoint on wire body splits target + shares node
{
  const d = new CircuitDocument();
  d.add("wire", 0, 100, 200, 100, null, null, ["nL", "nR"]); // horizontal wire body at y=100
  const wId = d.elements[0].id;
  // vertical wire ending at (100,100) on the horizontal wire body
  d.addWireWithJunctions({ x: 100, y: 0 }, { x: 100, y: 100 }, "nT", null, false);
  const wires = d.elements.filter((e) => e.kind === "wire");
  check("junction splits target wire", wires.length === 3, `${wires.length}`);
  const halves = wires.filter((w) => w.id === wId || w.id.startsWith(wId));
  // horizontal original replaced by two halves sharing junction
  const left = wires.find((w) => w.x === 0 && w.x2 === 100 && w.y === 100);
  const right = wires.find((w) => w.x === 100 && w.x2 === 200 && w.y === 100);
  check("junction halves", !!left && !!right, JSON.stringify(wires.map((w) => [w.x, w.y, w.x2, w.y2, w.nodes])));
  const vertical = wires.find((w) => w.x === 100 && w.y === 0 && w.x2 === 100 && w.y2 === 100);
  check("junction vertical", !!vertical);
  const junction = left?.nodes[1];
  check("junction shared node L", junction && left.nodes[1] === right?.nodes[0], `${left?.nodes} vs ${right?.nodes}`);
  check("junction shared node V", junction && vertical?.nodes[1] === junction, `${vertical?.nodes} vs ${junction}`);
  check("junction originals preserved", left.nodes[0] === "nL" && right.nodes[1] === "nR" && vertical.nodes[0] === "nT");
  check("junction one undo", d.undo() && d.elements.length === 1, `${d.elements.length}`);
}

// ---- crossing without junction stays disconnected
{
  const d = new CircuitDocument();
  d.add("wire", 0, 100, 200, 100, null, null, ["nL", "nR"]);   // horizontal
  d.add("wire", 100, 0, 100, 200, null, null, ["nT", "nB"]);   // vertical crossing at (100,100)
  const wires = d.elements.filter((e) => e.kind === "wire");
  check("crossing no split", wires.length === 2, `${wires.length}`);
  const hNodes = new Set([wires[0].nodes[0], wires[0].nodes[1]]);
  check("crossing disconnected", !hNodes.has(wires[1].nodes[0]) && !hNodes.has(wires[1].nodes[1]) && wires[1].nodes[0] !== wires[1].nodes[1]);
}

// ---- split wire at selected point
{
  const d = new CircuitDocument();
  d.add("wire", 0, 0, 200, 0, null, null, ["nA", "nB"]);
  const id = d.elements[0].id;
  const res = d.splitWireAtPoint(id, 100, 0);
  check("split token", !!res?.token);
  const wires = d.elements.filter((e) => e.kind === "wire");
  check("split into two", wires.length === 2, `${wires.length}`);
  const first = wires.find((w) => w.x2 === 100 && w.y2 === 0);
  const second = wires.find((w) => w.x === 100 && w.y === 0);
  check("split shared node", first?.nodes[1] === second?.nodes[0] && first.nodes[1] === res.node, `${first?.nodes} vs ${second?.nodes}`);
  check("split preserves ends", first?.nodes[0] === "nA" && second?.nodes[1] === "nB");
  check("split rejects endpoint", d.splitWireAtPoint(first.id, first.x, first.y) === null);
  check("split one undo", d.undo() && d.elements.length === 1);
}

// ---- drag modes
function makeGrid() {
  const d = new CircuitDocument();
  d.add("resistor", 0, 0, 100, 0, "r1", null, ["n1", "n2"]);       // row y=0
  d.add("resistor", 0, 100, 100, 100, "r2", null, ["n3", "n4"]);   // row y=100, col x=0 matches r1 x=0
  d.add("resistor", 200, 0, 300, 0, "r3", null, ["n5", "n6"]);     // row y=0
  return d;
}
{
  const d = makeGrid();
  d.moveSelection(["r1"], 20, 20);
  const r1 = d.find("r1");
  check("element move", r1.x === 20 && r1.y === 20 && d.find("r3").x === 200, `r3=${d.find("r3").x}`);
}
{
  const d = makeGrid();
  d.moveRow(["r1"], 20, 0);
  check("row drag moves shared row", d.find("r1").x === 20 && d.find("r3").x === 220 && d.find("r2").x === 0, `${d.find("r1").x},${d.find("r3").x},${d.find("r2").x}`);
}
{
  const d = makeGrid();
  d.moveColumn(["r1"], 0, 20);
  check("column drag moves shared column", d.find("r1").y === 20 && d.find("r2").y === 120 && d.find("r3").y === 0, `${d.find("r1").y},${d.find("r2").y},${d.find("r3").y}`);
}
{
  const d = makeGrid();
  d.moveAll(20, 20);
  check("all drag moves everything", d.find("r1").x === 20 && d.find("r2").y === 120 && d.find("r3").x === 220);
  check("all drag one undo", d.undo() && d.find("r1").x === 0 && d.find("r3").x === 200);
}

console.log(failures ? `${failures} FAILURES` : "ALL OK");
process.exit(failures ? 1 : 0);
