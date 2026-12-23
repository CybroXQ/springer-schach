// Move-matching of the Maia nets on real positions: node maia_eval.mjs <dir with pos_*.json> [positions]
import fs from "fs";
import os from "os";
import path from "path";
import zlib from "zlib";
import { createRequire } from "module";
import { pathToFileURL, fileURLToPath } from "url";

const require = createRequire(import.meta.url);
const web = path.dirname(fileURLToPath(import.meta.url));
const docs = path.join(web, "..", "..", "dist", "github_upload", "docs");
const tmp = path.join(os.tmpdir(), `chess_${process.pid}.mjs`);
fs.copyFileSync(path.join(docs, "vendor", "chess.js", "chess.js"), tmp);
const { Chess } = await import(pathToFileURL(tmp).href);
fs.unlinkSync(tmp);
const Maia = require(path.join(web, "maia.js"));
const limit = Number(process.argv[3] || 1e9);

export const uciOf = (m) => m.from + m.to + (m.promotion || "");
for (const [band, elo] of [["1300", 1300], ["1800", 1800], ["2400", 1900]]) {
  const net = Maia.load(zlib.gunzipSync(fs.readFileSync(path.join(web, "maia", `maia-${elo}.pb.gz`))));
  const positions = JSON.parse(fs.readFileSync(path.join(process.argv[2], `pos_${band}.json`), "utf8")).slice(0, limit);
  let n = 0, hit = 0;
  const t0 = Date.now();
  const rows = [];
  for (const pos of positions) {
    const game = new Chess();
    const fens = [game.fen()];
    for (const m of pos.history) {
      game.move({ from: m.slice(0, 2), to: m.slice(2, 4), promotion: m[4] });
      fens.unshift(game.fen());
    }
    const legal = game.moves({ verbose: true }).map(uciOf);
    if (legal.length < 2) continue;
    const ok = net.policy(fens.slice(0, 8), legal)[0].uci === pos.human ? 1 : 0;
    rows.push(JSON.stringify({ game: pos.game, maia: ok }));
    hit += ok;
    n++;
  }
  fs.writeFileSync(path.join(process.argv[2], `maia${band}.log`), rows.join("\n"));
  console.log(`band ${band} (maia-${elo}): n=${n} match=${((100 * hit) / n).toFixed(1)}%  ${((Date.now() - t0) / n).toFixed(0)} ms/move`);
}
