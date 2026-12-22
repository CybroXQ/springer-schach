//! Pseudo-legale Zuggenerierung (All / Captures / Quiets) und Legal-Filter (Stufe 1).
//!
//! Legalität wird über `Board::make_move` geprüft (König nach dem Zug nicht angegriffen);
//! dadurch sind Fesselungen inkl. der horizontalen en-passant-Fesselung automatisch abgedeckt.

use crate::attacks::*;
use crate::board::*;
use crate::types::*;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum GenKind {
    /// Alle pseudo-legalen Züge.
    All,
    /// Schlagzüge, en passant und alle Umwandlungen („laute“ Züge).
    Captures,
    /// Ruhige Züge (keine Schläge, keine Umwandlungen), inkl. Rochade.
    Quiets,
}

#[inline(always)]
fn push_promotions(list: &mut MoveList, from: Square, to: Square, capture: bool) {
    let base = if capture { FLAG_PROMO_CAPTURE } else { FLAG_PROMO };
    // Queen first: helps simple ordering.
    for p in [3u16, 0, 2, 1] {
        list.push(Move::new(from, to, base + p));
    }
}

/// Erzeugt pseudo-legale Züge der Art `kind` und hängt sie an `list` an.
pub fn generate(b: &Board, kind: GenKind, list: &mut MoveList) {
    let us = b.stm;
    let them_bb = b.them();
    let us_bb = b.us();
    let occ = us_bb | them_bb;
    let noisy = kind != GenKind::Quiets;
    let quiet = kind != GenKind::Captures;

    // ----- pawns -----
    let (up, start_rank, promo_from_rank): (i8, Bitboard, Bitboard) = if us == Color::White {
        (8, RANK_2, RANK_7)
    } else {
        (-8, RANK_7, RANK_2)
    };
    let mut pawns = b.pieces_of(us, PieceType::Pawn);
    while pawns != 0 {
        let from = pop_lsb(&mut pawns);
        let fb = bb(from);
        let to = (from as i8 + up) as Square;
        let promo = fb & promo_from_rank != 0;
        if occ & bb(to) == 0 {
            if promo {
                if noisy {
                    push_promotions(list, from, to, false);
                }
            } else if quiet {
                list.push(Move::new(from, to, FLAG_QUIET));
                if fb & start_rank != 0 {
                    let to2 = (to as i8 + up) as Square;
                    if occ & bb(to2) == 0 {
                        list.push(Move::new(from, to2, FLAG_DOUBLE_PUSH));
                    }
                }
            }
        }
        if noisy {
            let att = pawn_attacks(us, from);
            let mut caps = att & them_bb;
            while caps != 0 {
                let to = pop_lsb(&mut caps);
                if promo {
                    push_promotions(list, from, to, true);
                } else {
                    list.push(Move::new(from, to, FLAG_CAPTURE));
                }
            }
            if let Some(ep) = b.ep
                && att & bb(ep) != 0
            {
                list.push(Move::new(from, ep, FLAG_EP));
            }
        }
    }

    // ----- pieces -----
    let target = match kind {
        GenKind::All => !us_bb,
        GenKind::Captures => them_bb,
        GenKind::Quiets => !occ,
    };
    for pt in [
        PieceType::Knight,
        PieceType::Bishop,
        PieceType::Rook,
        PieceType::Queen,
        PieceType::King,
    ] {
        let mut pcs = b.pieces_of(us, pt);
        while pcs != 0 {
            let from = pop_lsb(&mut pcs);
            let mut att = piece_attacks(pt, from, occ) & target;
            while att != 0 {
                let to = pop_lsb(&mut att);
                let flag = if them_bb & bb(to) != 0 {
                    FLAG_CAPTURE
                } else {
                    FLAG_QUIET
                };
                list.push(Move::new(from, to, flag));
            }
        }
    }

    // ----- castling -----
    if quiet && b.castling != 0 && !b.in_check() {
        let them = us.flip();
        let (oo, ooo, k) = if us == Color::White {
            (WHITE_OO, WHITE_OOO, 4u8)
        } else {
            (BLACK_OO, BLACK_OOO, 60u8)
        };
        if b.castling & oo != 0
            && occ & (bb(k + 1) | bb(k + 2)) == 0
            && !b.is_attacked(k + 1, them)
            && !b.is_attacked(k + 2, them)
        {
            list.push(Move::new(k, k + 2, FLAG_KING_CASTLE));
        }
        if b.castling & ooo != 0
            && occ & (bb(k - 1) | bb(k - 2) | bb(k - 3)) == 0
            && !b.is_attacked(k - 1, them)
            && !b.is_attacked(k - 2, them)
        {
            list.push(Move::new(k, k - 2, FLAG_QUEEN_CASTLE));
        }
    }
}

/// Alle legalen Züge.
pub fn generate_legal(b: &Board) -> MoveList {
    let mut pseudo = MoveList::new();
    generate(b, GenKind::All, &mut pseudo);
    let mut legal = MoveList::new();
    for &m in pseudo.iter() {
        if b.is_legal(m) {
            legal.push(m);
        }
    }
    legal
}

/// Gibt es mindestens einen legalen Zug?
pub fn has_legal_move(b: &Board) -> bool {
    let mut pseudo = MoveList::new();
    generate(b, GenKind::All, &mut pseudo);
    pseudo.iter().any(|&m| b.is_legal(m))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startpos_has_20_moves() {
        assert_eq!(generate_legal(&Board::startpos()).len(), 20);
    }

    #[test]
    fn captures_plus_quiets_equals_all() {
        let b = Board::from_fen(
            "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
        )
        .unwrap();
        let mut all = MoveList::new();
        generate(&b, GenKind::All, &mut all);
        let mut c = MoveList::new();
        generate(&b, GenKind::Captures, &mut c);
        let mut q = MoveList::new();
        generate(&b, GenKind::Quiets, &mut q);
        assert_eq!(all.len(), c.len() + q.len());
        for m in c.iter() {
            assert!(m.is_noisy());
        }
        for m in q.iter() {
            assert!(!m.is_noisy());
        }
    }

    #[test]
    fn ep_horizontal_pin() {
        // White king a5, black rook h5; after ...c5 the ep capture bxc6 would expose the king.
        let b = Board::from_fen("8/8/8/KPp4r/8/8/8/7k w - c6 0 1").unwrap();
        assert!(b.ep.is_some());
        let legal = generate_legal(&b);
        assert!(!legal.iter().any(|m| m.is_ep()));
    }

    #[test]
    fn promotions_all_four() {
        let b = Board::from_fen("8/P7/8/8/8/8/8/k6K w - - 0 1").unwrap();
        let legal = generate_legal(&b);
        let promos: Vec<String> = legal
            .iter()
            .filter(|m| m.is_promotion())
            .map(|m| m.to_uci())
            .collect();
        assert_eq!(promos.len(), 4);
        for s in ["a7a8q", "a7a8r", "a7a8b", "a7a8n"] {
            assert!(promos.contains(&s.to_string()));
        }
    }

    #[test]
    fn castling_through_attack_forbidden() {
        // Black rook on f8 attacks f1: O-O illegal, O-O-O fine.
        let b = Board::from_fen("5rk1/8/8/8/8/8/8/R3K2R w KQ - 0 1").unwrap();
        let legal = generate_legal(&b);
        assert!(!legal.iter().any(|m| m.to_uci() == "e1g1"));
        assert!(legal.iter().any(|m| m.to_uci() == "e1c1"));
        // b1 attacked does not forbid O-O-O.
        let b = Board::from_fen("1r4k1/8/8/8/8/8/8/R3K2R w KQ - 0 1").unwrap();
        let legal = generate_legal(&b);
        assert!(legal.iter().any(|m| m.to_uci() == "e1c1"));
    }
}
