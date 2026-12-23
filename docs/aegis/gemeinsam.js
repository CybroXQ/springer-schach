// Agent 8 – gemeinsame Hilfen der Oberfläche (app.js, partie.js, training.js, einstellungen.js).
// Gemeinsamer Zustand (Einstellungen, Status), DOM-Bau ohne innerHTML, Notation, Brett-Erzeugung mit
// chessground, legale Ziele aus chess.js, Umwandlungs-Auswahl. Keine fremden Abhängigkeiten.

import { Chessground } from "./vendor/chessground/chessground.min.js";
import { Chess } from "./vendor/chess.js/chess.js";

export { Chess, Chessground };
import { KLASSEN } from "./klassen.js";

/** Gemeinsamer Zustand; wird von app.js befüllt. */
export const Z = {
  einstellungen: null, // Antwort von GET /api/einstellungen (Feld "einstellungen")
  aenderbar: [],
  status: null, // Serverstatus
};

export const START_FEN = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

export const BRUSHES = {
  green: { key: "green", color: "#15781b", opacity: 0.9, lineWidth: 14 },
  gelb: { key: "gelb", color: "#e6c619", opacity: 0.92, lineWidth: 10 },
  orange: { key: "orange", color: "#e68f00", opacity: 0.92, lineWidth: 7 },
  drohung: { key: "drohung", color: "#c0392b", opacity: 0.5, lineWidth: 9 },
  besser: { key: "besser", color: "#1565c0", opacity: 0.9, lineWidth: 11 },
};

for (const [k, v] of Object.entries(KLASSEN)) [14, 10, 7].forEach((breite, i) => (BRUSHES[k + (i + 1)] = { key: k + (i + 1), color: v.farben?.[i] || v.farbe, opacity: 0.92, lineWidth: breite }));

/** Kurzform für Elemente: el("button", {class:"x", onclick: f}, "Text", kind). */
export function el(tag, eig = {}, ...kinder) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(eig || {})) {
    if (v === null || v === undefined || v === false) continue;
    if (k === "class") e.className = v;
    else if (k === "text") e.textContent = v;
    else if (k.startsWith("on") && typeof v === "function") e.addEventListener(k.slice(2), v);
    else if (k === "dataset") Object.assign(e.dataset, v);
    else if (v === true) e.setAttribute(k, "");
    else e.setAttribute(k, String(v));
  }
  for (const kind of kinder.flat()) {
    if (kind === null || kind === undefined || kind === false) continue;
    e.append(kind instanceof Node ? kind : document.createTextNode(String(kind)));
  }
  return e;
}

export function leeren(knoten) {
  while (knoten.firstChild) knoten.removeChild(knoten.firstChild);
  return knoten;
}

export const $ = (sel, wurzel = document) => wurzel.querySelector(sel);

/** Meldung in der Statuszeile (aria-live). art: "info" | "fehler". */
export function sag(text, art = "info") {
  const z = document.getElementById("status-meldung");
  if (!z) return;
  z.textContent = text || "";
  z.dataset.art = art;
}

export function notation() {
  return Z.einstellungen?.oberflaeche?.figurenbuchstaben === "englisch" ? "englisch" : "deutsch";
}

/** SAN (englisch) → in der gewählten Notation. */
export function sanAnzeige(sanEnglisch) {
  if (notation() === "englisch") return sanEnglisch;
  return sanEnglisch
    .replace(/^([KQRBN])/, (m) => ({ K: "K", Q: "D", R: "T", B: "L", N: "S" })[m])
    .replace(/=([QRBN])/, (_, m) => "=" + { Q: "D", R: "T", B: "L", N: "S" }[m]);
}

/** SAN-Feld eines Kandidaten/Halbzugs je nach Notation. */
export function sanVon(obj) {
  return notation() === "englisch" ? obj.san : obj.san_deutsch;
}

const MOTIVE = {
  matt: "Matt", mattdrohung: "Mattdrohung", schach: "Schach", schlagzug: "Schlagzug", materialgewinn: "Materialgewinn", damengewinn: "Damengewinn",
  qualitaetsgewinn: "Qualitätsgewinn", figurengewinn: "Figurengewinn", bauerngewinn: "Bauerngewinn", remis_rettung: "Remis-Rettung", gabel: "Gabel",
  springergabel: "Springergabel", bauerngabel: "Bauerngabel", damengabel: "Doppelangriff der Dame", koenigsgabel: "Königsgabel",
  fesselung_absolut: "Fesselung", fesselung_relativ: "Fesselung", spiess: "Spieß", abzugsangriff: "Abzugsangriff", abzugsschach: "Abzugsschach",
  doppelschach: "Doppelschach", ueberlastung: "Überlastung", ablenkung: "Ablenkung", hinlenkung: "Hinlenkung",
  beseitigung_verteidiger: "Beseitigung des Verteidigers", zwischenzug: "Zwischenzug", haengende_figur: "Hängende Figur",
  unzureichend_gedeckt: "Unzureichend gedeckte Figur", roentgen: "Röntgenangriff", desperado: "Desperado", umwandlung: "Umwandlung",
  unterverwandlung: "Unterverwandlung", freibauer: "Freibauer", patt: "Patt", dauerschach: "Dauerschach", zugzwang: "Zugzwang", rochade: "Rochade",
  en_passant: "En passant", matt_verpasst: "Matt verpasst", matt_zugelassen: "Matt zugelassen",
};
/** Anzeigename eines Motiv-Schlüssels (Quelle: analyse/erklaerung.py MOTIV_NAMEN; unbekannte Schlüssel werden lesbar gemacht). */
export function motivName(schluessel) {
  return MOTIVE[schluessel] || schluessel.replace(/_/g, " ").replace(/^./, (c) => c.toUpperCase());
}

export function varianteVon(k) {
  return notation() === "englisch" ? k.variante_text_englisch || k.variante_text : k.variante_text;
}

/** Legale Zielfelder für chessground aus chess.js. */
export function dests(chess) {
  const m = new Map();
  for (const z of chess.moves({ verbose: true })) {
    if (!m.has(z.from)) m.set(z.from, []);
    const liste = m.get(z.from);
    if (!liste.includes(z.to)) liste.push(z.to);
  }
  return m;
}

export function uciVon(zug) {
  return zug.from + zug.to + (zug.promotion || "");
}

/** Führt einen UCI-Zug in chess.js aus; null bei illegalem Zug. */
export function ziehe(chess, uci) {
  try {
    return chess.move({ from: uci.slice(0, 2), to: uci.slice(2, 4), promotion: uci[4] || undefined });
  } catch {
    return null;
  }
}

export function neuesSpiel(fen) {
  try {
    return new Chess(fen);
  } catch {
    return null;
  }
}

/** Zugnummern-Text für Variantenzeile, z. B. "12." oder "12..." */
export function zugPraefix(chessVorher, index) {
  const weissBeginnt = chessVorher.turn() === "w";
  const nr = Number(chessVorher.fen().split(" ")[5] || 1);
  const halb = index + (weissBeginnt ? 0 : 1);
  const num = nr + Math.floor(halb / 2);
  const istWeiss = halb % 2 === 0;
  return istWeiss ? `${num}.` : index === 0 ? `${num}...` : "";
}

export function ansichtAktiv() {
  return document.querySelector("#navigation [aria-current='page']")?.dataset.bereich || "analyse";
}

let _promotionOffen = false;
/** Fragt die Umwandlungsfigur ab; liefert "q"|"r"|"b"|"n" oder null (abgebrochen). */
export function fragePromotion() {
  const dlg = document.getElementById("promotion-dialog");
  if (!dlg || _promotionOffen) return Promise.resolve(null);
  _promotionOffen = true;
  return new Promise((ok) => {
    const behandeln = () => {
      dlg.removeEventListener("close", behandeln);
      _promotionOffen = false;
      ok(dlg.returnValue && dlg.returnValue !== "abbruch" ? dlg.returnValue : null);
    };
    dlg.returnValue = "";
    dlg.addEventListener("close", behandeln);
    if (typeof dlg.showModal === "function") dlg.showModal();
    else dlg.setAttribute("open", "");
    dlg.querySelector("button")?.focus();
  });
}

export function reduzierteBewegung() {
  return window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

/** Erzeugt ein chessground-Brett im Container. */
export function erzeugeBrett(container, optionen = {}) {
  const o = Z.einstellungen?.oberflaeche || {};
  return Chessground(container, {
    coordinates: o.koordinaten !== false,
    animation: { enabled: !reduzierteBewegung(), duration: 180 },
    highlight: { lastMove: true, check: true },
    premovable: { enabled: false },
    drawable: { enabled: true, visible: true, brushes: BRUSHES },
    movable: { free: false, showDests: true },
    draggable: { showGhost: true },
    ...optionen,
  });
}

/** Setzt Stellung auf ein chessground-Brett; interaktiv nur mit onZug. */
export function zeigeStellung(cg, chess, { letzterZug = null, onZug = null, pfeile = [] } = {}) {
  const farbe = chess.turn() === "w" ? "white" : "black";
  cg.set({
    fen: chess.fen(),
    turnColor: farbe,
    check: chess.inCheck(),
    lastMove: letzterZug,
    movable: onZug
      ? { free: false, color: chess.isGameOver() ? undefined : farbe, dests: dests(chess), showDests: true, events: { after: onZug } }
      : { free: false, color: undefined, dests: new Map() },
  });
  cg.setAutoShapes(pfeile);
}

/** Pfeil-Form aus UCI. */
export function pfeil(uci, brush, extra = {}) {
  return { orig: uci.slice(0, 2), dest: uci.slice(2, 4), brush, ...extra };
}

export function zufallsId() {
  const a = new Uint8Array(6);
  crypto.getRandomValues(a);
  return [...a].map((b) => b.toString(16).padStart(2, "0")).join("");
}

export function fehlerText(e) {
  if (e && e.text) return e.hinweis ? `${e.text} ${e.hinweis}` : e.text;
  return String(e?.message || e);
}

/** Meldungen (Meldung-Objekte oder Strings) als Liste darstellen. */
export function meldungenZeigen(ziel, meldungen) {
  leeren(ziel);
  for (const m of meldungen || []) {
    const text = typeof m === "string" ? m : m.text;
    const hinweis = typeof m === "string" ? "" : m.hinweis;
    const schwere = typeof m === "string" ? "info" : m.schwere || "info";
    ziel.append(
      el("p", { class: `meldung meldung-${schwere}` },
        el("strong", {}, { fehler: "Fehler: ", warnung: "Hinweis: ", info: "" }[schwere] || ""),
        text, hinweis ? ` ${hinweis}` : ""),
    );
  }
}

export function setzeTheme() {
  const t = Z.einstellungen?.oberflaeche?.theme || "system";
  if (t === "system") delete document.documentElement.dataset.theme;
  else document.documentElement.dataset.theme = t;
}
