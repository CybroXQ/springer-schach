//! Zobrist-Schlüssel (Stufe 1): eigener SplitMix64 mit festem Seed, zur Compile-Zeit erzeugt.

use crate::types::{Color, Piece, Square};

const fn splitmix64(state: u64) -> (u64, u64) {
    let s = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = s;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (s, z ^ (z >> 31))
}

pub struct Keys {
    pub pieces: [[u64; 64]; 12],
    pub castling: [u64; 16],
    pub ep_file: [u64; 8],
    pub side: u64,
}

const fn build_keys() -> Keys {
    let mut state: u64 = 0x5A0B_0815_2026_1218;
    let mut pieces = [[0u64; 64]; 12];
    let mut p = 0;
    while p < 12 {
        let mut sq = 0;
        while sq < 64 {
            let (s, v) = splitmix64(state);
            state = s;
            pieces[p][sq] = v;
            sq += 1;
        }
        p += 1;
    }
    let mut castling = [0u64; 16];
    // Each castling right gets its own key; combined rights are XORs, so that
    // updating the rights is a single XOR of old and new combination.
    let mut single = [0u64; 4];
    let mut i = 0;
    while i < 4 {
        let (s, v) = splitmix64(state);
        state = s;
        single[i] = v;
        i += 1;
    }
    let mut c = 0;
    while c < 16 {
        let mut k = 0u64;
        let mut b = 0;
        while b < 4 {
            if c & (1 << b) != 0 {
                k ^= single[b];
            }
            b += 1;
        }
        castling[c] = k;
        c += 1;
    }
    let mut ep_file = [0u64; 8];
    let mut f = 0;
    while f < 8 {
        let (s, v) = splitmix64(state);
        state = s;
        ep_file[f] = v;
        f += 1;
    }
    let (_, side) = splitmix64(state);
    Keys {
        pieces,
        castling,
        ep_file,
        side,
    }
}

pub static KEYS: Keys = build_keys();

#[inline(always)]
pub fn piece_key(p: Piece, sq: Square) -> u64 {
    KEYS.pieces[p.idx()][sq as usize]
}

#[inline(always)]
pub fn castling_key(rights: u8) -> u64 {
    KEYS.castling[rights as usize & 15]
}

#[inline(always)]
pub fn ep_key(sq: Square) -> u64 {
    KEYS.ep_file[(sq & 7) as usize]
}

#[inline(always)]
pub fn side_key(c: Color) -> u64 {
    if c == Color::Black { KEYS.side } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_distinct() {
        let mut all: Vec<u64> = KEYS.pieces.iter().flatten().copied().collect();
        all.extend_from_slice(&KEYS.ep_file);
        all.push(KEYS.side);
        let n = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), n);
        assert_eq!(KEYS.castling[0], 0);
    }
}
