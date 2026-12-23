// Agent 5 – reine Hilfsfunktionen des Brett-Editors (ohne DOM, deshalb mit Node testbar).
// Genutzt von editor.js und bildimport.js. Der Server bleibt die Wahrheit für die Gültigkeit (POST /api/pruefen);
// hier steht nur das Zerlegen/Zusammensetzen von FEN, der Undo/Redo-Verlauf und Geometrie.

export const FIGUREN_REIHENFOLGE = ["K", "Q", "R", "B", "N", "P", "k", "q", "r", "b", "n", "p"];

const ROLLEN = { p: "pawn", n: "knight", b: "bishop", r: "rook", q: "queen", k: "king" };
const NAMEN = {
  P: "Weißer Bauer", N: "Weißer Springer", B: "Weißer Läufer", R: "Weißer Turm", Q: "Weiße Dame", K: "Weißer König",
  p: "Schwarzer Bauer", n: "Schwarzer Springer", b: "Schwarzer Läufer", r: "Schwarzer Turm", q: "Schwarze Dame", k: "Schwarzer König",
};

/** FEN-Buchstabe → chessground-Figur `{role, color}`. */
export function figurAusSymbol(symbol) {
  const klein = symbol.toLowerCase();
  if (!ROLLEN[klein]) return null;
  return { role: ROLLEN[klein], color: symbol === klein ? "black" : "white" };
}

/** chessground-Figur → FEN-Buchstabe. */
export function symbolAusFigur(figur) {
  const eintrag = Object.entries(ROLLEN).find(([, rolle]) => rolle === figur.role);
  if (!eintrag) return "";
  return figur.color === "white" ? eintrag[0].toUpperCase() : eintrag[0];
}

/** Deutscher Name einer Figur (für Beschriftungen/Screenreader). */
export function figurName(symbol) {
  return NAMEN[symbol] || "Unbekannte Figur";
}

/**
 * Zerlegt eine (auch unvollständige) FEN in ihre Felder. Fehlende Felder bleiben `null`.
 * @param {string} fen
 */
export function zerlegeFen(fen) {
  const t = String(fen || "").trim().split(/\s+/);
  return {
    teil: t[0] || "",
    seite: t[1] === "b" ? "b" : t[1] === "w" ? "w" : null,
    rochade: t[2] ?? null,
    ep: t[3] ?? null,
    halb: t[4] !== undefined && /^\d+$/.test(t[4]) ? parseInt(t[4], 10) : null,
    zug: t[5] !== undefined && /^\d+$/.test(t[5]) ? parseInt(t[5], 10) : null,
  };
}

/** Rochade-Zeichenkette („KQkq“, „Kq“, „-“) → `{K,Q,k,q}`. */
export function rochadeObjekt(text) {
  const s = text || "-";
  return { K: s.includes("K"), Q: s.includes("Q"), k: s.includes("k"), q: s.includes("q") };
}

/** `{K,Q,k,q}` → „KQkq“-Teilmenge oder „-“. */
export function rochadeText(obj) {
  const s = ["K", "Q", "k", "q"].filter((c) => obj[c]).join("");
  return s || "-";
}

/** Schnittmenge der gewünschten mit den erlaubten Rochaderechten (beide als Text). */
export function rochadeSchnitt(wunsch, erlaubt) {
  const e = erlaubt || "-";
  return rochadeText(Object.fromEntries(["K", "Q", "k", "q"].map((c) => [c, wunsch[c] && e.includes(c)])));
}

/** Setzt eine vollständige FEN aus den Editorwerten zusammen. */
export function baueFen({ teil, weissAmZug, rochade, ep, halb, zug }) {
  return `${teil} ${weissAmZug ? "w" : "b"} ${rochade || "-"} ${ep || "-"} ${halb ?? 0} ${zug ?? 1}`;
}

/** Feldname (z. B. „e4“) unter einem Punkt; `null` außerhalb des Bretts. `rect`: {left, top, width, height}. */
export function feldVonPunkt(x, y, rect, orientierung) {
  const fx = Math.floor(((x - rect.left) / rect.width) * 8);
  const fy = Math.floor(((y - rect.top) / rect.height) * 8);
  if (fx < 0 || fx > 7 || fy < 0 || fy > 7) return null;
  const datei = orientierung === "white" ? fx : 7 - fx;
  const reihe = orientierung === "white" ? 7 - fy : fy;
  return "abcdefgh"[datei] + (reihe + 1);
}

/** Alle Felder, die die ep-Auswahl anbieten würde, passend zur Seite am Zug (Sortierung a→h). */
export function epFelderFuerSeite(weissAmZug) {
  const reihe = weissAmZug ? "6" : "3";
  return [..."abcdefgh"].map((d) => d + reihe);
}

/** Verlauf für Rückgängig/Wiederholen. Speichert beliebige (unveränderliche) Zustandsstrings. */
export class Verlauf {
  constructor(max = 200) {
    this.max = max;
    this.liste = [];
    this.pos = -1;
  }

  /** Neuen Zustand merken (verwirft „Wiederholen“-Zweig; gleiche Zustände hintereinander zählen nicht doppelt). */
  push(zustand) {
    if (this.pos >= 0 && this.liste[this.pos] === zustand) return false;
    this.liste = this.liste.slice(0, this.pos + 1);
    this.liste.push(zustand);
    if (this.liste.length > this.max) this.liste.shift();
    this.pos = this.liste.length - 1;
    return true;
  }

  get kannZurueck() {
    return this.pos > 0;
  }

  get kannVor() {
    return this.pos >= 0 && this.pos < this.liste.length - 1;
  }

  zurueck() {
    return this.kannZurueck ? this.liste[--this.pos] : null;
  }

  vor() {
    return this.kannVor ? this.liste[++this.pos] : null;
  }
}

/** Teil-FEN (nur Figurenteil) → 8×8-Feld mit FEN-Buchstaben oder `null`, Reihe 8 zuerst. Wirft bei Syntaxfehlern. */
export function teilZuMatrix(teil) {
  const reihen = teil.split("/");
  if (reihen.length !== 8) throw new Error("Die Figurenstellung braucht 8 Reihen.");
  return reihen.map((r, i) => {
    const zeile = [];
    for (const z of r) {
      if (/[1-8]/.test(z)) for (let k = 0; k < Number(z); k++) zeile.push(null);
      else if (/[pnbrqkPNBRQK]/.test(z)) zeile.push(z);
      else throw new Error(`Ungültiges Zeichen „${z}“ in Reihe ${8 - i}.`);
    }
    if (zeile.length !== 8) throw new Error(`Reihe ${8 - i} hat ${zeile.length} statt 8 Felder.`);
    return zeile;
  });
}

/** 8×8-Matrix (Reihe 8 zuerst) → Figurenteil der FEN. */
export function matrixZuTeil(matrix) {
  return matrix
    .map((zeile) => {
      let s = "";
      let leer = 0;
      for (const f of zeile) {
        if (f) {
          if (leer) s += leer;
          leer = 0;
          s += f;
        } else leer++;
      }
      return s + (leer || "");
    })
    .join("/");
}
