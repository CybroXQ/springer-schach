"""Baut das Eröffnungsbuch des Bots je Ratingklasse (Agent 6B, Phase G).

Ausgabe: ``web/daten/bot_eroeffnungen.json``::

    {"version": 1, "quelle": "...", "lizenz": "CC0-1.0", "max_halbzuege": 12, "min_anzahl": 20,
     "baender": {"<800": {"": {"e2e4": 1234, "d2d4": 800}, "e2e4": {"e7e5": 400, ...}}, ...}}

Schlüssel = bisherige Züge (UCI, durch Leerzeichen getrennt, ab Grundstellung), Werte = Häufigkeit des nächsten
Zugs. Jeder Zug zählt für das Ratingband **des ziehenden Spielers** (WhiteElo für Weißzüge, BlackElo für Schwarzzüge).

Datenquellen (``--pgn``): eine Monatsdatei der offiziellen Lichess-Datenbank (CC0, https://database.lichess.org/,
``lichess_db_standard_rated_YYYY-MM.pgn.zst``) oder eine entpackte ``.pgn``. ``.zst`` wird streamend gelesen
(Python-Paket ``zstandard`` oder Kommando ``zstd``); nichts davon wird ins Projekt kopiert.

``--fallback``: ohne Lichess-Partien aus ``data/eroeffnungen.tsv`` (lichess chess-openings, CC0) ein einfaches Buch
bauen; dann sind **alle Ratingbänder gleich** (Zählung nach ECO-Linien, ohne Häufigkeiten). Nur Notlösung.

Beispiele::

    python training/bot/eroeffnungen_bauen.py --pgn lichess_db_standard_rated_2013-02.pgn.zst
    python training/bot/eroeffnungen_bauen.py --fallback
"""

import argparse
import io
import json
import re
import shutil
import subprocess
import sys
from collections import defaultdict
from collections.abc import Iterator
from pathlib import Path

import chess

WURZEL = Path(__file__).resolve().parents[2]
AUSGABE = WURZEL / "web" / "daten" / "bot_eroeffnungen.json"
BAENDER = [("<800", 0, 800), ("800-1100", 800, 1100), ("1100-1400", 1100, 1400), ("1400-1700", 1400, 1700),
           ("1700-2000", 1700, 2000), ("2000-2300", 2000, 2300), (">2300", 2300, 99999)]
"""Muss mit ``BUCH_BAENDER`` in web/bot.js übereinstimmen (Test prüft das)."""

KOPF = re.compile(r'^\[(\w+) "(.*)"\]$')
ZUGZAHL = re.compile(r"\d+\.(\.\.)?")
KOMMENTAR = re.compile(r"\{[^}]*\}|\([^)]*\)|\$\d+")


def band_fuer(elo: int) -> str:
    for name, von, bis in BAENDER:
        if von <= elo < bis:
            return name
    return BAENDER[-1][0]


def _zeilen(pfad: Path) -> Iterator[str]:
    """Liest Zeilen streamend aus .pgn oder .pgn.zst."""
    if pfad.suffix != ".zst":
        with open(pfad, encoding="utf-8", errors="replace") as f:
            yield from f
        return
    try:
        import zstandard

        with open(pfad, "rb") as roh:
            leser = zstandard.ZstdDecompressor().stream_reader(roh)
            yield from io.TextIOWrapper(leser, encoding="utf-8", errors="replace")
        return
    except ImportError:
        pass
    if shutil.which("zstd") is None:
        sys.exit("Für .zst wird das Python-Paket „zstandard“ oder das Kommando „zstd“ gebraucht "
                 "(oder vorher entpacken und die .pgn angeben).")
    proc = subprocess.Popen(["zstd", "-dc", str(pfad)], stdout=subprocess.PIPE, text=True, encoding="utf-8", errors="replace")
    assert proc.stdout is not None
    yield from proc.stdout
    proc.wait()


def partien(pfad: Path) -> Iterator[tuple[dict[str, str], str]]:
    """Liefert (Kopfzeilen, Zugtext) je Partie."""
    kopf: dict[str, str] = {}
    zuege: list[str] = []
    for zeile in _zeilen(pfad):
        zeile = zeile.strip()
        m = KOPF.match(zeile)
        if m:
            if zuege:
                yield kopf, " ".join(zuege)
                kopf, zuege = {}, []
            kopf[m.group(1)] = m.group(2)
        elif zeile:
            zuege.append(zeile)
    if zuege:
        yield kopf, " ".join(zuege)


def erste_zuege(text: str, max_halbzuege: int) -> list[str]:
    """Die ersten Halbzüge als UCI (bricht bei Unlesbarem ab)."""
    text = KOMMENTAR.sub(" ", text)
    board = chess.Board()
    uci: list[str] = []
    for token in text.split():
        if token in ("1-0", "0-1", "1/2-1/2", "*"):
            break
        token = ZUGZAHL.sub("", token).strip()
        if not token:
            continue
        try:
            zug = board.parse_san(token)
        except ValueError:
            break
        uci.append(zug.uci())
        board.push(zug)
        if len(uci) >= max_halbzuege:
            break
    return uci


def baue(pfad: Path, max_halbzuege: int, min_anzahl: int, max_partien: int | None) -> tuple[dict, int]:
    zaehler: dict[str, dict[str, dict[str, int]]] = {n: defaultdict(lambda: defaultdict(int)) for n, _, _ in BAENDER}
    anzahl = 0
    for kopf, text in partien(pfad):
        try:
            elo_w, elo_s = int(kopf["WhiteElo"]), int(kopf["BlackElo"])
        except (KeyError, ValueError):
            continue
        if kopf.get("Termination") == "Abandoned":
            continue
        zuege = erste_zuege(text, max_halbzuege)
        for i, z in enumerate(zuege):
            band = band_fuer(elo_w if i % 2 == 0 else elo_s)
            zaehler[band][" ".join(zuege[:i])][z] += 1
        anzahl += 1
        if max_partien and anzahl >= max_partien:
            break
    baender = {}
    for name, tabelle in zaehler.items():
        baender[name] = {}
        for schluessel, folge in sorted(tabelle.items(), key=lambda kv: (len(kv[0].split()), kv[0])):
            behalten = {z: n for z, n in sorted(folge.items(), key=lambda kv: -kv[1]) if n >= min_anzahl}
            if behalten:
                baender[name][schluessel] = behalten
    return baender, anzahl


def baue_fallback(max_halbzuege: int) -> tuple[dict, int]:
    tabelle: dict[str, dict[str, int]] = defaultdict(lambda: defaultdict(int))
    anzahl = 0
    with open(WURZEL / "data" / "eroeffnungen.tsv", encoding="utf-8") as f:
        next(f)
        for zeile in f:
            teile = zeile.rstrip("\n").split("\t")
            if len(teile) < 4:
                continue
            uci = teile[3].split()[:max_halbzuege]
            for i, z in enumerate(uci):
                tabelle[" ".join(uci[:i])][z] += 1
            anzahl += 1
    einheitlich = {k: dict(sorted(v.items(), key=lambda kv: -kv[1])) for k, v in tabelle.items()}
    return {"alle": einheitlich}, anzahl


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--pgn", type=Path, help="Lichess-Monatsdatei (.pgn oder .pgn.zst)")
    p.add_argument("--fallback", action="store_true", help="Notlösung aus data/eroeffnungen.tsv")
    p.add_argument("--max-halbzuege", type=int, default=12)
    p.add_argument("--min-anzahl", type=int, default=20, help="Mindesthäufigkeit eines Zugs im Band")
    p.add_argument("--max-partien", type=int, default=None, help="nur die ersten N Partien (Tests)")
    p.add_argument("--ausgabe", type=Path, default=AUSGABE)
    a = p.parse_args()
    if bool(a.pgn) == a.fallback:
        p.error("Entweder --pgn DATEI oder --fallback angeben.")
    if a.fallback:
        baender, n = baue_fallback(a.max_halbzuege)
        quelle = f"Fallback aus data/eroeffnungen.tsv (lichess chess-openings, CC0): {n} Linien, alle Bänder gleich (Tabelle „alle“)"
        a.min_anzahl = 1
    else:
        baender, n = baue(a.pgn, a.max_halbzuege, a.min_anzahl, a.max_partien)
        quelle = f"Lichess-Datenbank {a.pgn.name.removesuffix('.zst')} (https://database.lichess.org/): {n} Partien"
    daten = {"version": 1, "quelle": quelle, "lizenz": "CC0-1.0", "max_halbzuege": a.max_halbzuege,
             "min_anzahl": a.min_anzahl, "baender": baender}
    a.ausgabe.parent.mkdir(parents=True, exist_ok=True)
    text = json.dumps(daten, separators=(",", ":"), ensure_ascii=False)
    a.ausgabe.write_text(text, encoding="utf-8")
    print(f"{a.ausgabe} geschrieben: {len(text) / 1024:.0f} KiB, {quelle}")


if __name__ == "__main__":
    main()
