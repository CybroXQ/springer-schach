# Aegis (C++20 chess engine)

Source of the second app in this repository: `docs/aegis/`, served at `/aegis/` on GitHub Pages. GPL-3.0-or-later, like the rest.

Build the WebAssembly file from this folder with Zig 0.17.1:

    zig c++ -target wasm32-wasi -std=c++20 -O3 -DNDEBUG -fno-exceptions -fno-rtti -mexec-model=reactor -s -I src src/core/*.cpp src/eval/*.cpp src/search/*.cpp web/wasm_main.cpp -o web/out/aegis.wasm
    node web/test_wasm.js
    python web/build_web.py ../docs

The interface is shared with the Springer page. The bot's Elo steps were tuned for Springer and are not measured for Aegis.
Fair play: for training and finished games only, never during a live game against another person.
