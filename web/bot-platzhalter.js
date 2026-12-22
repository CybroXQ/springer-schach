// Agent 8 – PLATZHALTER mit der Schnittstelle von web/bot.js (Agent 6B). Wird von bot-ui.js nur benutzt, solange web/bot.js
// fehlt oder sich nicht laden lässt. Enthält bewusst KEINE Stärkelogik: immer der beste Zug der Engine bei kurzer Bedenkzeit.
//   botZug({fen, verlauf_uci, elo, engine, zufall}) → {uci, quelle, info}

export const BOT_STUFEN = Array.from({ length: 26 }, (_, i) => 500 + i * 100);

export async function botZug({ fen, engine }) {
  const t0 = performance.now();
  const zeilen = await engine.analysiere({ fen, multipv: 1, movetimeMs: 150 });
  if (!zeilen.length) throw new Error("Die Engine hat keinen Zug geliefert.");
  return { uci: zeilen[0].uci, quelle: "platzhalter", info: { platzhalter: true } };
}
