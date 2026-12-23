// Labels the suggested moves of the analysis (Brillant, Großartig, Tricky, Bester, Gut, Ungenauigkeit, Fehler,
// Patzer). Own rules, not those of any chess site. Thresholds in winning-chance points as in the desktop app
// (analyse/partie.py). SPDX-License-Identifier: GPL-3.0-or-later
import { Chess } from "./vendor/chess.js/chess.js";

export const KLASSEN = {
  brilliant: { name: "Brillant", zeichen: "!!", farbe: "#12b5a5" },
  great: { name: "Großartig", zeichen: "!", farbe: "#3b82f6" },
  tricky: { name: "Tricky", zeichen: "!?", farbe: "#a855f7" },
  best: { name: "Bester", zeichen: "★", farbe: "#22a03f", farben: ["#0a5c1c", "#2fae4a", "#86dc93"] }, // by rank: the best one darkest
  gut: { name: "Gut", zeichen: "✓", farbe: "#8bc34a", farben: ["#5d9a2c", "#98cc55", "#c6e89b"] },
  ungenau: { name: "Ungenauigkeit", zeichen: "?!", farbe: "#eab308" },
  fehler: { name: "Fehler", zeichen: "?", farbe: "#f97316" },
  patzer: { name: "Patzer", zeichen: "??", farbe: "#dc2626" },
};

const WERT = { p: 1, n: 3, b: 3, r: 5, q: 9, k: 100 };

/** True if the move offers at least two points of material: the moved piece can be taken at a profit. */
export function istOpfer(fen, uci) {
  const c = new Chess(fen);
  const m = c.move({ from: uci.slice(0, 2), to: uci.slice(2, 4), promotion: uci[4] });
  if (m.piece === "p" || m.piece === "k") return false;
  const schlaege = c.moves({ verbose: true }).filter((z) => z.to === m.to);
  if (!schlaege.length) return false;
  const gewonnen = m.captured ? WERT[m.captured] : 0;
  if (WERT[m.piece] - gewonnen < 2) return false;
  const billigster = Math.min(...schlaege.map((z) => WERT[z.piece]));
  return billigster < WERT[m.piece] || !c.isAttacked(m.to, m.color);
}

/**
 * Sets `klasse` on every candidate (sorted best first). `mensch` is an optional Map uci -> probability that a
 * human plays the move (Maia); without it no move is called "tricky".
 */
export function einstufen(fen, kandidaten, mensch = null) {
  if (!kandidaten.length) return kandidaten;
  const beste = kandidaten[0];
  const legal = new Chess(fen).moves({ verbose: true });
  const abstand = kandidaten[1] ? beste.gewinnchance_am_zug - kandidaten[1].gewinnchance_am_zug : 0;
  for (const k of kandidaten) {
    const verlust = Math.max(0, beste.gewinnchance_am_zug - k.gewinnchance_am_zug);
    if (verlust >= 15) k.klasse = "patzer";
    else if (verlust >= 10) k.klasse = "fehler";
    else if (verlust >= 5) k.klasse = "ungenau";
    else if (verlust >= 2) k.klasse = "gut";
    else k.klasse = "best";
  }
  if (legal.length < 2) return kandidaten;
  const zug = legal.find((z) => z.from + z.to + (z.promotion || "") === beste.zug_uci);
  const offensichtlich = zug?.captured && WERT[zug.captured] >= WERT[zug.piece];
  const chance = mensch?.get(beste.zug_uci);
  if (beste.gewinnchance_am_zug >= 45 && (kandidaten[1]?.gewinnchance_am_zug ?? 0) < 97 && istOpfer(fen, beste.zug_uci)) beste.klasse = "brilliant";
  else if (chance !== undefined && chance < 0.15 && abstand >= 5 && beste.matt_am_zug !== 1) beste.klasse = "tricky";
  else if (abstand >= 15 && !offensichtlich) beste.klasse = "great";
  return kandidaten;
}
