# Aegis (C++20 chess engine)

Source of the second app in this repository: `docs/aegis/`, served at `/aegis/` on GitHub Pages. GPL-3.0-or-later, like the rest.

Build the WebAssembly file from this folder with Zig 0.17.1:

    zig c++ -target wasm32-wasi -std=c++20 -O3 -DNDEBUG -fno-exceptions -fno-rtti -mexec-model=reactor -s -I src src/core/*.cpp src/eval/*.cpp src/search/*.cpp web/wasm_main.cpp -o web/out/aegis.wasm
    node web/test_wasm.js
    python web/build_web.py ../docs

The interface is shared with the Springer page. The bot mode uses the Maia-1 networks (CSSLab, GPL-3.0, fetched with `web/get_maia.ps1`)
with our own JavaScript inference (`web/maia.js`). On every bot move Maia and Aegis both judge the position and the bot plays the best compromise (`web/maiabot.js`). Analysis is Aegis only.

Joint decision, measured: same move as the real player 51.5 % (1300) and 54.2 % (1800); against Stockfish `UCI_Elo` 1500: -22, 1900: -83 Elo (about 30 games each). The figures below are from the version before it.

Measured 2026-12-23 on a PC (not on a phone):
- Same move as the real Lichess player, ~780 positions per level: networks 50.6 / 54.2 / 48.4 % at 1300 / 1800 / 2400, the previous bot 27.5 / 34.9 / 35.1 %. Finished bot at 2200 / 2500: 49.1 / 47.0 %.
- Strength: the raw network is far weaker than full Aegis (0 wins, 1 draw, 41 losses).
- Against Stockfish `UCI_Elo` of the same number, 40 games each: 1500: -241, 1900: -301, 2200: -89, 2500: +17 Elo. The slider numbers are approximations.
Fair play: for training and finished games only, never during a live game against another person.
