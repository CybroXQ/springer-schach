//! Zugsortierung (Stufe 5): SEE, History, Killer, MVV-LVA und der `MovePicker`.
//!
//! Reihenfolge: Hash-Zug, gute Schlagzüge/Umwandlungen (SEE >= 0, nach MVV-LVA),
//! Killer, ruhige Züge nach History, schlechte Schlagzüge (SEE < 0).

use crate::attacks::*;
use crate::board::Board;
use crate::movegen::{GenKind, generate};
use crate::types::*;

/// Figurenwerte für SEE (Bauer, Springer, Läufer, Turm, Dame, König).
pub const SEE_VALUE: [i32; 6] = [100, 320, 330, 500, 900, 20_000];

/// Static Exchange Evaluation (Swap-Algorithmus mit Bitboards, CPW „Static Exchange
/// Evaluation“): Gewinnt der Zug `m` mindestens `threshold` Centipawns?
pub fn see(b: &Board, m: Move, threshold: i32) -> bool {
    if m.is_castle() {
        return threshold <= 0;
    }
    let from = m.from();
    let to = m.to();
    let mover = b.piece_at(from).piece_type();
    let mut captured_val = if m.is_ep() {
        SEE_VALUE[0]
    } else if m.is_capture() {
        SEE_VALUE[b.piece_at(to).piece_type().idx()]
    } else {
        0
    };
    let mut attacker_val = SEE_VALUE[mover.idx()];
    if let Some(p) = m.promotion() {
        captured_val += SEE_VALUE[p.idx()] - SEE_VALUE[0];
        attacker_val = SEE_VALUE[p.idx()];
    }
    let mut occ = b.occupied() ^ bb(from);
    if m.is_ep() {
        occ ^= bb(if b.stm == Color::White { to - 8 } else { to + 8 });
    }
    let bishops_queens = b.pieces[PieceType::Bishop.idx()] | b.pieces[PieceType::Queen.idx()];
    let rooks_queens = b.pieces[PieceType::Rook.idx()] | b.pieces[PieceType::Queen.idx()];
    let mut attackers = b.attackers_to(to, occ) & occ;
    let mut stm = b.stm.flip();
    let mut gain = [0i32; 40];
    gain[0] = captured_val;
    let mut d = 0usize;
    loop {
        let mine = attackers & b.colors[stm.idx()];
        if mine == 0 || d >= 38 {
            break;
        }
        // Wertloseste Figur der Seite am Zug wählen.
        let mut pt = PieceType::Pawn;
        let mut sel = 0;
        for cand in PieceType::ALL {
            let s = mine & b.pieces[cand.idx()];
            if s != 0 {
                pt = cand;
                sel = 1u64 << s.trailing_zeros();
                break;
            }
        }
        d += 1;
        gain[d] = attacker_val - gain[d - 1];
        occ ^= sel;
        if matches!(pt, PieceType::Pawn | PieceType::Bishop | PieceType::Queen) {
            attackers |= bishop_attacks(to, occ) & bishops_queens;
        }
        if matches!(pt, PieceType::Rook | PieceType::Queen) {
            attackers |= rook_attacks(to, occ) & rooks_queens;
        }
        attackers &= occ;
        attacker_val = SEE_VALUE[pt.idx()];
        stm = stm.flip();
    }
    while d > 0 {
        gain[d - 1] = -((-gain[d - 1]).max(gain[d]));
        d -= 1;
    }
    gain[0] >= threshold
}

/// Quiet-History `[Farbe][von][nach]` mit „Gravity“-Aktualisierung (Werte bleiben beschränkt).
pub struct History {
    pub quiet: [[[i16; 64]; 64]; 2],
}

impl History {
    pub fn new() -> Box<History> {
        Box::new(History {
            quiet: [[[0; 64]; 64]; 2],
        })
    }
    #[inline(always)]
    pub fn get(&self, c: Color, m: Move) -> i32 {
        self.quiet[c.idx()][m.from() as usize][m.to() as usize] as i32
    }
    #[inline]
    pub fn update(&mut self, c: Color, m: Move, bonus: i32) {
        let e = &mut self.quiet[c.idx()][m.from() as usize][m.to() as usize];
        let v = *e as i32;
        *e = (v + bonus - v * bonus.abs() / 16384).clamp(-16000, 16000) as i16;
    }
}

/// Rang der Figur für MVV-LVA (Bauer 0 … König 5).
#[inline(always)]
fn rank_of_pt(pt: PieceType) -> i32 {
    pt.idx() as i32
}

pub const SCORE_TT: i32 = 2_000_000;
pub const SCORE_GOOD_CAPTURE: i32 = 1_000_000;
pub const SCORE_KILLER1: i32 = 900_000;
pub const SCORE_KILLER2: i32 = 800_000;
pub const SCORE_BAD_CAPTURE: i32 = -1_000_000;

/// Sortiert und liefert pseudo-legale Züge lazy (Auswahl des jeweils besten Rests).
pub struct MovePicker {
    list: MoveList,
    scores: [i32; 256],
    idx: usize,
    /// Score des zuletzt gelieferten Zugs (für „schlechter Schlagzug“-Abfragen).
    pub last_score: i32,
}

impl MovePicker {
    /// `ordering`: 0 = nur MVV-LVA (Hash-Zug zuerst), 1 = zusätzlich SEE, Killer, History.
    pub fn new(
        b: &Board,
        kind: GenKind,
        tt_move: Move,
        killers: [Move; 2],
        hist: &History,
        ordering: i32,
    ) -> MovePicker {
        let mut list = MoveList::new();
        generate(b, kind, &mut list);
        let mut scores = [0i32; 256];
        for i in 0..list.len {
            let m = list.moves[i];
            scores[i] = if !tt_move.is_null() && m == tt_move {
                SCORE_TT
            } else if m.is_noisy() {
                Self::score_noisy(b, m, ordering)
            } else if ordering >= 1 {
                if m == killers[0] {
                    SCORE_KILLER1
                } else if m == killers[1] {
                    SCORE_KILLER2
                } else {
                    hist.get(b.stm, m)
                }
            } else {
                0
            };
        }
        MovePicker {
            list,
            scores,
            idx: 0,
            last_score: 0,
        }
    }

    fn score_noisy(b: &Board, m: Move, ordering: i32) -> i32 {
        let attacker = b.piece_at(m.from()).piece_type();
        let victim_rank = if m.is_ep() {
            0
        } else if m.is_capture() {
            rank_of_pt(b.piece_at(m.to()).piece_type())
        } else {
            0
        };
        let mut mvv = victim_rank * 16 - rank_of_pt(attacker);
        if let Some(p) = m.promotion() {
            if p != PieceType::Queen {
                return SCORE_BAD_CAPTURE - 100_000 + mvv;
            }
            mvv += 60;
        }
        if ordering >= 1 {
            let clearly_good = m.is_capture()
                && !m.is_promotion()
                && victim_rank >= rank_of_pt(attacker).max(1)
                && !m.is_ep();
            if clearly_good || see(b, m, 0) {
                SCORE_GOOD_CAPTURE + mvv
            } else {
                SCORE_BAD_CAPTURE + mvv
            }
        } else {
            SCORE_GOOD_CAPTURE + mvv
        }
    }

    /// Nächster Zug in absteigender Güte, `None` am Ende.
    #[inline]
    pub fn pick(&mut self) -> Option<Move> {
        if self.idx >= self.list.len {
            return None;
        }
        let mut best = self.idx;
        let mut best_s = self.scores[best];
        for (i, &sc) in self.scores.iter().enumerate().take(self.list.len).skip(self.idx + 1) {
            if sc > best_s {
                best_s = sc;
                best = i;
            }
        }
        self.list.moves.swap(self.idx, best);
        self.scores.swap(self.idx, best);
        let m = self.list.moves[self.idx];
        self.last_score = best_s;
        self.idx += 1;
        Some(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mv(b: &Board, s: &str) -> Move {
        b.parse_uci_move(s).unwrap_or_else(|| panic!("illegal {s}"))
    }

    #[test]
    fn see_cases() {
        // (FEN, Zug, SEE >= 0 ?, Schwelle-Wert-Test)
        let cases: [(&str, &str, bool); 12] = [
            // Bauer schlägt ungedeckten Bauern
            ("4k3/8/8/3p4/4P3/8/8/4K3 w - - 0 1", "e4d5", true),
            // Läufer schlägt Springer, gedeckt durch Bauern: B(330) für N(320) = verliert 10 -> nicht >= 0
            ("4k3/8/2p5/3n4/8/8/6B1/4K3 w - - 0 1", "g2d5", false),
            // Turm schlägt gedeckten Bauern: schlecht
            ("4k3/8/2p5/3p4/8/8/8/3RK3 w - - 0 1", "d1d5", false),
            // Turm schlägt ungedeckten Bauern: gut
            ("4k3/8/8/3p4/8/8/8/3RK3 w - - 0 1", "d1d5", true),
            // Dame schlägt gedeckten Bauern: schlecht
            ("4k3/2p5/3p4/8/8/8/8/3QK3 w - - 0 1", "d1d6", false),
            // Springer schlägt Läufer, gedeckt durch Bauern: gewinnt 330-320
            ("4k3/8/2p5/3b4/8/4N3/8/4K3 w - - 0 1", "e3d5", true),
            // Turm schlägt Turm, gedeckt durch Turm: ausgeglichen (500-500)
            ("3r2k1/3r4/8/8/8/8/3R4/3RK3 w - - 0 1", "d2d7", true),
            // Dame schlägt Läufer, der von Springer gedeckt wird: verliert
            ("4k3/4n3/8/3b4/8/8/8/3QK3 w - - 0 1", "d1d5", false),
            // En passant
            ("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1", "e5d6", true),
            // König schlägt gedeckten Bauern: illegal -> nicht getestet; König schlägt ungedeckten
            ("8/8/8/3k4/3P4/8/8/3K4 b - - 0 1", "d5d4", true),
            // X-Ray: Turm schlägt Bauer, Turm dahinter deckt, Gegner Turm deckt: 100 - 500 + 500 -> gewinnt Bauern
            ("3r2k1/8/8/3p4/8/8/3R4/3RK3 w - - 0 1", "d2d5", true),
            // Springer schlägt Bauer, gedeckt von Bauer: verliert
            ("4k3/8/4p3/3p4/8/4N3/8/4K3 w - - 0 1", "e3d5", false),
        ];
        for (fen, m, expect) in cases {
            let b = Board::from_fen(fen).unwrap();
            let mv = mv(&b, m);
            assert_eq!(see(&b, mv, 0), expect, "{fen} {m}");
        }
    }

    #[test]
    fn see_thresholds() {
        let b = Board::from_fen("4k3/8/8/3p4/8/8/8/3RK3 w - - 0 1").unwrap();
        let m = mv(&b, "d1d5");
        assert!(see(&b, m, 100));
        assert!(!see(&b, m, 101));
        let b = Board::from_fen("4k3/8/2p5/3n4/8/8/6B1/4K3 w - - 0 1").unwrap();
        let m = mv(&b, "g2d5");
        assert!(see(&b, m, -10));
        assert!(!see(&b, m, -9));
    }

    #[test]
    fn picker_returns_every_move_once() {
        let b = Board::from_fen(
            "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
        )
        .unwrap();
        let h = History::new();
        for ord in [0, 1] {
            let mut mp = MovePicker::new(&b, GenKind::All, Move::NULL, [Move::NULL; 2], &h, ord);
            let mut n = 0;
            while mp.pick().is_some() {
                n += 1;
            }
            let mut l = MoveList::new();
            generate(&b, GenKind::All, &mut l);
            assert_eq!(n, l.len());
        }
    }
}


