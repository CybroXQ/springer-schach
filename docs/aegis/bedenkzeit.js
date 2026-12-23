// Agent 8 – gemeinsame Stufen für den Regler „Bedenkzeit“ (Bot, Analyse „Eigene Zeit“), Desktop-App und Handy-Seite.

/** Wählbare Bedenkzeiten in Millisekunden (Reglerstellung 0 … 6). */
export const BEDENKZEITEN = [100, 300, 500, 1000, 2000, 3000, 5000];
export const STANDARD_INDEX = 3; // 1 s

export const zeitVonIndex = (i) => BEDENKZEITEN[Math.max(0, Math.min(BEDENKZEITEN.length - 1, Number(i) || 0))];

/** „0,1 s“, „1 s“, „2 s“ (deutsche Schreibweise). */
export const zeitText = (ms) => `${(ms / 1000).toLocaleString("de-DE", { minimumFractionDigits: ms < 1000 ? 1 : 0, maximumFractionDigits: 1 })} s`;

/** Nächstliegender Server-Modus für eine freie Zeit (die Server-API kennt nur Modi, siehe engine-adapter.js). */
export function modusFuerZeit(ms) {
  if (ms <= 1000) return "schnell"; // ≈ 0,7 s
  if (ms <= 4000) return "normal"; // ≈ 2,5 s
  return "gruendlich"; // ≈ 10 s
}
