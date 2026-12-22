# web/vendor – Drittbibliotheken (Eigentümer: Agent 8)

Festgelegt von Agent 4 (docs/architektur.md Abschnitt 8.2). Nur diese Dateien, kein Build-Schritt, kein CDN,
keine Laufzeit-Downloads. Abgelegt von Agent 8 am 19.12.2026.

## Herkunft und Prüfung

Beide Pakete wurden als Tarball direkt aus der **offiziellen npm-Registry** geladen, die npm-Prüfsumme
(`dist.integrity`, SHA-512) wurde nachgerechnet und stimmte überein. Jedes Paket wurde in ein eigenes, leeres
Verzeichnis entpackt; **nichts** davon wurde ausgeführt (kein `npm install`, keine Skripte). Übernommen wurden nur
die fertigen Dateien aus `dist/` bzw. `assets/` sowie die Lizenztexte, **unverändert**.

| Bibliothek | Version | Lizenz | Quelle (Tarball) | npm-Prüfsumme (SHA-512, stimmt) | SHA-256 Tarball |
|---|---|---|---|---|---|
| @lichess-org/chessground | 10.5.0 | GPL-3.0-or-later | https://registry.npmjs.org/@lichess-org/chessground/-/chessground-10.5.0.tgz (Repo github.com/lichess-org/chessground) | `sha512-LmTNnzCQ67RQsryzouWY0jYoN24LlpubtPyYko1gmdpTj5HSfz0VgUGB4Gpo6oifg0MyeT9YeV2TdZEbOP6byA==` | `12121f076d3ed9752b90a294e303c403cd36cd4910a63a5e2e25d02a2008c596` |
| chess.js | 1.4.0 | BSD-2-Clause | https://registry.npmjs.org/chess.js/-/chess.js-1.4.0.tgz (Repo github.com/jhlywa/chess.js) | `sha512-BBJgrrtKQOzFLonR0l+k64A98NLemPwNsCskwb+29bRwobUa4iTm51E1kwGPbWXAcfdDa18nad6vpPPKPWarqw==` | `dce92e280439d7a16f645be94f22e6da50e579a1f3011d0a2381755bfe2c2ef7` |

## Abgelegte Dateien (SHA-256)

| Datei | aus dem Paket | SHA-256 |
|---|---|---|
| `chessground/chessground.min.js` | `dist/chessground.min.js` (eigenständiges ES-Modul, exportiert `Chessground`) | `ccc1aaf2389a7faca68c47e1df24b91976dad208fdd005100e655cb0ef70a591` |
| `chessground/assets/chessground.base.css` | `assets/chessground.base.css` | `fbfa4b0e791c58c9e793161e543ce712d85663318a82e547aee7db8f817770f2` |
| `chessground/assets/chessground.brown.css` | `assets/chessground.brown.css` (Brettfarben, Daten-URI) | `cc666266d116b752ea085851f2514b25a0273501c6e6f224cbf4282bf01e8123` |
| `chessground/assets/chessground.cburnett.css` | `assets/chessground.cburnett.css` (Figuren als Daten-URIs) | `f9216192b5383a83e62a81de1cf58520f7c251f6f24930f5710a3c797f78ced4` |
| `chessground/LICENSE` | `LICENSE` (GPL-3.0) | `8ceb4b9ee5adedde47b31e975c1d90c73ad27b6b165a1dcd80c7c545eb65b903` |
| `chess.js/chess.js` | `dist/esm/chess.js` (ES-Modul, exportiert `Chess`) | `76c7c34f0e2e9ab076521a5d6fe786a9cce537bb1b6f29d32a9c9970b5b232d2` |
| `chess.js/LICENSE` | `LICENSE` (BSD-2-Clause, © 2025 Jeff Hlywa) | `0b3a3c2b4432a26bb18f9d06f5bba4de015bcc980306b7db28b06025495e2186` |

Prüfen: `cd web/vendor && sha256sum chessground/chessground.min.js chessground/assets/*.css chess.js/chess.js`.

Import im Browser (relativ, ohne Import-Map wegen CSP):

```js
import { Chessground } from "./vendor/chessground/chessground.min.js";
import { Chess } from "./vendor/chess.js/chess.js";
```

Hinweis: `chess.js` endet mit `//# sourceMappingURL=chess.js.map`; die Map-Datei wird bewusst nicht mitgeliefert
(nur Entwicklerwerkzeuge fragen sie an, normale Seitenaufrufe nicht).

## Figurensatz

**cburnett** von Colin M. L. Burnett – in `chessground.cburnett.css` als SVG-Daten-URIs enthalten (keine
weiteren Dateien). Lizenz laut `docs/recherche_bilderkennung.md` Tabelle 5.1: **GPLv2+** (lila, Lichess),
auf Wikimedia Commons dreifach lizenziert **GFDL / BSD / GPL**
(https://commons.wikimedia.org/wiki/File:Chess_klt45.svg) – verträglich mit der GPL-3.0-or-later dieser App.
Genannt im „Über“-Bereich der App und in der README.

Brett-Hintergrund „brown“ aus `chessground.brown.css` (Teil von chessground, GPL-3.0-or-later).
