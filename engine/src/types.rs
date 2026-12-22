//! Grundtypen: Square, Color, PieceType, Piece, Move, MoveList, Bitboard-Helfer (Bauplan Stufe 1).
//!
//! Feldnummerierung: a1 = 0, b1 = 1, …, h1 = 7, a2 = 8, …, h8 = 63.
//! Zugkodierung (16 Bit) nach der Idee aus dem Chess Programming Wiki („Encoding Moves“):
//! Bits 0–5 Startfeld, 6–11 Zielfeld, 12–15 Flags.

use std::fmt;

pub type Bitboard = u64;
pub type Square = u8;

/// Maximale Suchtiefe in Halbzügen (Plies).
pub const MAX_PLY: usize = 128;
/// Größer als jeder mögliche Bewertungswert.
pub const INF: i32 = 32_001;
/// Wert eines Matts auf dem Brett (Ply 0).
pub const MATE: i32 = 32_000;
/// `|score| >= MATE_BOUND` bedeutet Mattwert.
pub const MATE_BOUND: i32 = MATE - MAX_PLY as i32;
/// Remiswert.
pub const DRAW: i32 = 0;

#[repr(u8)]
#[derive(Copy, Clone, PartialEq, Eq, Debug, Hash)]
pub enum Color {
    White = 0,
    Black = 1,
}

impl Color {
    #[inline(always)]
    pub const fn flip(self) -> Color {
        match self {
            Color::White => Color::Black,
            Color::Black => Color::White,
        }
    }
    #[inline(always)]
    pub const fn idx(self) -> usize {
        self as usize
    }
}

#[repr(u8)]
#[derive(Copy, Clone, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub enum PieceType {
    Pawn = 0,
    Knight = 1,
    Bishop = 2,
    Rook = 3,
    Queen = 4,
    King = 5,
}

impl PieceType {
    pub const ALL: [PieceType; 6] = [
        PieceType::Pawn,
        PieceType::Knight,
        PieceType::Bishop,
        PieceType::Rook,
        PieceType::Queen,
        PieceType::King,
    ];
    #[inline(always)]
    pub const fn idx(self) -> usize {
        self as usize
    }
    #[inline(always)]
    pub const fn from_index(i: usize) -> PieceType {
        match i {
            0 => PieceType::Pawn,
            1 => PieceType::Knight,
            2 => PieceType::Bishop,
            3 => PieceType::Rook,
            4 => PieceType::Queen,
            _ => PieceType::King,
        }
    }
    /// Kleinbuchstabe der Figur (englische Notation, wie in FEN/UCI).
    pub const fn to_char(self) -> char {
        match self {
            PieceType::Pawn => 'p',
            PieceType::Knight => 'n',
            PieceType::Bishop => 'b',
            PieceType::Rook => 'r',
            PieceType::Queen => 'q',
            PieceType::King => 'k',
        }
    }
}

/// Figur mit Farbe: `color * 6 + type`, `NONE = 12`.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Hash)]
pub struct Piece(pub u8);

impl Piece {
    pub const NONE: Piece = Piece(12);

    #[inline(always)]
    pub const fn new(c: Color, pt: PieceType) -> Piece {
        Piece(c as u8 * 6 + pt as u8)
    }
    #[inline(always)]
    pub const fn is_none(self) -> bool {
        self.0 == 12
    }
    #[inline(always)]
    pub const fn color(self) -> Color {
        if self.0 < 6 { Color::White } else { Color::Black }
    }
    #[inline(always)]
    pub const fn piece_type(self) -> PieceType {
        PieceType::from_index((self.0 % 6) as usize)
    }
    #[inline(always)]
    pub const fn idx(self) -> usize {
        self.0 as usize
    }
    /// FEN-Zeichen (Großbuchstabe = Weiß).
    pub fn to_char(self) -> char {
        if self.is_none() {
            return '.';
        }
        let c = self.piece_type().to_char();
        if self.color() == Color::White {
            c.to_ascii_uppercase()
        } else {
            c
        }
    }
    pub fn from_char(ch: char) -> Option<Piece> {
        let color = if ch.is_ascii_uppercase() {
            Color::White
        } else {
            Color::Black
        };
        let pt = match ch.to_ascii_lowercase() {
            'p' => PieceType::Pawn,
            'n' => PieceType::Knight,
            'b' => PieceType::Bishop,
            'r' => PieceType::Rook,
            'q' => PieceType::Queen,
            'k' => PieceType::King,
            _ => return None,
        };
        Some(Piece::new(color, pt))
    }
}

// ---------------------------------------------------------------------------
// Moves
// ---------------------------------------------------------------------------

pub const FLAG_QUIET: u16 = 0;
pub const FLAG_DOUBLE_PUSH: u16 = 1;
pub const FLAG_KING_CASTLE: u16 = 2;
pub const FLAG_QUEEN_CASTLE: u16 = 3;
pub const FLAG_CAPTURE: u16 = 4;
pub const FLAG_EP: u16 = 5;
/// Umwandlung (ohne Schlag) in N/B/R/Q = 8..=11, mit Schlag = 12..=15.
pub const FLAG_PROMO: u16 = 8;
pub const FLAG_PROMO_CAPTURE: u16 = 12;

/// 16-Bit-Zug.
#[derive(Copy, Clone, PartialEq, Eq, Default, Hash)]
pub struct Move(pub u16);

impl Move {
    pub const NULL: Move = Move(0);

    #[inline(always)]
    pub const fn new(from: Square, to: Square, flags: u16) -> Move {
        Move(from as u16 | ((to as u16) << 6) | (flags << 12))
    }
    #[inline(always)]
    pub const fn from(self) -> Square {
        (self.0 & 63) as Square
    }
    #[inline(always)]
    pub const fn to(self) -> Square {
        ((self.0 >> 6) & 63) as Square
    }
    #[inline(always)]
    pub const fn flags(self) -> u16 {
        self.0 >> 12
    }
    #[inline(always)]
    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
    /// Schlagzug (inkl. en passant und Umwandlung mit Schlag).
    #[inline(always)]
    pub const fn is_capture(self) -> bool {
        self.flags() & 4 != 0
    }
    #[inline(always)]
    pub const fn is_promotion(self) -> bool {
        self.flags() & 8 != 0
    }
    #[inline(always)]
    pub const fn is_ep(self) -> bool {
        self.flags() == FLAG_EP
    }
    #[inline(always)]
    pub const fn is_castle(self) -> bool {
        let f = self.flags();
        f == FLAG_KING_CASTLE || f == FLAG_QUEEN_CASTLE
    }
    /// Schlag oder Umwandlung („laute“ Züge).
    #[inline(always)]
    pub const fn is_noisy(self) -> bool {
        self.flags() & 12 != 0
    }
    #[inline(always)]
    pub const fn promotion(self) -> Option<PieceType> {
        if self.is_promotion() {
            Some(PieceType::from_index(((self.flags() & 3) + 1) as usize))
        } else {
            None
        }
    }
    /// UCI-Schreibweise, z. B. `e2e4`, `e7e8q`, `e1g1`; Nullzug `0000`.
    pub fn to_uci(self) -> String {
        if self.is_null() {
            return "0000".to_string();
        }
        let mut s = String::with_capacity(5);
        s.push_str(&square_name(self.from()));
        s.push_str(&square_name(self.to()));
        if let Some(p) = self.promotion() {
            s.push(p.to_char());
        }
        s
    }
}

impl fmt::Debug for Move {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_uci())
    }
}

impl fmt::Display for Move {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_uci())
    }
}

/// Feste Zugliste (die maximale Zahl legaler Züge in einer Schachstellung ist 218).
#[derive(Clone)]
pub struct MoveList {
    pub moves: [Move; 256],
    pub len: usize,
}

impl Default for MoveList {
    fn default() -> Self {
        Self::new()
    }
}

impl MoveList {
    #[inline(always)]
    pub const fn new() -> Self {
        MoveList {
            moves: [Move::NULL; 256],
            len: 0,
        }
    }
    #[inline(always)]
    pub fn push(&mut self, m: Move) {
        debug_assert!(self.len < 256);
        self.moves[self.len] = m;
        self.len += 1;
    }
    #[inline(always)]
    pub fn as_slice(&self) -> &[Move] {
        &self.moves[..self.len]
    }
    #[inline(always)]
    pub fn len(&self) -> usize {
        self.len
    }
    #[inline(always)]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    pub fn iter(&self) -> std::slice::Iter<'_, Move> {
        self.as_slice().iter()
    }
    pub fn contains(&self, m: Move) -> bool {
        self.as_slice().contains(&m)
    }
}

// ---------------------------------------------------------------------------
// Bitboard helpers
// ---------------------------------------------------------------------------

pub const FILE_A: Bitboard = 0x0101_0101_0101_0101;
pub const FILE_H: Bitboard = FILE_A << 7;
pub const RANK_1: Bitboard = 0xFF;
pub const RANK_2: Bitboard = RANK_1 << 8;
pub const RANK_3: Bitboard = RANK_1 << 16;
pub const RANK_4: Bitboard = RANK_1 << 24;
pub const RANK_5: Bitboard = RANK_1 << 32;
pub const RANK_6: Bitboard = RANK_1 << 40;
pub const RANK_7: Bitboard = RANK_1 << 48;
pub const RANK_8: Bitboard = RANK_1 << 56;
pub const LIGHT_SQUARES: Bitboard = 0x55AA_55AA_55AA_55AA;
pub const DARK_SQUARES: Bitboard = !LIGHT_SQUARES;

#[inline(always)]
pub const fn bb(sq: Square) -> Bitboard {
    1u64 << sq
}

#[inline(always)]
pub const fn file_of(sq: Square) -> u8 {
    sq & 7
}

#[inline(always)]
pub const fn rank_of(sq: Square) -> u8 {
    sq >> 3
}

#[inline(always)]
pub const fn make_square(file: u8, rank: u8) -> Square {
    rank * 8 + file
}

#[inline(always)]
pub const fn file_bb(file: u8) -> Bitboard {
    FILE_A << file
}

#[inline(always)]
pub const fn rank_bb(rank: u8) -> Bitboard {
    RANK_1 << (8 * rank)
}

/// Niedrigstes gesetztes Bit (Bitboard darf nicht leer sein).
#[inline(always)]
pub fn lsb(b: Bitboard) -> Square {
    debug_assert!(b != 0);
    b.trailing_zeros() as Square
}

/// Entfernt und liefert das niedrigste gesetzte Bit.
#[inline(always)]
pub fn pop_lsb(b: &mut Bitboard) -> Square {
    let s = lsb(*b);
    *b &= *b - 1;
    s
}

#[inline(always)]
pub const fn popcount(b: Bitboard) -> u32 {
    b.count_ones()
}

/// Mehr als ein Bit gesetzt.
#[inline(always)]
pub const fn more_than_one(b: Bitboard) -> bool {
    b & b.wrapping_sub(1) != 0
}

pub fn square_name(sq: Square) -> String {
    let f = (b'a' + file_of(sq)) as char;
    let r = (b'1' + rank_of(sq)) as char;
    format!("{f}{r}")
}

pub fn parse_square(s: &str) -> Option<Square> {
    let b = s.as_bytes();
    if b.len() != 2 {
        return None;
    }
    let f = b[0].wrapping_sub(b'a');
    let r = b[1].wrapping_sub(b'1');
    if f < 8 && r < 8 {
        Some(make_square(f, r))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_encoding_roundtrip() {
        let m = Move::new(12, 28, FLAG_DOUBLE_PUSH);
        assert_eq!(m.from(), 12);
        assert_eq!(m.to(), 28);
        assert_eq!(m.to_uci(), "e2e4");
        let p = Move::new(52, 61, FLAG_PROMO_CAPTURE + 3);
        assert!(p.is_capture() && p.is_promotion());
        assert_eq!(p.promotion(), Some(PieceType::Queen));
        assert_eq!(p.to_uci(), "e7f8q");
        let n = Move::new(52, 60, FLAG_PROMO);
        assert_eq!(n.promotion(), Some(PieceType::Knight));
        assert!(!n.is_capture());
        assert_eq!(Move::NULL.to_uci(), "0000");
    }

    #[test]
    fn square_names() {
        assert_eq!(parse_square("a1"), Some(0));
        assert_eq!(parse_square("h8"), Some(63));
        assert_eq!(parse_square("i1"), None);
        assert_eq!(square_name(36), "e5");
    }

    #[test]
    fn pieces() {
        let p = Piece::new(Color::Black, PieceType::Queen);
        assert_eq!(p.to_char(), 'q');
        assert_eq!(Piece::from_char('N'), Some(Piece::new(Color::White, PieceType::Knight)));
        assert_eq!(p.color(), Color::Black);
        assert_eq!(p.piece_type(), PieceType::Queen);
    }
}
