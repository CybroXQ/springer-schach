//! NNUE-Inferenz V2 (Stufe 9): Netz `(768 -> HIDDEN) x2 -> 1`, SCReLU, inkrementeller Accumulator.
//!
//! Eigenes Binärformat (little endian):
//! `b"SPRNNUE1"`, `u32 version(=1)`, `u32 hidden`, `u32 qa`, `u32 qb`, `u32 scale`, `[u8;32] sha256` (des Rests),
//! dann `ft_w[768][hidden] i16`, `ft_b[hidden] i16`, `out_w[2*hidden] i16` (erst Seite am Zug, dann Gegner),
//! `out_b i32` (Einheit QA*QB). Training: `training/engine/train_nnue.py`, Export: `quantize.py`.
//!
//! Auswertung: `cp = ((sum_j clamp(a_j,0,QA)^2 * w_j) / QA + out_b) * SCALE / (QA*QB)`.

use crate::board::Board;
use crate::types::*;

pub const INPUTS: usize = 768;
pub const HIDDEN: usize = 256;
pub const QA: i32 = 255;
pub const QB: i32 = 64;
pub const SCALE: i32 = 400;
pub const MAGIC: &[u8; 8] = b"SPRNNUE1";
const HEADER_LEN: usize = 8 + 4 * 5 + 32;

#[derive(Debug)]
pub enum NetError {
    Format(String),
}

pub struct Network {
    pub ft_w: Vec<i16>, // [INPUTS][HIDDEN]
    pub ft_b: Vec<i16>, // [HIDDEN]
    pub out_w: Vec<i16>, // [2*HIDDEN]
    pub out_b: i32,
    /// AVX2-Pfad nutzbar (CPU-Erkennung + Gewichtsbereich).
    pub avx2: bool,
    pub name: String,
    pub sha12: String,
}

#[derive(Clone)]
#[repr(C, align(64))]
pub struct Accumulator {
    pub v: [[i16; HIDDEN]; 2], // [weiss, schwarz]
}

impl Default for Accumulator {
    fn default() -> Self {
        Accumulator {
            v: [[0; HIDDEN]; 2],
        }
    }
}

/// Merkmalsindex einer Figur aus Sicht von `persp` (Weiß: direkt, Schwarz: Farben tauschen, Feld spiegeln).
#[inline(always)]
pub fn feature_index(persp: Color, piece: Piece, sq: Square) -> usize {
    let rel = (piece.color() != persp) as usize;
    let s = if persp == Color::White { sq } else { sq ^ 56 } as usize;
    (rel * 6 + piece.piece_type().idx()) * 64 + s
}

fn sha256_hex(data: &[u8]) -> ([u8; 32], String) {
    let d = crate::sha256::sha256(data);
    let hex: String = d.iter().map(|b| format!("{b:02x}")).collect();
    (d, hex)
}

/// Netz aus Bytes laden und Prüfsumme/Architektur kontrollieren.
pub fn load_network(bytes: &[u8], name: &str) -> Result<Network, NetError> {
    let fail = |s: &str| Err(NetError::Format(s.to_string()));
    if bytes.len() < HEADER_LEN || &bytes[..8] != MAGIC {
        return fail("kein Springer-Netz (Magic)");
    }
    let rd = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().expect("4 bytes"));
    if rd(8) != 1 {
        return fail("unbekannte Version");
    }
    if rd(12) as usize != HIDDEN || rd(16) as i32 != QA || rd(20) as i32 != QB || rd(24) as i32 != SCALE {
        return fail("Architektur/Quantisierung passt nicht zu dieser Engine");
    }
    let body = &bytes[HEADER_LEN..];
    let expect = (INPUTS * HIDDEN + HIDDEN + 2 * HIDDEN) * 2 + 4;
    if body.len() != expect {
        return fail("falsche Dateigroesse");
    }
    let (digest, hex) = sha256_hex(body);
    if digest[..] != bytes[28..60] {
        return fail("Pruefsumme stimmt nicht");
    }
    let i16s = |o: usize, n: usize| -> Vec<i16> {
        (0..n)
            .map(|i| i16::from_le_bytes([body[o + 2 * i], body[o + 2 * i + 1]]))
            .collect()
    };
    let ft_w = i16s(0, INPUTS * HIDDEN);
    let ft_b = i16s(INPUTS * HIDDEN * 2, HIDDEN);
    let out_w = i16s((INPUTS * HIDDEN + HIDDEN) * 2, 2 * HIDDEN);
    let o = (INPUTS * HIDDEN + HIDDEN + 2 * HIDDEN) * 2;
    let out_b = i32::from_le_bytes(body[o..o + 4].try_into().expect("4 bytes"));
    let avx2 = cpu_avx2() && out_w.iter().all(|w| w.abs() <= 128);
    Ok(Network {
        ft_w,
        ft_b,
        out_w,
        out_b,
        avx2,
        name: name.to_string(),
        sha12: hex[..12].to_string(),
    })
}

impl Network {
    /// Info-Zeile `info string evaltype nnue ...` (Bauplan Abschnitt 11).
    pub fn evaltype_line(&self) -> String {
        format!(
            "info string evaltype nnue net {} sha256 {} arch {}x{}x2-1",
            self.name, self.sha12, INPUTS, HIDDEN
        )
    }

    #[inline(always)]
    fn add_feature(&self, acc: &mut Accumulator, persp: usize, idx: usize) {
        let w = &self.ft_w[idx * HIDDEN..(idx + 1) * HIDDEN];
        for (a, &x) in acc.v[persp].iter_mut().zip(w) {
            *a += x;
        }
    }

    /// Accumulator aus der Stellung neu aufbauen.
    pub fn refresh(&self, b: &Board) -> Accumulator {
        let mut acc = Accumulator::default();
        for half in acc.v.iter_mut() {
            half.copy_from_slice(&self.ft_b);
        }
        let mut occ = b.occupied();
        while occ != 0 {
            let sq = pop_lsb(&mut occ);
            let pc = b.mailbox[sq as usize];
            self.add_feature(&mut acc, 0, feature_index(Color::White, pc, sq));
            self.add_feature(&mut acc, 1, feature_index(Color::Black, pc, sq));
        }
        acc
    }

    /// Accumulator nach Zug `m` (aus Stellung `b` vor dem Zug) inkrementell berechnen.
    pub fn update(&self, parent: &Accumulator, b: &Board, m: Move) -> Accumulator {
        let us = b.stm;
        let from = m.from();
        let to = m.to();
        let piece = b.mailbox[from as usize];
        let moved_to = match m.promotion() {
            Some(pt) => Piece::new(us, pt),
            None => piece,
        };
        let mut subs = [(Piece::NONE, 0u8); 3];
        let mut adds = [(Piece::NONE, 0u8); 2];
        let (mut ns, mut na) = (0, 0);
        subs[ns] = (piece, from);
        ns += 1;
        if m.is_ep() {
            let cap_sq = if us == Color::White { to - 8 } else { to + 8 };
            subs[ns] = (b.mailbox[cap_sq as usize], cap_sq);
            ns += 1;
        } else if m.is_capture() {
            subs[ns] = (b.mailbox[to as usize], to);
            ns += 1;
        }
        adds[na] = (moved_to, to);
        na += 1;
        if m.flags() == FLAG_KING_CASTLE || m.flags() == FLAG_QUEEN_CASTLE {
            let (rf, rt) = match (us, m.flags() == FLAG_KING_CASTLE) {
                (Color::White, true) => (7u8, 5u8),
                (Color::White, false) => (0, 3),
                (Color::Black, true) => (63, 61),
                (Color::Black, false) => (56, 59),
            };
            let rook = Piece::new(us, PieceType::Rook);
            subs[ns] = (rook, rf);
            ns += 1;
            adds[na] = (rook, rt);
            na += 1;
        }
        let mut acc = parent.clone();
        for (p, persp) in [Color::White, Color::Black].into_iter().enumerate() {
            let mut si = [0usize; 3];
            let mut ai = [0usize; 2];
            for k in 0..ns {
                si[k] = feature_index(persp, subs[k].0, subs[k].1);
            }
            for k in 0..na {
                ai[k] = feature_index(persp, adds[k].0, adds[k].1);
            }
            self.apply(&mut acc.v[p], &si[..ns], &ai[..na]);
        }
        acc
    }

    #[inline(always)]
    fn apply(&self, dst: &mut [i16; HIDDEN], subs: &[usize], adds: &[usize]) {
        #[cfg(target_arch = "x86_64")]
        if self.avx2 {
            // SAFETY: `avx2` ist nur true, wenn die CPU AVX2 meldet (Laufzeit-Erkennung beim Laden);
            // alle Indizes sind < INPUTS, die Lese-/Schreibbereiche liegen innerhalb der Slices.
            unsafe { apply_avx2(dst, &self.ft_w, subs, adds) };
            return;
        }
        for &i in subs {
            for (a, &x) in dst.iter_mut().zip(&self.ft_w[i * HIDDEN..(i + 1) * HIDDEN]) {
                *a -= x;
            }
        }
        for &i in adds {
            for (a, &x) in dst.iter_mut().zip(&self.ft_w[i * HIDDEN..(i + 1) * HIDDEN]) {
                *a += x;
            }
        }
    }

    /// Bewertung in cp aus Sicht der Seite am Zug.
    pub fn evaluate(&self, acc: &Accumulator, stm: Color) -> i32 {
        let (us, them) = if stm == Color::White { (0, 1) } else { (1, 0) };
        let mut sum: i64 = 0;
        #[allow(unused_mut)]
        let mut done = false;
        #[cfg(target_arch = "x86_64")]
        if self.avx2 {
            // SAFETY: siehe `apply` (AVX2 geprüft); Gewichte betragen höchstens ±128 (beim Laden geprüft),
            // damit überläuft das 16-Bit-Produkt `clamp(a) * w` nicht.
            sum = unsafe { eval_avx2(&acc.v[us], &acc.v[them], &self.out_w) };
            done = true;
        }
        if !done {
            for j in 0..HIDDEN {
                let a = (acc.v[us][j] as i32).clamp(0, QA);
                let c = (acc.v[them][j] as i32).clamp(0, QA);
                sum += (a * a) as i64 * self.out_w[j] as i64;
                sum += (c * c) as i64 * self.out_w[HIDDEN + j] as i64;
            }
        }
        let v = sum / QA as i64 + self.out_b as i64;
        ((v * SCALE as i64) / (QA as i64 * QB as i64)) as i32
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn apply_avx2(dst: &mut [i16; HIDDEN], w: &[i16], subs: &[usize], adds: &[usize]) {
    use std::arch::x86_64::*;
    for c in 0..HIDDEN / 16 {
        let p = unsafe { dst.as_mut_ptr().add(c * 16) } as *mut __m256i;
        let mut v = unsafe { _mm256_loadu_si256(p) };
        for &i in subs {
            let x = unsafe { _mm256_loadu_si256(w.as_ptr().add(i * HIDDEN + c * 16) as *const __m256i) };
            v = _mm256_sub_epi16(v, x);
        }
        for &i in adds {
            let x = unsafe { _mm256_loadu_si256(w.as_ptr().add(i * HIDDEN + c * 16) as *const __m256i) };
            v = _mm256_add_epi16(v, x);
        }
        unsafe { _mm256_storeu_si256(p, v) };
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn eval_avx2(us: &[i16; HIDDEN], them: &[i16; HIDDEN], out_w: &[i16]) -> i64 {
    use std::arch::x86_64::*;
    let zero = _mm256_setzero_si256();
    let qa = _mm256_set1_epi16(QA as i16);
    let mut total = _mm256_setzero_si256();
    for (acc, off) in [(us, 0usize), (them, HIDDEN)] {
        for c in 0..HIDDEN / 16 {
            let a = unsafe { _mm256_loadu_si256(acc.as_ptr().add(c * 16) as *const __m256i) };
            let x = _mm256_min_epi16(_mm256_max_epi16(a, zero), qa);
            let w = unsafe { _mm256_loadu_si256(out_w.as_ptr().add(off + c * 16) as *const __m256i) };
            let t = _mm256_mullo_epi16(x, w);
            total = _mm256_add_epi32(total, _mm256_madd_epi16(t, x));
        }
    }
    let mut lanes = [0i32; 8];
    unsafe { _mm256_storeu_si256(lanes.as_mut_ptr() as *mut __m256i, total) };
    lanes.iter().map(|&v| v as i64).sum()
}

fn cpu_avx2() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        std::is_x86_feature_detected!("avx2")
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::movegen::generate_legal;

    /// Deterministisches Zufallsnetz für Tests.
    fn random_net() -> Network {
        let mut s = 0x1234_5678_9abc_def0u64;
        let mut rnd = move |range: i32| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            ((s % (2 * range as u64 + 1)) as i32 - range) as i16
        };
        Network {
            ft_w: (0..INPUTS * HIDDEN).map(|_| rnd(60)).collect(),
            ft_b: (0..HIDDEN).map(|_| rnd(40)).collect(),
            out_w: (0..2 * HIDDEN).map(|_| rnd(30)).collect(),
            out_b: 1234,
            avx2: cpu_avx2(),
            name: "test".into(),
            sha12: "000000000000".into(),
        }
    }

    #[test]
    fn incremental_equals_refresh_over_random_games() {
        let net = random_net();
        let mut seed = 42u64;
        let mut total = 0;
        for game in 0..40 {
            let mut b = Board::startpos();
            let mut acc = net.refresh(&b);
            for _ in 0..120 {
                let l = generate_legal(&b);
                if l.is_empty() {
                    break;
                }
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407 + game);
                let m = l.moves[(seed >> 33) as usize % l.len()];
                acc = net.update(&acc, &b, m);
                b = b.make_move(m).unwrap();
                let fresh = net.refresh(&b);
                assert_eq!(acc.v, fresh.v, "nach {m} in {}", b.to_fen());
                total += 1;
            }
        }
        assert!(total > 1000);
    }

    #[test]
    fn avx2_and_scalar_paths_agree() {
        let fast = random_net();
        let mut slow = random_net();
        slow.avx2 = false;
        let mut seed = 99u64;
        let mut b = Board::startpos();
        let mut acc_f = fast.refresh(&b);
        let mut acc_s = slow.refresh(&b);
        for _ in 0..300 {
            let l = generate_legal(&b);
            if l.is_empty() {
                b = Board::startpos();
                acc_f = fast.refresh(&b);
                acc_s = slow.refresh(&b);
                continue;
            }
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let m = l.moves[(seed >> 33) as usize % l.len()];
            acc_f = fast.update(&acc_f, &b, m);
            acc_s = slow.update(&acc_s, &b, m);
            b = b.make_move(m).unwrap();
            assert_eq!(acc_f.v, acc_s.v);
            assert_eq!(fast.evaluate(&acc_f, b.stm), slow.evaluate(&acc_s, b.stm));
        }
    }

    #[test]
    fn eval_is_deterministic_and_bounded() {
        let net = random_net();
        let b = Board::startpos();
        let acc = net.refresh(&b);
        let v = net.evaluate(&acc, Color::White);
        assert_eq!(v, net.evaluate(&acc, Color::White));
        assert!(v.abs() < 30_000);
    }

    #[test]
    fn rejects_garbage() {
        assert!(load_network(b"nope", "x").is_err());
        let mut v = MAGIC.to_vec();
        v.extend_from_slice(&[0u8; 100]);
        assert!(load_network(&v, "x").is_err());
    }
}
