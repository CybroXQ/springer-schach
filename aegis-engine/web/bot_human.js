// The phone app's bot (same interface as the Springer page's bot.js): Maia plays like a human of the chosen
// level, Aegis checks its moves above 1900. SPDX-License-Identifier: GPL-3.0-or-later
import { Chess } from "./vendor/chess.js/chess.js";
import "./maia.js";
import "./maiabot.js";

export const BOT_STUFEN = Array.from({ length: 20 }, (_, i) => 600 + i * 100); // 600 .. 2500

const nets = new Map();

function ladeNetz(stufe) {
  if (!nets.has(stufe)) {
    const laden = (async () => {
      const antwort = await fetch(new URL(`./maia/maia-${stufe}.pb.gz`, import.meta.url));
      if (!antwort.ok) throw new Error(`Maia-Netz ${stufe} fehlt (${antwort.status})`);
      let daten = new Uint8Array(await antwort.arrayBuffer());
      if (daten[0] === 0x1f && daten[1] === 0x8b) { // still compressed (a server may unpack it itself)
        const strom = new Blob([daten]).stream().pipeThrough(new DecompressionStream("gzip"));
        daten = new Uint8Array(await new Response(strom).arrayBuffer());
      }
      return self.Maia.load(daten);
    })();
    laden.catch(() => nets.delete(stufe));
    nets.set(stufe, laden);
  }
  return nets.get(stufe);
}

export async function botZug({ fen, verlauf_uci = [], elo, engine, zufall = Math.random }) {
  const spiel = new Chess();
  let fens = [spiel.fen()];
  for (const u of verlauf_uci) {
    spiel.move({ from: u.slice(0, 2), to: u.slice(2, 4), promotion: u[4] });
    fens.unshift(spiel.fen());
  }
  if (spiel.fen() !== fen) fens = [fen]; // game did not start from the usual position: no history
  const legal = new Chess(fen).moves({ verbose: true }).map((m) => m.from + m.to + (m.promotion || ""));
  const net = await ladeNetz(self.MaiaBot.maiaNetFor(elo));
  await new Promise((weiter) => setTimeout(weiter, 30)); // let the page paint "thinking" before the network runs
  const wahl = await self.MaiaBot.maiaZug({ elo, fens: fens.slice(0, 8), legal, net, engine, zufall });
  // what each of the two wanted, in German notation, for the status line
  const name = (uci) => new Chess(fen).move({ from: uci.slice(0, 2), to: uci.slice(2, 4), promotion: uci[4] }).san.replace(/[NBRQ]/g, (c) => ({ N: "S", B: "L", R: "T", Q: "D" })[c]);
  const rat = !wahl.maia ? "" : wahl.maia === wahl.aegis && wahl.uci === wahl.maia ? "Maia und Aegis waren sich einig" : `Maia wollte ${name(wahl.maia)}, Aegis ${name(wahl.aegis)}`;
  return { uci: wahl.uci, quelle: "engine", info: { elo, grund: wahl.grund, rat } };
}
