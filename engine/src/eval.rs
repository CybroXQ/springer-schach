//! Klassische Bewertung V1 (Stufe 3/8): linear in den Parametern (`eval_params::PARAMS`),
//! tapered (Phase 0–24), mit Bauernstruktur, Mobilität, Königssicherheit, Läuferpaar, Türmen.
//!
//! Alle Terme laufen über einen `Sink`: dieselbe Funktion berechnet entweder den Wert
//! (`ScoreSink`) oder den Merkmalsvektor für das Texel-Tuning (`TraceSink`, Befehl `tunedump`).
//! Rückgabe in Centipawns (intern) aus Sicht der Seite am Zug.

use crate::attacks::*;
use crate::board::Board;
use crate::eval_params::{PARAMS, PARAMS_ID};
use crate::types::*;

/// Gemischtes Paar Mittelspiel/Endspiel.
#[derive(Copy, Clone, Default, Debug, PartialEq, Eq)]
pub struct S {
    pub mg: i32,
    pub eg: i32,
}

// ---- Parameter-Layout (jeder Eintrag ist ein S-Paar) -----------------------------------------
pub const MAT: usize = 0; // Bauer, Springer, Läufer, Turm, Dame (5)
pub const PST: usize = MAT + 5; // 6 × 64, aus Sicht der eigenen Seite (a1 = 0)
pub const MOB_N: usize = PST + 6 * 64; // 9
pub const MOB_B: usize = MOB_N + 9; // 14
pub const MOB_R: usize = MOB_B + 14; // 15
pub const MOB_Q: usize = MOB_R + 15; // 28
pub const PASSED: usize = MOB_Q + 28; // 8 (relative Reihe)
pub const PASSED_FREE: usize = PASSED + 8; // 8: Vorfeld frei
pub const CONNECTED: usize = PASSED_FREE + 8; // 8: gedeckt/Phalanx je Reihe
pub const DOUBLED: usize = CONNECTED + 8;
pub const ISOLATED: usize = DOUBLED + 1;
pub const BACKWARD: usize = ISOLATED + 1;
pub const BISHOP_PAIR: usize = BACKWARD + 1;
pub const ROOK_OPEN: usize = BISHOP_PAIR + 1;
pub const ROOK_SEMI: usize = ROOK_OPEN + 1;
pub const ROOK_7TH: usize = ROOK_SEMI + 1;
pub const OUTPOST_N: usize = ROOK_7TH + 1;
pub const SHIELD_NEAR: usize = OUTPOST_N + 1;
pub const SHIELD_FAR: usize = SHIELD_NEAR + 1;
pub const KING_OPEN: usize = SHIELD_FAR + 1; // eigene Bauernlinie nahe König fehlt
pub const KING_ATT: usize = KING_OPEN + 1; // Angriffe auf Königszone durch N,B,R,Q (4)
pub const THREAT_PAWN: usize = KING_ATT + 4; // Bauer bedroht Leichtfigur / Turm / Dame (3)
pub const TEMPO: usize = THREAT_PAWN + 3;
pub const N_PARAMS: usize = TEMPO + 1;

const _: () = assert!(PARAMS.len() == N_PARAMS);

/// Spielphase 0 (nur Bauern/Könige) bis 24 (volle Besetzung).
#[inline]
pub fn phase(b: &Board) -> i32 {
    let ph = popcount(b.pieces[1]) + popcount(b.pieces[2]) + 2 * popcount(b.pieces[3]) + 4 * popcount(b.pieces[4]);
    (ph as i32).min(24)
}

pub trait Sink {
    /// `count` mal Parameter `idx` mit Vorzeichen `sign` (+1 Weiß, −1 Schwarz).
    fn add(&mut self, idx: usize, count: i32, sign: i32);
}

pub struct ScoreSink {
    pub mg: i32,
    pub eg: i32,
}

impl Sink for ScoreSink {
    #[inline(always)]
    fn add(&mut self, idx: usize, count: i32, sign: i32) {
        let p = &PARAMS[idx];
        self.mg += sign * count * p[0];
        self.eg += sign * count * p[1];
    }
}

pub struct TraceSink {
    pub coef: Vec<i32>,
}

impl Sink for TraceSink {
    #[inline(always)]
    fn add(&mut self, idx: usize, count: i32, sign: i32) {
        self.coef[idx] += sign * count;
    }
}

#[inline(always)]
fn rel_rank(c: Color, sq: Square) -> usize {
    if c == Color::White { rank_of(sq) as usize } else { 7 - rank_of(sq) as usize }
}

#[inline(always)]
fn rel_sq(c: Color, sq: Square) -> usize {
    if c == Color::White { sq as usize } else { (sq ^ 56) as usize }
}

/// Bitboard der Felder vor `sq` (aus Sicht von `c`) auf Linie und Nachbarlinien.
#[inline(always)]
fn front_span(c: Color, sq: Square) -> Bitboard {
    let f = file_of(sq);
    let mut files = file_bb(f);
    if f > 0 {
        files |= file_bb(f - 1);
    }
    if f < 7 {
        files |= file_bb(f + 1);
    }
    let r = rank_of(sq);
    let ranks: Bitboard = if c == Color::White {
        if r >= 7 { 0 } else { !0u64 << (8 * (r + 1)) }
    } else if r == 0 {
        0
    } else {
        !0u64 >> (8 * (8 - r))
    };
    files & ranks
}

fn eval_side<K: Sink>(b: &Board, c: Color, sink: &mut K) {
    let sign = if c == Color::White { 1 } else { -1 };
    let them = c.flip();
    let occ = b.occupied();
    let own_pawns = b.pieces_of(c, PieceType::Pawn);
    let their_pawns = b.pieces_of(them, PieceType::Pawn);
    let their_pawn_att = if them == Color::White {
        ((their_pawns & !FILE_A) << 7) | ((their_pawns & !FILE_H) << 9)
    } else {
        ((their_pawns & !FILE_A) >> 9) | ((their_pawns & !FILE_H) >> 7)
    };
    let own_ksq = b.king_sq(c);
    let their_ksq = b.king_sq(them);
    let their_zone = king_attacks(their_ksq) | bb(their_ksq);
    let mob_area = !(b.colors[c.idx()] | their_pawn_att);

    // Material + PST + Mobilität + Figurenterme
    let mut minors_threatened = 0i32;
    let mut heavy_threatened = 0i32;
    let mut q_threatened = 0i32;
    let own_pawn_att = if c == Color::White {
        ((own_pawns & !FILE_A) << 7) | ((own_pawns & !FILE_H) << 9)
    } else {
        ((own_pawns & !FILE_A) >> 9) | ((own_pawns & !FILE_H) >> 7)
    };
    for pt in PieceType::ALL {
        let mut pcs = b.pieces_of(c, pt);
        while pcs != 0 {
            let sq = pop_lsb(&mut pcs);
            if pt != PieceType::King {
                sink.add(MAT + pt.idx(), 1, sign);
            }
            sink.add(PST + pt.idx() * 64 + rel_sq(c, sq), 1, sign);
            match pt {
                PieceType::Knight => {
                    let att = knight_attacks(sq);
                    sink.add(MOB_N + popcount(att & mob_area) as usize, 1, sign);
                    sink.add(KING_ATT, popcount(att & their_zone) as i32, sign);
                    let rr = rel_rank(c, sq);
                    if (3..=5).contains(&rr)
                        && own_pawn_att & bb(sq) != 0
                        && front_span(c, sq) & their_pawns & !file_bb(file_of(sq)) == 0
                    {
                        sink.add(OUTPOST_N, 1, sign);
                    }
                }
                PieceType::Bishop => {
                    let att = bishop_attacks(sq, occ);
                    sink.add(MOB_B + popcount(att & mob_area) as usize, 1, sign);
                    sink.add(KING_ATT + 1, popcount(att & their_zone) as i32, sign);
                }
                PieceType::Rook => {
                    let att = rook_attacks(sq, occ);
                    sink.add(MOB_R + popcount(att & mob_area) as usize, 1, sign);
                    sink.add(KING_ATT + 2, popcount(att & their_zone) as i32, sign);
                    let f = file_bb(file_of(sq));
                    if f & own_pawns == 0 {
                        if f & their_pawns == 0 {
                            sink.add(ROOK_OPEN, 1, sign);
                        } else {
                            sink.add(ROOK_SEMI, 1, sign);
                        }
                    }
                    if rel_rank(c, sq) == 6 {
                        sink.add(ROOK_7TH, 1, sign);
                    }
                }
                PieceType::Queen => {
                    let att = queen_attacks(sq, occ);
                    sink.add(MOB_Q + popcount(att & mob_area) as usize, 1, sign);
                    sink.add(KING_ATT + 3, popcount(att & their_zone) as i32, sign);
                }
                _ => {}
            }
        }
    }
    if popcount(b.pieces_of(c, PieceType::Bishop)) >= 2 {
        sink.add(BISHOP_PAIR, 1, sign);
    }

    // Bedrohungen der eigenen Bauern gegen gegnerische Figuren
    let theirs = b.colors[them.idx()];
    let hit = own_pawn_att & theirs;
    minors_threatened += popcount(hit & (b.pieces[1] | b.pieces[2])) as i32;
    heavy_threatened += popcount(hit & b.pieces[3]) as i32;
    q_threatened += popcount(hit & b.pieces[4]) as i32;
    sink.add(THREAT_PAWN, minors_threatened, sign);
    sink.add(THREAT_PAWN + 1, heavy_threatened, sign);
    sink.add(THREAT_PAWN + 2, q_threatened, sign);

    // Bauernstruktur
    for f in 0..8u8 {
        let n = popcount(own_pawns & file_bb(f)) as i32;
        if n > 1 {
            sink.add(DOUBLED, n - 1, sign);
        }
    }
    let mut pawns = own_pawns;
    while pawns != 0 {
        let sq = pop_lsb(&mut pawns);
        let f = file_of(sq);
        let rr = rel_rank(c, sq);
        let adj = (if f > 0 { file_bb(f - 1) } else { 0 }) | (if f < 7 { file_bb(f + 1) } else { 0 });
        let isolated = own_pawns & adj == 0;
        if isolated {
            sink.add(ISOLATED, 1, sign);
        }
        if front_span(c, sq) & their_pawns == 0 && file_bb(f) & front_span(c, sq) & own_pawns == 0 {
            sink.add(PASSED + rr, 1, sign);
            let stop = if c == Color::White { sq + 8 } else { sq.wrapping_sub(8) };
            if stop < 64 && occ & bb(stop) == 0 {
                sink.add(PASSED_FREE + rr, 1, sign);
            }
        }
        // verbunden: von eigenem Bauern gedeckt oder Nebeneinander
        let supported = pawn_attacks(them, sq) & own_pawns != 0;
        let phalanx = adj & rank_bb(rank_of(sq)) & own_pawns != 0;
        if supported || phalanx {
            sink.add(CONNECTED + rr, 1, sign);
        }
        // rückständig: nicht isoliert, kein Nachbarbauer auf gleicher/niedrigerer Reihe,
        // Vorfeld von gegnerischem Bauern kontrolliert
        if !isolated && !supported && !phalanx {
            let behind: Bitboard = adj
                & own_pawns
                & if c == Color::White {
                    !0u64 >> (8 * (7 - rank_of(sq)))
                } else {
                    !0u64 << (8 * rank_of(sq))
                };
            let stop = if c == Color::White { sq + 8 } else { sq.wrapping_sub(8) };
            if behind == 0 && stop < 64 && pawn_attacks(c, stop) & their_pawns != 0 {
                sink.add(BACKWARD, 1, sign);
            }
        }
    }

    // Königssicherheit: Bauernschild und offene Linien
    let kf = file_of(own_ksq);
    let kr = rel_rank(c, own_ksq);
    if kr <= 1 {
        let mut near = 0i32;
        let mut far = 0i32;
        let mut open = 0i32;
        for f in kf.saturating_sub(1)..=(kf + 1).min(7) {
            let fb = file_bb(f) & own_pawns;
            if fb == 0 {
                open += 1;
            }
            let (r1, r2) = (kr + 1, kr + 2);
            let abs = |r: usize| if c == Color::White { r as u8 } else { 7 - r as u8 };
            if r1 < 8 && fb & rank_bb(abs(r1)) != 0 {
                near += 1;
            }
            if r2 < 8 && fb & rank_bb(abs(r2)) != 0 {
                far += 1;
            }
        }
        sink.add(SHIELD_NEAR, near, sign);
        sink.add(SHIELD_FAR, far, sign);
        sink.add(KING_OPEN, open, sign);
    }
}

fn eval_all<K: Sink>(b: &Board, sink: &mut K) {
    eval_side(b, Color::White, sink);
    eval_side(b, Color::Black, sink);
    sink.add(TEMPO, 1, if b.stm == Color::White { 1 } else { -1 });
}

/// Nicht-Bauern-Material (Mittelspielwerte, grob) einer Seite.
fn non_pawn_material(b: &Board, c: Color) -> i32 {
    const V: [i32; 6] = [0, 3, 3, 5, 9, 0];
    let mut v = 0;
    for pt in 1..5 {
        v += V[pt] * popcount(b.pieces[pt] & b.colors[c.idx()]) as i32;
    }
    v
}

/// Skalierungsfaktor (von 16) für die Seite, die vorne liegt: ohne Bauern und mit höchstens
/// einer Leichtfigur Vorsprung ist kaum zu gewinnen (z. B. KLK, KTKL, KSSK).
pub fn scale_factor(b: &Board, white_score: i32) -> i32 {
    let strong = if white_score >= 0 { Color::White } else { Color::Black };
    let weak = strong.flip();
    if b.pieces_of(strong, PieceType::Pawn) != 0 {
        return 16;
    }
    let s_npm = non_pawn_material(b, strong);
    let w_npm = non_pawn_material(b, weak);
    if b.colors[strong.idx()]
        == b.pieces_of(strong, PieceType::Knight) | b.pieces_of(strong, PieceType::King)
        && popcount(b.pieces_of(strong, PieceType::Knight)) <= 2
        && w_npm == 0
    {
        return if b.pieces_of(weak, PieceType::Pawn) == 0 { 0 } else { 4 };
    }
    if s_npm - w_npm <= 3 {
        return if s_npm < 5 { 0 } else { 2 };
    }
    16
}

/// Linearer Anteil (Weiß-Sicht, gemischt nach Phase) ohne Skalierung.
#[inline]
fn tapered_white(b: &Board) -> i32 {
    let mut s = ScoreSink { mg: 0, eg: 0 };
    eval_all(b, &mut s);
    let ph = phase(b);
    (s.mg * ph + s.eg * (24 - ph)) / 24
}

/// Bewertung in cp aus Sicht der Seite am Zug.
pub fn evaluate(b: &Board) -> i32 {
    let mut v = tapered_white(b);
    let sf = scale_factor(b, v);
    if sf != 16 {
        v = v * sf / 16;
    }
    if b.stm == Color::White { v } else { -v }
}

/// Merkmalsvektor für das Tuning: Nettokoeffizienten (Weiß − Schwarz) je Parameter, Phase und
/// Skalierungsfaktor (16 = linear).
pub fn features(b: &Board) -> (Vec<i32>, i32, i32) {
    let mut t = TraceSink {
        coef: vec![0; N_PARAMS],
    };
    eval_all(b, &mut t);
    let ph = phase(b);
    let v = tapered_white(b);
    (t.coef, ph, scale_factor(b, v))
}

/// Gruppen für die Textausgabe `eval`.
const GROUPS: [(&str, usize, usize); 14] = [
    ("Material", MAT, PST),
    ("Feldtabellen", PST, MOB_N),
    ("Mobilitaet", MOB_N, PASSED),
    ("Freibauern", PASSED, CONNECTED),
    ("Verbundene Bauern", CONNECTED, DOUBLED),
    ("Doppel-/Isolani/Rueckst.", DOUBLED, BISHOP_PAIR),
    ("Laeuferpaar", BISHOP_PAIR, ROOK_OPEN),
    ("Tuerme", ROOK_OPEN, OUTPOST_N),
    ("Springer-Vorposten", OUTPOST_N, SHIELD_NEAR),
    ("Koenigsschild", SHIELD_NEAR, KING_ATT),
    ("Koenigsangriff", KING_ATT, THREAT_PAWN),
    ("Bauerndrohungen", THREAT_PAWN, TEMPO),
    ("Tempo", TEMPO, N_PARAMS),
    ("(Summe)", 0, 0),
];

/// Textausgabe für den Befehl `eval` (Weiß-Sicht je Termgruppe, MG/EG).
pub fn trace(b: &Board) -> String {
    let (coef, ph, sf) = features(b);
    let mut out = String::from("Term                       |    MG     EG\n");
    out.push_str("---------------------------+---------------\n");
    let (mut tmg, mut teg) = (0, 0);
    for (name, lo, hi) in GROUPS.iter().take(GROUPS.len() - 1) {
        let (mut mg, mut eg) = (0, 0);
        for i in *lo..*hi {
            mg += coef[i] * PARAMS[i][0];
            eg += coef[i] * PARAMS[i][1];
        }
        tmg += mg;
        teg += eg;
        out.push_str(&format!("{name:<27}| {mg:>6} {eg:>6}\n"));
    }
    let tapered = (tmg * ph + teg * (24 - ph)) / 24;
    out.push_str(&format!(
        "Summe MG/EG {tmg}/{teg}, Phase {ph}/24, gemischt {tapered} cp, Skalierung {sf}/16\n"
    ));
    out.push_str(&format!("Endwert (Sicht Weiss): {} cp\n", tapered * sf / 16));
    out.push_str(&format!("Endwert (Sicht Seite am Zug): {} cp", evaluate(b)));
    out
}

/// Kurze Prüfsumme der Parameter (FNV-1a, 32 Bit) für `info string evaltype`.
pub fn params_checksum() -> u32 {
    let mut h: u32 = 0x811C_9DC5;
    for p in PARAMS.iter() {
        for v in p {
            for byte in v.to_le_bytes() {
                h ^= byte as u32;
                h = h.wrapping_mul(0x0100_0193);
            }
        }
    }
    h
}

/// Zeile `info string evaltype …` (Bauplan Abschnitt 11).
pub fn evaltype_line() -> String {
    format!(
        "info string evaltype classical params {}-{:08x}",
        PARAMS_ID,
        params_checksum()
    )
}

/// Mop-up (CPW-Idee): Gegner hat nur noch den König, die Gegenseite eine Dame oder einen Turm.
/// Belohnt, den gegnerischen König zum Rand zu treiben und den eigenen König heranzuführen, damit
/// Matt auch bei kleiner Suchtiefe zielgerichtet gefunden wird. Wert in cp aus Sicht der Seite am Zug
/// (0, wenn die Bedingung nicht zutrifft). Wirkt zusätzlich zu klassischer Bewertung und NNUE.
pub fn mopup(b: &Board) -> i32 {
    for att in [Color::White, Color::Black] {
        let weak = att.flip();
        if popcount(b.colors[weak.idx()]) != 1 {
            continue;
        }
        let heavy = b.pieces_of(att, PieceType::Queen) | b.pieces_of(att, PieceType::Rook);
        if heavy == 0 {
            continue;
        }
        let wk = b.king_sq(weak) as i32;
        let ak = b.king_sq(att) as i32;
        let (wf, wr) = (wk & 7, wk >> 3);
        let (af, ar) = (ak & 7, ak >> 3);
        let edge = (3 - wf.min(7 - wf).min(3)) + (3 - wr.min(7 - wr).min(3)); // 0 Mitte … 6 Ecke
        let dist = (wf - af).abs() + (wr - ar).abs();
        let v = 30 * edge + 12 * (14 - dist);
        return if att == b.stm { v } else { -v };
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::START_FEN;

    const FENS: [&str; 6] = [
        "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
        "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
        "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8",
        "8/8/4k3/8/8/3NK3/8/8 w - - 0 1",
        "r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10",
        "6k1/5ppp/8/8/8/8/5PPP/3R2K1 b - - 0 1",
    ];

    #[test]
    fn startpos_is_balanced() {
        let b = Board::from_fen(START_FEN).unwrap();
        // Nur der Tempo-Term unterscheidet die Seiten.
        let v = evaluate(&b);
        assert!(v.abs() <= PARAMS[TEMPO][0].abs() + 1, "{v}");
        assert_eq!(phase(&b), 24);
    }

    #[test]
    fn colour_symmetry() {
        for f in FENS {
            let b = Board::from_fen(f).unwrap();
            assert_eq!(evaluate(&b), evaluate(&b.mirror()), "{f}");
        }
    }

    #[test]
    fn trace_matches_score() {
        for f in FENS {
            let b = Board::from_fen(f).unwrap();
            let (coef, ph, _) = features(&b);
            let (mut mg, mut eg) = (0, 0);
            for i in 0..N_PARAMS {
                mg += coef[i] * PARAMS[i][0];
                eg += coef[i] * PARAMS[i][1];
            }
            assert_eq!((mg * ph + eg * (24 - ph)) / 24, tapered_white(&b), "{f}");
        }
    }

    #[test]
    fn drawish_material_scaled() {
        let b = Board::from_fen("8/8/4k3/8/8/3NK3/8/8 w - - 0 1").unwrap();
        assert_eq!(evaluate(&b), 0);
        let b = Board::from_fen("8/8/4k3/8/8/2NNK3/8/8 w - - 0 1").unwrap();
        assert_eq!(evaluate(&b), 0);
        let b = Board::from_fen("8/8/4k3/8/8/3RK3/8/8 w - - 0 1").unwrap();
        assert!(evaluate(&b) > 300);
        let b = Board::from_fen("8/8/4k3/8/8/3QK3/8/8 b - - 0 1").unwrap();
        // Texel-Werte kommen aus Selbstspiel ohne solche Endspiele; nur Vorzeichen/Größenordnung prüfen.
        assert!(evaluate(&b) < -300);
    }
}
