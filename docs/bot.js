// Bot mit wählbarer Stärke (500–3000 Elo) für den Spielmodus „Gegen den Bot spielen“.
//
// Eigentümer: Agent 6B (Phase G). ES-Modul ohne Abhängigkeiten, läuft im Browser (Desktop-Oberfläche,
// Handy-WASM) und in Node (Tests, Kalibrierung). FESTE SCHNITTSTELLE – nicht ändern ohne Meldung:
//
//   BOT_STUFEN                                 Liste 500, 600, … 3000
//   async botZug({fen, verlauf_uci, elo, engine, zufall, bedenkzeitMs?}) → {uci, quelle: 'buch'|'engine', info}
//
// `fen`          aktuelle Stellung (nach `verlauf_uci`).
// `verlauf_uci`  alle bisherigen Züge ab Grundstellung (Liste UCI). Das Eröffnungsbuch wird nur genutzt, wenn
//                die Partie in der Grundstellung begann (optional `ausgangsfen`; sonst Standard angenommen).
// `engine`       {analysiere({fen, multipv, movetimeMs, tiefe, knoten}) → Promise<[{uci, cp?|mate?, tiefe}]>};
//                Zeilen nach Rang sortiert, `cp`/`mate` aus Sicht der Seite am Zug (UCI-Konvention).
// `zufall`       () → Zahl in [0,1); Standard Math.random (in Tests ein fester Seed).
// `bedenkzeitMs` optional, 100–5000: begrenzt das Suchbudget und damit die Antwortzeit; ohne Angabe wie bisher. Keine künstliche Wartezeit.
//
// Wichtig (Fair Play): Das ist ausschließlich der Gegner im Spiel in dieser App. Die Analyse der App rechnet
// immer mit voller Stärke; die Begrenzung gilt nur hier. Es werden nie UCI_LimitStrength/UCI_Elo benutzt.
//
// Stärkemodell (alle Zahlen in web/daten/bot_stufen.json, erzeugt aus STUFEN_ANKER):
//   1. Suchbudget (Tiefe, Knoten, Zeitdeckel) – flache Suche = kurzsichtig, übersieht Drohungen.
//   2. MultiPV-Breite: so viele Kandidaten kommen überhaupt in Frage.
//   3. Softmax über die cp-Verluste der Kandidaten (Temperatur T).
//   4. Patzer je Zug: Wahrscheinlichkeit wächst mit der Komplexität (Kandidatenzahl, Abstand Bester–Zweiter,
//      ein „einziger Zug“ wird eher verfehlt); gewählt wird ein Zug mit begrenztem Verlust, auf niedrigen
//      Stufen werden Schlagzüge bevorzugt (menschlich: „erst mal schlagen“).
//   5. Eröffnungsbuch je Ratingklasse (web/daten/bot_eroeffnungen.json, Lichess-Datenbank CC0).
//   6. Gegen Matt in 1 (und Matt in 2) schützt eine Sicherung: ab 1200 Elo wird es fast immer gespielt.

export const BOT_STUFEN = Array.from({ length: 26 }, (_, i) => 500 + i * 100);

/** Stützstellen; dazwischen wird linear (Knoten: logarithmisch) interpoliert. `null` = unbegrenzt. */
export const STUFEN_ANKER = [
  { elo: 500, tiefe: 1, knoten: 200, zeit_ms: 400, multipv: 6, temperatur: 350, patzer: 0.35, max_verlust: 900, schlag: 1.8, buch_tiefe: 4, buch_exponent: 0.6, matt1: 0.55 },
  { elo: 1000, tiefe: 2, knoten: 1000, zeit_ms: 500, multipv: 5, temperatur: 200, patzer: 0.22, max_verlust: 600, schlag: 1.4, buch_tiefe: 6, buch_exponent: 0.8, matt1: 0.9 },
  { elo: 1500, tiefe: 3, knoten: 6000, zeit_ms: 600, multipv: 4, temperatur: 110, patzer: 0.12, max_verlust: 400, schlag: 1.15, buch_tiefe: 8, buch_exponent: 1.0, matt1: 0.985 },
  { elo: 2000, tiefe: 5, knoten: 40000, zeit_ms: 700, multipv: 3, temperatur: 55, patzer: 0.05, max_verlust: 250, schlag: 1.0, buch_tiefe: 10, buch_exponent: 1.0, matt1: 0.998 },
  { elo: 2500, tiefe: 8, knoten: 400000, zeit_ms: 900, multipv: 3, temperatur: 20, patzer: 0.01, max_verlust: 120, schlag: 1.0, buch_tiefe: 12, buch_exponent: 1.0, matt1: 1 },
  { elo: 3000, tiefe: null, knoten: null, zeit_ms: 1500, multipv: 2, temperatur: 1, patzer: 0, max_verlust: 40, schlag: 1.0, buch_tiefe: 12, buch_exponent: 1.0, matt1: 1 },
];

const MATT_CP = 10000;

function lerp(a, b, t) {
  return a + (b - a) * t;
}

/**
 * Kalibrierung (docs/bot_kalibrierung.md): gemessene Spielstärke weicht von der Nennstärke ab; die Parameter einer
 * Nennstufe werden deshalb mit der „internen“ Stufe berechnet. Stützstellen [Nennstufe, interne Stufe].
 */
export const KALIBRIERUNG = [[500, 600], [800, 1110], [1100, 1280], [1400, 1540], [1800, 2095], [2200, 2340], [2600, 2790], [3000, 3000]];

/** Interne Stufe (Parameterwahl) zur Nennstufe; linear zwischen den Stützstellen. */
export function interneStufe(elo) {
  const e = Math.max(500, Math.min(3000, Number(elo) || 1500));
  let i = 0;
  while (i < KALIBRIERUNG.length - 2 && e > KALIBRIERUNG[i + 1][0]) i++;
  const [n0, i0] = KALIBRIERUNG[i];
  const [n1, i1] = KALIBRIERUNG[i + 1];
  return i0 + ((e - n0) / (n1 - n0)) * (i1 - i0);
}

/** Parameter der Stufe `elo` (500–3000, wird auf 500..3000 begrenzt); `elo` im Ergebnis ist die Nennstufe. */
export function parameterFuer(elo) {
  const nenn = Math.max(500, Math.min(3000, Number(elo) || 1500));
  const e = interneStufe(nenn);
  let i = 0;
  while (i < STUFEN_ANKER.length - 2 && e > STUFEN_ANKER[i + 1].elo) i++;
  const a = STUFEN_ANKER[i];
  const b = STUFEN_ANKER[i + 1];
  const t = (e - a.elo) / (b.elo - a.elo);
  const zahl = (name) => lerp(a[name], b[name], t);
  const knoten = (a.knoten === null || b.knoten === null)
    ? (b.knoten === null ? (t >= 0.999 ? null : Math.round(a.knoten * Math.pow(30, t))) : null)
    : Math.round(Math.exp(lerp(Math.log(a.knoten), Math.log(b.knoten), t)));
  return {
    elo: nenn,
    elo_intern: Math.round(e),
    tiefe: b.tiefe === null ? (t >= 0.999 ? null : Math.round(lerp(a.tiefe, 14, t))) : Math.round(lerp(a.tiefe, b.tiefe, t)),
    knoten,
    zeit_ms: Math.round(zahl("zeit_ms")),
    multipv: Math.max(1, Math.round(zahl("multipv"))),
    temperatur: zahl("temperatur"),
    patzer: zahl("patzer"),
    max_verlust: zahl("max_verlust"),
    schlag: zahl("schlag"),
    buch_tiefe: Math.round(zahl("buch_tiefe")),
    buch_exponent: zahl("buch_exponent"),
    matt1: zahl("matt1"),
  };
}

/** Alle Stufen als Tabelle (wird nach web/daten/bot_stufen.json geschrieben). */
export function stufenTabelle() {
  return { version: 1, anker: STUFEN_ANKER, kalibrierung: KALIBRIERUNG, stufen: BOT_STUFEN.map((e) => parameterFuer(e)) };
}

// ---------------------------------------------------------------------------------------------
// Minimale Brett-Hilfen (ohne Zugerzeugung; Legalität kommt von der Engine bzw. aus Partien)
// ---------------------------------------------------------------------------------------------
const FELD = (s) => (s.charCodeAt(0) - 97) + 8 * (s.charCodeAt(1) - 49);

function fenBrett(fen) {
  const brett = new Array(64).fill("");
  const reihen = fen.split(" ")[0].split("/");
  for (let r = 0; r < 8; r++) {
    let f = 0;
    for (const ch of reihen[r]) {
      if (ch >= "1" && ch <= "8") f += Number(ch);
      else brett[(7 - r) * 8 + f++] = ch;
    }
  }
  return brett;
}

/** True, wenn `uci` in `fen` eine Figur schlägt (inkl. en passant). */
export function istSchlag(fen, uci) {
  const brett = fenBrett(fen);
  const von = brett[FELD(uci.slice(0, 2))];
  const nach = FELD(uci.slice(2, 4));
  if (brett[nach] !== "") return true;
  const ep = fen.split(" ")[3];
  return (von === "P" || von === "p") && ep && ep !== "-" && FELD(ep) === nach && uci[0] !== uci[2];
}

/** Wendet einen UCI-Zug auf eine FEN an (ohne Legalitätsprüfung; Rochade, en passant, Umwandlung). */
export function wendeZugAn(fen, uci) {
  const teile = fen.split(" ");
  const brett = fenBrett(fen);
  const von = FELD(uci.slice(0, 2));
  const nach = FELD(uci.slice(2, 4));
  const figur = brett[von];
  const weiss = teile[1] === "w";
  let rechte = teile[2] === "-" ? "" : teile[2];
  const schlag = brett[nach] !== "" || ((figur === "P" || figur === "p") && uci[0] !== uci[2]);
  // en passant
  if ((figur === "P" || figur === "p") && uci[0] !== uci[2] && brett[nach] === "") brett[nach + (weiss ? -8 : 8)] = "";
  brett[nach] = uci.length > 4 ? (weiss ? uci[4].toUpperCase() : uci[4].toLowerCase()) : figur;
  brett[von] = "";
  // Rochade: Turm mitziehen
  if ((figur === "K" || figur === "k") && Math.abs(nach - von) === 2) {
    const reihe = von - (von % 8);
    if (nach > von) { brett[reihe + 5] = brett[reihe + 7]; brett[reihe + 7] = ""; }
    else { brett[reihe + 3] = brett[reihe]; brett[reihe] = ""; }
  }
  const entfernen = (zeichen) => { rechte = rechte.split("").filter((c) => !zeichen.includes(c)).join(""); };
  if (figur === "K") entfernen("KQ");
  if (figur === "k") entfernen("kq");
  for (const [feld, z] of [[0, "Q"], [7, "K"], [56, "q"], [63, "k"]]) if (von === feld || nach === feld) entfernen(z);
  let ep = "-";
  if ((figur === "P" || figur === "p") && Math.abs(nach - von) === 16) {
    const m = (von + nach) / 2;
    ep = String.fromCharCode(97 + (m % 8)) + String(Math.floor(m / 8) + 1);
  }
  const reihen = [];
  for (let r = 7; r >= 0; r--) {
    let s = "";
    let leer = 0;
    for (let f = 0; f < 8; f++) {
      const c = brett[r * 8 + f];
      if (c === "") leer++;
      else { if (leer) s += leer; leer = 0; s += c; }
    }
    if (leer) s += leer;
    reihen.push(s);
  }
  const halb = (figur === "P" || figur === "p" || schlag) ? 0 : Number(teile[4] || 0) + 1;
  const nummer = Number(teile[5] || 1) + (weiss ? 0 : 1);
  return `${reihen.join("/")} ${weiss ? "b" : "w"} ${rechte || "-"} ${ep} ${halb} ${nummer}`;
}

// ---------------------------------------------------------------------------------------------
// Eröffnungsbuch
// ---------------------------------------------------------------------------------------------
/** Ratingklassen des Buchs (untere Grenze inklusive); passt zu training/bot/eroeffnungen_bauen.py. */
export const BUCH_BAENDER = [
  { name: "<800", von: 0, bis: 800 },
  { name: "800-1100", von: 800, bis: 1100 },
  { name: "1100-1400", von: 1100, bis: 1400 },
  { name: "1400-1700", von: 1400, bis: 1700 },
  { name: "1700-2000", von: 1700, bis: 2000 },
  { name: "2000-2300", von: 2000, bis: 2300 },
  { name: ">2300", von: 2300, bis: 99999 },
];

let buchDaten = null;
let buchVersuch = null;

/** Setzt das Buch von außen (Tests, Handy); Format siehe training/bot/eroeffnungen_bauen.py. */
export function setzeBuch(daten) {
  buchDaten = daten;
}

async function ladeBuch() {
  if (buchDaten) return buchDaten;
  if (!buchVersuch) {
    buchVersuch = (async () => {
      try {
        if (typeof process !== "undefined" && process.versions && process.versions.node) {
          const fs = await import("node:fs/promises");
          const url = new URL("./daten/bot_eroeffnungen.json", import.meta.url);
          buchDaten = JSON.parse(await fs.readFile(url, "utf8"));
        } else {
          const antwort = await fetch(new URL("./daten/bot_eroeffnungen.json", import.meta.url));
          if (antwort.ok) buchDaten = await antwort.json();
        }
      } catch (_) {
        buchDaten = null; // ohne Buch spielt der Bot ab dem ersten Zug mit der Engine
      }
      return buchDaten;
    })();
  }
  return buchVersuch;
}

function bandFuer(elo) {
  return BUCH_BAENDER.find((b) => elo >= b.von && elo < b.bis) || BUCH_BAENDER[BUCH_BAENDER.length - 1];
}

const GRUNDSTELLUNG = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

function buchZug(buch, verlauf, par, zufall) {
  const tabelle = buch && buch.baender && (buch.baender[bandFuer(par.elo).name] || buch.baender.alle);
  if (!tabelle || verlauf.length >= par.buch_tiefe) return null;
  const eintrag = tabelle[verlauf.join(" ")];
  if (!eintrag) return null;
  const zuege = Object.entries(eintrag);
  if (zuege.length === 0) return null;
  const gewichte = zuege.map(([, n]) => Math.pow(n, par.buch_exponent));
  const summe = gewichte.reduce((a, b) => a + b, 0);
  let r = zufall() * summe;
  for (let i = 0; i < zuege.length; i++) {
    r -= gewichte[i];
    if (r <= 0) return zuege[i][0];
  }
  return zuege[zuege.length - 1][0];
}

// ---------------------------------------------------------------------------------------------
// Zugwahl
// ---------------------------------------------------------------------------------------------
function wert(zeile) {
  if (zeile.mate !== undefined && zeile.mate !== null) {
    return zeile.mate > 0 ? MATT_CP - 10 * zeile.mate : -MATT_CP - 10 * zeile.mate;
  }
  return zeile.cp ?? 0;
}

const MIN_PATZER_VERLUST = 50;

/** Wählt aus den Engine-Zeilen einen Zug; reine Funktion (testbar). Rückgabe {uci, grund, komplexitaet}. */
export function waehleZug(zeilen, fen, par, zufall) {
  const kand = zeilen
    .filter((z) => z && typeof z.uci === "string")
    .map((z) => ({ uci: z.uci, v: wert(z), mate: z.mate ?? null }))
    .sort((a, b) => b.v - a.v)
    .slice(0, Math.max(1, par.multipv));
  if (kand.length === 0) throw new Error("Engine lieferte keinen Zug");
  const bester = kand[0];
  for (const k of kand) k.verlust = bester.v - k.v;
  if (kand.length === 1) return { uci: bester.uci, grund: "einziger", komplexitaet: 0 };

  // Komplexität: Wie viele Züge sind nahezu gleichwertig? Ein offensichtlicher Zug (großer Abstand zum Zweitbesten,
  // vor allem Zurückschlagen) ist einfach und macht Fehler nicht wahrscheinlicher.
  const luecke = Math.min(kand[1].verlust, 600);
  const nahe = kand.filter((k) => k.verlust <= 150).length;
  const offensichtlich = luecke >= 200 && istSchlag(fen, bester.uci);
  const komplexitaet = offensichtlich ? 0.1 : Math.max(0, Math.min(1, nahe / 4) * 0.6 + Math.min(1, kand.length / 5) * 0.4 - Math.min(0.3, luecke / 1000));

  // Sicherung: Matt in 1/2 wird je nach Stufe fast immer gespielt; sonst wurde es „übersehen“ (menschlich).
  let uebersehen = false;
  if (bester.mate !== null && bester.mate > 0 && bester.mate <= 2) {
    if (zufall() < par.matt1) return { uci: bester.uci, grund: "matt", komplexitaet };
    uebersehen = true;
  }

  // 1. Patzer: ein unvollkommener Zug mit begrenztem Verlust (Schlagzüge bevorzugt)
  // Offensichtliches Zurückschlagen wird kaum verpasst (nimmt mit der Stärke auf 0 ab, ab 2000 nie).
  const pPatzer = offensichtlich ? par.patzer * 0.1 * Math.max(0, (2000 - par.elo) / 1500) : par.patzer * (0.5 + 0.8 * komplexitaet);
  if (uebersehen || zufall() < pPatzer) {
    // Ein Patzer muss ein echter sein (mindestens MIN_PATZER_VERLUST cp schlechter), aber nicht absurd (max_verlust).
    const moegliche = kand.slice(1).filter((k) => uebersehen || (k.verlust >= MIN_PATZER_VERLUST && k.verlust <= par.max_verlust));
    if (moegliche.length > 0) {
      const gew = moegliche.map((k) => (istSchlag(fen, k.uci) ? par.schlag : 1));
      const s = gew.reduce((a, b) => a + b, 0);
      let r = zufall() * s;
      for (let i = 0; i < moegliche.length; i++) {
        r -= gew[i];
        if (r <= 0) return { uci: moegliche[i].uci, grund: "patzer", komplexitaet };
      }
      return { uci: moegliche[moegliche.length - 1].uci, grund: "patzer", komplexitaet };
    }
  }

  // 2. Softmax über den Verlust (Temperatur T); Schlagzüge leicht bevorzugt
  const T = Math.max(par.temperatur * (offensichtlich ? 0.4 : 1), 0.5);
  const gew = kand.map((k) => Math.exp(-k.verlust / T) * (istSchlag(fen, k.uci) ? par.schlag : 1));
  const s = gew.reduce((a, b) => a + b, 0);
  let r = zufall() * s;
  for (let i = 0; i < kand.length; i++) {
    r -= gew[i];
    if (r <= 0) return { uci: kand[i].uci, grund: "softmax", komplexitaet };
  }
  return { uci: bester.uci, grund: "softmax", komplexitaet };
}

/**
 * Bestimmt den Zug des Bots.
 * @param {{fen:string, verlauf_uci?:string[], elo:number, engine:object, zufall?:()=>number, ausgangsfen?:string, buch?:object}} p
 */
export async function botZug({ fen, verlauf_uci = [], elo, engine, zufall = Math.random, ausgangsfen, buch, bedenkzeitMs }) {
  const par = parameterFuer(elo);
  const zeitLimit = bedenkzeitMs === undefined || bedenkzeitMs === null ? null : Math.max(100, Math.min(5000, Number(bedenkzeitMs) || 100));
  const verlauf = verlauf_uci || [];
  const ausGrundstellung = !ausgangsfen || ausgangsfen.split(" ").slice(0, 4).join(" ") === GRUNDSTELLUNG.split(" ").slice(0, 4).join(" ");
  if (ausGrundstellung && verlauf.length < par.buch_tiefe) {
    const daten = buch || (await ladeBuch());
    const zug = buchZug(daten, verlauf, par, zufall);
    if (zug) {
      return { uci: zug, quelle: "buch", info: { elo: par.elo, band: bandFuer(par.elo).name } };
    }
  }
  // Bedenkzeit: begrenzt die Rechenzeit (Stärke hängt weiter vor allem von `elo` ab: Tiefe/Knoten/Auswahl bleiben).
  // Ohne Tiefen-/Knotenlimit (Stufe 3000) darf die Engine die Bedenkzeit nutzen.
  const unbegrenzt = par.tiefe === null && par.knoten === null;
  const rechenzeit = zeitLimit === null ? par.zeit_ms : unbegrenzt ? Math.round(zeitLimit * 0.8) : Math.min(par.zeit_ms, Math.max(50, Math.round(zeitLimit * 0.8)));
  const zeilen = await engine.analysiere({
    fen,
    multipv: par.multipv,
    movetimeMs: rechenzeit,
    tiefe: par.tiefe ?? undefined,
    knoten: par.knoten ?? undefined,
  });
  const wahl = waehleZug(zeilen, fen, par, zufall);
  const besterZeile = zeilen[0] || {};
  return {
    uci: wahl.uci,
    quelle: "engine",
    info: { elo: par.elo, bedenkzeit_ms: zeitLimit, rechenzeit_ms: rechenzeit, grund: wahl.grund, komplexitaet: Number(wahl.komplexitaet.toFixed(3)), tiefe: besterZeile.tiefe ?? null, kandidaten: zeilen.length },
  };
}

// ---------------------------------------------------------------------------------------------
// Adapter für die Desktop-Oberfläche: nutzt den bestehenden Server (POST /api/analyse, volle Engine, MultiPV).
// Das Suchbudget wird auf die Server-Modi abgebildet (Tiefe → Modus „tiefe“; sonst nach Zeit). `knoten` kennt der
// Server nicht; dort begrenzt die Tiefe. Für die Handy-WASM-Variante implementiert Agent 8 dieselbe Schnittstelle.
// ---------------------------------------------------------------------------------------------
/** @param {string} basis Basis-URL ("" = gleicher Ursprung) @param {typeof fetch} [holen] */
export function engineVonServer(basis = "", holen = (...a) => fetch(...a)) {
  let zaehler = 0;
  return {
    async analysiere({ fen, multipv = 1, movetimeMs, tiefe }) {
      const modus = tiefe ? "tiefe" : movetimeMs <= 900 ? "schnell" : movetimeMs <= 3000 ? "normal" : "gruendlich";
      const auftrag = { fen, zuege: [], modus, multipv: Math.min(5, multipv), mit_drohung: false, analyse_id: `bot-${Date.now()}-${zaehler++}` };
      if (tiefe) auftrag.tiefe = tiefe;
      const antwort = await holen(`${basis}/api/analyse`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(auftrag) });
      if (!antwort.ok) throw new Error(`Analyse fehlgeschlagen (${antwort.status})`);
      const daten = await antwort.json();
      return (daten.kandidaten || []).map((k) => ({
        uci: k.zug_uci,
        ...(k.matt_am_zug !== null && k.matt_am_zug !== undefined ? { mate: k.matt_am_zug } : { cp: k.cp_am_zug }),
        tiefe: k.tiefe,
      }));
    },
  };
}