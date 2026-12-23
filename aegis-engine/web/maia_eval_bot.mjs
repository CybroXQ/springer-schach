// Move-matching of the finished bot level (network plus Aegis check): node maia_eval_bot.mjs <pos file> <elo>
import fs from "fs";
import os from "os";
import path from "path";
import zlib from "zlib";
import { createRequire } from "module";
import { pathToFileURL, fileURLToPath } from "url";

const require = createRequire(import.meta.url);
const web = path.dirname(fileURLToPath(import.meta.url));
const tmp = path.join(os.tmpdir(), `chess_${process.pid}.mjs`);
fs.copyFileSync(path.join(web, "..", "..", "dist", "github_upload", "docs", "vendor", "chess.js", "chess.js"), tmp);
const { Chess } = await import(pathToFileURL(tmp).href);
fs.unlinkSync(tmp);
const Aegis = require(path.join(web, "aegis.js"));
const Maia = require(path.join(web, "maia.js"));
const { maiaZug, maiaNetFor } = require(process.env.BOTFILE || path.join(web, "maiabot.js"));
const [file, elo] = [process.argv[2], Number(process.argv[3])];
const net = Maia.load(zlib.gunzipSync(fs.readFileSync(path.join(web, "maia", `maia-${maiaNetFor(elo)}.pb.gz`))));
const eng = await Aegis.load(fs.readFileSync(path.join(web, "out", "aegis.wasm")), { hashMb: 16 });
const engine = {
  async analysiere({ fen, multipv, movetimeMs, tiefe }) {
    eng.setPosition({ fen });
    return eng.go({ movetimeMs, multipv, depth: tiefe }).lines.map((l) => ({ uci: l.pv[0], ...(l.score.mate !== undefined ? { mate: l.score.mate } : { cp: l.score.cp }) }));
  },
};
let n = 0, hit = 0;
for (const pos of JSON.parse(fs.readFileSync(file, "utf8"))) {
  const game = new Chess();
  const fens = [game.fen()];
  for (const m of pos.history) {
    game.move({ from: m.slice(0, 2), to: m.slice(2, 4), promotion: m[4] });
    fens.unshift(game.fen());
  }
  const legal = game.moves({ verbose: true }).map((m) => m.from + m.to + (m.promotion || ""));
  if (legal.length < 2) continue;
  eng.newGame();
  hit += (await maiaZug({ elo, fens: fens.slice(0, 8), legal, net, engine, zufall: () => 0, nach: (u) => { const c = new Chess(game.fen()); c.move({ from: u.slice(0, 2), to: u.slice(2, 4), promotion: u[4] }); return c.fen(); } })).uci === pos.human ? 1 : 0;
  n++;
}
console.log(`bot:${elo} n=${n} match=${((100 * hit) / n).toFixed(1)}%`);
