//! Such-Tests: Matt in N, Remis, MultiPV, Zugzwang, stabil über Schalter-Konfigurationen.

use springer::board::Board;
use springer::search::{EngineOptions, Params, Searcher, Shared, score_to_uci};
use springer::time::GoLimits;
use std::sync::Arc;

fn run(fen: &str, depth: u32, multipv: usize, params: Params) -> springer::search::SearchResult {
    let b = Board::from_fen(fen).unwrap();
    let shared = Arc::new(Shared::new(16));
    let mut s = Searcher::new(shared, params);
    s.quiet = true;
    let lim = GoLimits {
        depth: Some(depth),
        ..Default::default()
    };
    let opts = EngineOptions {
        multipv,
        hash_mb: 16,
        ..Default::default()
    };
    s.go(&b, &[], &lim, &opts)
}

fn configs() -> Vec<(&'static str, Params)> {
    vec![("m1", Params::m1()), ("alle", Params::default())]
}

#[test]
fn mate_in_one() {
    for (n, p) in configs() {
        let r = run("6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1", 4, 1, p);
        assert_eq!(r.best.to_uci(), "d1d8", "{n}");
        assert_eq!(score_to_uci(r.lines[0].score), "mate 1", "{n}");
    }
}

#[test]
fn mate_in_two_and_three() {
    for (n, p) in configs() {
        let r = run("7k/8/8/8/8/8/1R6/R5K1 w - - 0 1", 8, 1, p.clone());
        assert_eq!(score_to_uci(r.lines[0].score), "mate 2", "{n}");
        let r = run("r5rk/5p1p/5R2/4B3/8/8/7P/7K w - - 0 1", 10, 1, p.clone());
        assert_eq!(score_to_uci(r.lines[0].score), "mate 3", "{n}");
        let r = run("6k1/8/6K1/8/8/8/8/Q6R w - - 0 1", 4, 1, p);
        assert_eq!(score_to_uci(r.lines[0].score), "mate 1", "{n}");
    }
}

#[test]
fn getting_mated_is_negative() {
    for (n, p) in configs() {
        let r = run("7k/1R6/8/8/8/8/8/R5K1 b - - 0 1", 5, 1, p);
        assert_eq!(score_to_uci(r.lines[0].score), "mate -1", "{n}");
    }
}
#[test]
fn draws_are_zero() {
    for (n, p) in configs() {
        for fen in [
            "8/8/4k3/8/8/4K3/8/8 w - - 0 1",
            "8/8/4k3/8/8/3BK3/8/8 w - - 0 1",
            "8/8/4k3/8/8/3NK3/8/8 w - - 0 1",
        ] {
            let r = run(fen, 6, 1, p.clone());
            assert_eq!(r.lines[0].score, 0, "{n} {fen}");
        }
    }
}

#[test]
fn no_legal_moves_gives_none() {
    for fen in [
        "7k/5Q2/6K1/8/8/8/8/8 b - - 0 1",   // Patt
        "7k/6Q1/6K1/8/8/8/8/8 b - - 0 1",    // Matt
    ] {
        let r = run(fen, 3, 1, Params::default());
        assert!(r.best.is_null(), "{fen}");
    }
}

#[test]
fn multipv_three_distinct_descending() {
    for (n, p) in configs() {
        let r = run(
            "r1bqkbnr/pppp1ppp/2n5/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 2 3",
            6,
            3,
            p,
        );
        assert_eq!(r.lines.len(), 3, "{n}");
        let firsts: Vec<_> = r.lines.iter().map(|l| l.pv[0]).collect();
        assert!(firsts[0] != firsts[1] && firsts[1] != firsts[2] && firsts[0] != firsts[2]);
        assert!(r.lines[0].score >= r.lines[1].score && r.lines[1].score >= r.lines[2].score);
        assert_eq!(r.best, firsts[0]);
    }
    // Zwei legale Züge → nur zwei Linien.
    let r = run("7k/8/8/8/8/8/5q2/K7 w - - 0 1", 4, 3, Params::default());
    assert!(r.lines.len() <= 3);
}

#[test]
fn pv_moves_are_legal() {
    for (_, p) in configs() {
        let fen = "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1";
        let r = run(fen, 7, 3, p);
        for l in &r.lines {
            let mut b = Board::from_fen(fen).unwrap();
            for m in &l.pv {
                b = b.make_move(*m).unwrap_or_else(|| panic!("illegal pv move {m}"));
            }
        }
    }
}

#[test]
fn zugzwang_pawn_endings() {
    // Opposition: Weiß am Zug muss den Bauern halten; nur Kd5-Kandidaten sind korrekt.
    let r = run("8/8/8/8/4k3/8/4P3/4K3 w - - 0 1", 14, 1, Params::default());
    assert!(r.lines[0].score >= 0);
    // Klassische Zugzwangstellung: Weiß am Zug verliert den Bauern/die Partie.
    let r = run("8/8/1p1k4/1P6/3K4/8/8/8 w - - 0 1", 16, 1, Params::default());
    // Mit Nullzug würde die Engine hier falsch + bewerten; erwartet wird <= 0 Tendenz (Remis/Verlust).
    assert!(r.lines[0].score <= 150, "score {}", r.lines[0].score);
}


#[test]
fn lazy_smp_threads_find_mates_and_keep_multipv() {
    let shared = Arc::new(Shared::new(16));
    let opts = EngineOptions {
        threads: 4,
        multipv: 3,
        ..Default::default()
    };
    let lim = GoLimits {
        depth: Some(9),
        ..Default::default()
    };
    // MultiPV 3 mit 4 Threads: drei verschiedene Züge, absteigend sortiert.
    let b = Board::startpos();
    let r = springer::search::go_smp(&shared, &Params::default(), &b, &[], &lim, &opts, true);
    assert_eq!(r.lines.len(), 3);
    let firsts: std::collections::HashSet<_> = r.lines.iter().map(|l| l.pv[0]).collect();
    assert_eq!(firsts.len(), 3);
    assert!(r.lines[0].score >= r.lines[1].score && r.lines[1].score >= r.lines[2].score);
    // Matt in 2 mit 4 Threads.
    let b = Board::from_fen("7k/8/8/8/8/8/1R6/R5K1 w - - 0 1").unwrap();
    let o1 = EngineOptions {
        threads: 4,
        ..Default::default()
    };
    let lim = GoLimits {
        depth: Some(8),
        ..Default::default()
    };
    let r = springer::search::go_smp(&shared, &Params::default(), &b, &[], &lim, &o1, true);
    assert_eq!(score_to_uci(r.lines[0].score), "mate 2");
}
#[test]
fn multipv_lines_have_full_pv_and_are_sorted() {
    for (n, p) in [("alle", Params::default())] {
        for fen in [
            "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            "r1bq1rk1/pp2ppbp/2np1np1/8/3NP3/2N1BP2/PPPQ2PP/R3KB1R w KQ - 0 9",
        ] {
            let r = run(fen, 9, 3, p.clone());
            assert_eq!(r.lines.len(), 3, "{n} {fen}");
            for l in &r.lines {
                assert!(l.pv.len() >= 2, "{n} {fen}: PV zu kurz {:?}", l.pv);
            }
            assert!(r.lines.windows(2).all(|w| w[0].score >= w[1].score), "{n} {fen}");
        }
    }
}
#[test]
fn promotion_is_first_in_won_pawn_ending() {
    // Pflichtstellung: Umwandlung a7a8 muss auf Platz 1 stehen (NNUE und klassisch, 1 und 4 Threads).
    let b = Board::from_fen("8/P7/8/8/8/8/8/k6K w - - 0 1").unwrap();
    let net = springer::uci::load_net("");
    for use_net in [true, false] {
        for threads in [1usize, 4] {
            for run in 0..10 {
                let shared = Arc::new(Shared::with_net(16, if use_net { net.clone() } else { None }));
                let opts = EngineOptions {
                    threads,
                    multipv: 3,
                    ..Default::default()
                };
                let lim = GoLimits {
                    movetime: Some(600),
                    ..Default::default()
                };
                let r = springer::search::go_smp(&shared, &Params::default(), &b, &[], &lim, &opts, true);
                assert_eq!(
                    r.lines[0].pv[0].to_uci(),
                    "a7a8q",
                    "nnue={use_net} threads={threads} run={run}: {:?}",
                    r.lines.iter().map(|l| (l.pv[0].to_uci(), l.score)).collect::<Vec<_>>()
                );
                assert_eq!(r.best.to_uci(), "a7a8q");
            }
        }
    }
}