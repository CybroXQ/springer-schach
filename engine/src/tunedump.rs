//! `springer tunedump <eingabe.txt> <ausgabe.bin>`: wandelt Selbstspiel-Zeilen
//! `FEN | eval_weiss | ergebnis` in Merkmalsvektoren für das Texel-Tuning (`training/engine/texel_tune.py`).
//!
//! Binärformat (little endian): `u32 n`, `u32 n_params`, dann Blöcke
//! `f32 ergebnis[n]`, `i16 score[n]`, `u8 phase[n]`, `u16 nnz[n]`, `u16 idx[sum nnz]`, `i16 coef[sum nnz]`.
//! Nur Stellungen mit linearer Bewertung (Skalierungsfaktor 16) werden übernommen.

use crate::board::Board;
use crate::eval::{N_PARAMS, features};
use std::io::{BufRead, BufReader, Write};

/// `springer nnuedump <eingabe.txt> <ausgabe.bin> [max]`: Trainingsdaten für NNUE.
/// Datensatz (68 Byte, little endian): `u16 idx[32]` (Merkmale aus Weiß-Sicht, 768 = leer),
/// `u8 stm` (0 Weiß), `u8 ergebnis` (0, 1, 2 = Verlust/Remis/Gewinn für Weiß), `i16 score_weiss`.
pub fn run_nnue(args: &[String]) {
    if args.len() < 2 {
        eprintln!("Aufruf: springer nnuedump <eingabe.txt> <ausgabe.bin> [max]");
        return;
    }
    let max: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(usize::MAX);
    let input = BufReader::new(std::fs::File::open(&args[0]).expect("Eingabe"));
    let mut out = std::io::BufWriter::new(std::fs::File::create(&args[1]).expect("Ausgabe"));
    let mut n = 0usize;
    for line in input.lines() {
        let Ok(line) = line else { continue };
        let parts: Vec<&str> = line.split('|').map(|s| s.trim()).collect();
        if parts.len() < 3 {
            continue;
        }
        let Ok(b) = Board::from_fen(parts[0]) else { continue };
        let (Ok(sc), Ok(r)) = (parts[1].parse::<i32>(), parts[2].parse::<f32>()) else {
            continue;
        };
        let mut rec = [768u16; 32];
        let mut k = 0;
        for sq in 0..64u8 {
            let pc = b.mailbox[sq as usize];
            if !pc.is_none() && k < 32 {
                rec[k] = crate::nnue::feature_index(crate::types::Color::White, pc, sq) as u16;
                k += 1;
            }
        }
        for v in rec {
            let _ = out.write_all(&v.to_le_bytes());
        }
        let _ = out.write_all(&[(b.stm == crate::types::Color::Black) as u8, (r * 2.0).round() as u8]);
        let _ = out.write_all(&(sc.clamp(-32000, 32000) as i16).to_le_bytes());
        n += 1;
        if n >= max {
            break;
        }
    }
    let _ = out.flush();
    eprintln!("{n} Stellungen geschrieben");
}

pub fn run(args: &[String]) {
    if args.len() < 2 {
        eprintln!("Aufruf: springer tunedump <eingabe.txt> <ausgabe.bin> [max]");
        return;
    }
    let max: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(usize::MAX);
    let input = BufReader::new(std::fs::File::open(&args[0]).expect("Eingabe"));
    let mut res: Vec<f32> = Vec::new();
    let mut score: Vec<i16> = Vec::new();
    let mut phase: Vec<u8> = Vec::new();
    let mut nnz: Vec<u16> = Vec::new();
    let mut idx: Vec<u16> = Vec::new();
    let mut coef: Vec<i16> = Vec::new();
    for line in input.lines() {
        let Ok(line) = line else { continue };
        let parts: Vec<&str> = line.split('|').map(|s| s.trim()).collect();
        if parts.len() < 3 {
            continue;
        }
        let Ok(b) = Board::from_fen(parts[0]) else { continue };
        let (Ok(sc), Ok(r)) = (parts[1].parse::<i32>(), parts[2].parse::<f32>()) else {
            continue;
        };
        let (c, ph, sf) = features(&b);
        if sf != 16 {
            continue;
        }
        let mut k = 0u16;
        for (i, &v) in c.iter().enumerate() {
            if v != 0 {
                idx.push(i as u16);
                coef.push(v as i16);
                k += 1;
            }
        }
        res.push(r);
        score.push(sc.clamp(-32000, 32000) as i16);
        phase.push(ph as u8);
        nnz.push(k);
        if res.len() >= max {
            break;
        }
    }
    let mut out = std::io::BufWriter::new(std::fs::File::create(&args[1]).expect("Ausgabe"));
    let _ = out.write_all(&(res.len() as u32).to_le_bytes());
    let _ = out.write_all(&(N_PARAMS as u32).to_le_bytes());
    for v in &res {
        let _ = out.write_all(&v.to_le_bytes());
    }
    for v in &score {
        let _ = out.write_all(&v.to_le_bytes());
    }
    let _ = out.write_all(&phase);
    for v in &nnz {
        let _ = out.write_all(&v.to_le_bytes());
    }
    for v in &idx {
        let _ = out.write_all(&v.to_le_bytes());
    }
    for v in &coef {
        let _ = out.write_all(&v.to_le_bytes());
    }
    let _ = out.flush();
    eprintln!("{} Stellungen, {} Merkmale geschrieben", res.len(), idx.len());
}
