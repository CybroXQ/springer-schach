//! Selbstspiel-Datengenerator (Stufe 8/9): `springer datagen <partien> <threads> <knoten> <ausgabe> [buch.epd] [seed]`.
//!
//! Spielt Springer gegen sich selbst mit festem Knotenlimit pro Zug und schreibt Zeilen
//! `FEN | eval_weiss_cp | ergebnis` (Ergebnis aus Sicht von Weiß: 1.0 / 0.5 / 0.0).
//! Daten stammen ausschließlich aus unserem eigenen Selbstspiel (keine fremden Evaluierungen).
//! Gefiltert wird nach Bauplan Stufe 9: nicht im Schach, bester Zug kein Schlag/keine Umwandlung,
//! kein Mattwert.

use crate::board::Board;
use crate::movegen::generate_legal;
use crate::search::{EngineOptions, Params, Searcher, Shared};
use crate::time::GoLimits;
use crate::types::*;
use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Ein Selbstspiel; liefert die Stellungen `(fen, eval_weiss)` und das Ergebnis (Weiß-Sicht).
fn play_game(
    start: Board,
    nodes: u64,
    shared: &Arc<Shared>,
    params: &Params,
    rng: &mut Rng,
) -> Option<(Vec<(String, i32)>, f32)> {
    let mut board = start;
    let mut hist: Vec<u64> = Vec::new();
    // Zufällige Zusatzzüge zur Diversifizierung (0-3 Halbzüge).
    for _ in 0..rng.below(4) {
        let l = generate_legal(&board);
        if l.is_empty() {
            return None;
        }
        let m = l.moves[rng.below(l.len())];
        hist.push(board.hash);
        board = board.make_move(m)?;
    }
    let mut samples: Vec<(String, i32)> = Vec::new();
    let opts = EngineOptions {
        hash_mb: 16,
        ..EngineOptions::default()
    };
    let mut win_streak = 0i32;
    let mut loss_streak = 0i32;
    let mut draw_streak = 0i32;
    let result: f32;
    let mut ply = 0;
    loop {
        let legal = generate_legal(&board);
        if legal.is_empty() {
            result = if board.in_check() {
                if board.stm == Color::White { 0.0 } else { 1.0 }
            } else {
                0.5
            };
            break;
        }
        if board.halfmove >= 100 || board.is_insufficient_material() {
            result = 0.5;
            break;
        }
        let rep = hist.iter().rev().take(board.halfmove as usize).filter(|&&h| h == board.hash).count();
        if rep >= 2 {
            result = 0.5;
            break;
        }
        if ply > 400 {
            result = 0.5;
            break;
        }
        let mut s = Searcher::new(shared.clone(), params.clone());
        s.quiet = true;
        let lim = GoLimits {
            nodes: Some(nodes),
            depth: Some(40),
            ..GoLimits::default()
        };
        let r = s.go(&board, &hist, &lim, &opts);
        if r.best.is_null() || r.lines.is_empty() {
            return None;
        }
        let score = r.lines[0].score;
        let white_score = if board.stm == Color::White { score } else { -score };
        let noisy = r.best.is_noisy();
        if !board.in_check() && !noisy && score.abs() < MATE_BOUND && ply >= 0 {
            samples.push((board.to_fen(), white_score));
        }
        // Adjudikation
        if white_score.abs() >= MATE_BOUND || white_score.abs() > 1200 {
            if white_score > 0 {
                win_streak += 1;
                loss_streak = 0;
            } else {
                loss_streak += 1;
                win_streak = 0;
            }
            if win_streak >= 4 {
                result = 1.0;
                break;
            }
            if loss_streak >= 4 {
                result = 0.0;
                break;
            }
        } else {
            win_streak = 0;
            loss_streak = 0;
        }
        if white_score.abs() <= 5 && ply > 80 {
            draw_streak += 1;
            if draw_streak >= 10 {
                result = 0.5;
                break;
            }
        } else {
            draw_streak = 0;
        }
        hist.push(board.hash);
        board = board.make_move(r.best)?;
        ply += 1;
    }
    Some((samples, result))
}

/// Einstieg für `springer datagen ...`.
pub fn run(args: &[String]) {
    if args.len() < 4 {
        eprintln!("Aufruf: springer datagen <partien> <threads> <knoten> <ausgabe> [buch.epd] [seed]");
        return;
    }
    let games: u64 = args[0].parse().unwrap_or(100);
    let threads: usize = args[1].parse().unwrap_or(1).max(1);
    let nodes: u64 = args[2].parse().unwrap_or(5000);
    let out_path = args[3].clone();
    let book: Vec<String> = args
        .get(4)
        .filter(|p| p.as_str() != "-")
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|t| {
            t.lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let seed: u64 = args.get(5).and_then(|s| s.parse().ok()).unwrap_or(12345);
    let book = Arc::new(book);
    let next_game = Arc::new(AtomicU64::new(0));
    let positions = Arc::new(AtomicU64::new(0));
    let file = Arc::new(Mutex::new(std::io::BufWriter::new(
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&out_path)
            .expect("Ausgabedatei"),
    )));
    let params = crate::uci::default_params();
    let t0 = std::time::Instant::now();
    let mut handles = Vec::new();
    for t in 0..threads {
        let (book, next_game, positions, file, params) = (
            book.clone(),
            next_game.clone(),
            positions.clone(),
            file.clone(),
            params.clone(),
        );
        handles.push(
            std::thread::Builder::new()
                .stack_size(64 * 1024 * 1024)
                .spawn(move || {
                    let mut rng = Rng(seed ^ ((t as u64 + 1) * 0xD1B5_4A32_D192_ED03));
                    let shared = Arc::new(Shared::new(16));
                    loop {
                        let g = next_game.fetch_add(1, Ordering::SeqCst);
                        if g >= games {
                            break;
                        }
                        shared.tt.clear();
                        let start = if book.is_empty() {
                            let mut b = Board::startpos();
                            for _ in 0..8 {
                                let l = generate_legal(&b);
                                if l.is_empty() {
                                    break;
                                }
                                b = b.make_move(l.moves[rng.below(l.len())]).unwrap_or(b);
                            }
                            b
                        } else {
                            let fen = &book[rng.below(book.len())];
                            match Board::from_fen(fen) {
                                Ok(b) => b,
                                Err(_) => continue,
                            }
                        };
                        if let Some((samples, res)) = play_game(start, nodes, &shared, &params, &mut rng) {
                            let mut f = file.lock().expect("lock");
                            for (fen, sc) in &samples {
                                let _ = writeln!(f, "{fen} | {sc} | {res}");
                            }
                            positions.fetch_add(samples.len() as u64, Ordering::Relaxed);
                            if g % 100 == 99 {
                                let _ = f.flush();
                                eprintln!(
                                    "partien {} stellungen {} zeit {}s",
                                    g + 1,
                                    positions.load(Ordering::Relaxed),
                                    t0.elapsed().as_secs()
                                );
                            }
                        }
                    }
                })
                .expect("thread"),
        );
    }
    for h in handles {
        let _ = h.join();
    }
    let _ = file.lock().expect("lock").flush();
    eprintln!(
        "fertig: {} Stellungen in {} s",
        positions.load(Ordering::Relaxed),
        t0.elapsed().as_secs()
    );
}
