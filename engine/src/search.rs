//! Suche (Stufen 3–7): Iterative Deepening, Alpha-Beta/PVS, Ruhesuche, MultiPV (Wurzelzugliste),
//! Aspiration Windows, TT, Zugsortierung, Null-Move, LMR, Futility/LMP/RFP, Mattdistanz, Remis.
//!
//! Jede Technik hängt an einem Schalter in [`Params`]; die Schalter sind als versteckte UCI-Optionen
//! setzbar (z. B. `setoption name nmp value 1`), damit SPRT-Tests zwei Konfigurationen derselben
//! Binary gegeneinander spielen lassen können.

use crate::board::Board;
use crate::eval::evaluate;
use crate::movegen::{GenKind, has_legal_move};
use crate::nnue::{Accumulator, Network};
use crate::ordering::{History, MovePicker, see};
use crate::time::{GoLimits, TimeManager};
use crate::tt::{Bound, TranspositionTable};
use crate::types::*;
use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

macro_rules! params {
    ($($name:ident = $def:expr),* $(,)?) => {
        /// Schalter und Tuning-Parameter der Suche.
        #[derive(Clone, Debug)]
        pub struct Params { $(pub $name: i32,)* }
        impl Default for Params {
            fn default() -> Self { Params { $($name: $def,)* } }
        }
        impl Params {
            /// Alle Parameter als (Name, Wert) – für Entwicklungsoptionen in der `uci`-Ausgabe.
            pub fn list(&self) -> Vec<(&'static str, i32)> {
                vec![$((stringify!($name), self.$name),)*]
            }
            /// Setzt einen Parameter nach Namen (klein geschrieben); `false` wenn unbekannt.
            pub fn set(&mut self, name: &str, v: i32) -> bool {
                match name.to_ascii_lowercase().as_str() {
                    $(stringify!($name) => { self.$name = v; true },)*
                    _ => false,
                }
            }
        }
    };
}

params! {
    tt = 1, asp = 1, ord = 1, pvs = 1, chk_ext = 1, nmp = 1, rfp = 1, lmr = 1,
    fut = 1, lmp = 1, iir = 1, delta = 1, qsee = 1,
    asp_delta = 25, rfp_margin = 120, rfp_depth = 6, nmp_base = 3, nmp_div = 4,
    lmr_base = 75, lmr_div = 225, fut_base = 100, fut_mult = 100, lmp_base = 3,
    delta_margin = 200, hist_max = 1200,
    hlmr = 0, seepr = 0, tmstab = 0, ttev = 0, tm_mtg = 30,
}

impl Params {
    /// Konfiguration „M1“: nur Alpha-Beta + Ruhesuche + MVV-LVA.
    pub fn m1() -> Params {
        Params {
            tt: 0,
            asp: 0,
            ord: 0,
            pvs: 0,
            chk_ext: 0,
            nmp: 0,
            rfp: 0,
            lmr: 0,
            fut: 0,
            lmp: 0,
            iir: 0,
            delta: 0,
            qsee: 0,
            ..Params::default()
        }
    }
}

#[derive(Clone, Debug)]
pub struct EngineOptions {
    pub hash_mb: usize,
    pub threads: usize,
    pub multipv: usize,
    pub show_wdl: bool,
    pub move_overhead_ms: u64,
    pub analyse_mode: bool,
}

impl Default for EngineOptions {
    fn default() -> Self {
        EngineOptions {
            hash_mb: 64,
            threads: 1,
            multipv: 1,
            show_wdl: false,
            move_overhead_ms: 10,
            analyse_mode: false,
        }
    }
}

/// Zwischen Such-Threads geteilter Zustand.
pub struct Shared {
    pub tt: TranspositionTable,
    pub stop: AtomicBool,
    pub nodes: AtomicU64,
    /// Knoten der Hilfsthreads (Lazy SMP), nur für die Anzeige.
    pub helper_nodes: AtomicU64,
    /// Haupt-Thread ist fertig: Hilfsthreads beenden (ohne das UCI-`stop`-Flag zu berühren).
    pub done: AtomicBool,
    /// Geladenes NNUE-Netz (None = klassische Bewertung).
    pub net: Option<Arc<Network>>,
}

impl Shared {
    pub fn new(hash_mb: usize) -> Shared {
        Shared::with_net(hash_mb, None)
    }

    pub fn with_net(hash_mb: usize, net: Option<Arc<Network>>) -> Shared {
        Shared {
            net,
            tt: TranspositionTable::new(hash_mb),
            stop: AtomicBool::new(false),
            nodes: AtomicU64::new(0),
            helper_nodes: AtomicU64::new(0),
            done: AtomicBool::new(false),
        }
    }
}

/// wasm32: keine Threads, immer Einzel-Thread-Suche.
#[cfg(target_arch = "wasm32")]
pub fn go_smp(
    shared: &Arc<Shared>,
    params: &Params,
    root: &Board,
    game_hist: &[u64],
    limits: &GoLimits,
    opts: &EngineOptions,
    main_quiet: bool,
) -> SearchResult {
    let mut s = Searcher::new(shared.clone(), params.clone());
    s.quiet = main_quiet;
    s.go(root, game_hist, limits, opts)
}

/// Suche mit `opts.threads` Threads (Lazy SMP: gemeinsame TT, Hilfsthreads mit versetzten
/// Iterationstiefen). Der Haupt-Thread liefert Ergebnis und Ausgabe. Nicht für wasm32.
#[cfg(not(target_arch = "wasm32"))]
pub fn go_smp(
    shared: &Arc<Shared>,
    params: &Params,
    root: &Board,
    game_hist: &[u64],
    limits: &GoLimits,
    opts: &EngineOptions,
    main_quiet: bool,
) -> SearchResult {
    shared.done.store(false, Ordering::SeqCst);
    shared.helper_nodes.store(0, Ordering::SeqCst);
    let helpers = opts.threads.clamp(1, 64) - 1;
    let mut hl = limits.clone();
    hl.infinite = true;
    hl.movetime = None;
    hl.nodes = None;
    hl.depth = None;
    hl.mate = None;
    std::thread::scope(|sc| {
        let mut handles = Vec::new();
        for t in 1..=helpers {
            let (shared, params, hl) = (shared.clone(), params.clone(), hl.clone());
            let h = std::thread::Builder::new()
                .stack_size(64 * 1024 * 1024)
                .spawn_scoped(sc, move || {
                    let mut s = Searcher::new(shared, params);
                    s.main = false;
                    s.quiet = true;
                    s.tid = t;
                    let mut o = opts.clone();
                    o.threads = 1;
                    s.go(root, game_hist, &hl, &o);
                });
            if let Ok(h) = h {
                handles.push(h);
            }
        }
        let mut s = Searcher::new(shared.clone(), params.clone());
        s.quiet = main_quiet;
        let r = s.go(root, game_hist, limits, opts);
        shared.done.store(true, Ordering::SeqCst);
        for h in handles {
            let _ = h.join();
        }
        r
    })
}

#[derive(Clone, Debug)]
pub struct PvLine {
    pub score: i32,
    pub depth: u32,
    pub seldepth: u32,
    pub pv: Vec<Move>,
}

#[derive(Clone, Debug)]
pub struct SearchResult {
    pub best: Move,
    pub lines: Vec<PvLine>,
    pub nodes: u64,
    pub depth: u32,
}

#[derive(Clone, Debug)]
struct RootMove {
    mv: Move,
    score: i32,
    pv: Vec<Move>,
}

const NO_EVAL: i32 = -INF;

pub struct Searcher {
    shared: Arc<Shared>,
    pub params: Params,
    pub quiet: bool,
    pub main: bool,
    /// Thread-Nummer (0 = Haupt-Thread), steuert die versetzten Tiefen der Hilfsthreads.
    pub tid: usize,
    nodes: u64,
    seldepth: usize,
    keys: Vec<u64>,
    base: usize,
    pv: Box<[[Move; MAX_PLY + 2]; MAX_PLY + 2]>,
    pv_len: [usize; MAX_PLY + 2],
    killers: [[Move; 2]; MAX_PLY + 2],
    evals: [i32; MAX_PLY + 2],
    history: Box<History>,
    time: TimeManager,
    node_limit: u64,
    stopped: bool,
    can_stop: bool,
    root_depth: i32,
    net: Option<Arc<Network>>,
    acc: Vec<Accumulator>,
    lmr: Box<[[i32; 64]; 64]>,
    root_moves: Vec<RootMove>,
    show_wdl: bool,
}

/// Provisorisches WDL-Modell (Promille), wird in Stufe 8 aus Selbstspiel neu gefittet.
pub fn wdl_from_cp(cp: i32) -> (u32, u32, u32) {
    let x = cp as f64;
    let win = 1.0 / (1.0 + (-(x - 60.0) / 140.0).exp());
    let loss = 1.0 / (1.0 + ((x + 60.0) / 140.0).exp());
    let w = (win * 1000.0).round() as i32;
    let l = (loss * 1000.0).round() as i32;
    let d = (1000 - w - l).max(0);
    (w as u32, d as u32, l as u32)
}

/// UCI-Bewertungstext aus einem internen Score.
pub fn score_to_uci(score: i32) -> String {
    if score.abs() >= MATE_BOUND {
        let plies = MATE - score.abs();
        let n = if score > 0 { (plies + 1) / 2 } else { -(plies / 2) };
        format!("mate {n}")
    } else {
        format!("cp {score}")
    }
}

impl Searcher {
    pub fn new(shared: Arc<Shared>, params: Params) -> Searcher {
        let mut lmr = Box::new([[0i32; 64]; 64]);
        for (d, row) in lmr.iter_mut().enumerate().skip(1) {
            for (n, v) in row.iter_mut().enumerate().skip(1) {
                let r = params.lmr_base as f64 / 100.0
                    + (d as f64).ln() * (n as f64).ln() / (params.lmr_div as f64 / 100.0);
                *v = r as i32;
            }
        }
        let net = shared.net.clone();
        let acc = if net.is_some() {
            vec![Accumulator::default(); MAX_PLY + 4]
        } else {
            Vec::new()
        };
        Searcher {
            net,
            acc,
            shared,
            params,
            quiet: false,
            main: true,
            tid: 0,
            nodes: 0,
            seldepth: 0,
            keys: Vec::new(),
            base: 0,
            pv: Box::new([[Move::NULL; MAX_PLY + 2]; MAX_PLY + 2]),
            pv_len: [0; MAX_PLY + 2],
            killers: [[Move::NULL; 2]; MAX_PLY + 2],
            evals: [NO_EVAL; MAX_PLY + 2],
            history: History::new(),
            time: TimeManager::new(&GoLimits::default(), Color::White, 0),
            node_limit: u64::MAX,
            stopped: false,
            can_stop: false,
            root_depth: 1,
            lmr,
            root_moves: Vec::new(),
            show_wdl: false,
        }
    }

    // ------------------------------------------------------------------ Bewertung

    /// Statische Bewertung (cp, Seite am Zug): NNUE, falls ein Netz geladen ist.
    #[inline(always)]
    fn eval_at(&self, b: &Board, ply: usize) -> i32 {
        let base = match &self.net {
            Some(n) => n.evaluate(&self.acc[ply], b.stm),
            None => evaluate(b),
        };
        (base + crate::eval::mopup(b)).clamp(-(MATE_BOUND - 1), MATE_BOUND - 1)
    }

    /// Accumulator für das Kind nach Zug `m` bereitstellen (nur mit NNUE).
    #[inline(always)]
    fn push_acc(&mut self, b: &Board, m: Move, ply: usize) {
        if let Some(n) = self.net.as_deref() {
            let next = n.update(&self.acc[ply], b, m);
            self.acc[ply + 1] = next;
        }
    }

    #[inline(always)]
    fn push_acc_null(&mut self, ply: usize) {
        if self.net.is_some() {
            let cur = self.acc[ply].clone();
            self.acc[ply + 1] = cur;
        }
    }

    // ------------------------------------------------------------------ Steuerung

    #[inline(always)]
    fn check_stop(&mut self) {
        if self.nodes & 2047 == 0 {
            if !self.main {
                self.shared.helper_nodes.fetch_add(2048, Ordering::Relaxed);
            }
            if self.can_stop
                && (self.shared.stop.load(Ordering::Relaxed)
                    || (!self.main && self.shared.done.load(Ordering::Relaxed))
                    || self.time.hard_stop()
                    || self.nodes >= self.node_limit)
            {
                self.stopped = true;
            }
        }
    }

    fn is_repetition(&self, b: &Board, ply: usize) -> bool {
        let hm = b.halfmove as usize;
        let n = self.base + ply;
        let mut count = 0;
        let mut dist = 4;
        while dist <= hm && dist <= n {
            let idx = n - dist;
            if self.keys[idx] == b.hash {
                if idx >= self.base {
                    return true;
                }
                count += 1;
                if count >= 2 {
                    return true;
                }
            }
            dist += 2;
        }
        false
    }

    // ------------------------------------------------------------------ Einstieg

    pub fn go(
        &mut self,
        root: &Board,
        game_hist: &[u64],
        limits: &GoLimits,
        opts: &EngineOptions,
    ) -> SearchResult {
        self.keys = Vec::with_capacity(game_hist.len() + MAX_PLY + 8);
        self.keys.extend_from_slice(game_hist);
        self.base = self.keys.len();
        self.keys.resize(self.base + MAX_PLY + 8, 0);
        self.keys[self.base] = root.hash;
        if let Some(n) = self.net.as_deref() {
            self.acc[0] = n.refresh(root);
        }
        let mut tl = limits.clone();
        if tl.movestogo.is_none() && self.params.tm_mtg != 30 {
            tl.movestogo = Some(self.params.tm_mtg.clamp(2, 50) as u32);
        }
        self.time = TimeManager::new(&tl, root.stm, opts.move_overhead_ms);
        self.node_limit = limits.nodes.unwrap_or(u64::MAX);
        self.show_wdl = opts.show_wdl;
        self.nodes = 0;
        self.stopped = false;
        self.can_stop = false;
        if self.main {
            self.shared.tt.new_search();
        }

        // Wurzelzüge
        let legal = crate::movegen::generate_legal(root);
        self.root_moves = legal
            .iter()
            .copied()
            .filter(|m| limits.searchmoves.is_empty() || limits.searchmoves.contains(m))
            .map(|m| RootMove {
                mv: m,
                score: -INF,
                pv: vec![m],
            })
            .collect();
        if self.root_moves.is_empty() {
            return SearchResult {
                best: Move::NULL,
                lines: Vec::new(),
                nodes: 0,
                depth: 0,
            };
        }
        let multipv = opts.multipv.clamp(1, self.root_moves.len());
        let max_depth = limits.depth.unwrap_or(MAX_PLY as u32 - 2).min(MAX_PLY as u32 - 2) as i32;
        let mut best = self.root_moves[0].mv;
        let mut lines: Vec<PvLine> = Vec::new();
        let mut done_depth = 0u32;
        let mut tm_scale = 100u64;
        let mut stable = 0u32;
        let mut last_best = Move::NULL;
        let mut last_score = 0i32;

        'iter: for depth in 1..=max_depth {
            if depth > 1 && !self.time.can_start_iteration(tm_scale) {
                break;
            }
            if depth > 1
                && (self.shared.stop.load(Ordering::Relaxed)
                    || (!self.main && self.shared.done.load(Ordering::Relaxed)))
            {
                break;
            }
            // Lazy SMP: Hilfsthreads überspringen je nach Nummer einzelne Tiefen und laufen so versetzt.
            if !self.main && depth > 3 {
                let skip = if self.tid % 2 == 1 {
                    (depth as usize + self.tid).is_multiple_of(2)
                } else {
                    (depth as usize / 2 + self.tid).is_multiple_of(3)
                };
                if skip {
                    continue;
                }
            }
            self.root_depth = depth;
            self.seldepth = 0;
            let prev_best = self.root_moves[0].mv;
            let snapshot = self.root_moves.clone();
            for pv_idx in 0..multipv {
                let prev = if depth > 1 && self.root_moves[pv_idx].score > -INF {
                    self.root_moves[pv_idx].score
                } else {
                    0
                };
                // Scores dieser Iteration zurücksetzen (Reihenfolge bleibt).
                let use_asp = self.params.asp != 0 && depth >= 4 && prev.abs() < MATE_BOUND;
                let mut delta = self.params.asp_delta.max(5);
                let (mut alpha, mut beta) = if use_asp {
                    ((prev - delta).max(-INF), (prev + delta).min(INF))
                } else {
                    (-INF, INF)
                };
                for rm in self.root_moves[pv_idx..].iter_mut() {
                    rm.score = -INF;
                }
                loop {
                    let s = self.root_search(root, alpha, beta, depth, pv_idx);
                    if self.stopped {
                        break;
                    }
                    if s <= alpha && alpha > -INF {
                        beta = (alpha + beta) / 2;
                        alpha = (s - delta).max(-INF);
                    } else if s >= beta && beta < INF {
                        beta = (s + delta).min(INF);
                    } else {
                        break;
                    }
                    delta += delta / 2 + 5;
                    if delta > 700 {
                        alpha = -INF;
                        beta = INF;
                    }
                }
                if self.stopped {
                    // Unfertige Iteration: bestes bereits voll gesuchtes Wurzel-Ergebnis nutzen.
                    if pv_idx == 0 {
                        let cand = self
                            .root_moves
                            .iter()
                            .filter(|r| r.score > -INF)
                            .max_by_key(|r| r.score)
                            .cloned();
                        if let Some(c) = cand {
                            best = c.mv;
                            if let Some(l0) = lines.first_mut() {
                                l0.pv = c.pv.clone();
                                l0.score = c.score;
                            }
                        } else {
                            self.root_moves = snapshot;
                        }
                    } else {
                        // Linien ab pv_idx stammen noch aus der vorigen Iteration.
                        let keep: Vec<RootMove> = self.root_moves[..pv_idx].to_vec();
                        let mut restored = snapshot;
                        for (i, r) in keep.into_iter().enumerate() {
                            restored[i] = r;
                        }
                        self.root_moves = restored;
                        best = self.root_moves[0].mv;
                        if let Some(l0) = lines.first_mut() {
                            l0.pv = self.root_moves[0].pv.clone();
                            l0.score = self.root_moves[0].score;
                        }
                    }
                    break 'iter;
                }
                self.root_moves[pv_idx..].sort_by_key(|r| std::cmp::Reverse(r.score));
            }
            // Iteration vollständig.
            self.can_stop = true;
            // Jede MultiPV-Zeile ist eine eigene Suche; mit Hilfsthreads (gemeinsame TT) kann eine
            // spätere Zeile knapp besser ausfallen. Die Ausgabe wird deshalb absteigend sortiert.
            self.root_moves[..multipv].sort_by_key(|r| std::cmp::Reverse(r.score));
            for i in 0..multipv {
                if self.root_moves[i].pv.len() < 2 && depth >= 2 {
                    let mut pv = std::mem::take(&mut self.root_moves[i].pv);
                    self.extend_pv_from_tt(root, &mut pv);
                    self.root_moves[i].pv = pv;
                }
            }
            best = self.root_moves[0].mv;
            done_depth = depth as u32;
            lines = (0..multipv)
                .map(|i| PvLine {
                    score: self.root_moves[i].score,
                    depth: depth as u32,
                    seldepth: self.seldepth.max(depth as usize) as u32,
                    pv: self.root_moves[i].pv.clone(),
                })
                .collect();
            if self.main && !self.quiet {
                self.report(&lines);
            }
            let _ = prev_best;
            if self.params.tmstab != 0 && self.main {
                let sc = lines[0].score;
                if best == last_best {
                    stable += 1;
                } else {
                    stable = 0;
                }
                tm_scale = match stable {
                    0 => 150,
                    1 => 120,
                    2 | 3 => 100,
                    _ => 75,
                };
                if depth >= 6 && sc + 25 < last_score {
                    tm_scale = tm_scale * 13 / 10;
                }
                last_best = best;
                last_score = sc;
            }
            if let Some(n) = limits.mate {
                let s = lines[0].score;
                if s >= MATE_BOUND && ((MATE - s + 1) / 2) as u32 <= n {
                    break;
                }
            }
            if self.root_moves.len() == 1 && !limits.infinite && limits.depth.is_none() && depth >= 8
                && limits.movetime.is_none() && limits.nodes.is_none()
            {
                break;
            }
        }
        // Auch nach einem Abbruch mitten in der Iteration müssen die Zeilen absteigend sortiert sein.
        if lines.len() > 1 && lines.windows(2).any(|w| w[0].score < w[1].score) {
            lines.sort_by_key(|l| std::cmp::Reverse(l.score));
            if let Some(m) = lines.first().and_then(|l| l.pv.first()) {
                best = *m;
            }
        }
        for l in lines.iter_mut() {
            if l.pv.len() < 2 && l.depth >= 2 {
                let mut pv = std::mem::take(&mut l.pv);
                self.extend_pv_from_tt(root, &mut pv);
                l.pv = pv;
            }
        }
        self.shared.nodes.fetch_add(self.nodes, Ordering::Relaxed);
        SearchResult {
            best,
            lines,
            nodes: self.nodes,
            depth: done_depth,
        }
    }

    /// Verlängert eine (zu kurze) PV mit den TT-Zügen, solange sie legal sind und keine Stellung
    /// wiederholt wird. Garantiert, dass die Hauptvariante nicht auf einen Zug zusammenschrumpft.
    fn extend_pv_from_tt(&self, root: &Board, pv: &mut Vec<Move>) {
        let mut b = *root;
        let mut seen: Vec<u64> = vec![b.hash];
        for &m in pv.iter() {
            match b.make_move(m) {
                Some(nb) => b = nb,
                None => return,
            }
            seen.push(b.hash);
        }
        for _ in 0..16 {
            let Some(e) = self.shared.tt.probe(b.hash, 0) else { return };
            if e.mv == Move::NULL {
                return;
            }
            let Some(nb) = b.make_move(e.mv) else { return };
            if seen.contains(&nb.hash) {
                return;
            }
            pv.push(e.mv);
            seen.push(nb.hash);
            b = nb;
        }
    }

    fn report(&self, lines: &[PvLine]) {
        let ms = self.time.elapsed_ms().max(1);
        let total = self.nodes + self.shared.helper_nodes.load(Ordering::Relaxed);
        let nps = total * 1000 / ms;
        let hashfull = self.shared.tt.hashfull();
        let out = std::io::stdout();
        let mut out = out.lock();
        for (i, l) in lines.iter().enumerate() {
            let mut s = format!(
                "info depth {} seldepth {} multipv {} score {}",
                l.depth,
                l.seldepth,
                i + 1,
                score_to_uci(l.score)
            );
            if self.show_wdl {
                let (w, d, lo) = if l.score.abs() >= MATE_BOUND {
                    if l.score > 0 { (1000, 0, 0) } else { (0, 0, 1000) }
                } else {
                    wdl_from_cp(l.score)
                };
                s.push_str(&format!(" wdl {w} {d} {lo}"));
            }
            s.push_str(&format!(
                " nodes {} nps {} hashfull {} time {} pv",
                total, nps, hashfull, ms
            ));
            for m in &l.pv {
                s.push(' ');
                s.push_str(&m.to_uci());
            }
            let _ = writeln!(out, "{s}");
        }
        let _ = out.flush();
    }

    // ------------------------------------------------------------------ Wurzel

    fn root_search(
        &mut self,
        root: &Board,
        mut alpha: i32,
        beta: i32,
        depth: i32,
        pv_idx: usize,
    ) -> i32 {
        let mut best = -INF;
        let n = self.root_moves.len();
        self.pv_len[0] = 0;
        for i in pv_idx..n {
            let m = self.root_moves[i].mv;
            let Some(child) = root.make_move(m) else {
                continue;
            };
            self.push_acc(root, m, 0);
            let score = if i == pv_idx || self.params.pvs == 0 {
                -self.search(&child, -beta, -alpha, depth - 1, 1, true, false)
            } else {
                let mut s = -self.search(&child, -alpha - 1, -alpha, depth - 1, 1, false, false);
                if !self.stopped && s > alpha {
                    s = -self.search(&child, -beta, -alpha, depth - 1, 1, true, false);
                }
                s
            };
            if self.stopped {
                return best.max(alpha);
            }
            // Tempo-Bonus: in gewonnenen Stellungen ist sofortiges Umwandeln zur Dame besser als jeder
            // gleichwertig scheinende Wartezug (der Horizont sieht beides ähnlich).
            let score = if m.promotion() == Some(PieceType::Queen) && score > 300 && score < MATE_BOUND - 200 {
                score + 80
            } else {
                score
            };
            if score > best {
                best = score;
                if score > alpha {
                    alpha = score;
                    let rm = &mut self.root_moves[i];
                    rm.score = score;
                    rm.pv.clear();
                    rm.pv.push(m);
                    let len = self.pv_len[1];
                    rm.pv.extend_from_slice(&self.pv[1][..len]);
                    if score >= beta {
                        self.root_moves.swap(pv_idx, i);
                        return score;
                    }
                }
            }
        }
        best
    }

    // ------------------------------------------------------------------ Hauptsuche

    #[allow(clippy::too_many_arguments)]
    fn search(
        &mut self,
        b: &Board,
        mut alpha: i32,
        mut beta: i32,
        mut depth: i32,
        ply: usize,
        pv: bool,
        was_null: bool,
    ) -> i32 {
        self.pv_len[ply] = 0;
        let in_check = b.in_check();
        let p = &self.params;
        if in_check && p.chk_ext != 0 && (ply as i32) < 2 * self.root_depth + 4 {
            depth += 1;
        }
        if depth <= 0 {
            return self.qsearch(b, alpha, beta, ply);
        }
        self.nodes += 1;
        self.check_stop();
        if self.stopped {
            return 0;
        }
        if ply > self.seldepth {
            self.seldepth = ply;
        }
        if ply >= MAX_PLY - 1 {
            return self.eval_at(b, ply);
        }
        self.keys[self.base + ply] = b.hash;
        if ply > 0 {
            if b.halfmove >= 100 && (!in_check || has_legal_move(b)) {
                return DRAW;
            }
            if self.is_repetition(b, ply) || b.is_insufficient_material() {
                return DRAW;
            }
            alpha = alpha.max(-MATE + ply as i32);
            beta = beta.min(MATE - ply as i32 - 1);
            if alpha >= beta {
                return alpha;
            }
        }
        let p = &self.params;
        let use_tt = p.tt != 0;
        let ord = p.ord;

        // Transposition Table
        let mut tt_move = Move::NULL;
        let mut tt_eval = NO_EVAL;
        if use_tt && let Some(e) = self.shared.tt.probe(b.hash, ply) {
            tt_move = e.mv;
            tt_eval = e.eval;
            if !pv && ply > 0 && e.depth >= depth {
                match e.bound {
                    Bound::Exact => return e.score,
                    Bound::Lower if e.score >= beta => return e.score,
                    Bound::Upper if e.score <= alpha => return e.score,
                    _ => {}
                }
            }
        }

        let static_eval = if in_check {
            NO_EVAL
        } else if p.ttev != 0 && tt_eval != NO_EVAL && tt_eval != 0 {
            tt_eval
        } else {
            self.eval_at(b, ply)
        };
        self.evals[ply] = static_eval;
        let improving = !in_check && ply >= 2 && self.evals[ply - 2] != NO_EVAL
            && static_eval > self.evals[ply - 2];

        // Interne Iterative Reduktion
        if p.iir != 0 && depth >= 4 && tt_move.is_null() && !in_check {
            depth -= 1;
        }

        if !pv && !in_check && beta.abs() < MATE_BOUND {
            // Reverse Futility Pruning
            if p.rfp != 0
                && depth <= p.rfp_depth
                && static_eval - p.rfp_margin * (depth - improving as i32) >= beta
            {
                return static_eval;
            }
            // Null-Move-Pruning
            if p.nmp != 0
                && !was_null
                && depth >= 3
                && static_eval >= beta
                && b.has_non_pawn_material(b.stm)
            {
                let r = p.nmp_base + depth / p.nmp_div.max(1) + ((static_eval - beta) / 200).min(3);
                let child = b.make_null();
                self.push_acc_null(ply);
                let s = -self.search(&child, -beta, -beta + 1, depth - 1 - r, ply + 1, false, true);
                if self.stopped {
                    return 0;
                }
                if s >= beta {
                    return if s >= MATE_BOUND { beta } else { s };
                }
            }
        }

        let p = self.params.clone();
        let fut_ok = p.fut != 0
            && !pv
            && !in_check
            && depth <= 3
            && static_eval + p.fut_base + p.fut_mult * depth <= alpha
            && alpha.abs() < MATE_BOUND;
        let killers = self.killers[ply];
        let mut mp = MovePicker::new(b, GenKind::All, tt_move, killers, &self.history, ord);
        let orig_alpha = alpha;
        let mut best = -INF;
        let mut best_move = Move::NULL;
        let mut move_count = 0usize;
        let mut quiet_count = 0usize;
        let mut quiets = [Move::NULL; 64];

        while let Some(m) = mp.pick() {
            let Some(child) = b.make_move(m) else {
                continue;
            };
            self.push_acc(b, m, ply);
            move_count += 1;
            let quiet = !m.is_noisy();
            let gives_check = child.in_check();

            if best > -MATE_BOUND && !pv && !in_check && quiet && !gives_check {
                if fut_ok && move_count > 1 {
                    continue;
                }
                if p.lmp != 0
                    && depth <= 4
                    && quiet_count as i32 > p.lmp_base + depth * depth / (2 - improving as i32)
                {
                    continue;
                }
            }

            // SEE-Pruning: klar verlierende Tauschzüge/Ruhezüge bei geringer Restdepth überspringen.
            if p.seepr != 0 && best > -MATE_BOUND && !pv && !in_check && !gives_check && move_count > 1 && depth <= 6 {
                let thr = if quiet { -40 * depth } else { -90 * depth };
                if !see(b, m, thr) {
                    continue;
                }
            }

            if quiet {
                if quiet_count < 64 {
                    quiets[quiet_count] = m;
                }
                quiet_count += 1;
            }

            let new_depth = depth - 1;
            let mut score;
            if move_count == 1 || p.pvs == 0 {
                score = -self.search(&child, -beta, -alpha, new_depth, ply + 1, pv, false);
            } else {
                let mut r = 0;
                if p.lmr != 0
                    && depth >= 3
                    && quiet
                    && !gives_check
                    && !in_check
                    && move_count > 1 + pv as usize
                {
                    r = self.lmr[(depth as usize).min(63)][move_count.min(63)];
                    if pv {
                        r -= 1;
                    }
                    if improving {
                        r -= 1;
                    }
                    if ord >= 1 && (m == killers[0] || m == killers[1]) {
                        r -= 1;
                    }
                    if p.hlmr != 0 {
                        r -= self.history.get(b.stm, m) / 6000;
                    }
                    r = r.clamp(0, new_depth - 1);
                }
                score = -self.search(&child, -alpha - 1, -alpha, new_depth - r, ply + 1, false, false);
                if score > alpha && r > 0 {
                    score = -self.search(&child, -alpha - 1, -alpha, new_depth, ply + 1, false, false);
                }
                if score > alpha && score < beta && pv {
                    score = -self.search(&child, -beta, -alpha, new_depth, ply + 1, true, false);
                }
            }
            if self.stopped {
                return 0;
            }
            if score > best {
                best = score;
                if score > alpha {
                    best_move = m;
                    alpha = score;
                    if pv {
                        self.pv[ply][0] = m;
                        let len = self.pv_len[ply + 1];
                        for k in 0..len {
                            self.pv[ply][k + 1] = self.pv[ply + 1][k];
                        }
                        self.pv_len[ply] = len + 1;
                    }
                    if score >= beta {
                        if quiet && ord >= 1 {
                            if killers[0] != m {
                                self.killers[ply][1] = killers[0];
                                self.killers[ply][0] = m;
                            }
                            let bonus = (depth * depth).min(p.hist_max);
                            self.history.update(b.stm, m, bonus);
                            for q in quiets.iter().take(quiet_count.min(64)) {
                                if *q != m {
                                    self.history.update(b.stm, *q, -bonus);
                                }
                            }
                        }
                        break;
                    }
                }
            }
        }

        if move_count == 0 {
            return if in_check { -MATE + ply as i32 } else { DRAW };
        }
        if use_tt {
            let bound = if best >= beta {
                Bound::Lower
            } else if alpha > orig_alpha {
                Bound::Exact
            } else {
                Bound::Upper
            };
            self.shared.tt.store(
                b.hash,
                best_move,
                best,
                if in_check { 0 } else { static_eval },
                depth,
                bound,
                ply,
            );
        }
        best
    }

    // ------------------------------------------------------------------ Ruhesuche

    fn qsearch(&mut self, b: &Board, mut alpha: i32, beta: i32, ply: usize) -> i32 {
        self.nodes += 1;
        self.check_stop();
        if self.stopped {
            return 0;
        }
        if ply > self.seldepth {
            self.seldepth = ply;
        }
        self.pv_len[ply] = 0;
        if ply >= MAX_PLY - 1 {
            return self.eval_at(b, ply);
        }
        if b.halfmove >= 100 || b.is_insufficient_material() {
            let in_check = b.in_check();
            if !in_check || has_legal_move(b) {
                return DRAW;
            }
        }
        let in_check = b.in_check();
        let p = &self.params;
        let mut best;
        let stand;
        if in_check {
            stand = NO_EVAL;
            best = -INF;
        } else {
            stand = self.eval_at(b, ply);
            if stand >= beta {
                return stand;
            }
            if stand > alpha {
                alpha = stand;
            }
            best = stand;
        }
        let kind = if in_check { GenKind::All } else { GenKind::Captures };
        let mut mp = MovePicker::new(b, kind, Move::NULL, [Move::NULL; 2], &self.history, p.qsee);
        let mut moves = 0;
        let (delta_on, delta_margin, qsee_on) = (p.delta != 0, p.delta_margin, p.qsee != 0);
        while let Some(m) = mp.pick() {
            if !in_check {
                if let Some(pt) = m.promotion() && pt != PieceType::Queen {
                    continue;
                }
                if qsee_on && mp.last_score < 0 && mp.last_score > -2_000_000 {
                    // schlechter Schlagzug (SEE < 0)
                    continue;
                }
                if delta_on && !m.is_promotion() {
                    let victim = if m.is_ep() {
                        100
                    } else {
                        crate::ordering::SEE_VALUE[b.piece_at(m.to()).piece_type().idx()]
                    };
                    if stand + victim + delta_margin < alpha {
                        continue;
                    }
                }
            }
            let Some(child) = b.make_move(m) else {
                continue;
            };
            self.push_acc(b, m, ply);
            moves += 1;
            let s = -self.qsearch(&child, -beta, -alpha, ply + 1);
            if self.stopped {
                return 0;
            }
            if s > best {
                best = s;
                if s > alpha {
                    alpha = s;
                    if s >= beta {
                        return s;
                    }
                }
            }
        }
        if in_check && moves == 0 {
            return -MATE + ply as i32;
        }
        best
    }
}
