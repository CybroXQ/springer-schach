//! Angriffstabellen: Springer, König, Bauern (zur Compile-Zeit berechnet) und
//! Magic Bitboards für Läufer/Türme (Stufe 1).
//!
//! Die Magic-Zahlen werden beim ersten Zugriff zur Laufzeit **selbst gesucht**
//! (Zufallskandidaten mit wenigen gesetzten Bits, bis keine destruktive Kollision auftritt;
//! Verfahren nach CPW „Looking for Magics“). Der Zufallsgenerator hat einen festen Seed,
//! dadurch sind die Tabellen deterministisch. Es werden keine Tabellen anderer Engines verwendet.

use crate::types::*;
use std::sync::OnceLock;

// ---------------------------------------------------------------------------
// Leaper tables (const)
// ---------------------------------------------------------------------------

const fn leaper_table(deltas: &[(i8, i8)]) -> [Bitboard; 64] {
    let mut t = [0u64; 64];
    let mut sq = 0;
    while sq < 64 {
        let f = (sq % 8) as i8;
        let r = (sq / 8) as i8;
        let mut i = 0;
        while i < deltas.len() {
            let nf = f + deltas[i].0;
            let nr = r + deltas[i].1;
            if nf >= 0 && nf < 8 && nr >= 0 && nr < 8 {
                t[sq] |= 1u64 << (nr * 8 + nf);
            }
            i += 1;
        }
        sq += 1;
    }
    t
}

pub static KNIGHT_ATTACKS: [Bitboard; 64] = leaper_table(&[
    (1, 2),
    (2, 1),
    (2, -1),
    (1, -2),
    (-1, -2),
    (-2, -1),
    (-2, 1),
    (-1, 2),
]);

pub static KING_ATTACKS: [Bitboard; 64] = leaper_table(&[
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
]);

/// `PAWN_ATTACKS[color][sq]`: Felder, die ein Bauer der Farbe `color` auf `sq` angreift.
pub static PAWN_ATTACKS: [[Bitboard; 64]; 2] = [
    leaper_table(&[(-1, 1), (1, 1)]),
    leaper_table(&[(-1, -1), (1, -1)]),
];

#[inline(always)]
pub fn knight_attacks(sq: Square) -> Bitboard {
    KNIGHT_ATTACKS[sq as usize]
}

#[inline(always)]
pub fn king_attacks(sq: Square) -> Bitboard {
    KING_ATTACKS[sq as usize]
}

#[inline(always)]
pub fn pawn_attacks(c: Color, sq: Square) -> Bitboard {
    PAWN_ATTACKS[c.idx()][sq as usize]
}

// ---------------------------------------------------------------------------
// Slider reference (slow) attacks, used to build the magic tables and in tests
// ---------------------------------------------------------------------------

const ROOK_DIRS: [(i8, i8); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
const BISHOP_DIRS: [(i8, i8); 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];

/// Langsame Referenzberechnung der Schiebe-Angriffe (Strahlen bis zum ersten Hindernis).
pub fn slider_attacks_slow(sq: Square, occ: Bitboard, dirs: &[(i8, i8); 4]) -> Bitboard {
    let mut att = 0u64;
    let f0 = file_of(sq) as i8;
    let r0 = rank_of(sq) as i8;
    for &(df, dr) in dirs {
        let (mut f, mut r) = (f0 + df, r0 + dr);
        while (0..8).contains(&f) && (0..8).contains(&r) {
            let b = 1u64 << (r * 8 + f);
            att |= b;
            if occ & b != 0 {
                break;
            }
            f += df;
            r += dr;
        }
    }
    att
}

/// Relevante Belegungsmaske: Strahlen ohne das jeweilige Randfeld.
fn relevant_mask(sq: Square, dirs: &[(i8, i8); 4]) -> Bitboard {
    let mut mask = 0u64;
    let f0 = file_of(sq) as i8;
    let r0 = rank_of(sq) as i8;
    for &(df, dr) in dirs {
        let (mut f, mut r) = (f0 + df, r0 + dr);
        // Stop one square before the edge in the direction of travel.
        while (0..8).contains(&(f + df)) && (0..8).contains(&(r + dr)) {
            mask |= 1u64 << (r * 8 + f);
            f += df;
            r += dr;
        }
    }
    mask
}

// ---------------------------------------------------------------------------
// Magic bitboards
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Default)]
struct Magic {
    mask: Bitboard,
    magic: u64,
    shift: u32,
    offset: usize,
}

pub struct SliderTables {
    rook: [Magic; 64],
    bishop: [Magic; 64],
    table: Vec<Bitboard>,
    /// `BETWEEN[a][b]`: Felder strikt zwischen a und b (falls auf einer Linie), sonst 0.
    pub between: Vec<[Bitboard; 64]>,
    /// `LINE[a][b]`: ganze Linie durch a und b (falls auf einer Linie), sonst 0.
    pub line: Vec<[Bitboard; 64]>,
}

/// Eigener kleiner Zufallsgenerator (xorshift64*), fester Seed.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn sparse(&mut self) -> u64 {
        self.next() & self.next() & self.next()
    }
}

fn find_magic(
    sq: Square,
    dirs: &[(i8, i8); 4],
    rng: &mut Rng,
    table: &mut Vec<Bitboard>,
) -> Magic {
    let mask = relevant_mask(sq, dirs);
    let bits = mask.count_ones();
    let size = 1usize << bits;
    // Enumerate all subsets of the mask (carry-rippler) with their reference attacks.
    let mut occs = Vec::with_capacity(size);
    let mut refs = Vec::with_capacity(size);
    let mut sub: u64 = 0;
    loop {
        occs.push(sub);
        refs.push(slider_attacks_slow(sq, sub, dirs));
        sub = sub.wrapping_sub(mask) & mask;
        if sub == 0 {
            break;
        }
    }
    let shift = 64 - bits;
    let mut used = vec![0u64; size];
    let mut epoch = vec![0u32; size];
    let mut attempt = 0u32;
    loop {
        let magic = rng.sparse();
        // Quick reject: the high byte of mask*magic should be reasonably dense.
        if (mask.wrapping_mul(magic) & 0xFF00_0000_0000_0000).count_ones() < 6 {
            continue;
        }
        attempt += 1;
        let mut ok = true;
        for i in 0..size {
            let idx = (occs[i].wrapping_mul(magic) >> shift) as usize;
            if epoch[idx] != attempt {
                epoch[idx] = attempt;
                used[idx] = refs[i];
            } else if used[idx] != refs[i] {
                ok = false;
                break;
            }
        }
        if ok {
            let offset = table.len();
            table.resize(offset + size, 0);
            for i in 0..size {
                let idx = (occs[i].wrapping_mul(magic) >> shift) as usize;
                table[offset + idx] = refs[i];
            }
            return Magic {
                mask,
                magic,
                shift,
                offset,
            };
        }
    }
}

fn build_tables() -> SliderTables {
    let mut rng = Rng(0x5350_5249_4E47_4552); // "SPRINGER"
    let mut table = Vec::with_capacity(110_000);
    let mut rook = [Magic::default(); 64];
    let mut bishop = [Magic::default(); 64];
    for sq in 0..64u8 {
        rook[sq as usize] = find_magic(sq, &ROOK_DIRS, &mut rng, &mut table);
    }
    for sq in 0..64u8 {
        bishop[sq as usize] = find_magic(sq, &BISHOP_DIRS, &mut rng, &mut table);
    }
    let mut between = vec![[0u64; 64]; 64];
    let mut line = vec![[0u64; 64]; 64];
    for a in 0..64u8 {
        for b in 0..64u8 {
            if a == b {
                continue;
            }
            for dirs in [&ROOK_DIRS, &BISHOP_DIRS] {
                let att_a = slider_attacks_slow(a, 0, dirs);
                if att_a & bb(b) != 0 {
                    let att_b = slider_attacks_slow(b, 0, dirs);
                    between[a as usize][b as usize] =
                        slider_attacks_slow(a, bb(b), dirs) & slider_attacks_slow(b, bb(a), dirs);
                    line[a as usize][b as usize] = (att_a & att_b) | bb(a) | bb(b);
                }
            }
        }
    }
    SliderTables {
        rook,
        bishop,
        table,
        between,
        line,
    }
}

static TABLES: OnceLock<SliderTables> = OnceLock::new();

#[inline(always)]
pub fn tables() -> &'static SliderTables {
    TABLES.get_or_init(build_tables)
}

/// Erzwingt die Initialisierung (z. B. beim Programmstart, damit die erste Suche nicht wartet).
pub fn init() {
    let _ = tables();
}

#[inline(always)]
fn magic_lookup(t: &SliderTables, m: &Magic, occ: Bitboard) -> Bitboard {
    let idx = ((occ & m.mask).wrapping_mul(m.magic) >> m.shift) as usize;
    t.table[m.offset + idx]
}

#[inline(always)]
pub fn rook_attacks(sq: Square, occ: Bitboard) -> Bitboard {
    let t = tables();
    magic_lookup(t, &t.rook[sq as usize], occ)
}

#[inline(always)]
pub fn bishop_attacks(sq: Square, occ: Bitboard) -> Bitboard {
    let t = tables();
    magic_lookup(t, &t.bishop[sq as usize], occ)
}

#[inline(always)]
pub fn queen_attacks(sq: Square, occ: Bitboard) -> Bitboard {
    rook_attacks(sq, occ) | bishop_attacks(sq, occ)
}

#[inline(always)]
pub fn between(a: Square, b: Square) -> Bitboard {
    tables().between[a as usize][b as usize]
}

#[inline(always)]
pub fn line(a: Square, b: Square) -> Bitboard {
    tables().line[a as usize][b as usize]
}

/// Angriffe einer Figurart (ohne Bauern) auf `sq` bei Belegung `occ`.
#[inline(always)]
pub fn piece_attacks(pt: PieceType, sq: Square, occ: Bitboard) -> Bitboard {
    match pt {
        PieceType::Knight => knight_attacks(sq),
        PieceType::Bishop => bishop_attacks(sq, occ),
        PieceType::Rook => rook_attacks(sq, occ),
        PieceType::Queen => queen_attacks(sq, occ),
        PieceType::King => king_attacks(sq),
        PieceType::Pawn => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leapers() {
        assert_eq!(knight_attacks(0), bb(10) | bb(17));
        assert_eq!(king_attacks(0), bb(1) | bb(8) | bb(9));
        assert_eq!(pawn_attacks(Color::White, 12), bb(19) | bb(21));
        assert_eq!(pawn_attacks(Color::Black, 8), bb(1));
        assert_eq!(pawn_attacks(Color::White, 63), 0);
    }

    #[test]
    fn magics_match_reference() {
        let mut rng = Rng(12345);
        for sq in 0..64u8 {
            for _ in 0..300 {
                let occ = rng.next() & rng.next();
                assert_eq!(rook_attacks(sq, occ), slider_attacks_slow(sq, occ, &ROOK_DIRS));
                assert_eq!(
                    bishop_attacks(sq, occ),
                    slider_attacks_slow(sq, occ, &BISHOP_DIRS)
                );
            }
        }
    }

    #[test]
    fn between_and_line() {
        assert_eq!(between(0, 3), bb(1) | bb(2));
        assert_eq!(between(0, 9), 0);
        assert_eq!(between(0, 63).count_ones(), 6);
        assert_eq!(between(0, 10), 0);
        assert_eq!(line(0, 9), 0x8040_2010_0804_0201);
    }
}
