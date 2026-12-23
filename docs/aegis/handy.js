// Agent 8 – Handy-Seite (Phase G): Stellung eintragen oder ziehen, mit der Engine „Springer“ (WebAssembly im Web-Worker) die
// drei besten Züge berechnen und „Gegen den Bot spielen“. Läuft ohne Server; die Analyse geht ausschließlich über
// web/engine-adapter.js (hier mit dem WASM-Adapter), die Bot-Ansicht ist web/bot-ui.js (dieselbe wie in der Desktop-App).
// Gestaltung und Kartenformat entsprechen der Desktop-Oberfläche (style.css), damit beide gleich aussehen.

import { Chess, START_FEN, $, el, leeren, sag, erzeugeBrett, zeigeStellung, pfeil, ziehe, zufallsId, meldungenZeigen, fragePromotion, sanAnzeige } from "./gemeinsam.js";
import { figurAusSymbol, symbolAusFigur, figurName, FIGUREN_REIHENFOLGE, rochadeObjekt, rochadeText } from "./editor_logik.js";
import { analysiere, pruefe } from "./engine-adapter.js";
import { baueBotAnsicht } from "./bot-ui.js";
import { zeitVonIndex, zeitText } from "./bedenkzeit.js";
import { KLASSEN, einstufen } from "./klassen.js";
import { erzeugeRechner, installiereWasmAdapter } from "./wasm-adapter.js";

const MODUS_TEXT = { schnell: 700, normal: 2500, gruendlich: 10000 };

const S = {
  chess: new Chess(),
  startFen: START_FEN,
  zuege: [], // UCI ab startFen
  orient: "white",
  edit: false,
  wahl: null, // {color, role} | "radierer" | null
  seite: "w",
  rochade: { K: true, Q: true, k: true, q: true },
  ergebnis: null,
  auswahl: null,
  laeuft: false,
  analyseId: null,
  bereit: false,
};
window.schachHandy = { zustand: S }; // nur für Tests

const rechner = erzeugeRechner(location.href);
const botEngine = installiereWasmAdapter(rechner);

let cg = null;

/* ---------------------------------------------------------------- Brett */

function pfeile() {
  const e = S.ergebnis;
  if (!e || !e.kandidaten.length || S.edit) return [];
  const liste = e.kandidaten.map((k) => ({ rang: k.rang, form: pfeil(k.zug_uci, k.klasse + Math.min(3, k.rang)) })).reverse(); // best arrow drawn last = on top
  return (S.auswahl ? liste.filter((x) => x.rang === S.auswahl) : liste).map((x) => x.form);
}

function letzterZug() {
  const h = S.chess.history({ verbose: true });
  const z = h[h.length - 1];
  return z ? [z.from, z.to] : null;
}

function rendere() {
  if (S.edit) return;
  cg.set({ orientation: S.orient });
  zeigeStellung(cg, S.chess, { letzterZug: letzterZug(), onZug: bretZug, pfeile: pfeile() });
  $("#analyse-fen").textContent = S.chess.fen();
  const teile = [];
  const c = new Chess(S.startFen);
  S.zuege.forEach((u, i) => {
    const m = ziehe(c, u);
    if (!m) return;
    const nr = Number(S.startFen.split(" ")[5] || 1) + Math.floor((i + (S.startFen.split(" ")[1] === "b" ? 1 : 0)) / 2);
    const weiss = (i + (S.startFen.split(" ")[1] === "b" ? 1 : 0)) % 2 === 0;
    teile.push((weiss ? `${nr}. ` : i === 0 ? `${nr}... ` : "") + sanAnzeige(m.san));
  });
  $("#zugliste").textContent = teile.length ? `Gespielt: ${teile.join(" ")}` : "";
  $("#btn-zurueck").disabled = S.zuege.length === 0 || S.laeuft;
}

async function bretZug(von, nach) {
  const figur = S.chess.get(von);
  let umw;
  if (figur && figur.type === "p" && (nach[1] === "8" || nach[1] === "1")) {
    umw = await fragePromotion();
    if (!umw) {
      rendere();
      return;
    }
  }
  spieleUci(von + nach + (umw || ""));
}

function spieleUci(uci) {
  if (!ziehe(S.chess, uci)) {
    rendere();
    return;
  }
  S.zuege.push(uci);
  verwirfErgebnis();
  rendere();
}

function zurueck() {
  if (!S.zuege.length) return;
  S.zuege.pop();
  S.chess = new Chess(S.startFen);
  for (const u of S.zuege) ziehe(S.chess, u);
  verwirfErgebnis();
  rendere();
}

function verwirfErgebnis() {
  S.analyseId = null; // spätere Antworten verwerfen
  S.laeuft = false;
  S.ergebnis = null;
  S.auswahl = null;
  $("#fortschritt-zeile").hidden = true;
  $("#btn-analysieren").disabled = false;
  for (const id of ["gesamtbewertung", "kandidaten", "analyse-hinweise"]) leeren(document.getElementById(id));
  const bl = $("#bewertungsleiste");
  bl.querySelector(".bl-weiss").style.setProperty("--anteil", "50%");
  bl.querySelector(".bl-text").textContent = "";
  bl.setAttribute("aria-label", "Bewertungsleiste: keine Analyse");
}

/* ---------------------------------------------------------------- Aufstellen */

function fenTeil(pieces) {
  const reihen = [];
  for (let r = 8; r >= 1; r--) {
    let s = "";
    let leer = 0;
    for (const d of "abcdefgh") {
      const p = pieces.get(d + r);
      if (!p) {
        leer++;
        continue;
      }
      if (leer) {
        s += leer;
        leer = 0;
      }
      s += symbolAusFigur(p);
    }
    if (leer) s += leer;
    reihen.push(s);
  }
  return reihen.join("/");
}

function baueFigurenleiste() {
  const pal = $("#palette");
  leeren(pal);
  let reihe = null;
  FIGUREN_REIHENFOLGE.forEach((sym, i) => {
    if (i % 6 === 0) {
      reihe = el("div", { class: "pal-reihe" });
      pal.append(reihe);
    }
    const f = figurAusSymbol(sym);
    reihe.append(el("button", {
      type: "button", class: "pal-knopf", dataset: { figur: `${f.color}-${f.role}` }, "aria-pressed": "false", "aria-label": figurName(sym), title: figurName(sym),
      onclick: () => waehleFigur(f),
    }, el("span", { class: "cg-wrap pal-figur" }, el("piece", { class: `${f.color} ${f.role}` }))));
  });
  reihe.append(el("button", {
    type: "button", class: "pal-knopf radierer", dataset: { figur: "radierer" }, "aria-pressed": "false", "aria-label": "Radiergummi: Figur entfernen", title: "Radiergummi",
    onclick: () => waehleFigur("radierer"),
  }, "⌫"));
}

function waehleFigur(w) {
  S.wahl = JSON.stringify(S.wahl) === JSON.stringify(w) ? null : w;
  const k = S.wahl === "radierer" ? "radierer" : S.wahl ? `${S.wahl.color}-${S.wahl.role}` : "";
  for (const b of document.querySelectorAll(".pal-knopf")) b.setAttribute("aria-pressed", b.dataset.figur === k ? "true" : "false");
  cg.selectSquare(null);
}

function zeigeSeite() {
  $("#btn-seite").textContent = S.seite === "w" ? "Am Zug: Weiß" : "Am Zug: Schwarz";
}

function zeigeRechte() {
  for (const b of document.querySelectorAll("#rochade-leiste .recht")) b.setAttribute("aria-pressed", S.rochade[b.dataset.recht] ? "true" : "false");
}

function setzeEdit(an) {
  S.edit = an;
  $("#aufstell-leiste").hidden = !an;
  $("#btn-aufstellen").setAttribute("aria-pressed", an ? "true" : "false");
  $("#btn-aufstellen").textContent = an ? "✓ Aufstellen beenden" : "✎ Aufstellen";
  if (an) {
    verwirfErgebnis();
    const t = S.chess.fen().split(" ");
    S.seite = t[1] === "b" ? "b" : "w";
    S.rochade = rochadeObjekt(t[2]);
    zeigeSeite();
    zeigeRechte();
    cg.setAutoShapes([]);
    cg.set({
      fen: t[0],
      lastMove: undefined,
      check: false,
      movable: { free: true, color: "both", showDests: false, events: { after: undefined } },
      draggable: { deleteOnDropOff: true },
      selectable: { enabled: true },
      events: {
        select: (key) => {
          if (!S.wahl) return;
          cg.setPieces(new Map([[key, S.wahl === "radierer" ? undefined : { ...S.wahl, promoted: false }]]));
          cg.selectSquare(null);
        },
      },
    });
    sag("Aufstellen: Figur in der Leiste wählen, dann Felder antippen.");
  } else {
    cg.set({ draggable: { deleteOnDropOff: false }, events: { select: undefined } });
    S.wahl = null;
    waehleFigur(null);
    rendere();
  }
}

/** Übernimmt das aufgestellte Brett nach der Prüfung (chess.js + Zusatzregeln); false bei ungültiger Stellung. */
async function uebernehmeAufstellung() {
  const roh = `${fenTeil(cg.state.pieces)} ${S.seite} ${rochadeText(S.rochade)} - 0 1`;
  const p = await pruefe(roh);
  const ziel = $("#analyse-hinweise");
  if (!p.gueltig) {
    meldungenZeigen(ziel, p.meldungen);
    sag("Die Stellung ist ungültig – siehe Meldung unter den Knöpfen.", "fehler");
    return false;
  }
  S.chess = new Chess(p.fen);
  S.startFen = p.fen;
  S.zuege = [];
  setzeEdit(false);
  meldungenZeigen(ziel, p.meldungen);
  return true;
}

function grundstellung() {
  if (S.edit) {
    S.seite = "w";
    S.rochade = { K: true, Q: true, k: true, q: true };
    zeigeSeite();
    zeigeRechte();
    cg.set({ fen: START_FEN.split(" ")[0] });
  } else {
    S.chess = new Chess();
    S.startFen = START_FEN;
    S.zuege = [];
    verwirfErgebnis();
    rendere();
  }
  sag("Grundstellung.");
}

function brettLeeren() {
  if (!S.edit) setzeEdit(true);
  cg.set({ fen: "8/8/8/8/8/8/8/8" });
  sag("Brett leer. Figuren aus der Leiste setzen.");
}

/* ---------------------------------------------------------------- Analyse */

function renderLeiste(b) {
  const bl = $("#bewertungsleiste");
  const anteil = b ? Math.max(0, Math.min(100, b.gewinnchance_weiss)) : 50;
  bl.querySelector(".bl-weiss").style.setProperty("--anteil", `${anteil}%`);
  bl.querySelector(".bl-text").textContent = b ? b.text_kurz : "";
  bl.classList.toggle("weiss-vorn", anteil >= 50);
  bl.setAttribute("aria-label", b ? `Bewertungsleiste: ${b.text_kurz}, ${b.worte}` : "Bewertungsleiste: keine Analyse");
}

function karte(k) {
  const kopf = el("button", {
    type: "button", class: "karte-kopf", "aria-pressed": "false", title: "Nur diesen Pfeil zeigen",
    onclick: () => {
      S.auswahl = S.auswahl === k.rang ? null : k.rang;
      for (const li of document.querySelectorAll("#kandidaten > li")) {
        const an = Number(li.dataset.rang) === S.auswahl;
        li.classList.toggle("gewaehlt", an);
        li.querySelector(".karte-kopf").setAttribute("aria-pressed", an ? "true" : "false");
      }
      rendere();
    },
  },
  el("span", { class: `rang rang-${k.rang}`, "aria-label": `Rang ${k.rang}` }, String(k.rang)),
  el("span", { class: "zug" }, sanAnzeige(k.san)),
  el("span", { class: "wert" }, k.bewertung_text),
  el("span", { class: "worte" }, el("strong", { class: "kl-name" }, k.klasse === "best" && k.rang > 1 ? "Auch gut ✓" : `${KLASSEN[k.klasse].name} ${KLASSEN[k.klasse].zeichen}`), ` · ${k.bewertung_worte}`));
  return el("li", { class: `karte karte-${k.rang} kl-${k.klasse}${S.auswahl === k.rang ? " gewaehlt" : ""}`, dataset: { rang: k.rang } },
    kopf,
    el("p", { class: "begruendung" }, k.begruendung),
    el("details", { class: "variante" }, el("summary", {}, "Hauptvariante"), el("p", { class: "variante-text" }, k.variante_text)),
    el("div", { class: "karte-fuss" },
      el("span", { class: "tiefe" }, `Tiefe ${k.tiefe}`),
      k.einziger_zug ? el("span", { class: "marke" }, "Einziger Zug") : null,
      el("button", { type: "button", class: "gespielt", onclick: () => spieleUci(k.zug_uci) }, "Diesen Zug ausführen")));
}

function renderErgebnis() {
  const e = S.ergebnis;
  renderLeiste(e.gesamtbewertung);
  const g = $("#gesamtbewertung");
  leeren(g);
  if (e.gesamtbewertung) {
    g.append(el("span", { class: "gb-zahl" }, e.gesamtbewertung.text_kurz), el("span", { class: "gb-symbol", "aria-hidden": "true" }, e.gesamtbewertung.symbol), el("span", { class: "gb-worte" }, e.gesamtbewertung.worte));
  }
  const liste = $("#kandidaten");
  leeren(liste);
  e.kandidaten.forEach((k) => liste.append(karte(k)));
  const hinweise = [...e.hinweise];
  if (e.kandidaten.length) hinweise.push({ schwere: "info", text: `Tiefe ${e.tiefe}, ${e.knoten.toLocaleString("de-DE")} Knoten, ${(e.laufzeit_ms / 1000).toLocaleString("de-DE", { maximumFractionDigits: 1 })} s (Engine im Browser).` });
  meldungenZeigen($("#analyse-hinweise"), hinweise);
}

async function analysierenKlick() {
  if (S.laeuft) return;
  if (S.edit && !(await uebernehmeAufstellung())) return;
  const modus = $("#modus").value;
  const bedenkzeitMs = modus === "eigen" ? zeitVonIndex($("#zeit-eingabe").value) : null;
  const id = zufallsId();
  verwirfErgebnis();
  S.analyseId = id;
  S.laeuft = true;
  $("#btn-analysieren").disabled = true;
  $("#fortschritt-zeile").hidden = false;
  $("#fortschritt").removeAttribute("value");
  $("#fortschritt-text").textContent = S.bereit ? `Die Engine rechnet (etwa ${(bedenkzeitMs ?? MODUS_TEXT[modus]) / 1000} s) …` : "Die Engine wird geladen …";
  sag("Analyse läuft …");
  rendere();
  try {
    const erg = await analysiere({ fen: S.chess.fen(), zuege: [], modus, multipv: 3, mit_drohung: false, analyse_id: id, ...(bedenkzeitMs ? { bedenkzeit_ms: bedenkzeitMs } : {}) }, () => {});
    if (S.analyseId !== id) return; // inzwischen verworfen (Stellung geändert)
    S.laeuft = false;
    S.ergebnis = erg;
    einstufen(erg.stellung.fen, erg.kandidaten);
    pruefeTricky(id, erg);
    $("#fortschritt-zeile").hidden = true;
    $("#btn-analysieren").disabled = false;
    renderErgebnis();
    rendere();
    sag("Analyse fertig.");
  } catch (e) {
    if (S.analyseId !== id) return;
    S.laeuft = false;
    $("#fortschritt-zeile").hidden = true;
    $("#btn-analysieren").disabled = false;
    meldungenZeigen($("#analyse-hinweise"), [{ schwere: "fehler", text: "Die Engine konnte nicht rechnen.", hinweis: String(e.message || e) }]);
    sag("Die Engine konnte nicht rechnen.", "fehler");
    rendere();
  }
}

// "Tricky" needs Maia (which move would a human find?), so it is added after the arrows are already shown.
async function pruefeTricky(id, erg) {
  if (!erg.kandidaten.length) return;
  const c = new Chess(S.startFen);
  const fens = [c.fen()];
  for (const u of S.zuege) {
    if (ziehe(c, u)) fens.unshift(c.fen());
  }
  try {
    const { menschChancen } = await import("./bot.js");
    const mensch = await menschChancen(fens[0] === erg.stellung.fen ? fens : [erg.stellung.fen]);
    if (S.analyseId !== id) return;
    einstufen(erg.stellung.fen, erg.kandidaten, mensch);
    renderErgebnis();
    rendere();
  } catch (e) {
    console.warn("Maia-Bewertung nicht verfügbar:", e);
  }
}

/* ---------------------------------------------------------------- Start */

function ansicht(bereich) {
  for (const s of document.querySelectorAll("main > [data-bereich]")) s.hidden = s.dataset.bereich !== bereich;
  for (const b of document.querySelectorAll("#navigation button")) {
    if (b.dataset.bereich === bereich) b.setAttribute("aria-current", "page");
    else b.removeAttribute("aria-current");
  }
  requestAnimationFrame(() => {
    cg.redrawAll();
    botAnsicht?.redraw();
  });
}

let botAnsicht = null;

function start() {
  cg = erzeugeBrett($("#analyse-brett"), { orientation: "white", fen: START_FEN.split(" ")[0] });
  baueFigurenleiste();
  rendere();
  $("#btn-analysieren").addEventListener("click", analysierenKlick);
  $("#btn-grundstellung").addEventListener("click", grundstellung);
  $("#btn-leeren").addEventListener("click", brettLeeren);
  $("#btn-aufstellen").addEventListener("click", async () => {
    if (!S.edit) setzeEdit(true);
    else await uebernehmeAufstellung();
  });
  const zeigeZeit = () => {
    const text = zeitText(zeitVonIndex($("#zeit-eingabe").value));
    $("#zeit-anzeige").textContent = text;
    $("#zeit-eingabe").setAttribute("aria-valuetext", text);
  };
  $("#modus").addEventListener("change", () => {
    for (const id of ["zeit-eingabe", "zeit-label", "zeit-anzeige"]) $("#" + id).hidden = $("#modus").value !== "eigen";
  });
  $("#zeit-eingabe").addEventListener("input", zeigeZeit);
  $("#btn-zurueck").addEventListener("click", zurueck);
  $("#btn-drehen").addEventListener("click", () => {
    S.orient = S.orient === "white" ? "black" : "white";
    cg.set({ orientation: S.orient });
    if (!S.edit) rendere();
  });
  $("#btn-seite").addEventListener("click", () => {
    S.seite = S.seite === "w" ? "b" : "w";
    zeigeSeite();
  });
  for (const b of document.querySelectorAll("#rochade-leiste .recht")) {
    b.addEventListener("click", () => {
      S.rochade[b.dataset.recht] = !S.rochade[b.dataset.recht];
      zeigeRechte();
    });
  }
  for (const b of document.querySelectorAll("#navigation button")) b.addEventListener("click", () => !b.disabled && ansicht(b.dataset.bereich));

  baueBotAnsicht($("#bot-bereich"), {
    engine: botEngine,
    beiStatus: (laeuft) => {
      const b = document.querySelector('#navigation [data-bereich="analyse"]');
      b.disabled = laeuft;
      b.title = laeuft ? "Während einer Partie gegen den Bot ist die Analyse ausgeblendet; sie ist nach dem Partieende wieder da." : "";
    },
  }).then((a) => {
    botAnsicht = a;
  });

  rechner.start().then(
    (info) => {
      S.bereit = true;
      $("#status-engine").textContent = `Engine: Aegis (WebAssembly${info.netz ? ", NNUE" : ""}) – bereit`;
    },
    (e) => {
      $("#status-engine").textContent = "Engine nicht verfügbar";
      meldungenZeigen($("#analyse-hinweise"), [{ schwere: "fehler", text: "Die Engine im Browser konnte nicht geladen werden.", hinweis: `${e.message || e} Dieser Browser unterstützt vermutlich kein WebAssembly oder keine Web-Worker.` }]);
    },
  );
}

start();
