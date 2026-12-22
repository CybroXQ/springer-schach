#!/usr/bin/env python3
"""Baut die eigenständige Handy-Seite (Agent 8, Phase G) als einzelnen Ordner mit relativen Pfaden.

    python scripts/handy_bauen.py [--ziel dist/handy]

Ergebnis: ein Ordner, der ohne Server-Logik und ohne Laptop läuft (nur statische Dateien; die Engine „Springer“ kommt als
WebAssembly aus ``engine/wasm/`` und rechnet im Browser in einem Web-Worker). Alle Pfade sind relativ, es gibt keine externen
Ressourcen. Die Quellen bleiben an ihrem Platz (``web/handy/*``, gemeinsame Module in ``web/``); beim Kopieren der Dateien aus
``web/handy/`` werden relative Verweise ``../`` zu ``./`` umgeschrieben, weil im Ausgabeordner alles auf einer Ebene liegt.

Aufruf von außen ist ungefährlich: Gelöscht wird nur der Zielordner, und nur wenn er ``handy`` heißt oder leer/nicht vorhanden ist.
"""

from __future__ import annotations

import argparse
import re
import shutil
import sys
from pathlib import Path

PROJEKT = Path(__file__).resolve().parent.parent
WEB = PROJEKT / "web"
WASM = PROJEKT / "engine" / "wasm"

# Aus web/handy/ (Verweise „../“ werden zu „./“)
HANDY_DATEIEN = ["index.html", "handy.js", "handy.css", "engine-worker.js", "wasm-adapter.js", "ergebnis.js", "pruefung.js"]
# Gemeinsame Module und Gestaltung aus web/ (unverändert)
GEMEINSAM = ["gemeinsam.js", "editor_logik.js", "engine-adapter.js", "api.js", "bot-ui.js", "bedenkzeit.js", "bot-platzhalter.js", "bot.js", "style.css", "bot.css", "symbol.svg"]
VENDOR = [
    "vendor/chess.js/chess.js",
    "vendor/chess.js/LICENSE",
    "vendor/chessground/chessground.min.js",
    "vendor/chessground/LICENSE",
    "vendor/chessground/assets/chessground.base.css",
    "vendor/chessground/assets/chessground.brown.css",
    "vendor/chessground/assets/chessground.cburnett.css",
    "vendor/LIESMICH.md",
]
WASM_DATEIEN = ["springer.wasm", "springer_simd.wasm", "springer.js"]

LIESMICH = """Schach-Analyse am Handy
=======================

Eigenständige Seite: Alles läuft im Browser, ohne Server und ohne Laptop. Die Engine „Springer“ (WebAssembly) rechnet in
einem Web-Worker. Öffne index.html über eine Internetadresse (https://…) oder einen lokalen Webserver – direkt aus dem
Dateisystem (file://) erlauben Browser keine Web-Worker.

Nutzung nur für beendete Partien, Puzzles und Training; nicht in laufenden Partien gegen andere Menschen (Fair Play, FIDE Art. 11.3).

Lizenz: GPL-3.0-or-later (Datei LICENSE im Projekt). Enthalten: chessground (GPL-3.0+), chess.js (BSD-2-Clause), Figurensatz cburnett
(GPLv2+), Springer-Engine (Projektlizenz), Eröffnungsdaten des Bots aus lichess-org/chess-openings (CC0).
Den Quelltext der Seite liefert das Projekt schach-analyse (web/, engine/).
"""


def umschreiben(text: str) -> str:
    """„../“ → „./“ in Anführungszeichen und url(...)."""
    return re.sub(r"""(["'(])\.\./""", r"\1./", text)


def bauen(ziel: Path) -> dict[str, int]:
    ziel = ziel.resolve()
    if ziel in (PROJEKT, WEB, Path(ziel.anchor)):
        raise SystemExit(f"Abbruch: {ziel} ist kein zulässiger Zielordner.")
    if ziel.exists():
        if ziel.name != "handy" and any(ziel.iterdir()):
            raise SystemExit(f"Abbruch: {ziel} ist nicht leer und heißt nicht „handy“.")
        shutil.rmtree(ziel)
    ziel.mkdir(parents=True)

    fehlt: list[str] = []

    def kopiere(quelle: Path, name: str, umschreiben_an: bool = False) -> None:
        if not quelle.is_file():
            fehlt.append(str(quelle))
            return
        ausgabe = ziel / name
        ausgabe.parent.mkdir(parents=True, exist_ok=True)
        if umschreiben_an:
            ausgabe.write_text(umschreiben(quelle.read_text(encoding="utf-8")), encoding="utf-8", newline="\n")
        else:
            shutil.copyfile(quelle, ausgabe)

    for n in HANDY_DATEIEN:
        kopiere(WEB / "handy" / n, n, umschreiben_an=True)
    for n in GEMEINSAM:
        kopiere(WEB / n, n)
    for n in VENDOR:
        kopiere(WEB / n, n)
    for n in WASM_DATEIEN:
        kopiere(WASM / n, n)
    for daten in sorted((WEB / "daten").glob("bot_*.json")):
        kopiere(daten, f"daten/{daten.name}")
    kopiere(PROJEKT / "LICENSE", "LICENSE")
    (ziel / "LIESMICH.txt").write_text(LIESMICH, encoding="utf-8", newline="\n")
    if fehlt:
        raise SystemExit("Abbruch: Quelldateien fehlen:\n  " + "\n  ".join(fehlt))

    # Selbstprüfung: keine externen Adressen, keine Verweise auf Elternordner
    for datei in ziel.rglob("*"):
        if datei.suffix in {".html", ".js", ".css"} and "vendor" not in datei.parts:
            text = datei.read_text(encoding="utf-8")
            roh = text.replace("http://www.w3.org", "")
            if re.search(r"https?://", roh):
                raise SystemExit(f"Abbruch: {datei.name} enthält eine externe Adresse.")
            if re.search(r"""["'(]\.\./""", text):
                raise SystemExit(f"Abbruch: {datei.name} verweist noch auf einen Elternordner.")
    groessen = {str(p.relative_to(ziel)).replace("\\", "/"): p.stat().st_size for p in ziel.rglob("*") if p.is_file()}
    return groessen


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--ziel", default=str(PROJEKT / "dist" / "handy"), help="Ausgabeordner (Standard: dist/handy)")
    args = ap.parse_args()
    groessen = bauen(Path(args.ziel))
    gesamt = sum(groessen.values())
    print(f"Handy-Seite gebaut: {args.ziel}  ({len(groessen)} Dateien, {gesamt / 1024 / 1024:.2f} MB)")
    for name, n in sorted(groessen.items(), key=lambda x: -x[1])[:6]:
        print(f"  {n / 1024:8.0f} kB  {name}")
    if gesamt > 5 * 1024 * 1024:
        print("Warnung: größer als 5 MB.", file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
