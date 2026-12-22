//! Suchlimits (`go …`) und Zeitmanagement mit weichem/hartem Limit.
//!
//! - `movetime`: hartes Limit = movetime − Move Overhead, kein weiches Limit (UCI: „genau so lange“).
//! - Partiezeit: `mtg = movestogo` (Standard 30), `soft = rest/mtg + inc·3/4`,
//!   `hard = min(rest·0,4, soft·3)`; neue Iteration nur, wenn `elapsed < soft·0,5`
//!   (Formeln nach Bauplan Stufe 4 / CPW „Time Management“).
//! - `infinite`, `depth`, `nodes`, `mate`: keine Zeitgrenze.

use crate::types::{Color, Move};
use std::time::Duration;

/// Zeitquelle: nativ `std::time::Instant`; unter `wasm32` (kein `Instant`) ruft sie den Import
/// `env.sp_now_ms` des JS-Laders auf (z. B. `performance.now()`).
#[derive(Clone, Copy, Debug)]
pub struct Stamp {
    #[cfg(not(target_arch = "wasm32"))]
    t: std::time::Instant,
    #[cfg(target_arch = "wasm32")]
    t: u64,
}

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "env")]
unsafe extern "C" {
    /// Vom JS-Lader bereitgestellt (`env.sp_now_ms`, z. B. `performance.now()`).
    fn sp_now_ms() -> f64;
}

/// Nur wasm32: Zeit in Millisekunden aus dem Browser/Node (Import `env.sp_now_ms`).
#[cfg(target_arch = "wasm32")]
fn external_ms() -> u64 {
    // SAFETY: reiner Import ohne Zeiger/Seiteneffekte; der Lader muss ihn bereitstellen.
    unsafe { sp_now_ms() as u64 }
}

impl Stamp {
    pub fn now() -> Stamp {
        #[cfg(not(target_arch = "wasm32"))]
        {
            Stamp { t: std::time::Instant::now() }
        }
        #[cfg(target_arch = "wasm32")]
        {
            Stamp { t: external_ms() }
        }
    }
    pub fn elapsed(&self) -> Duration {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.t.elapsed()
        }
        #[cfg(target_arch = "wasm32")]
        {
            Duration::from_millis(external_ms().saturating_sub(self.t))
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct GoLimits {
    pub movetime: Option<u64>,
    pub depth: Option<u32>,
    pub nodes: Option<u64>,
    pub mate: Option<u32>,
    pub infinite: bool,
    pub wtime: Option<u64>,
    pub btime: Option<u64>,
    pub winc: Option<u64>,
    pub binc: Option<u64>,
    pub movestogo: Option<u32>,
    pub searchmoves: Vec<Move>,
}

impl GoLimits {
    /// Zeitkontrolle über Restzeit (Partie) statt fester Analysezeit.
    pub fn uses_clock(&self) -> bool {
        self.wtime.is_some() || self.btime.is_some()
    }
}

#[derive(Clone, Debug)]
pub struct TimeManager {
    start: Stamp,
    soft: Option<Duration>,
    hard: Option<Duration>,
}

impl TimeManager {
    pub fn new(limits: &GoLimits, stm: Color, overhead_ms: u64) -> TimeManager {
        let start = Stamp::now();
        if limits.infinite {
            return TimeManager {
                start,
                soft: None,
                hard: None,
            };
        }
        if let Some(mt) = limits.movetime {
            let hard = mt.saturating_sub(overhead_ms).max(1);
            return TimeManager {
                start,
                soft: None,
                hard: Some(Duration::from_millis(hard)),
            };
        }
        let (time, inc) = match stm {
            Color::White => (limits.wtime, limits.winc.unwrap_or(0)),
            Color::Black => (limits.btime, limits.binc.unwrap_or(0)),
        };
        if let Some(rest) = time {
            let rest = rest.saturating_sub(overhead_ms).max(1);
            let mtg = limits.movestogo.unwrap_or(30).clamp(1, 50) as u64;
            let mut soft = rest / mtg + inc * 3 / 4;
            let hard = (rest * 4 / 10).min(soft * 3).max(1);
            if mtg == 1 {
                // Last move before the time control: use most of the remaining time.
                soft = rest * 7 / 10;
            }
            let soft = soft.min(hard).max(1);
            return TimeManager {
                start,
                soft: Some(Duration::from_millis(soft)),
                hard: Some(Duration::from_millis(if mtg == 1 { soft } else { hard })),
            };
        }
        TimeManager {
            start,
            soft: None,
            hard: None,
        }
    }

    pub fn elapsed_ms(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    pub fn elapsed(&self) -> Duration {
        self.start.elapsed()
    }

    /// Hartes Limit überschritten (wird alle 2048 Knoten geprüft).
    pub fn hard_stop(&self) -> bool {
        match self.hard {
            Some(h) => self.start.elapsed() >= h,
            None => false,
        }
    }

    /// Darf eine neue Iteration begonnen werden? `scale` (in Prozent) verlängert/verkürzt
    /// das weiche Limit (z. B. bei instabilem besten Zug).
    pub fn can_start_iteration(&self, scale_percent: u64) -> bool {
        if self.hard_stop() {
            return false;
        }
        match self.soft {
            Some(s) => {
                let limit = s.as_millis() as u64 * scale_percent / 100;
                self.elapsed_ms() < limit / 2
            }
            None => true,
        }
    }

    pub fn has_soft_limit(&self) -> bool {
        self.soft.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movetime_uses_overhead() {
        let l = GoLimits {
            movetime: Some(1000),
            ..Default::default()
        };
        let tm = TimeManager::new(&l, Color::White, 10);
        assert_eq!(tm.hard, Some(Duration::from_millis(990)));
        assert!(tm.soft.is_none());
    }

    #[test]
    fn clock_limits_sane() {
        let l = GoLimits {
            wtime: Some(8000),
            btime: Some(8000),
            winc: Some(80),
            binc: Some(80),
            ..Default::default()
        };
        let tm = TimeManager::new(&l, Color::Black, 10);
        let soft = tm.soft.unwrap().as_millis() as u64;
        let hard = tm.hard.unwrap().as_millis() as u64;
        assert!(soft > 200 && soft < 400, "{soft}");
        assert!(hard >= soft && hard <= 3200, "{hard}");
    }
}
