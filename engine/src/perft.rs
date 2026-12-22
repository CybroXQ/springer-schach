//! Perft und Divide (Stufe 1). Bulk Counting auf der letzten Ebene.

use crate::board::Board;
use crate::movegen::{GenKind, generate, generate_legal};
use crate::types::*;

/// Anzahl der Blattknoten bis Tiefe `depth`.
pub fn perft(b: &Board, depth: u32) -> u64 {
    if depth == 0 {
        return 1;
    }
    let mut list = MoveList::new();
    generate(b, GenKind::All, &mut list);
    let mut nodes = 0u64;
    if depth == 1 {
        for &m in list.iter() {
            if b.is_legal(m) {
                nodes += 1;
            }
        }
        return nodes;
    }
    for &m in list.iter() {
        if let Some(child) = b.make_move(m) {
            nodes += perft(&child, depth - 1);
        }
    }
    nodes
}

/// Perft pro Wurzelzug (Divide), in Generierungsreihenfolge.
pub fn divide(b: &Board, depth: u32) -> Vec<(Move, u64)> {
    let legal = generate_legal(b);
    legal
        .iter()
        .map(|&m| {
            let child = b.make_move(m).expect("legal move");
            let n = if depth <= 1 {
                1
            } else {
                perft(&child, depth - 1)
            };
            (m, n)
        })
        .collect()
}
