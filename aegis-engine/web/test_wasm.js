// node web/test_wasm.js   -- checks the WebAssembly build through the same loader the page uses
const fs = require("fs");
const path = require("path");
const Aegis = require(process.argv[2] || path.join(__dirname, "aegis.js"));
const wasm = process.argv[3] || path.join(__dirname, "out", "aegis.wasm");

(async () => {
  const eng = await Aegis.load(fs.readFileSync(wasm), { hashMb: 16 });
  let failed = 0;
  const check = (name, ok, info) => {
    if (!ok) failed++;
    console.log((ok ? "ok   " : "FAIL ") + name + "  " + info);
  };
  eng.setPosition({ fen: "6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1" });
  let r = eng.go({ movetimeMs: 1000 });
  check("mate in one", r.lines[0].pv[0] === "d1d8" && r.lines[0].score.mate === 1, JSON.stringify(r.lines[0]));
  eng.newGame();
  eng.setPosition({});
  const t0 = Date.now();
  r = eng.go({ movetimeMs: 1000, multipv: 3 });
  const ms = Date.now() - t0;
  check("three lines from the start", r.lines.length === 3, r.lines.map((l) => l.pv[0]).join(" "));
  check("respects the time limit", ms < 1300, ms + " ms, depth " + r.depth + ", " + Math.round(r.nodes / ms) + " knodes/s");
  eng.setPosition({ moves: "f2f3 e7e5 g2g4 d8h4" });
  r = eng.go({ movetimeMs: 200 });
  check("mated position has no move", r.lines.length === 0, JSON.stringify(r));
  let threw = false;
  try {
    eng.setPosition({ moves: "e2e5" });
  } catch {
    threw = true;
  }
  check("illegal move is rejected", threw, "");
  // same game, many searches: memory must stay usable
  for (let i = 0; i < 40; i++) {
    eng.setPosition({ moves: "e2e4 e7e5 g1f3 b8c6" });
    r = eng.go({ movetimeMs: 30, multipv: 2 });
  }
  check("40 searches in a row", r.lines.length === 2, "");
  process.exit(failed ? 1 : 0);
})();
