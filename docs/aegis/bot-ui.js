// Agent 8 – Oberfläche „Gegen den Bot spielen“ (Desktop-App und Handy-Seite teilen sich dieses Modul).
// Die Zugwahl und die Stärkestufen kommen aus web/bot.js (Agent 6B, feste Schnittstelle):
//   import { BOT_STUFEN, botZug } from "./bot.js";  await botZug({fen, verlauf_uci, elo, engine, zufall}) → {uci, quelle, info}
// Fehlt bot.js noch, wird bot-platzhalter.js (gleiche Schnittstelle, keine Stärkelogik) geladen und das angezeigt.
// `engine` = {analysiere({fen, multipv, movetimeMs, tiefe, knoten}) → Promise<[{uci, cp?|mate?, tiefe}]>} (vom Aufrufer geliefert).
// Während einer laufenden Partie ist die Analyse-Anzeige ausgeblendet (beiStatus(true) → der Aufrufer sperrt die Analyse);
// erst nach Partieende (beiStatus(false)) ist sie wieder erreichbar.

import { BEDENKZEITEN, STANDARD_INDEX, zeitVonIndex, zeitText } from "./bedenkzeit.js";
import { Chess, START_FEN, el, leeren, erzeugeBrett, zeigeStellung, ziehe, fragePromotion, sanAnzeige, sag } from "./gemeinsam.js";

async function ladeBot() {
  try {
    const m = await import("./bot.js");
    if (typeof m.botZug === "function") return { ...m, platzhalter: false };
  } catch {
    /* bot.js fehlt oder ist fehlerhaft → Platzhalter */
  }
  const p = await import("./bot-platzhalter.js");
  return { ...p, platzhalter: true };
}

function stufenListe(BOT_STUFEN) {
  let werte = [];
  if (Array.isArray(BOT_STUFEN)) werte = BOT_STUFEN.map((s) => (typeof s === "number" ? s : Number(s?.elo ?? s?.wert)));
  else if (BOT_STUFEN && typeof BOT_STUFEN === "object") werte = Object.keys(BOT_STUFEN).map(Number);
  werte = [...new Set(werte.filter((x) => Number.isFinite(x)))].sort((a, b) => a - b);
  return werte.length ? werte : Array.from({ length: 26 }, (_, i) => 500 + i * 100);
}

const ERGEBNIS_TEXT = {
  "1-0": "Weiß gewinnt",
  "0-1": "Schwarz gewinnt",
  "1/2-1/2": "Remis",
};

/**
 * @param {HTMLElement} wurzel Container, in dem die Ansicht aufgebaut wird
 * @param {{engine: object, beiStatus?: (laeuft:boolean)=>void, beiAnalyse?: (pgn:string)=>void}} opt
 */
export async function baueBotAnsicht(wurzel, { engine, beiStatus = () => {}, beiAnalyse = null }) {
  const bot = await ladeBot();
  const stufen = stufenListe(bot.BOT_STUFEN);
  const G = {
    chess: new Chess(),
    spieler: "w", // Farbe des Menschen
    laeuft: false,
    denkt: false,
    ende: null, // {ergebnis, grund, text}
    verlauf: [], // UCI
    sans: [],
    elo: stufen[Math.floor(stufen.length / 2)],
    zuruecknahme: true,
    marke: 0, // erhöht sich bei jeder neuen Partie/Aufgabe, verwirft späte Antworten
    quelle: bot.platzhalter ? "platzhalter" : "bot",
    letzterBotZug: null,
    bedenkzeitMs: BEDENKZEITEN[STANDARD_INDEX],
  };
  window.schachBot = { zustand: G };

  /* ---------------- Aufbau ---------------- */
  const ui = {};
  leeren(wurzel);
  wurzel.classList.add("bot-ansicht");
  ui.einstellung = el("section", { class: "kasten bot-einstellung", "aria-label": "Einstellungen der Partie" },
    el("h2", {}, "Gegen Maia spielen"),
    el("div", { class: "zeile" },
      el("label", { for: "bot-elo" }, "Stärke des Bots: "),
      ui.eloAnzeige = el("output", { id: "bot-elo-anzeige", for: "bot-elo" }, `${G.elo} Elo`)),
    ui.elo = el("input", { type: "range", id: "bot-elo", min: stufen[0], max: stufen[stufen.length - 1], step: 100, value: G.elo, "aria-valuetext": `${G.elo} Elo` }),
    el("div", { class: "zeile" },
      el("label", { for: "bot-zeit" }, "Bedenkzeit: "),
      ui.zeitAnzeige = el("output", { id: "bot-zeit-anzeige", for: "bot-zeit" }, zeitText(BEDENKZEITEN[STANDARD_INDEX]))),
    ui.zeit = el("input", { type: "range", id: "bot-zeit", min: 0, max: BEDENKZEITEN.length - 1, step: 1, value: STANDARD_INDEX, "aria-valuetext": zeitText(BEDENKZEITEN[STANDARD_INDEX]) }),
    el("div", { class: "zeile bot-farbe", role: "group", "aria-label": "Eigene Farbe" },
      ...[["w", "Weiß"], ["b", "Schwarz"], ["z", "Zufall"]].map(([wert, text]) =>
        el("label", { class: "radio" }, el("input", { type: "radio", name: "bot-farbe", value: wert, checked: wert === "w" }), ` ${text}`))),
    el("label", { class: "zeile" }, ui.zurueckOk = el("input", { type: "checkbox", id: "bot-zuruecknahme", checked: true }), " Zug zurücknehmen erlauben"),
    el("div", { class: "zeile" }, ui.neu = el("button", { type: "button", id: "bot-neu", class: "haupt" }, "Neue Partie")),
    bot.platzhalter ? el("p", { class: "leise", id: "bot-platzhalter-hinweis" }, "Hinweis: Die Stärkestufen sind noch nicht eingebaut; der Bot spielt vorerst mit voller Engine-Stärke.") : null,
  );
  ui.brettKasten = el("div", { class: "brett-huelle bot-brett-huelle" }, ui.brett = el("div", { id: "bot-brett", class: "brett", "aria-label": "Schachbrett der Partie gegen den Bot" }));
  ui.status = el("p", { id: "bot-status", role: "status", "aria-live": "polite", class: "bot-status" }, "Wähle Stärke und Farbe und starte eine Partie.");
  ui.knoepfe = el("div", { class: "zeile bot-knoepfe", hidden: true },
    ui.aufgeben = el("button", { type: "button", id: "bot-aufgeben" }, "Aufgeben"),
    ui.remis = el("button", { type: "button", id: "bot-remis" }, "Remis anbieten"),
    ui.zurueck = el("button", { type: "button", id: "bot-zurueck" }, "↶ Zug zurück"),
    ui.drehen = el("button", { type: "button", id: "bot-drehen" }, "⟳ Drehen"));
  ui.zuege = el("p", { id: "bot-zuege", class: "zugliste", "aria-label": "Zugliste" });
  ui.endeKasten = el("section", { class: "kasten bot-ende", id: "bot-ende", hidden: true, "aria-label": "Partie beendet" },
    ui.endeText = el("p", { id: "bot-ende-text", class: "bot-ergebnis" }),
    el("div", { class: "zeile" },
      beiAnalyse ? ui.analyse = el("button", { type: "button", id: "bot-analyse", class: "haupt" }, "Partie analysieren") : null,
      ui.pgnKopieren = el("button", { type: "button", id: "bot-pgn-kopieren" }, "PGN kopieren"),
      ui.neu2 = el("button", { type: "button", id: "bot-neu2" }, "Neue Partie")),
    el("label", { for: "bot-pgn" }, "PGN der Partie:"),
    ui.pgn = el("textarea", { id: "bot-pgn", readonly: true, rows: 5, spellcheck: "false" }));
  wurzel.append(ui.einstellung, ui.brettKasten, ui.status, ui.knoepfe, ui.zuege, ui.endeKasten);

  const cg = erzeugeBrett(ui.brett, { orientation: "white", fen: START_FEN.split(" ")[0], viewOnly: false, movable: { free: false, color: undefined, dests: new Map() } });

  /* ---------------- Darstellung ---------------- */
  function zeigeZuege() {
    const teile = [];
    G.sans.forEach((s, i) => teile.push((i % 2 === 0 ? `${i / 2 + 1}. ` : "") + sanAnzeige(s)));
    ui.zuege.textContent = teile.join(" ");
  }
  function sagStatus(text) {
    ui.status.textContent = text;
    sag(text);
  }
  function rendere() {
    const interaktiv = G.laeuft && !G.denkt && !G.ende && G.chess.turn() === G.spieler;
    zeigeStellung(cg, G.chess, { letzterZug: letzter(), onZug: interaktiv ? (von, nach) => spielerZug(von, nach) : null });
    ui.knoepfe.hidden = !G.laeuft;
    ui.aufgeben.disabled = !G.laeuft || !!G.ende;
    ui.remis.disabled = !G.laeuft || !!G.ende || G.denkt;
    const meinZug = G.chess.turn() === G.spieler;
    ui.zurueck.disabled = !G.laeuft || !!G.ende || G.denkt || !G.zuruecknahme || G.sans.length < (meinZug ? 2 : 1);
    ui.zurueck.hidden = !G.zuruecknahme;
    zeigeZuege();
  }
  function letzter() {
    const h = G.chess.history({ verbose: true });
    const z = h[h.length - 1];
    return z ? [z.from, z.to] : null;
  }

  /* ---------------- Ablauf ---------------- */
  function beendePartie(ergebnis, text) {
    G.ende = { ergebnis, text };
    G.laeuft = false;
    G.denkt = false;
    ui.endeText.textContent = `${ergebnis} · ${text}`;
    ui.pgn.value = baueNotation(ergebnis);
    ui.endeKasten.hidden = false;
    ui.einstellung.hidden = false;
    sagStatus(`Partie beendet: ${text} (${ergebnis}).`);
    rendere();
    ui.knoepfe.hidden = true;
    beiStatus(false);
  }

  function baueNotation(ergebnis) {
    const c = new Chess();
    const botName = `Maia-Bot (≈${G.elo} Elo)`;
    c.header("Event", "Partie gegen den Bot", "Site", "lokal", "Date", new Date().toISOString().slice(0, 10).replace(/-/g, "."),
      "White", G.spieler === "w" ? "Du" : botName, "Black", G.spieler === "b" ? "Du" : botName, "Result", ergebnis);
    for (const u of G.verlauf) ziehe(c, u);
    return c.pgn();
  }

  function pruefeEnde() {
    const c = G.chess;
    if (c.isCheckmate()) {
      const weissMatt = c.turn() === "b";
      beendePartie(weissMatt ? "1-0" : "0-1", `${weissMatt ? "Weiß" : "Schwarz"} gewinnt durch Schachmatt`);
      return true;
    }
    if (c.isStalemate()) return beendePartie("1/2-1/2", "Patt"), true;
    if (c.isInsufficientMaterial()) return beendePartie("1/2-1/2", "Remis durch unzureichendes Material"), true;
    if (c.isThreefoldRepetition()) return beendePartie("1/2-1/2", "Remis durch dreifache Stellungswiederholung"), true;
    if (c.isDraw()) return beendePartie("1/2-1/2", "Remis nach der 50-Züge-Regel"), true;
    return false;
  }

  async function botZieht() {
    if (!G.laeuft || G.ende) return;
    const marke = G.marke;
    G.denkt = true;
    rendere();
    sagStatus("Der Bot denkt …");
    let antwort;
    try {
      antwort = await bot.botZug({ fen: G.chess.fen(), verlauf_uci: [...G.verlauf], elo: G.elo, engine, zufall: Math.random, bedenkzeitMs: G.bedenkzeitMs });
    } catch (e) {
      if (marke !== G.marke) return;
      G.denkt = false;
      rendere();
      sagStatus(`Der Bot kann nicht ziehen: ${e.message || e}. Prüfe, ob die Engine läuft, und starte eine neue Partie.`);
      return;
    }
    if (marke !== G.marke || !G.laeuft) return;
    let zug = ziehe(G.chess, antwort.uci);
    if (!zug) {
      // Sicherheitsnetz: ein illegaler Zug des Bots darf die Partie nicht zerstören.
      const m = G.chess.moves({ verbose: true })[0];
      zug = ziehe(G.chess, m.from + m.to + (m.promotion || ""));
      antwort = { ...antwort, uci: m.from + m.to + (m.promotion || "") };
    }
    G.verlauf.push(antwort.uci);
    G.sans.push(zug.san);
    G.letzterBotZug = antwort;
    G.denkt = false;
    if (!pruefeEnde()) {
      rendere();
      sagStatus(`Maia hat ${sanAnzeige(zug.san)} gespielt${antwort.info?.rat ? ` (${antwort.info.rat})` : ""}. Du bist am Zug.`);
    }
  }

  async function spielerZug(von, nach) {
    const marke = G.marke;
    const figur = G.chess.get(von);
    let umw;
    if (figur && figur.type === "p" && (nach[1] === "8" || nach[1] === "1")) {
      umw = await fragePromotion();
      if (marke !== G.marke) return;
      if (!umw) {
        rendere();
        return;
      }
    }
    const uci = von + nach + (umw || "");
    const zug = ziehe(G.chess, uci);
    if (!zug) {
      rendere();
      return;
    }
    G.verlauf.push(uci);
    G.sans.push(zug.san);
    if (pruefeEnde()) return;
    await botZieht();
  }

  function neuePartie() {
    G.marke++;
    const wahl = wurzel.querySelector('input[name="bot-farbe"]:checked')?.value || "w";
    G.spieler = wahl === "z" ? (Math.random() < 0.5 ? "w" : "b") : wahl;
    G.elo = Number(ui.elo.value);
    G.zuruecknahme = ui.zurueckOk.checked;
    G.chess = new Chess();
    G.verlauf = [];
    G.sans = [];
    G.ende = null;
    G.laeuft = true;
    G.denkt = false;
    G.letzterBotZug = null;
    ui.endeKasten.hidden = true;
    ui.pgn.value = "";
    cg.set({ orientation: G.spieler === "w" ? "white" : "black" });
    cg.setAutoShapes([]);
    beiStatus(true);
    rendere();
    sagStatus(`Neue Partie gegen den Bot (≈${G.elo} Elo). Du spielst ${G.spieler === "w" ? "Weiß" : "Schwarz"}.${G.spieler === "w" ? " Du beginnst." : ""}`);
    if (G.chess.turn() !== G.spieler) botZieht();
  }

  async function remisAnbieten() {
    if (!G.laeuft || G.denkt || G.ende) return;
    const marke = G.marke;
    // Einfache Regel: Der Bot nimmt an, wenn er nach mindestens 20 Halbzügen höchstens minimal besser steht (≤ +0,10).
    let cpBot = null;
    try {
      const z = await engine.analysiere({ fen: G.chess.fen(), multipv: 1, movetimeMs: 300 });
      if (z[0]) cpBot = z[0].mate !== undefined ? (z[0].mate > 0 ? -100000 : 100000) : -z[0].cp; // Sicht des Spielers am Zug → Bot
    } catch {
      cpBot = null;
    }
    if (marke !== G.marke || !G.laeuft) return;
    if (G.sans.length >= 20 && cpBot !== null && cpBot <= 10) beendePartie("1/2-1/2", "Remis vereinbart (der Bot hat angenommen)");
    else sagStatus(G.sans.length < 20 ? "Der Bot lehnt das Remis ab: Es ist noch zu früh in der Partie (mindestens 10 Züge)." : "Der Bot lehnt das Remis ab.");
  }

  function zugZurueck() {
    if (!G.laeuft || G.denkt || G.ende || !G.zuruecknahme) return;
    const meinZug = G.chess.turn() === G.spieler;
    const n = meinZug ? 2 : 1;
    if (G.sans.length < n) return;
    for (let i = 0; i < n; i++) {
      G.chess.undo();
      G.verlauf.pop();
      G.sans.pop();
    }
    rendere();
    sagStatus("Zug zurückgenommen. Du bist am Zug.");
  }

  async function kopiere() {
    const text = ui.pgn.value;
    try {
      await navigator.clipboard.writeText(text);
      sagStatus("PGN in die Zwischenablage kopiert.");
    } catch {
      ui.pgn.focus();
      ui.pgn.select();
      sagStatus("PGN markiert – bitte mit „Kopieren“ übernehmen.");
    }
  }

  ui.elo.addEventListener("input", () => {
    ui.eloAnzeige.textContent = `${ui.elo.value} Elo`;
    ui.elo.setAttribute("aria-valuetext", `${ui.elo.value} Elo`);
  });
  ui.zeit.addEventListener("input", () => {
    G.bedenkzeitMs = zeitVonIndex(ui.zeit.value);
    ui.zeitAnzeige.textContent = zeitText(G.bedenkzeitMs);
    ui.zeit.setAttribute("aria-valuetext", zeitText(G.bedenkzeitMs));
  });
  ui.neu.addEventListener("click", neuePartie);
  ui.neu2.addEventListener("click", neuePartie);
  ui.aufgeben.addEventListener("click", () => {
    if (!G.laeuft || G.ende) return;
    G.marke++;
    const weissGibtAuf = G.spieler === "w";
    beendePartie(weissGibtAuf ? "0-1" : "1-0", `Du hast aufgegeben – ${weissGibtAuf ? "Schwarz" : "Weiß"} gewinnt`);
  });
  ui.remis.addEventListener("click", remisAnbieten);
  ui.zurueck.addEventListener("click", zugZurueck);
  ui.drehen.addEventListener("click", () => cg.toggleOrientation());
  ui.pgnKopieren.addEventListener("click", kopiere);
  if (ui.analyse) ui.analyse.addEventListener("click", () => beiAnalyse(ui.pgn.value));
  rendere();
  ui.knoepfe.hidden = true;
  return { neuePartie, zustand: G, redraw: () => cg.redrawAll() };
}
