//! `bench`: feste Stellungsliste (30 Stellungen), deterministische Knotensumme + nps.

use crate::board::Board;
use crate::search::{EngineOptions, Params, Searcher, Shared};
use crate::time::GoLimits;
use std::sync::Arc;
use std::time::Instant;

pub const BENCH_FENS: [&str; 30] = [
    "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
    "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
    "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
    "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1",
    "r2q1rk1/pP1p2pp/Q4n2/bbp1p3/Np6/1B3NBn/pPPP1PPP/R3K2R b KQ - 0 1",
    "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8",
    "r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10",
    "r1bqkbnr/pppp1ppp/2n5/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 2 3",
    "rnbqkb1r/pp2pppp/3p1n2/8/3NP3/2N5/PPP2PPP/R1BQKB1R b KQkq - 2 5",
    "r1bq1rk1/pp2ppbp/2np1np1/8/3NP3/2N1BP2/PPPQ2PP/R3KB1R w KQ - 2 9",
    "r2q1rk1/ppp2ppp/2n1bn2/3pp3/1b2P3/2NP1N2/PPP1BPPP/R1BQ1RK1 w - - 4 8",
    "rn1qkb1r/pp2pppp/2p2n2/5b2/2pP4/2N2N2/PP2PPPP/R1BQKB1R w KQkq - 0 6",
    "r1b2rk1/2q1bppp/p2p1n2/np2p3/3PP3/1BN2N1P/PPB2PP1/R1BQR1K1 w - - 2 12",
    "2rr2k1/pp3pp1/1n2p2p/q2nP3/3P4/P1N1BQ1P/1P3PP1/2RR2K1 w - - 0 21",
    "r4rk1/pp2qppp/2p1bn2/3p4/3P4/2NBPN2/PP3PPP/R2Q1RK1 b - - 3 13",
    "3r2k1/pp3ppp/2p5/4p3/4P3/2P2P2/PP4PP/3R2K1 w - - 0 25",
    "8/5pk1/6p1/8/5P2/6P1/5K2/8 w - - 0 50",
    "8/8/4kpp1/3p1b2/p6P/2B5/6P1/6K1 b - - 2 47",
    "6k1/5pp1/7p/8/8/5P1P/5KP1/3R4 w - - 0 40",
    "8/p4pk1/6p1/2P5/1P6/6P1/5K2/8 w - - 0 45",
    "4k3/8/8/8/8/8/4P3/4K3 w - - 0 1",
    "8/8/8/3k4/8/3K4/3P4/8 w - - 0 1",
    "2r3k1/5ppp/8/8/8/8/5PPP/2R3K1 w - - 0 1",
    "r1bqk2r/ppp2ppp/2n2n2/3pp3/1bB1P3/2NP1N2/PPP2PPP/R1BQ1RK1 b kq - 0 6",
    "rnbqkb1r/ppp1pppp/5n2/3p4/2PP4/8/PP2PPPP/RNBQKBNR w KQkq - 1 3",
    "r3kb1r/pp1n1ppp/2p1pn2/q2p4/2PP4/2NBPN2/PP3PPP/R1BQK2R w KQkq - 0 8",
    "5rk1/pp3ppp/2n1b3/3p4/3P4/2P1BN2/PP3PPP/4R1K1 w - - 0 18",
    "1k1r4/pp3pp1/2p1b2p/8/2PP4/4B1P1/PP3P1P/1K1R4 w - - 0 24",
    "r5k1/5ppp/p1p5/1p6/4P3/1P1R1P2/P5PP/6K1 b - - 0 30",
    "q5k1/5ppp/8/8/8/8/5PPP/1Q4K1 w - - 0 1",
];

/// Führt den Bench aus und gibt Knoten, nps und Zeit aus.
pub fn run_bench(
    depth: Option<u32>,
    params: &Params,
    net: Option<Arc<crate::nnue::Network>>,
) {
    let depth = depth.unwrap_or(12);
    let opts = EngineOptions {
        hash_mb: 16,
        ..EngineOptions::default()
    };
    println!(
        "Bewertung: {}",
        net.as_ref().map_or_else(crate::eval::evaltype_line, |n| n.evaltype_line())
    );
    let shared = Arc::new(Shared::with_net(16, net));
    let t0 = Instant::now();
    let mut total = 0u64;
    for fen in BENCH_FENS {
        let b = Board::from_fen(fen).expect("bench fen");
        shared.tt.clear();
        let mut s = Searcher::new(shared.clone(), params.clone());
        s.quiet = true;
        let lim = GoLimits {
            depth: Some(depth),
            ..GoLimits::default()
        };
        total += s.go(&b, &[], &lim, &opts).nodes;
    }
    let ms = t0.elapsed().as_millis().max(1) as u64;
    println!("Nodes searched: {total}");
    println!("Nodes/second: {}", total * 1000 / ms);
    println!("Time (ms): {ms}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bench_fens_are_valid() {
        for f in BENCH_FENS {
            Board::from_fen(f).unwrap_or_else(|e| panic!("{f}: {e}"));
        }
    }
}
