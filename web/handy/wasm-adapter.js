// Agent 8 – Handy-Seite: Engine-Anbindung über Springer-WebAssembly im Web-Worker.
// Setzt über web/engine-adapter.js (setzeAdapter) einen Adapter, der denselben Vertrag erfüllt wie die Server-Variante
// (analysiere / stoppe / pruefe) und zusätzlich eine „Bot-Engine“ im Format von web/bot.js liefert.
// Alle Dateien liegen relativ zur Seite (kein CDN, kein Server nötig).

import { setzeAdapter } from "../engine-adapter.js";
import { baueErgebnis } from "./ergebnis.js";
import { pruefeAufstellung } from "./pruefung.js";

const MODUS_MS = { schnell: 700, normal: 2500, gruendlich: 10000 };

class Rechner {
  constructor(basis) {
    this.basis = basis;
    this.worker = null;
    this.bereit = null;
    this.naechsteId = 1;
    this.offen = new Map();
    this.kette = Promise.resolve();
    this.info = { simd: false, netz: false };
  }

  start() {
    if (this.bereit) return this.bereit;
    this.bereit = new Promise((ok, nein) => {
      let w;
      try {
        w = new Worker(new URL("engine-worker.js", this.basis), { name: "springer" });
      } catch (e) {
        nein(new Error("Dieser Browser kann keine Web-Worker starten."));
        return;
      }
      this.worker = w;
      w.onerror = (ev) => nein(new Error(ev.message || "Worker-Fehler (Datei engine-worker.js fehlt?)"));
      w.onmessage = (ev) => {
        const m = ev.data;
        if (m.typ === "bereit") {
          this.info = { simd: m.simd, netz: m.netz };
          ok(this.info);
        } else if (m.typ === "fehler" && m.id === undefined) nein(new Error(m.text));
        else if (m.id !== undefined && this.offen.has(m.id)) {
          const [gut, schlecht] = this.offen.get(m.id);
          this.offen.delete(m.id);
          m.typ === "ergebnis" ? gut(m.r) : schlecht(new Error(m.text));
        }
      };
      w.postMessage({
        typ: "start",
        wasm: new URL("springer.wasm", this.basis).href,
        wasmSimd: new URL("springer_simd.wasm", this.basis).href,
        hashMb: 16,
      });
    });
    return this.bereit;
  }

  /** Eine Suche; mehrere Aufrufe werden hintereinander abgearbeitet (ein Worker, eine Suche gleichzeitig). */
  rechne({ fen, zuege = "", ms = 1000, multipv = 1, tiefe = 0 }) {
    const lauf = this.kette.then(async () => {
      await this.start();
      const id = this.naechsteId++;
      return new Promise((gut, schlecht) => {
        this.offen.set(id, [gut, schlecht]);
        this.worker.postMessage({ id, typ: "los", fen, zuege, ms, multipv, tiefe });
      });
    });
    this.kette = lauf.catch(() => {});
    return lauf;
  }

  neuesSpiel() {
    if (this.worker) this.worker.postMessage({ typ: "neu" });
  }
}

/** Erzeugt den Rechner; `basis` = Adresse, relativ zu der die Dateien liegen (Standard: Seite selbst). */
export function erzeugeRechner(basis = location.href) {
  return new Rechner(basis);
}

/** Setzt den WASM-Adapter in engine-adapter.js und liefert Rechner + Bot-Engine zurück. */
export function installiereWasmAdapter(rechner) {
  const aktiv = new Set();
  setzeAdapter({
    name: "Springer (WebAssembly im Browser)",
    async analysiere(auftrag) {
      aktiv.add(auftrag.analyse_id);
      const t0 = performance.now();
      const ms = auftrag.bedenkzeit_ms || (auftrag.modus === "tiefe" ? 60000 : MODUS_MS[auftrag.modus] || MODUS_MS.normal); // freie Zeit direkt als movetime
      const r = await rechne(rechner, { fen: auftrag.fen, ms, multipv: auftrag.multipv || 3, tiefe: auftrag.modus === "tiefe" ? auftrag.tiefe || 12 : 0 });
      aktiv.delete(auftrag.analyse_id);
      return baueErgebnis(auftrag.fen, r.lines, {
        analyse_id: auftrag.analyse_id,
        modus: auftrag.modus,
        laufzeit_ms: Math.round(performance.now() - t0),
        tiefe: r.depth,
        knoten: r.nodes,
      });
    },
    async stoppe() {
      /* Die WASM-Suche ist zeitbegrenzt und nicht unterbrechbar; das Ergebnis wird beim Eintreffen verworfen. */
    },
    async pruefe(fen) {
      const t = fen.split(/\s+/);
      return pruefeAufstellung(t[0], t[1] === "b" ? "b" : "w", t[2] || "-");
    },
  });
  return botEngine(rechner);
}

function rechne(rechner, p) {
  return rechner.rechne({ fen: p.fen, ms: p.ms, multipv: p.multipv, tiefe: p.tiefe });
}

/** Engine-Schnittstelle für web/bot.js: analysiere({fen, multipv, movetimeMs, tiefe, knoten}) → [{uci, cp|mate, tiefe}]. */
export function botEngine(rechner) {
  return {
    async analysiere({ fen, multipv = 1, movetimeMs = 200, tiefe = 0, knoten = 0 }) {
      // Knotenlimit: grob in Zeit umrechnen (Handy ≈ 100 kn/s), die Zeit bleibt die harte Grenze.
      const ms = knoten ? Math.max(20, Math.min(movetimeMs || 1e9, Math.round(knoten / 100))) : movetimeMs || 200;
      const r = await rechne(rechner, { fen, ms, multipv, tiefe });
      return r.lines
        .filter((l) => l.pv && l.pv.length)
        .map((l) => ({ uci: l.pv[0], ...(l.score.mate !== undefined ? { mate: l.score.mate } : { cp: l.score.cp }), tiefe: l.depth }));
    },
  };
}
