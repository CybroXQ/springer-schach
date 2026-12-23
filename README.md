# Schach-Analyse

An offline chess analysis board and bot that runs entirely in the browser, powered by **Springer**, a small chess engine written in Rust and compiled to WebAssembly. No server, no account, no external requests. The user interface is in German.

- Set up a position or play moves, then get the three best moves with evaluation, main line and arrows.
- Play against a bot with selectable strength (500-3000, an approximation, not an official rating).

**Fair play:** use it only for finished games, puzzles and training, never during a live game against another person.

## Install on iPhone

1. Open the GitHub Pages address of this repository in **Safari**.
2. Tap **Share** > **Add to Home Screen** > **Add**.
3. Open the app once from the Home Screen while online so it can cache its files. After that it works offline.

## Repository layout

| Path | Contents |
|---|---|
| `docs/` | The built, installable web app (served by GitHub Pages) |
| `engine/` | Engine source (Rust, no external crates), embedded network, WebAssembly build script |
| `web/` | Web app sources and vendored libraries |
| `scripts/handy_bauen.py` | Assembles the static page |
| `training/`, `data/` | Scripts and data used to tune the engine and build the bot data |
| `licenses/` | Third-party license texts |

The large self-play training data sets are not included.

## Build

Requirements: Rust (rustup) and Python 3.12 or newer.

```powershell
rustup target add wasm32-unknown-unknown
powershell -ExecutionPolicy Bypass -File engine\wasm\build.ps1   # builds engine\wasm\springer*.wasm
python scripts\handy_bauen.py                                    # writes dist\handy
```

On Linux or macOS (untested), run the two `cargo rustc` commands from `build.ps1` in `engine/` and copy the results to `engine/wasm/`.

Engine tests: `cargo test --release` in `engine/`.

To update the published app, copy everything from `dist/handy/` into `docs/` **except `index.html`**. The files `docs/index.html`, `docs/manifest.webmanifest`, `docs/sw.js`, `docs/app-start.js` and the icons are maintained by hand (they add installability and offline caching); port any change from `web/handy/index.html` into `docs/index.html` manually. Then change the `CACHE` name in `docs/sw.js` so installed copies refresh.

## License

GPL-3.0-or-later, see [LICENSE](LICENSE). Third-party components are listed in [THIRD_PARTY.md](THIRD_PARTY.md). There is no warranty.

## Second app: Aegis

The same interface with the Aegis engine (C++, WebAssembly): open `/aegis/` on the GitHub Pages address and add it to the Home Screen the same way. Source: `aegis-engine/`.
