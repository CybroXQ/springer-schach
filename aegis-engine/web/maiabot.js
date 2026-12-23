// The "human" bot: on every move a Maia network says what a human of that level would play and Aegis says
// how good each move is; the bot takes the move that is the best compromise. The higher the level, the more
// Aegis' opinion counts.
// SPDX-License-Identifier: GPL-3.0-or-later
//   maiaNetFor(elo)                      -> which network file the level uses (1100 .. 1900)
//   await maiaZug({elo, fens, legal, net, engine, zufall}) -> {uci, grund, maia, aegis}
(function (root, factory) {
  if (typeof module === "object" && module.exports) module.exports = factory();
  else root.MaiaBot = factory();
})(typeof self !== "undefined" ? self : this, function () {
  const lerp = (table, x) => {
    if (x <= table[0][0]) return table[0][1];
    for (let i = 1; i < table.length; i++) {
      const [x0, y0] = table[i - 1], [x1, y1] = table[i];
      if (x <= x1) return y0 + ((x - x0) / (x1 - x0)) * (y1 - y0);
    }
    return table[table.length - 1][1];
  };
  // [rating, value] support points
  const TAU = [[600, 3000], [1100, 900], [1500, 450], [1900, 260], [2000, 160], [2200, 70], [2500, 25], [2800, 10]]; // centipawns a move may give away
  const DEPTH = [[600, 1], [1100, 2], [1500, 3], [1900, 4], [2000, 6], [2200, 8], [2500, 11], [2800, 14]];
  const MOVETIME = [[1900, 150], [2500, 900], [2800, 1500]];
  const BLUNDER = [[600, 0.22], [800, 0.12], [1100, 0]]; // below the weakest network: extra random moves

  const maiaNetFor = (elo) => Math.max(1100, Math.min(1900, Math.round(elo / 100) * 100));

  function sample(items, weights, zufall) {
    let r = zufall() * weights.reduce((a, b) => a + b, 0);
    for (let i = 0; i < items.length; i++) {
      r -= weights[i];
      if (r <= 0) return items[i];
    }
    return items[items.length - 1];
  }

  async function maiaZug({ elo, fens, legal, net, engine, zufall = Math.random }) {
    if (legal.length === 1) return { uci: legal[0], grund: "einziger" };
    if (elo < 1100 && zufall() < lerp(BLUNDER, elo)) return { uci: legal[Math.floor(zufall() * legal.length)], grund: "patzer" };
    const human = net.policy(fens, legal);
    const lines = await engine.analysiere({ fen: fens[0], multipv: 10, movetimeMs: Math.round(lerp(MOVETIME, elo)), tiefe: Math.round(lerp(DEPTH, elo)) });
    const value = (l) => (l.mate !== undefined ? (l.mate > 0 ? 10000 - l.mate : -10000 - l.mate) : l.cp);
    const known = new Map(lines.map((l) => [l.uci, value(l)]));
    const best = Math.max(...known.values());
    const worst = Math.min(...known.values());
    const wishes = { maia: human[0].uci, aegis: lines[0].uci };
    if (best > 9000 && elo >= 1500) return { uci: lines[0].uci, grund: "matt", ...wishes };
    const tau = lerp(TAU, elo);
    // compromise: how human (log probability) minus how much the move gives away (centipawn loss / tau)
    const scored = human.map((m) => {
      const loss = Math.min(1000, best - (known.has(m.uci) ? known.get(m.uci) : worst - 100));
      return { uci: m.uci, score: Math.log(m.p + 1e-6) - loss / tau };
    }).sort((a, b) => b.score - a.score);
    let uci = scored[0].uci;
    if (elo <= 1900) {
      // below the top levels a little variety, more in the first moves
      const t = fens.length < 8 ? 0.7 : 0.35;
      const pool = scored.slice(0, 5);
      uci = sample(pool, pool.map((m) => Math.exp((m.score - pool[0].score) / t)), zufall).uci;
    }
    return { uci, grund: "maia+aegis", ...wishes };
  }
  return { maiaZug, maiaNetFor };
});
