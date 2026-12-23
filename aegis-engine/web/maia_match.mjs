// Matches between the phone players: node maia_match.mjs <playerA> <playerB> <games> [first opening]
//   maia:1900  raw network, always its top move      bot:2200   the Maia bot of that level (maiabot.js)
//   aegis:full Aegis at 500 ms per move              old:1500   the current app bot (bot.js + Aegis)
//   sf:2000    Stockfish with UCI_Elo (external reference only), 100 ms per move
import fs from "fs";
import os from "os";
import path from "path";
import zlib from "zlib";
import { spawn } from "child_process";
import readline from "readline";
import { createRequire } from "module";
import { pathToFileURL, fileURLToPath } from "url";

const require = createRequire(import.meta.url);
const web = path.dirname(fileURLToPath(import.meta.url));
const root = path.join(web, "..", "..");
const docs = path.join(root, "dist", "github_upload", "docs");
async function esm(file) {
  const tmp = path.join(os.tmpdir(), `${path.basename(file, ".js")}_${process.pid}.mjs`);
  fs.copyFileSync(file, tmp);
  const mod = await import(pathToFileURL(tmp).href);
  fs.unlinkSync(tmp);
  return mod;
}
const { Chess } = await esm(path.join(docs, "vendor", "chess.js", "chess.js"));
const { botZug } = await esm(path.join(docs, "bot.js"));
const Aegis = require(path.join(web, "aegis.js"));
const Maia = require(path.join(web, "maia.js"));
const { maiaZug, maiaNetFor } = require(path.join(web, "maiabot.js"));
const wasm = fs.readFileSync(path.join(web, "out", "aegis.wasm"));
const nets = new Map();
const netFor = (elo) => {
  if (!nets.has(elo)) nets.set(elo, Maia.load(zlib.gunzipSync(fs.readFileSync(path.join(web, "maia", `maia-${elo}.pb.gz`)))));
  return nets.get(elo);
};
let seed = 12345 + Number(process.argv[5] || 0);
const zufall = () => {
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};
const adapter = (eng) => ({
  async analysiere({ fen, multipv = 1, movetimeMs = 200, tiefe = 0, knoten = 0 }) {
    const ms = knoten ? Math.max(20, Math.min(movetimeMs || 1e9, Math.round(knoten / 100))) : movetimeMs || 200;
    eng.setPosition({ fen });
    return eng.go({ movetimeMs: ms, multipv, depth: tiefe || 0 }).lines.filter((l) => l.pv.length).map((l) => ({ uci: l.pv[0], ...(l.score.mate !== undefined ? { mate: l.score.mate } : { cp: l.score.cp }), tiefe: l.depth }));
  },
});

async function stockfish(elo) {
  const exe = path.join(root, ".testwerkzeuge", "stockfish", "stockfish", "stockfish-windows-x86-64-universal.exe");
  const child = spawn(exe, [], { windowsHide: true });
  const lines = readline.createInterface({ input: child.stdout });
  let wait = null;
  lines.on("line", (l) => {
    if (wait && l.startsWith(wait.prefix)) {
      const w = wait;
      wait = null;
      w.done(l);
    }
  });
  const ask = (cmd, prefix) => new Promise((done) => {
    wait = { prefix, done };
    child.stdin.write(cmd + "\n");
  });
  await ask("uci", "uciok");
  child.stdin.write(`setoption name UCI_LimitStrength value true\nsetoption name UCI_Elo value ${elo}\n`);
  await ask("isready", "readyok");
  return {
    async move({ history, start }) {
      const best = await ask(`position fen ${start}${history.length ? " moves " + history.join(" ") : ""}\ngo movetime 100`, "bestmove");
      return best.split(" ")[1];
    },
    close: () => child.kill(),
  };
}

async function player(spec) {
  const [kind, value] = spec.split(":");
  if (kind === "sf") return stockfish(Number(value));
  const eng = await Aegis.load(wasm, { hashMb: 16 });
  if (kind === "maia") {
    const net = netFor(Number(value));
    return { async move({ fens, legal }) { return net.policy(fens, legal)[0].uci; } };
  }
  if (kind === "var") { // another maiabot variant: var:name:elo, file VARDIR/name.cjs
    const elo = Number(spec.split(":")[2]), net = netFor(maiaNetFor(elo)), bot = require(path.join(process.env.VARDIR, value + ".cjs"));
    return { async move({ fens, legal }) { const nach = (u) => { const c = new Chess(fens[0]); c.move({ from: u.slice(0, 2), to: u.slice(2, 4), promotion: u[4] }); return c.fen(); }; return (await bot.maiaZug({ elo, fens, legal, net, engine: adapter(eng), zufall, nach })).uci; } };
  }
  if (kind === "bot") {
    const elo = Number(value), net = netFor(maiaNetFor(elo));
    return { async move({ fens, legal }) { const nach = (u) => { const c = new Chess(fens[0]); c.move({ from: u.slice(0, 2), to: u.slice(2, 4), promotion: u[4] }); return c.fen(); }; return (await maiaZug({ elo, fens, legal, net, engine: adapter(eng), zufall, nach })).uci; } };
  }
  if (kind === "old") {
    return { async move({ fens, history }) { return (await botZug({ fen: fens[0], verlauf_uci: history, elo: Number(value), engine: adapter(eng), zufall, buch: { baender: {} }, ausgangsfen: "other" })).uci; } };
  }
  return {
    async move({ start, history }) {
      eng.setPosition({ fen: start, moves: history.join(" ") });
      return eng.go({ movetimeMs: 500, multipv: 1 }).lines[0].pv[0];
    },
  };
}

const [specA, specB, total, first = "0"] = process.argv.slice(2);
const A = await player(specA), B = await player(specB);
const book = fs.readFileSync(path.join(root, ".testwerkzeuge", "buecher", "UHO_4060_v2.epd"), "utf8").split(/\r?\n/).filter(Boolean);
for (let g = 0; g < Number(total); g++) {
  const opening = Number(first) + Math.floor(g / 2);
  const aWhite = g % 2 === 0;
  const start = book[opening * Math.floor(book.length / 1000)].split(";")[0].trim().split(/\s+/).slice(0, 4).join(" ") + " 0 1";
  const game = new Chess(start);
  const history = [], fens = [game.fen()];
  while (!game.isGameOver() && history.length < 250) {
    const who = (game.turn() === "w") === aWhite ? A : B;
    const legal = game.moves({ verbose: true }).map((m) => m.from + m.to + (m.promotion || ""));
    const uci = await who.move({ start, history, fens: fens.slice(0, 8), legal });
    game.move({ from: uci.slice(0, 2), to: uci.slice(2, 4), promotion: uci[4] });
    history.push(uci);
    fens.unshift(game.fen());
  }
  const score = game.isCheckmate() ? ((game.turn() === "w") === aWhite ? 0 : 1) : 0.5;
  console.log(JSON.stringify({ a: specA, b: specB, opening, aWhite, score, plies: history.length }));
}
A.close?.();
B.close?.();
