// Agent 8 – dünne Engine-Adapter-Schicht. Die Oberfläche (app.js) spricht NUR mit diesem Modul, wenn sie eine Stellung
// analysieren oder prüfen lassen will – nie direkt mit fetch/WebSocket. So kann später eine Variante mit einer
// WebAssembly-Engine (Analyse direkt im Handy-Browser, ohne Laptop) dieselben JS-Module nutzen: einfach
//   import { setzeAdapter } from "./engine-adapter.js";  setzeAdapter({ name, analysiere, stoppe, pruefe });
// Vertrag (alle Daten wie in docs/architektur.md 4):
//   analysiere(auftrag: Analyseauftrag, beiZwischenstand: (Analyseergebnis) => void) -> Promise<Analyseergebnis>
//   stoppe(analyseId: string) -> Promise<void>
//   pruefe(fen: string) -> Promise<Validierungsergebnis>
// Standard: HTTP + WebSocket zum lokalen Server (Python-Engine „Springer“).

import { post, EREIGNIS } from "./api.js";

/** Ob der Server das freie Zeitfeld kennt: undefined = noch unbekannt, true/false = erkannt. */
export const serverKennt = { zeit: undefined };

const httpAdapter = {
  name: "Server (Springer)",
  analysiere(auftrag, beiZwischenstand = () => {}) {
    const beiWs = (ev) => {
      if (ev.detail?.analyse_id === auftrag.analyse_id) beiZwischenstand(ev.detail);
    };
    document.addEventListener(EREIGNIS.WS + "analyse_zwischenstand", beiWs);
    // Freie Zeit: `bedenkzeit_ms` (100–5000) geht an den Server, sobald dessen API das Feld kennt (Analyseauftrag.bedenkzeit_ms).
    // Ältere Server lehnen unbekannte Felder ab (extra="forbid"): dann einmalig ohne das Feld, nur mit dem gewählten Nachbar-Modus.
    const { bedenkzeit_ms, ...ohneZeit } = auftrag;
    const senden = async () => {
      if (bedenkzeit_ms && serverKennt.zeit !== false) {
        try {
          const erg = await post("/api/analyse", auftrag);
          serverKennt.zeit = true;
          return erg;
        } catch (e) {
          if (serverKennt.zeit === true || e?.code !== "E_ANFRAGE_UNGUELTIG") throw e;
          serverKennt.zeit = false;
        }
      }
      return post("/api/analyse", ohneZeit);
    };
    return senden().finally(() => document.removeEventListener(EREIGNIS.WS + "analyse_zwischenstand", beiWs));
  },
  async stoppe(analyseId) {
    await post("/api/stopp", { analyse_id: analyseId });
  },
  pruefe(fen) {
    return post("/api/pruefen", { fen });
  },
};

let aktuell = httpAdapter;

/** Ersetzt die Engine-Anbindung (z. B. durch eine WebAssembly-Engine). */
export function setzeAdapter(adapter) {
  aktuell = { ...httpAdapter, ...adapter };
}
export const adapterName = () => aktuell.name;
export const analysiere = (auftrag, rueckruf) => aktuell.analysiere(auftrag, rueckruf);
export const stoppe = (id) => aktuell.stoppe(id);
export const pruefe = (fen) => aktuell.pruefe(fen);
