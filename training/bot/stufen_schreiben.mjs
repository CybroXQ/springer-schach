// Schreibt web/daten/bot_stufen.json aus web/bot.js (STUFEN_ANKER) – einzige Quelle der Wahrheit ist bot.js.
import { writeFileSync, mkdirSync } from "node:fs";
import { stufenTabelle } from "../../web/bot.js";

mkdirSync(new URL("../../web/daten/", import.meta.url), { recursive: true });
writeFileSync(new URL("../../web/daten/bot_stufen.json", import.meta.url), JSON.stringify(stufenTabelle(), null, 1) + "\n");
console.log("web/daten/bot_stufen.json geschrieben");
