//! Transposition Table (Stufe 4): 2er-Buckets mit je 16 Byte, lock-less per XOR-Trick,
//! damit mehrere Such-Threads (Lazy SMP, Stufe 10) ohne Sperren teilen können.
//!
//! Eintrag: `a = key ^ data`, `b = data`; `data` = Zug(16) | Score(16) | Eval(16) | Tiefe(8) | Generation/Bound(8).
//! Ein beim Lesen zerrissener Eintrag (zwei Threads schreiben gleichzeitig) besteht die
//! Prüfung `a ^ b == key` nicht und wird verworfen.

use crate::types::*;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Bound {
    Exact = 0,
    Lower = 1,
    Upper = 2,
}

#[derive(Copy, Clone, Debug)]
pub struct TTData {
    pub mv: Move,
    pub score: i32,
    pub eval: i32,
    pub depth: i32,
    pub bound: Bound,
}

pub struct TranspositionTable {
    /// 2 × u64 pro Slot, 2 Slots pro Bucket.
    words: Vec<AtomicU64>,
    buckets: usize,
    generation: AtomicU8,
}

/// Mattwert für die Ablage normieren („Abstand ab diesem Knoten“).
#[inline]
pub fn score_to_tt(score: i32, ply: usize) -> i32 {
    if score >= MATE_BOUND {
        score + ply as i32
    } else if score <= -MATE_BOUND {
        score - ply as i32
    } else {
        score
    }
}

#[inline]
pub fn score_from_tt(score: i32, ply: usize) -> i32 {
    if score >= MATE_BOUND {
        score - ply as i32
    } else if score <= -MATE_BOUND {
        score + ply as i32
    } else {
        score
    }
}

impl TranspositionTable {
    pub fn new(mb: usize) -> TranspositionTable {
        let mb = mb.max(1);
        let buckets = (mb * 1024 * 1024 / 32).max(1);
        let zeros = vec![0u64; buckets * 4];
        // SAFETY: `AtomicU64` hat laut Dokumentation dieselbe Größe und Ausrichtung wie `u64`;
        // die Umwandlung übernimmt den Speicher des Vec ohne Kopie (calloc statt Schleife).
        let words = unsafe {
            let mut zeros = std::mem::ManuallyDrop::new(zeros);
            Vec::from_raw_parts(
                zeros.as_mut_ptr() as *mut AtomicU64,
                zeros.len(),
                zeros.capacity(),
            )
        };
        TranspositionTable {
            words,
            buckets,
            generation: AtomicU8::new(0),
        }
    }

    pub fn clear(&self) {
        for w in &self.words {
            w.store(0, Ordering::Relaxed);
        }
        self.generation.store(0, Ordering::Relaxed);
    }

    /// Neue Suche: Alter erhöhen (6 Bit).
    pub fn new_search(&self) {
        let g = self.generation.load(Ordering::Relaxed);
        self.generation.store((g + 1) & 63, Ordering::Relaxed);
    }

    #[inline(always)]
    fn bucket_index(&self, key: u64) -> usize {
        ((key as u128 * self.buckets as u128) >> 64) as usize * 4
    }

    #[inline]
    fn unpack(data: u64) -> TTData {
        let gb = (data >> 56) as u8;
        TTData {
            mv: Move((data & 0xFFFF) as u16),
            score: ((data >> 16) & 0xFFFF) as u16 as i16 as i32,
            eval: ((data >> 32) & 0xFFFF) as u16 as i16 as i32,
            depth: ((data >> 48) & 0xFF) as i32,
            bound: match gb & 3 {
                0 => Bound::Exact,
                1 => Bound::Lower,
                _ => Bound::Upper,
            },
        }
    }

    /// Eintrag zu `key` suchen; Mattwerte werden auf `ply` umgerechnet.
    #[inline]
    pub fn probe(&self, key: u64, ply: usize) -> Option<TTData> {
        let base = self.bucket_index(key);
        for s in 0..2 {
            let a = self.words[base + 2 * s].load(Ordering::Relaxed);
            let d = self.words[base + 2 * s + 1].load(Ordering::Relaxed);
            if d != 0 && a ^ d == key {
                let mut e = Self::unpack(d);
                e.score = score_from_tt(e.score, ply);
                return Some(e);
            }
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    pub fn store(
        &self,
        key: u64,
        mv: Move,
        score: i32,
        eval: i32,
        depth: i32,
        bound: Bound,
        ply: usize,
    ) {
        let base = self.bucket_index(key);
        let gen_now = self.generation.load(Ordering::Relaxed);
        let mut target = 0usize;
        let mut worst = i32::MAX;
        let mut old_mv = Move::NULL;
        let mut found = false;
        for s in 0..2 {
            let a = self.words[base + 2 * s].load(Ordering::Relaxed);
            let d = self.words[base + 2 * s + 1].load(Ordering::Relaxed);
            if d != 0 && a ^ d == key {
                // Gleiche Stellung: diesen Slot überschreiben, Zug ggf. behalten.
                let old = Self::unpack(d);
                old_mv = old.mv;
                let old_depth = old.depth;
                let old_gen = ((d >> 56) as u8) >> 2;
                if bound != Bound::Exact && old_gen == gen_now && depth < old_depth - 3 {
                    return;
                }
                target = s;
                found = true;
                break;
            }
            let value = if d == 0 {
                -1_000_000
            } else {
                let g = (((d >> 56) as u8) >> 2) as i32;
                let age = (gen_now as i32 - g).rem_euclid(64);
                ((d >> 48) & 0xFF) as i32 - 8 * age
            };
            if value < worst {
                worst = value;
                target = s;
            }
        }
        let _ = found;
        let mv = if mv.is_null() { old_mv } else { mv };
        let s16 = score_to_tt(score, ply).clamp(-32_767, 32_767) as i16 as u16 as u64;
        let e16 = eval.clamp(-32_767, 32_767) as i16 as u16 as u64;
        let d8 = depth.clamp(0, 255) as u64;
        let gb = ((gen_now << 2) | bound as u8) as u64;
        let data = mv.0 as u64 | (s16 << 16) | (e16 << 32) | (d8 << 48) | (gb << 56);
        // data == 0 ist „leer“; ein echter Eintrag hat nie alle Felder 0 (Bound/Gen können 0 sein,
        // Tiefe 0 mit Score 0 und Zug 0 wäre aber möglich) → Bit 63 der Generation reicht nicht.
        // Daher setzen wir Bit 55 (oberstes Tiefenbit, Tiefe ≤ 127 in der Praxis) nicht, sondern
        // erzwingen data != 0 über einen Marker in den unteren Generationsbits.
        let data = if data == 0 { 1u64 << 63 } else { data };
        self.words[base + 2 * target].store(key ^ data, Ordering::Relaxed);
        self.words[base + 2 * target + 1].store(data, Ordering::Relaxed);
    }

    /// Füllgrad in Promille (erste 1000 Buckets, nur aktuelle Generation).
    pub fn hashfull(&self) -> u32 {
        let gen_now = self.generation.load(Ordering::Relaxed);
        let n = self.buckets.min(500);
        let mut cnt = 0u32;
        for i in 0..n {
            for s in 0..2 {
                let d = self.words[i * 4 + 2 * s + 1].load(Ordering::Relaxed);
                if d != 0 && (((d >> 56) as u8) >> 2) == gen_now {
                    cnt += 1;
                }
            }
        }
        cnt * 1000 / (n as u32 * 2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_probe_roundtrip() {
        let tt = TranspositionTable::new(1);
        let m = Move::new(12, 28, FLAG_DOUBLE_PUSH);
        tt.store(0x1234_5678_9abc_def0, m, 55, 12, 7, Bound::Lower, 3);
        let e = tt.probe(0x1234_5678_9abc_def0, 3).unwrap();
        assert_eq!(e.mv, m);
        assert_eq!(e.score, 55);
        assert_eq!(e.eval, 12);
        assert_eq!(e.depth, 7);
        assert_eq!(e.bound, Bound::Lower);
        assert!(tt.probe(0x1234_5678_9abc_def1, 3).is_none());
    }

    #[test]
    fn mate_scores_roundtrip_over_plies() {
        let tt = TranspositionTable::new(1);
        for ply in [0usize, 1, 5, 40, 100] {
            let mate_in = MATE - (ply as i32 + 7);
            tt.store(77 + ply as u64, Move::NULL, mate_in, 0, 3, Bound::Exact, ply);
            // Aus einer anderen Wurzeltiefe gelesen: Abstand zum Matt bleibt gleich.
            let e = tt.probe(77 + ply as u64, ply).unwrap();
            assert_eq!(e.score, mate_in);
            let e2 = tt.probe(77 + ply as u64, ply + 2).unwrap();
            assert_eq!(e2.score, mate_in - 2);
            let neg = -(MATE - (ply as i32 + 4));
            tt.store(5000 + ply as u64, Move::NULL, neg, 0, 3, Bound::Exact, ply);
            assert_eq!(tt.probe(5000 + ply as u64, ply).unwrap().score, neg);
        }
    }

    #[test]
    fn keeps_move_when_new_entry_has_none() {
        let tt = TranspositionTable::new(1);
        let m = Move::new(1, 18, FLAG_QUIET);
        tt.store(99, m, 10, 0, 5, Bound::Exact, 0);
        tt.store(99, Move::NULL, 20, 0, 6, Bound::Upper, 0);
        let e = tt.probe(99, 0).unwrap();
        assert_eq!(e.mv, m);
        assert_eq!(e.score, 20);
    }

    #[test]
    fn hashfull_grows() {
        let tt = TranspositionTable::new(1);
        let h0 = tt.hashfull();
        for i in 0..200_000u64 {
            tt.store(i.wrapping_mul(0x9E37_79B9_7F4A_7C15), Move::NULL, 1, 0, 1, Bound::Exact, 0);
        }
        assert!(tt.hashfull() > h0);
    }
}
