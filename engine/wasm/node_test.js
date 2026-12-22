// Node-Test: node engine/wasm/node_test.js [springer.wasm]
const path = require("path");
const Springer = require("./springer.js");
(async () => {
  const wasm = process.argv[2] || path.join(__dirname, "springer.wasm");
  const eng = await Springer.load(wasm, { hashMb: 16 });
  console.log("Netz eingebettet:", eng.hasNet);
  let ok = true;
  const check = (c, msg) => { console.log((c ? "OK   " : "FEHLER ") + msg); if (!c) ok = false; };

  eng.setPosition({});
  let t0 = Date.now();
  let r = eng.go({ movetimeMs: 2500, multipv: 3 });
  const wall = Date.now() - t0;
  console.log(JSON.stringify(r.lines.map(l => ({ mpv: l.multipv, d: l.depth, s: l.score, pv: l.pv.slice(0, 4).join(" ") }))));
  console.log(`Startstellung MultiPV 3: Tiefe ${r.depth}, ${r.nodes} Knoten, ${r.ms} ms (Wand ${wall} ms), ${Math.round(r.nodes / r.ms)} kn/s`);
  check(r.lines.length === 3, "drei Linien");
  check(new Set(r.lines.map(l => l.pv[0])).size === 3, "drei verschiedene Züge");
  check(r.depth >= 6, "Tiefe >= 6 nach 2,5 s");
  check(wall < 3200, "Zeitlimit eingehalten");

  eng.setPosition({ fen: "6k1/8/6K1/8/8/8/8/Q6R w - - 0 1" });
  r = eng.go({ movetimeMs: 500, multipv: 1 });
  check(r.lines[0].score.mate === 1, "Matt in 1 erkannt: " + r.best);

  eng.setPosition({ moves: "e2e4 e7e5 g1f3" });
  r = eng.go({ depth: 8, multipv: 1 });
  check(r.depth === 8 && r.best.length >= 4, "Zugliste + Tiefenlimit: " + r.best);

  eng.setPosition({ fen: "7k/6Q1/6K1/8/8/8/8/8 b - - 0 1" });
  r = eng.go({ movetimeMs: 200, multipv: 1 });
  check(r.best === "(none)", "matt: kein Zug");

  let threw = false;
  try { eng.setPosition({ fen: "kaputt" }); } catch (e) { threw = true; }
  check(threw, "ungültiges FEN wird gemeldet");
  console.log(ok ? "ALLES OK" : "FEHLER");
  process.exit(ok ? 0 : 1);
})();
