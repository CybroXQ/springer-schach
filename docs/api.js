// Gemeinsamer HTTP-Zugriff der Web-Oberfläche.
// Geschrieben von Agent 4 (vollständig), Eigentümer ab jetzt Agent 8. Nur additiv ändern:
// editor.js/bildimport.js (Agent 5) und app.js/partie.js/training.js (Agent 8) nutzen es.
//
// Alle Fehlerantworten des Servers haben die Form {code, text, hinweis, felder, bezug_id}
// (analyse.modelle.Fehlerantwort). Sie werden als ApiFehler geworfen.

export class ApiFehler extends Error {
  /** @param {{code:string,text:string,hinweis?:string|null,felder?:string[]}} f @param {number} status */
  constructor(f, status) {
    super(f.text || "Unbekannter Fehler");
    this.code = f.code || "E_INTERN";
    this.text = f.text || "Unbekannter Fehler";
    this.hinweis = f.hinweis || "";
    this.felder = f.felder || [];
    this.status = status;
  }
}

async function auswerten(antwort) {
  const typ = antwort.headers.get("content-type") || "";
  const daten = typ.includes("application/json") ? await antwort.json() : await antwort.text();
  if (!antwort.ok) {
    const f = typeof daten === "object" && daten ? daten
      : { code: "E_INTERN", text: `Serverfehler ${antwort.status}` };
    throw new ApiFehler(f, antwort.status);
  }
  return daten;
}

async function senden(pfad, optionen) {
  let antwort;
  try {
    antwort = await fetch(pfad, { credentials: "same-origin", ...optionen });
  } catch (e) {
    throw new ApiFehler({ code: "E_SERVER_NICHT_ERREICHBAR",
      text: "Der lokale Server ist nicht erreichbar.",
      hinweis: "Läuft die App noch? Bitte neu starten." }, 0);
  }
  return auswerten(antwort);
}

/** GET, Antwort als JSON (oder Text bei Nicht-JSON). */
export function get(pfad) {
  return senden(pfad, { method: "GET" });
}

/** POST mit JSON-Körper. */
export function post(pfad, daten = {}) {
  return senden(pfad, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(daten),
  });
}

/** POST mit FormData (Datei-Upload, z. B. /api/bild). */
export function postForm(pfad, formData) {
  return senden(pfad, { method: "POST", body: formData });
}

/** DELETE. */
export function loeschen(pfad) {
  return senden(pfad, { method: "DELETE" });
}

/**
 * Feste Ereignisnamen für die Zusammenarbeit der Module (CustomEvent auf `document`).
 * Siehe docs/architektur.md Abschnitt 8.3.
 */
export const EREIGNIS = Object.freeze({
  STELLUNG: "schach:stellung",              // detail {fen, zuege?, quelle}: Stellung übernehmen + analysieren
  ANALYSE_ERGEBNIS: "schach:analyse-ergebnis", // detail Analyseergebnis (nach jeder fertigen Analyse)
  EINSTELLUNGEN: "schach:einstellungen",    // detail {einstellungen, aenderbar}
  ANSICHT: "schach:ansicht",                // detail {bereich}
  ANSICHT_AKTIV: "schach:ansicht-aktiv",    // detail {bereich}: app.js meldet, welcher Bereich jetzt sichtbar ist (Zusatz A8)
  EDITOR_LADEN: "schach:editor-laden",      // detail {fen, quelle, unsicher?, ausrichtung?, meldungen?} (Agent 5)
  EDITOR_GUELTIG: "schach:editor-gueltig",  // detail {gueltig, fen} (Agent 5)
  WS: "schach:ws:",                        // Präfix: "schach:ws:<typ>", detail = daten der WsNachricht
});

/** Hilfsfunktion: Ereignis auslösen. */
export function melde(name, detail) {
  document.dispatchEvent(new CustomEvent(name, { detail }));
}
