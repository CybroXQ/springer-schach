"""Assembles the installable phone app of Aegis from the existing Springer phone page.

    python web/build_web.py <docs folder of the Springer page>

Writes <docs>/aegis/: the same interface, with the Aegis engine (web/out/aegis.wasm) behind it. The old page is not changed.
"""
import hashlib
import shutil
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
docs = Path(sys.argv[1]).resolve()
out = docs / "aegis"
SKIP = {"springer.js", "springer.wasm", "springer_simd.wasm", "sw.js", "LIESMICH.txt", "icon-192.png", "icon-512.png", ".nojekyll"}

if out.exists():
    shutil.rmtree(out)
out.mkdir()
for src in docs.rglob("*"):
    rel = src.relative_to(docs)
    if src.is_file() and rel.parts[0] != "aegis" and src.name not in SKIP:
        (out / rel).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(src, out / rel)


def edit(name, old, new, count=1):
    path = out / name
    text = path.read_text(encoding="utf-8")
    if text.count(old) != count:
        sys.exit(f"{name}: expected {count} x {old!r}, found {text.count(old)}")
    path.write_bytes(text.replace(old, new).encode("utf-8"))


shutil.copyfile(HERE / "aegis.js", out / "aegis.js")
shutil.copyfile(HERE / "out" / "aegis.wasm", out / "aegis.wasm")
for name in ("icon-192.png", "icon-512.png"):
    shutil.copyfile(HERE / "icons" / name, out / name)

edit("engine-worker.js", 'importScripts("springer.js");', 'importScripts("aegis.js");')
edit("engine-worker.js", "self.Springer.load", "self.Aegis.load", 2)
edit("engine-worker.js", "Agent 8 – Web-Worker der Handy-Seite: lädt Springer", "Web-Worker der Handy-Seite: lädt Aegis")
edit("wasm-adapter.js", 'new URL("springer.wasm", this.basis)', 'new URL("aegis.wasm", this.basis)')
edit("wasm-adapter.js", 'wasmSimd: new URL("springer_simd.wasm", this.basis).href,', 'wasmSimd: "",')
edit("wasm-adapter.js", '{ name: "springer" }', '{ name: "aegis" }')
edit("wasm-adapter.js", '"Springer (WebAssembly im Browser)"', '"Aegis (WebAssembly im Browser)"')
edit("handy.js", "Engine: Springer (WebAssembly", "Engine: Aegis (WebAssembly")
edit("handy.js", '${info.simd ? ", SIMD" : ""}', "")
edit("bot-ui.js", "Springer-Bot (≈", "Maia-Bot (≈")
# the bot: Maia networks (human-like) with Aegis as checker; replaces the strength model tuned for Springer
shutil.copyfile(HERE / "bot_human.js", out / "bot.js")
for name in ("maia.js", "maiabot.js"):
    shutil.copyfile(HERE / name, out / name)
(out / "maia").mkdir()
for net in sorted((HERE / "maia").glob("maia-*.pb.gz")):
    shutil.copyfile(net, out / "maia" / net.name)
(out / "maia" / "LIESMICH.txt").write_text("Maia-1 weights from https://github.com/CSSLab/maia-chess (release v1.0), licence GPL-3.0, unchanged.\n", encoding="utf-8")
(out / "daten" / "bot_stufen.json").unlink()
(out / "daten" / "bot_eroeffnungen.json").unlink()

edit("index.html", "<title>Schach-Analyse am Handy</title>", '<title>Aegis Schach</title>\n  <meta name="apple-mobile-web-app-title" content="Aegis">')
edit("index.html", "<h1>Schach-Analyse</h1>", "<h1>Aegis Schach</h1>")
edit("index.html", ">Gegen den Bot</button>", ">Gegen Maia</button>")
edit("bot-ui.js", 'el("h2", {}, "Gegen den Bot spielen")', 'el("h2", {}, "Gegen Maia spielen")')
edit("bot-ui.js", "sagStatus(`Der Bot hat ${sanAnzeige(zug.san)} gespielt. Du bist am Zug.`);",
     "sagStatus(`Maia hat ${sanAnzeige(zug.san)} gespielt${antwort.info?.rat ? ` (${antwort.info.rat})` : \"\"}. Du bist am Zug.`);")
start = (out / "index.html").read_text(encoding="utf-8")
a, b = start.index('  <meta name="claude:search"'), start.index('  <link rel="icon"')
(out / "index.html").write_bytes((start[:a] + start[b:]).encode("utf-8"))
edit("index.html", "Engine „Springer“ (eigene Schachengine, als WebAssembly): GPL-3.0-or-later.",
     "Engine „Aegis“ (eigene Schachengine in C++, als WebAssembly): GPL-3.0-or-later.</li>\n      <li>Der Bot nutzt die Netze „Maia-1“ (CSSLab, University of Toronto; GPL-3.0), ab 2000 Elo von Aegis geprüft. Die Elo-Zahl ist eine Näherung, nicht offiziell gemessen.")
edit("index.html", "Die Engine „Springer“ läuft", "Die Engine „Aegis“ läuft")
edit("manifest.webmanifest", '"name":"Schach-Analyse","short_name":"Schach"', '"name":"Aegis Schach","short_name":"Aegis"')

# analysis: label every suggested move and draw the arrows in the label's colour, size by rank
shutil.copyfile(HERE / "klassen.js", out / "klassen.js")
edit("gemeinsam.js", 'export { Chess, Chessground };', 'export { Chess, Chessground };\nimport { KLASSEN } from "./klassen.js";')
edit("gemeinsam.js", '/** Kurzform für Elemente:', 'for (const [k, v] of Object.entries(KLASSEN)) [14, 10, 7].forEach((breite, i) => (BRUSHES[k + (i + 1)] = { key: k + (i + 1), color: v.farben?.[i] || v.farbe, opacity: 0.92, lineWidth: breite }));\n\n/** Kurzform für Elemente:')
edit("handy.js", 'import { zeitVonIndex, zeitText } from "./bedenkzeit.js";', 'import { zeitVonIndex, zeitText } from "./bedenkzeit.js";\nimport { KLASSEN, einstufen } from "./klassen.js";')
edit("handy.js", 'form: pfeil(k.zug_uci, PFEIL_FARBEN[k.rang - 1] || "orange") }));', 'form: pfeil(k.zug_uci, k.klasse + Math.min(3, k.rang)) })).reverse(); // best arrow drawn last = on top')
edit("handy.js", 'const PFEIL_FARBEN = ["green", "gelb", "orange"];\n', '')
edit("handy.js", 'return el("li", { class: `karte karte-${k.rang}`,', 'return el("li", { class: `karte karte-${k.rang} kl-${k.klasse}${S.auswahl === k.rang ? " gewaehlt" : ""}`,')
edit("handy.js", 'el("span", { class: "worte" }, `${k.bewertung_symbol} ${k.bewertung_worte}`));', 'el("span", { class: "worte" }, el("strong", { class: "kl-name" }, k.klasse === "best" && k.rang > 1 ? "Auch gut ✓" : `${KLASSEN[k.klasse].name} ${KLASSEN[k.klasse].zeichen}`), ` · ${k.bewertung_worte}`));')
edit("handy.js", '    S.ergebnis = erg;\n', '    S.ergebnis = erg;\n    einstufen(erg.stellung.fen, erg.kandidaten);\n    pruefeTricky(id, erg);\n')
edit("handy.js", '/* ---------------------------------------------------------------- Start */', """// "Tricky" needs Maia (which move would a human find?), so it is added after the arrows are already shown.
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

/* ---------------------------------------------------------------- Start */""")
css = (out / "style.css").read_text(encoding="utf-8")
css += "\n/* move labels */\n.karte[class*='kl-'] { border-left-color: var(--kl); }\n.karte[class*='kl-'] .rang { background: var(--kl); color: #fff; }\n.kl-name { color: var(--kl); }\n"
colours = dict(__import__("re").findall(r'(\w+): \{ name: "[^"]+", zeichen: "[^"]+", farbe: "(#\w+)"', (HERE / "klassen.js").read_text(encoding="utf-8")))
css += "".join(f".kl-{k} {{ --kl: {v}; }}\n" for k, v in colours.items())
# green moves: the card's stripe and number have the same shade as its arrow
for k, shades in __import__("re").findall(r'(\w+): \{[^}]*farben: \[([^\]]+)\]', (HERE / "klassen.js").read_text(encoding="utf-8")):
    for rang, shade in enumerate(__import__("re").findall(r"#\w+", shades), 1):
        text = "#fff" if rang == 1 else "#111"
        css += f".karte.karte-{rang}.kl-{k} {{ border-left-color: {shade}; }}\n.karte.karte-{rang}.kl-{k} .rang {{ background: {shade}; color: {text}; }}\n"
(out / "style.css").write_bytes(css.encode("utf-8"))
files = sorted(p.relative_to(out).as_posix() for p in out.rglob("*") if p.is_file())
digest = hashlib.sha256(b"".join((out / f).read_bytes() for f in files)).hexdigest()[:12]
listed = ",\n".join(f'"./{f}"' for f in ["", *files])
# Own cache prefix: the Springer page next door deletes only "schach-*" caches, this one only "aegis-*".
(out / "sw.js").write_bytes(f"""const CACHE = "aegis-{digest}";
const DATEIEN = [
{listed}];
self.addEventListener("install", (e) => {{ e.waitUntil(caches.open(CACHE).then((c) => c.addAll(DATEIEN)).then(() => self.skipWaiting())); }});
self.addEventListener("activate", (e) => {{ e.waitUntil(caches.keys().then((ks) => Promise.all(ks.filter((k) => k.startsWith("aegis-") && k !== CACHE).map((k) => caches.delete(k)))).then(() => self.clients.claim())); }});
self.addEventListener("fetch", (e) => {{ if (e.request.method !== "GET") return; e.respondWith(caches.open(CACHE).then((c) => c.match(e.request, {{ ignoreSearch: true }})).then((t) => t || fetch(e.request))); }});
""".encode("utf-8"))
print(f"{len(files) + 1} files written to {out}, cache aegis-{digest}")
