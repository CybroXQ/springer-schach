// Agent 8 – Handy-Seite: aus den Rohzeilen der WASM-Engine ein Analyseergebnis im Format der Server-API bauen
// (docs/architektur.md 4), damit Karten und Pfeile dieselben Felder nutzen wie die Desktop-Oberfläche.
// Reine Funktionen ohne DOM (mit Node testbar). Bewertungsregeln wie im README: Zahlen aus Sicht von Weiß,
// Worte ausgeglichen < 0,3 · leicht besser < 0,9 · klar besser < 2,0 · entscheidender Vorteil.

import { Chess } from "../gemeinsam.js";

const NAMEN = { p: "Bauern", n: "Springer", b: "Läufer", r: "Turm", q: "Dame", k: "König" };

export const sanDeutsch = (san) =>
  san.replace(/^([KQRBN])/, (m) => ({ K: "K", Q: "D", R: "T", B: "L", N: "S" })[m]).replace(/=([QRBN])/, (_, m) => "=" + { Q: "D", R: "T", B: "L", N: "S" }[m]);

/** Gewinnchance für Weiß in Prozent (Lichess-Formel, cp auf ±1000 begrenzt). */
export function gewinnchance(cp) {
  const c = Math.max(-1000, Math.min(1000, cp));
  return Math.round((100 / (1 + Math.exp(-0.00368208 * c))) * 100) / 100;
}

export function worteUndSymbol(cpWeiss, mattWeiss) {
  if (mattWeiss !== null && mattWeiss !== undefined) return mattWeiss > 0 ? ["Weiß setzt matt", "#"] : ["Schwarz setzt matt", "#"];
  const a = Math.abs(cpWeiss) / 100;
  const w = cpWeiss >= 0;
  if (a < 0.3) return ["ausgeglichen", "="];
  if (a < 0.9) return [w ? "Weiß steht leicht besser" : "Schwarz steht leicht besser", w ? "⩲" : "⩱"];
  if (a < 2) return [w ? "Weiß steht klar besser" : "Schwarz steht klar besser", w ? "±" : "∓"];
  return [w ? "Weiß hat entscheidenden Vorteil" : "Schwarz hat entscheidenden Vorteil", w ? "+−" : "−+"];
}

/** „+1,4“, „−0,8“ (Vorzeichen immer sichtbar, Dezimalkomma). */
export const zahlText = (cp) => (cp > 0 ? "+" : cp < 0 ? "−" : "") + (Math.abs(cp) / 100).toFixed(1).replace(".", ",");

export function bewertungObjekt(cpWeiss, mattWeiss = null) {
  const [worte, symbol] = worteUndSymbol(cpWeiss, mattWeiss);
  const matt = mattWeiss !== null && mattWeiss !== undefined;
  return {
    cp_weiss: matt ? null : cpWeiss,
    matt_weiss: matt ? mattWeiss : null,
    gewinnchance_weiss: matt ? gewinnchance(mattWeiss > 0 ? 1000 : mattWeiss < 0 ? -1000 : 0) : gewinnchance(cpWeiss), // Matt = ±1000 cp wie analyse/bewertung.py (97,5 % / 2,5 %)
    worte,
    symbol,
    text_kurz: matt ? (mattWeiss === 0 ? "#" : `#${mattWeiss}`) : zahlText(cpWeiss), // „#3“ / „#-3“ wie am Desktop
  };
}

function varianteText(startFen, sans) {
  const nr0 = Number(startFen.split(" ")[5] || 1);
  const wBegin = startFen.split(" ")[1] !== "b";
  return sans
    .map((s, i) => {
      const halb = i + (wBegin ? 0 : 1);
      const num = nr0 + Math.floor(halb / 2);
      return (halb % 2 === 0 ? `${num}. ` : i === 0 ? `${num}... ` : "") + s;
    })
    .join(" ");
}

function begruendung(zug, san, bewertungText, rang = 1, abstand = "") {
  const kopf = rang === 1 ? "Laut Engine der beste Zug" : `Laut Engine ${rang === 2 ? "der zweitbeste" : "der drittbeste"} Zug${abstand ? ` (${abstand})` : ""}`;
  if (san.endsWith("#")) return "Setzt matt.";
  if (zug.flags.includes("k") || zug.flags.includes("q")) return "Rochade.";
  const teile = [];
  if (zug.promotion) teile.push(`Wandelt den Bauern in ${{ q: "eine Dame", r: "einen Turm", b: "einen Läufer", n: "einen Springer" }[zug.promotion]} um`);
  else if (zug.captured) teile.push(`Schlägt ${zug.captured === "q" ? "die" : "einen"} ${NAMEN[zug.captured]} auf ${zug.to}`);
  if (san.endsWith("+")) teile.push("gibt Schach");
  if (teile.length) {
    const t = teile.join(" und ").replace(/^./, (c) => c.toUpperCase());
    return `${t}. ${kopf}; Bewertung ${bewertungText}.`;
  }
  return `${kopf}; Bewertung ${bewertungText}.`;
}

/** „X Prozentpunkte Gewinnchance schlechter als der beste Zug“ (leer bei Rang 1). */
function abstandText(erster, gcZug) {
  if (!erster) return "";
  const d = Math.max(0, erster.gewinnchance_am_zug - gcZug);
  return d < 0.5 ? "praktisch gleich gut wie der beste" : `${d.toFixed(1).replace(".", ",")} Prozentpunkte Gewinnchance schlechter als der beste`;
}

/**
 * @param {string} fen Ausgangsstellung (Zugfolge davor ist in der Handy-Seite immer leer)
 * @param {{multipv:number, depth:number, score:{cp?:number, mate?:number}, pv:string[]}[]} zeilen Engine-Zeilen (Sicht der Seite am Zug)
 * @param {object} meta {analyse_id, modus, laufzeit_ms, tiefe, knoten, vorlaeufig}
 */
export function baueErgebnis(fen, zeilen, meta = {}) {
  const c0 = new Chess(fen);
  const seite = c0.turn() === "w" ? 1 : -1;
  const legal = c0.moves().length;
  const basis = {
    analyse_id: meta.analyse_id || "",
    stellung: { fen, zuege: [], fen_aktuell: fen, seite_am_zug: seite === 1 ? "weiss" : "schwarz", zugnummer: Number(fen.split(" ")[5] || 1) },
    modus: meta.modus || "normal",
    kandidaten: [],
    gesamtbewertung: null,
    eroeffnung: null,
    gegnerdrohung: null,
    spielende: null,
    anzahl_legale_zuege: legal,
    hinweise: [],
    laufzeit_ms: meta.laufzeit_ms || 0,
    tiefe: meta.tiefe || 0,
    knoten: meta.knoten || 0,
    vorlaeufig: !!meta.vorlaeufig,
    status: "fertig",
  };
  if (c0.isGameOver()) {
    const matt = c0.isCheckmate();
    basis.spielende = matt ? "matt" : "remis";
    basis.hinweise.push({
      schwere: "info",
      text: matt ? `${seite === 1 ? "Weiß" : "Schwarz"} ist schachmatt.` : "Die Partie ist remis (Patt oder unzureichendes Material).",
      hinweis: "Die Partie ist beendet; es gibt keine Züge zu analysieren.",
    });
    return basis;
  }
  const brauchbar = (zeilen || []).filter((z) => z.pv && z.pv.length).sort((a, b) => a.multipv - b.multipv).slice(0, 3);
  const karten = [];
  for (const z of brauchbar) {
    const c = new Chess(fen);
    const sans = [];
    let ersterZug = null;
    for (const u of z.pv.slice(0, 8)) {
      let m;
      try {
        m = c.move({ from: u.slice(0, 2), to: u.slice(2, 4), promotion: u[4] || undefined });
      } catch {
        m = null;
      }
      if (!m) break;
      if (!ersterZug) ersterZug = m;
      sans.push(m.san);
    }
    if (!ersterZug) continue;
    const mattAmZug = z.score.mate !== undefined ? z.score.mate : null;
    const cpAmZug = mattAmZug === null ? z.score.cp : null;
    const bo = mattAmZug === null ? bewertungObjekt(cpAmZug * seite, null) : bewertungObjekt(0, mattAmZug * seite);
    const text = mattAmZug === null ? bo.text_kurz : mattAmZug > 0 ? `Matt in ${mattAmZug}` : `wird in ${Math.abs(mattAmZug)} mattgesetzt`;
    const gcZug = seite === 1 ? bo.gewinnchance_weiss : Math.round((100 - bo.gewinnchance_weiss) * 100) / 100;
    karten.push({
      rang: karten.length + 1,
      zug_uci: ersterZug.from + ersterZug.to + (ersterZug.promotion || ""),
      san: sans[0],
      san_deutsch: sanDeutsch(sans[0]),
      cp_weiss: bo.cp_weiss,
      cp_am_zug: cpAmZug,
      matt_weiss: bo.matt_weiss,
      matt_am_zug: mattAmZug,
      gewinnchance_weiss: bo.gewinnchance_weiss,
      gewinnchance_am_zug: gcZug,
      hauptvariante_uci: z.pv.slice(0, sans.length),
      hauptvariante_san: sans,
      hauptvariante_san_deutsch: sans.map(sanDeutsch),
      variante_text: varianteText(fen, sans.map(sanDeutsch)),
      variante_text_englisch: varianteText(fen, sans),
      tiefe: z.depth,
      motive: [],
      begruendung: meta.vorlaeufig ? "" : begruendung(ersterZug, sans[0], mattAmZug === null ? bo.text_kurz : text, karten.length + 1, abstandText(karten[0], gcZug)),
      bewertung_worte: bo.worte,
      bewertung_symbol: bo.symbol,
      bewertung_text: text,
      einziger_zug: false,
    });
  }
  if (karten.length > 1 && karten[0].gewinnchance_am_zug - karten[1].gewinnchance_am_zug >= 15) karten[0].einziger_zug = true;
  if (legal === 1 && karten[0]) karten[0].einziger_zug = true;
  basis.kandidaten = karten;
  if (karten[0]) basis.gesamtbewertung = bewertungObjekt(karten[0].cp_weiss ?? 0, karten[0].matt_weiss);
  if (karten.length < 3) basis.hinweise.push({ schwere: "info", text: `Es gibt nur ${legal} legale${legal === 1 ? "n Zug" : " Züge"}.`, hinweis: "" });
  return basis;
}
