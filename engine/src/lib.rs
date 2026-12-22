//! Springer – UCI-Schachengine der Schach-Analyse-App (Bibliothek + Binary).
//!
//! Die Module liegen in einer Bibliothek, damit Integrationstests (`engine/tests`)
//! Brett, Zuggenerierung und Suche direkt ansprechen können; `main.rs` ruft nur `uci::run`.

pub mod attacks;
pub mod bench;
pub mod datagen;
pub mod tunedump;
pub mod board;
pub mod eval;
pub mod eval_params;
pub mod movegen;
pub mod nnue;
pub mod ordering;
pub mod perft;
pub mod search;
pub mod sha256;
pub mod time;
pub mod tt;
pub mod types;
pub mod uci;
pub mod zobrist;
#[cfg(target_arch = "wasm32")]
pub mod wasm_api;
