//! Springer – UCI-Schachengine der Schach-Analyse-App.
//!
//! Einstieg: startet die UCI-Schleife (`uci::run`). Kommandozeile: `springer bench [tiefe]`,
//! `springer perft <tiefe> [fen]`. Bauplan: docs/engine_bauplan.md.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    springer::uci::run(&args);
}
