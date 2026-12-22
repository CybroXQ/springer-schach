//! Brett: Bitboards + Mailbox, FEN, Copy-Make, Zobrist inkrementell, Legalitätsprüfung (Stufe 1).

use crate::attacks::*;
use crate::movegen;
use crate::types::*;
use crate::zobrist;

pub const WHITE_OO: u8 = 1;
pub const WHITE_OOO: u8 = 2;
pub const BLACK_OO: u8 = 4;
pub const BLACK_OOO: u8 = 8;

pub const START_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

/// Rechte, die erhalten bleiben, wenn ein Zug dieses Feld berührt (Start- oder Zielfeld).
const fn castle_mask_table() -> [u8; 64] {
    let mut t = [15u8; 64];
    t[0] = 15 & !WHITE_OOO; // a1
    t[4] = 15 & !(WHITE_OO | WHITE_OOO); // e1
    t[7] = 15 & !WHITE_OO; // h1
    t[56] = 15 & !BLACK_OOO; // a8
    t[60] = 15 & !(BLACK_OO | BLACK_OOO); // e8
    t[63] = 15 & !BLACK_OO; // h8
    t
}
static CASTLE_MASK: [u8; 64] = castle_mask_table();

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Board {
    pub pieces: [Bitboard; 6],
    pub colors: [Bitboard; 2],
    pub mailbox: [Piece; 64],
    pub stm: Color,
    pub castling: u8,
    /// Nur gesetzt, wenn ein en-passant-Schlag pseudo-legal möglich ist.
    pub ep: Option<Square>,
    pub halfmove: u16,
    pub fullmove: u16,
    pub hash: u64,
    /// Figuren, die den König der Seite am Zug angreifen.
    pub checkers: Bitboard,
}

impl std::fmt::Debug for Board {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Board({})", self.to_fen())
    }
}

impl Board {
    pub fn empty() -> Board {
        Board {
            pieces: [0; 6],
            colors: [0; 2],
            mailbox: [Piece::NONE; 64],
            stm: Color::White,
            castling: 0,
            ep: None,
            halfmove: 0,
            fullmove: 1,
            hash: 0,
            checkers: 0,
        }
    }

    pub fn startpos() -> Board {
        Board::from_fen(START_FEN).expect("start FEN is valid")
    }

    // ----- accessors -----------------------------------------------------

    #[inline(always)]
    pub fn occupied(&self) -> Bitboard {
        self.colors[0] | self.colors[1]
    }
    #[inline(always)]
    pub fn us(&self) -> Bitboard {
        self.colors[self.stm.idx()]
    }
    #[inline(always)]
    pub fn them(&self) -> Bitboard {
        self.colors[self.stm.flip().idx()]
    }
    #[inline(always)]
    pub fn pieces_of(&self, c: Color, pt: PieceType) -> Bitboard {
        self.pieces[pt.idx()] & self.colors[c.idx()]
    }
    #[inline(always)]
    pub fn piece_at(&self, sq: Square) -> Piece {
        self.mailbox[sq as usize]
    }
    #[inline(always)]
    pub fn king_sq(&self, c: Color) -> Square {
        lsb(self.pieces_of(c, PieceType::King))
    }
    #[inline(always)]
    pub fn in_check(&self) -> bool {
        self.checkers != 0
    }
    /// Läufer/Springer/Türme/Damen vorhanden (für Null-Move: Zugzwang-Schutz).
    #[inline(always)]
    pub fn has_non_pawn_material(&self, c: Color) -> bool {
        let pk = self.pieces[PieceType::Pawn.idx()] | self.pieces[PieceType::King.idx()];
        self.colors[c.idx()] & !pk != 0
    }

    // ----- low level piece placement --------------------------------------

    #[inline(always)]
    fn put_piece(&mut self, p: Piece, sq: Square) {
        let b = bb(sq);
        self.pieces[p.piece_type().idx()] |= b;
        self.colors[p.color().idx()] |= b;
        self.mailbox[sq as usize] = p;
        self.hash ^= zobrist::piece_key(p, sq);
    }

    #[inline(always)]
    fn remove_piece(&mut self, sq: Square) -> Piece {
        let p = self.mailbox[sq as usize];
        debug_assert!(!p.is_none());
        let b = bb(sq);
        self.pieces[p.piece_type().idx()] &= !b;
        self.colors[p.color().idx()] &= !b;
        self.mailbox[sq as usize] = Piece::NONE;
        self.hash ^= zobrist::piece_key(p, sq);
        p
    }

    // ----- attacks --------------------------------------------------------

    /// Alle Figuren (beider Farben), die `sq` bei Belegung `occ` angreifen.
    #[inline]
    pub fn attackers_to(&self, sq: Square, occ: Bitboard) -> Bitboard {
        let p = &self.pieces;
        (pawn_attacks(Color::White, sq) & self.colors[1] & p[0])
            | (pawn_attacks(Color::Black, sq) & self.colors[0] & p[0])
            | (knight_attacks(sq) & p[1])
            | (bishop_attacks(sq, occ) & (p[2] | p[4]))
            | (rook_attacks(sq, occ) & (p[3] | p[4]))
            | (king_attacks(sq) & p[5])
    }

    /// Wird `sq` von Farbe `by` angegriffen?
    #[inline]
    pub fn is_attacked(&self, sq: Square, by: Color) -> bool {
        self.is_attacked_occ(sq, by, self.occupied())
    }

    #[inline]
    pub fn is_attacked_occ(&self, sq: Square, by: Color, occ: Bitboard) -> bool {
        let them = self.colors[by.idx()];
        let p = &self.pieces;
        (pawn_attacks(by.flip(), sq) & p[0] & them) != 0
            || (knight_attacks(sq) & p[1] & them) != 0
            || (king_attacks(sq) & p[5] & them) != 0
            || (bishop_attacks(sq, occ) & (p[2] | p[4]) & them) != 0
            || (rook_attacks(sq, occ) & (p[3] | p[4]) & them) != 0
    }

    #[inline]
    fn compute_checkers(&self) -> Bitboard {
        let ksq = self.king_sq(self.stm);
        self.attackers_to(ksq, self.occupied()) & self.them()
    }

    // ----- hashing --------------------------------------------------------

    pub fn compute_hash_from_scratch(&self) -> u64 {
        let mut h = 0u64;
        for sq in 0..64u8 {
            let p = self.mailbox[sq as usize];
            if !p.is_none() {
                h ^= zobrist::piece_key(p, sq);
            }
        }
        h ^= zobrist::castling_key(self.castling);
        if let Some(ep) = self.ep {
            h ^= zobrist::ep_key(ep);
        }
        h ^= zobrist::side_key(self.stm);
        h
    }

    // ----- make move ------------------------------------------------------

    /// Copy-Make: liefert die neue Stellung oder `None`, wenn der Zug den eigenen König
    /// im Angriff lässt. `m` muss pseudo-legal sein.
    pub fn make_move(&self, m: Move) -> Option<Board> {
        let mut b = *self;
        let us = self.stm;
        let them = us.flip();
        let from = m.from();
        let to = m.to();
        let flags = m.flags();
        let piece = self.mailbox[from as usize];
        debug_assert!(!piece.is_none() && piece.color() == us, "bad move {m} in {self:?}");

        if let Some(ep) = b.ep.take() {
            b.hash ^= zobrist::ep_key(ep);
        }
        b.halfmove += 1;

        if flags == FLAG_EP {
            let cap_sq = if us == Color::White { to - 8 } else { to + 8 };
            b.remove_piece(cap_sq);
            b.halfmove = 0;
        } else if m.is_capture() {
            b.remove_piece(to);
            b.halfmove = 0;
        }

        b.remove_piece(from);
        match m.promotion() {
            Some(pt) => b.put_piece(Piece::new(us, pt), to),
            None => b.put_piece(piece, to),
        }

        if piece.piece_type() == PieceType::Pawn {
            b.halfmove = 0;
            if flags == FLAG_DOUBLE_PUSH {
                let ep_sq = (from + to) / 2;
                if pawn_attacks(us, ep_sq) & b.pieces_of(them, PieceType::Pawn) != 0 {
                    b.ep = Some(ep_sq);
                    b.hash ^= zobrist::ep_key(ep_sq);
                }
            }
        } else if flags == FLAG_KING_CASTLE {
            let (rf, rt) = if us == Color::White { (7, 5) } else { (63, 61) };
            let rook = b.remove_piece(rf);
            b.put_piece(rook, rt);
        } else if flags == FLAG_QUEEN_CASTLE {
            let (rf, rt) = if us == Color::White { (0, 3) } else { (56, 59) };
            let rook = b.remove_piece(rf);
            b.put_piece(rook, rt);
        }

        let new_rights = b.castling & CASTLE_MASK[from as usize] & CASTLE_MASK[to as usize];
        if new_rights != b.castling {
            b.hash ^= zobrist::castling_key(b.castling) ^ zobrist::castling_key(new_rights);
            b.castling = new_rights;
        }

        // Legality: our king must not be attacked after the move.
        let ksq = b.king_sq(us);
        if b.is_attacked(ksq, them) {
            return None;
        }

        b.stm = them;
        b.hash ^= zobrist::KEYS.side;
        if us == Color::Black {
            b.fullmove += 1;
        }
        b.checkers = b.compute_checkers();
        debug_assert_eq!(b.hash, b.compute_hash_from_scratch(), "hash mismatch after {m}");
        Some(b)
    }

    /// Nullzug (Seite wechselt, kein Figurenzug). Nicht im Schach aufrufen.
    pub fn make_null(&self) -> Board {
        debug_assert!(!self.in_check());
        let mut b = *self;
        if let Some(ep) = b.ep.take() {
            b.hash ^= zobrist::ep_key(ep);
        }
        b.halfmove += 1;
        b.stm = self.stm.flip();
        b.hash ^= zobrist::KEYS.side;
        b.checkers = 0;
        debug_assert_eq!(b.hash, b.compute_hash_from_scratch());
        b
    }

    /// Prüft, ob ein pseudo-legaler Zug legal ist (ohne die neue Stellung zu behalten).
    #[inline]
    pub fn is_legal(&self, m: Move) -> bool {
        self.make_move(m).is_some()
    }

    /// Wandelt eine UCI-Zugangabe in einen legalen Zug dieser Stellung um.
    pub fn parse_uci_move(&self, s: &str) -> Option<Move> {
        let s = s.trim();
        let legal = movegen::generate_legal(self);
        legal.iter().copied().find(|m| m.to_uci() == s)
    }

    // ----- draw helpers ---------------------------------------------------

    /// Ungenügendes Material nach den Regeln (kein Matt mehr möglich, gängige Fälle):
    /// KK, K+Leichtfigur vs K, K+L vs K+L mit gleichfarbigen Läufern.
    pub fn is_insufficient_material(&self) -> bool {
        let p = &self.pieces;
        if p[PieceType::Pawn.idx()] | p[PieceType::Rook.idx()] | p[PieceType::Queen.idx()] != 0 {
            return false;
        }
        let minors = p[PieceType::Knight.idx()] | p[PieceType::Bishop.idx()];
        if popcount(minors) <= 1 {
            return true;
        }
        // Only bishops, all on the same square colour.
        if p[PieceType::Knight.idx()] == 0 {
            let bishops = p[PieceType::Bishop.idx()];
            return bishops & LIGHT_SQUARES == 0 || bishops & DARK_SQUARES == 0;
        }
        false
    }

    // ----- FEN ------------------------------------------------------------

    /// Liest eine FEN (4 oder 6 Felder). Prüft Grundregeln (je ein König, keine Bauern auf
    /// der Grundreihe, Gegner nicht im Schach). Ungültige Rochaderechte und e.p.-Felder
    /// werden verworfen (wie python-chess beim Bereinigen).
    pub fn from_fen(fen: &str) -> Result<Board, String> {
        let parts: Vec<&str> = fen.split_whitespace().collect();
        if parts.len() < 4 {
            return Err(format!("FEN braucht mindestens 4 Felder: '{fen}'"));
        }
        let mut b = Board::empty();
        let ranks: Vec<&str> = parts[0].split('/').collect();
        if ranks.len() != 8 {
            return Err("FEN: Stellung braucht 8 Reihen".into());
        }
        for (i, rank_str) in ranks.iter().enumerate() {
            let rank = 7 - i as u8;
            let mut file: u8 = 0;
            for ch in rank_str.chars() {
                if let Some(d) = ch.to_digit(10) {
                    if !(1..=8).contains(&d) {
                        return Err("FEN: ungültige Ziffer".into());
                    }
                    file += d as u8;
                } else {
                    let p = Piece::from_char(ch)
                        .ok_or_else(|| format!("FEN: unbekannte Figur '{ch}'"))?;
                    if file >= 8 {
                        return Err("FEN: Reihe zu lang".into());
                    }
                    b.put_piece(p, make_square(file, rank));
                    file += 1;
                }
                if file > 8 {
                    return Err("FEN: Reihe zu lang".into());
                }
            }
            if file != 8 {
                return Err("FEN: Reihe hat nicht 8 Felder".into());
            }
        }
        b.stm = match parts[1] {
            "w" => Color::White,
            "b" => Color::Black,
            _ => return Err("FEN: Seite am Zug muss w oder b sein".into()),
        };
        for c in [Color::White, Color::Black] {
            if popcount(b.pieces_of(c, PieceType::King)) != 1 {
                return Err("FEN: jede Seite braucht genau einen König".into());
            }
            if popcount(b.pieces_of(c, PieceType::Pawn)) > 8 || popcount(b.colors[c.idx()]) > 16
            {
                return Err("FEN: zu viele Figuren".into());
            }
        }
        if b.pieces[PieceType::Pawn.idx()] & (RANK_1 | RANK_8) != 0 {
            return Err("FEN: Bauer auf der Grundreihe".into());
        }
        // Castling rights (only kept if king and rook stand on their home squares).
        let mut rights = 0u8;
        if parts[2] != "-" {
            for ch in parts[2].chars() {
                match ch {
                    'K' => rights |= WHITE_OO,
                    'Q' => rights |= WHITE_OOO,
                    'k' => rights |= BLACK_OO,
                    'q' => rights |= BLACK_OOO,
                    _ => return Err(format!("FEN: unbekanntes Rochadezeichen '{ch}'")),
                }
            }
        }
        let wk = Piece::new(Color::White, PieceType::King);
        let wr = Piece::new(Color::White, PieceType::Rook);
        let bk = Piece::new(Color::Black, PieceType::King);
        let br = Piece::new(Color::Black, PieceType::Rook);
        if b.mailbox[4] != wk {
            rights &= !(WHITE_OO | WHITE_OOO);
        }
        if b.mailbox[7] != wr {
            rights &= !WHITE_OO;
        }
        if b.mailbox[0] != wr {
            rights &= !WHITE_OOO;
        }
        if b.mailbox[60] != bk {
            rights &= !(BLACK_OO | BLACK_OOO);
        }
        if b.mailbox[63] != br {
            rights &= !BLACK_OO;
        }
        if b.mailbox[56] != br {
            rights &= !BLACK_OOO;
        }
        b.castling = rights;
        b.hash ^= zobrist::castling_key(rights);

        // En passant square: keep only if consistent and a capture is pseudo-legal.
        if parts[3] != "-" {
            let ep = parse_square(parts[3]).ok_or("FEN: ungültiges e.p.-Feld")?;
            let (ep_rank, pawn_sq, from_sq) = if b.stm == Color::White {
                (5, ep.wrapping_sub(8), ep.wrapping_add(8))
            } else {
                (2, ep.wrapping_add(8), ep.wrapping_sub(8))
            };
            let them = b.stm.flip();
            let valid = rank_of(ep) == ep_rank
                && b.mailbox[pawn_sq as usize] == Piece::new(them, PieceType::Pawn)
                && b.mailbox[ep as usize].is_none()
                && b.mailbox[from_sq as usize].is_none()
                && pawn_attacks(them, ep) & b.pieces_of(b.stm, PieceType::Pawn) != 0;
            if valid {
                b.ep = Some(ep);
                b.hash ^= zobrist::ep_key(ep);
            }
        }
        if parts.len() >= 5 {
            b.halfmove = parts[4].parse().map_err(|_| "FEN: ungültiger Halbzugzähler")?;
        }
        if parts.len() >= 6 {
            b.fullmove = parts[5].parse().map_err(|_| "FEN: ungültige Zugnummer")?;
            if b.fullmove == 0 {
                b.fullmove = 1;
            }
        }
        b.hash ^= zobrist::side_key(b.stm);
        // The side not to move must not be in check.
        let them = b.stm.flip();
        if b.is_attacked(b.king_sq(them), b.stm) {
            return Err("FEN: die Seite, die nicht am Zug ist, steht im Schach".into());
        }
        b.checkers = b.compute_checkers();
        Ok(b)
    }

    pub fn to_fen(&self) -> String {
        let mut s = String::with_capacity(90);
        for rank in (0..8u8).rev() {
            let mut empty = 0;
            for file in 0..8u8 {
                let p = self.mailbox[make_square(file, rank) as usize];
                if p.is_none() {
                    empty += 1;
                } else {
                    if empty > 0 {
                        s.push(char::from(b'0' + empty));
                        empty = 0;
                    }
                    s.push(p.to_char());
                }
            }
            if empty > 0 {
                s.push(char::from(b'0' + empty));
            }
            if rank > 0 {
                s.push('/');
            }
        }
        s.push(' ');
        s.push(if self.stm == Color::White { 'w' } else { 'b' });
        s.push(' ');
        if self.castling == 0 {
            s.push('-');
        } else {
            for (bit, ch) in [
                (WHITE_OO, 'K'),
                (WHITE_OOO, 'Q'),
                (BLACK_OO, 'k'),
                (BLACK_OOO, 'q'),
            ] {
                if self.castling & bit != 0 {
                    s.push(ch);
                }
            }
        }
        s.push(' ');
        match self.ep {
            Some(ep) => s.push_str(&square_name(ep)),
            None => s.push('-'),
        }
        s.push_str(&format!(" {} {}", self.halfmove, self.fullmove));
        s
    }

    /// ASCII-Darstellung für den Befehl `d`.
    pub fn display(&self) -> String {
        let mut s = String::new();
        s.push_str(" +---+---+---+---+---+---+---+---+\n");
        for rank in (0..8u8).rev() {
            for file in 0..8u8 {
                let p = self.mailbox[make_square(file, rank) as usize];
                let c = if p.is_none() { ' ' } else { p.to_char() };
                s.push_str(&format!(" | {c}"));
            }
            s.push_str(&format!(" | {}\n", rank + 1));
            s.push_str(" +---+---+---+---+---+---+---+---+\n");
        }
        s.push_str("   a   b   c   d   e   f   g   h\n\n");
        s.push_str(&format!("Fen: {}\n", self.to_fen()));
        s.push_str(&format!("Key: {:016X}\n", self.hash));
        let mut ch = self.checkers;
        s.push_str("Checkers:");
        while ch != 0 {
            s.push(' ');
            s.push_str(&square_name(pop_lsb(&mut ch)));
        }
        s
    }

    /// Spiegelt die Stellung (Farben tauschen, Brett vertikal spiegeln). Für Symmetrietests.
    pub fn mirror(&self) -> Board {
        let mut b = Board::empty();
        for sq in 0..64u8 {
            let p = self.mailbox[sq as usize];
            if !p.is_none() {
                b.put_piece(Piece::new(p.color().flip(), p.piece_type()), sq ^ 56);
            }
        }
        b.stm = self.stm.flip();
        let c = self.castling;
        b.castling = ((c & 3) << 2) | ((c >> 2) & 3);
        b.hash ^= zobrist::castling_key(b.castling);
        if let Some(ep) = self.ep {
            b.ep = Some(ep ^ 56);
            b.hash ^= zobrist::ep_key(ep ^ 56);
        }
        b.hash ^= zobrist::side_key(b.stm);
        b.halfmove = self.halfmove;
        b.fullmove = self.fullmove;
        b.checkers = b.compute_checkers();
        b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FENS: [&str; 7] = [
        START_FEN,
        "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
        "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
        "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1",
        "r2q1rk1/pP1p2pp/Q4n2/bbp1p3/Np6/1B3NBn/pPPP1PPP/R3K2R b KQ - 0 1",
        "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8",
        "r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10",
    ];

    #[test]
    fn fen_roundtrip() {
        for f in FENS {
            let b = Board::from_fen(f).unwrap();
            assert_eq!(b.to_fen(), f);
            assert_eq!(b.hash, b.compute_hash_from_scratch());
        }
    }

    #[test]
    fn fen_four_fields() {
        let b =
            Board::from_fen("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq -")
                .unwrap();
        assert_eq!(b.halfmove, 0);
        assert_eq!(b.fullmove, 1);
    }

    #[test]
    fn fen_rejects_garbage() {
        for f in [
            "",
            "xyz",
            "8/8/8/8/8/8/8/8 w - - 0 1",
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR x KQkq - 0 1",
            "rnbqkbnr/pppppppp/9/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            "k7/8/8/8/8/8/8/K6R b - - 0 1x",
            "k6R/8/8/8/8/8/8/K7 w - - 0 1",
            "P6k/8/8/8/8/8/8/K7 w - - 0 1",
        ] {
            let r = Board::from_fen(f);
            // The 6th entry has a garbage fullmove counter → error.
            assert!(r.is_err(), "should reject '{f}'");
        }
    }

    #[test]
    fn ep_only_when_capturable() {
        let b = Board::from_fen("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq e3 0 1")
            .unwrap();
        assert_eq!(b.ep, None);
        let b =
            Board::from_fen("rnbqkbnr/ppp1pppp/8/8/3pP3/8/PPPP1PPP/RNBQKBNR b KQkq e3 0 1").unwrap();
        assert_eq!(b.ep, Some(20));
    }

    #[test]
    fn mirror_is_involution() {
        for f in FENS {
            let b = Board::from_fen(f).unwrap();
            let m = b.mirror();
            assert_eq!(m.hash, m.compute_hash_from_scratch());
            assert_eq!(m.mirror().to_fen(), b.to_fen());
        }
    }

    #[test]
    fn insufficient_material() {
        let cases = [
            ("8/8/8/4k3/8/8/8/4K3 w - - 0 1", true),
            ("8/8/8/4k3/8/8/8/4KB2 w - - 0 1", true),
            ("8/8/8/4k3/8/8/8/4KN2 w - - 0 1", true),
            ("8/8/8/4kb2/8/8/8/4KB2 w - - 0 1", false), // f5 light? f5 = light, f1 = light -> true
            ("8/8/8/4k3/8/8/8/3NKN2 w - - 0 1", false),
            ("8/8/8/4k3/8/8/4P3/4K3 w - - 0 1", false),
        ];
        for (f, _) in cases {
            let _ = Board::from_fen(f).unwrap();
        }
        assert!(Board::from_fen(cases[0].0).unwrap().is_insufficient_material());
        assert!(Board::from_fen(cases[1].0).unwrap().is_insufficient_material());
        assert!(Board::from_fen(cases[2].0).unwrap().is_insufficient_material());
        // f5 and f1: f1 is light (file 5 + rank 0 odd → light), f5 is file 5 rank 4 → light.
        assert!(Board::from_fen(cases[3].0).unwrap().is_insufficient_material());
        // Bishops on opposite colours: e5 dark? e5 = file 4 rank 4 → dark; f1 light.
        assert!(
            !Board::from_fen("8/8/8/4b3/8/8/8/k4BK1 w - - 0 1")
                .unwrap()
                .is_insufficient_material()
        );
        assert!(!Board::from_fen(cases[4].0).unwrap().is_insufficient_material());
        assert!(!Board::from_fen(cases[5].0).unwrap().is_insufficient_material());
    }
}
