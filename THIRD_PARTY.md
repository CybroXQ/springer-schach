# Third-party components

| Component | Used for | License | Text / source |
|---|---|---|---|
| chessground 10.5.0 (`@lichess-org/chessground`) | board UI | GPL-3.0-or-later | `web/vendor/chessground/LICENSE`. Shipped minified; the corresponding TypeScript source is in the package https://registry.npmjs.org/@lichess-org/chessground/-/chessground-10.5.0.tgz (project: https://github.com/lichess-org/chessground) |
| chess.js 1.4.0, Copyright Jeff Hlywa | move rules | BSD-2-Clause | `web/vendor/chess.js/LICENSE` |
| cburnett piece set, by Colin M. L. Burnett (inside `chessground.cburnett.css`) | pieces | GPL-2.0-or-later (also offered as BSD / GFDL) | used here under the GPL, see `LICENSE` |
| lichess-org/chess-openings (tag 2026.10.28, commit e76b8b4) | bot opening book | CC0-1.0 | `licenses/CC0-1.0.txt` |
| Rust standard library, Copyright The Rust Project Developers | linked into the `.wasm` files | MIT or Apache-2.0 | `licenses/Rust-MIT.txt`, `licenses/Apache-2.0.txt` |
| dlmalloc 0.2.14 (Rust port), Copyright Alex Crichton | allocator in the `.wasm` files | MIT or Apache-2.0 | same texts |
| PeSTO piece-square tables by Ronald Friederich (Chess Programming Wiki) | starting values of the evaluation, later tuned | CC BY-SA 3.0 | https://creativecommons.org/licenses/by-sa/3.0/ |
