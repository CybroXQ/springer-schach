// The "human" bot: on every move a Maia network says what a human of that level would play and Aegis says
// how good each move is; the bot takes the move that is the best compromise. The higher the level, the more
// Aegis' opinion counts.
// SPDX-License-Identifier: GPL-3.0-or-later
//   maiaNetFor(elo)                      -> which network file the level uses (1100 .. 1900)
//   await maiaZug({elo, fens, legal, net, engine, zufall, nach}) -> {uci, grund, maia, aegis}
//   nach(uci) returns the FEN after that move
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
  const MAX_LOSS = [[600, 900], [1100, 350], [1500, 220], [1900, 130], [2200, 60], [2500, 25]]; // never give away more
  const DEPTH = [[600, 1], [1100, 2], [1500, 3], [1900, 6], [2000, 7], [2200, 9], [2500, 11], [2800, 14]];
  const MOVETIME = [[1900, 500], [2500, 900], [2800, 1500]];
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

  async function maiaZug({ elo, fens, legal, net, engine, zufall = Math.random, nach }) {
    if (legal.length === 1) return { uci: legal[0], grund: "einziger" };
    if (elo < 1100 && zufall() < lerp(BLUNDER, elo)) return { uci: legal[Math.floor(zufall() * legal.length)], grund: "patzer" };
    const human = net.policy(fens, legal);
    const lines = await engine.analysiere({ fen: fens[0], multipv: 10, movetimeMs: Math.round(lerp(MOVETIME, elo)), tiefe: Math.round(lerp(DEPTH, elo)) });
    const value = (l) => (l.mate !== undefined ? (l.mate > 0 ? 10000 - l.mate : -10000 - l.mate) : l.cp);
    const known = new Map(lines.map((l) => [l.uci, value(l)]));
    const wishes = { maia: human[0].uci, aegis: lines[0].uci };
    if (known.get(lines[0].uci) > 9000 && elo >= 1100) return { uci: lines[0].uci, grund: "matt", ...wishes };
    // Every candidate must have a real score: moves outside Aegis' list are searched one by one. A move the
    // engine never looked at (a queen given away) must not pass as harmless.
    const candidates = human.slice(0, 8);
    if (!candidates.some((m) => m.uci === lines[0].uci)) candidates.push(human.find((m) => m.uci === lines[0].uci) || { uci: lines[0].uci, p: 0 });
    for (const m of candidates) {
      if (known.has(m.uci)) continue;
      const reply = await engine.analysiere({ fen: nach(m.uci), multipv: 1, movetimeMs: 250, tiefe: Math.max(1, Math.round(lerp(DEPTH, elo)) - 1) });
      known.set(m.uci, reply.length ? -value(reply[0]) : 0); // no reply: stalemate (a mate would be in the list)
    }
    const best = Math.max(...candidates.map((m) => known.get(m.uci)));
    const tau = lerp(TAU, elo);
    const limit = lerp(MAX_LOSS, elo);
    // compromise: how human (log probability) minus how much the move gives away (centipawn loss / tau);
    // moves that give away more than the level allows are out
    const scored = candidates
      .map((m) => ({ uci: m.uci, loss: best - known.get(m.uci), p: m.p }))
      .filter((m) => m.loss <= limit)
      .map((m) => ({ uci: m.uci, score: Math.log(m.p + 1e-6) - Math.min(1000, m.loss) / tau }))
      .sort((a, b) => b.score - a.score);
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
