// Agent 8 – Handy-Seite: Gültigkeitsprüfung einer aufgestellten Stellung im Browser (chess.js plus Regeln, die chess.js nicht
// prüft). Antwortformat wie POST /api/pruefen: {gueltig, fen, meldungen:[{schwere,text,hinweis}], rochade_vorschlag}.
// Reine Funktion ohne DOM.

import { Chess } from "../gemeinsam.js";

const fehler = (text, hinweis = "") => ({ schwere: "fehler", text, hinweis });

/** Rochaderechte, die nach der Figurenaufstellung überhaupt möglich sind („KQkq“-Teilmenge oder „-“). */
export function moeglicheRochade(teil) {
  const reihen = teil.split("/");
  const feld = (r, d) => {
    let s = reihen[8 - r];
    let i = 0;
    for (const ch of s) {
      if (/\d/.test(ch)) i += Number(ch);
      else {
        if (i === d) return ch;
        i++;
      }
    }
    return "";
  };
  let r = "";
  if (feld(1, 4) === "K" && feld(1, 7) === "R") r += "K";
  if (feld(1, 4) === "K" && feld(1, 0) === "R") r += "Q";
  if (feld(8, 4) === "k" && feld(8, 7) === "r") r += "k";
  if (feld(8, 4) === "k" && feld(8, 0) === "r") r += "q";
  return r || "-";
}

/**
 * @param {string} teil Figurenstellung der FEN (nur das erste Feld)
 * @param {"w"|"b"} seite Seite am Zug
 * @param {string} rochade gewünschte Rochaderechte („KQkq“-Teilmenge oder „-“)
 */
export function pruefeAufstellung(teil, seite, rochade = "-") {
  const meldungen = [];
  const zaehle = (ch) => (teil.match(new RegExp(ch, "g")) || []).length;
  const wk = zaehle("K"), sk = zaehle("k");
  if (wk !== 1) meldungen.push(fehler(wk === 0 ? "Es fehlt der weiße König." : "Es gibt mehr als einen weißen König.", "Jede Seite braucht genau einen König."));
  if (sk !== 1) meldungen.push(fehler(sk === 0 ? "Es fehlt der schwarze König." : "Es gibt mehr als einen schwarzen König.", "Jede Seite braucht genau einen König."));
  const reihen = teil.split("/");
  if (/[Pp]/.test(reihen[0] + reihen[7])) meldungen.push(fehler("Ein Bauer steht auf der ersten oder letzten Reihe.", "Bauern können dort nicht stehen; sie wären umgewandelt."));
  if (zaehle("P") > 8) meldungen.push(fehler("Weiß hat mehr als 8 Bauern.", ""));
  if (zaehle("p") > 8) meldungen.push(fehler("Schwarz hat mehr als 8 Bauern.", ""));
  const weiss = (teil.match(/[KQRBNP]/g) || []).length;
  const schwarz = (teil.match(/[kqrbnp]/g) || []).length;
  if (weiss > 16) meldungen.push(fehler("Weiß hat mehr als 16 Figuren.", ""));
  if (schwarz > 16) meldungen.push(fehler("Schwarz hat mehr als 16 Figuren.", ""));
  if (meldungen.length) return { gueltig: false, fen: null, meldungen, rochade_vorschlag: "-" };

  const moeglich = moeglicheRochade(teil);
  const echt = ["K", "Q", "k", "q"].filter((c) => rochade.includes(c) && moeglich.includes(c)).join("") || "-";
  const fen = `${teil} ${seite} ${echt} - 0 1`;
  let c;
  try {
    c = new Chess(fen);
  } catch (e) {
    return { gueltig: false, fen: null, meldungen: [fehler("Die Stellung ist ungültig.", String(e.message || e))], rochade_vorschlag: moeglich };
  }
  // Die Seite, die NICHT am Zug ist, darf nicht im Schach stehen.
  const gegner = seite === "w" ? "b" : "w";
  let koenig = null;
  c.board().forEach((reihe) => reihe.forEach((f) => { if (f && f.type === "k" && f.color === gegner) koenig = f.square; }));
  if (koenig && c.isAttacked(koenig, seite)) {
    return {
      gueltig: false,
      fen: null,
      meldungen: [fehler(`Der ${gegner === "w" ? "weiße" : "schwarze"} König steht im Schach, obwohl ${seite === "w" ? "Weiß" : "Schwarz"} am Zug ist.`, "Stelle die Seite am Zug um oder korrigiere die Figuren.")],
      rochade_vorschlag: moeglich,
    };
  }
  const hinweise = [];
  if (rochade !== echt && rochade !== "-") hinweise.push({ schwere: "warnung", text: "Einige Rochaderechte passen nicht zur Aufstellung und wurden entfernt.", hinweis: "" });
  if (c.isGameOver()) hinweise.push({ schwere: "info", text: c.isCheckmate() ? "Die Seite am Zug ist schachmatt." : "Die Stellung ist remis (Patt oder zu wenig Material).", hinweis: "" });
  return { gueltig: true, fen, meldungen: hinweise, rochade_vorschlag: moeglich };
}
