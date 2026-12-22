//! UCI-Protokoll (Stufe 2): Eingabe-Thread (Hauptthread), Such-Thread, Optionen, `go`/`stop`,
//! Zusatzbefehle `go perft`, `perft`, `bench`, `eval`, `d`, `evalinfo`.
//!
//! Verboten (Nutzungsgrenze): UCI_LimitStrength, UCI_Elo, Ponder – diese Optionen gibt es nicht.

use crate::bench;
use crate::board::{Board, START_FEN};
use crate::eval;
use crate::nnue::{self, Network};
use crate::perft;
use crate::search::{EngineOptions, Params, Shared};
use crate::time::GoLimits;
use std::io::{self, BufRead, Write};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread::JoinHandle;
use std::time::Instant;

pub const ENGINE_NAME: &str = "Springer";
pub const ENGINE_AUTHOR: &str = "Schach-Analyse-Team";

/// Standardwerte der Suchschalter (nach SPRT-Ergebnissen gesetzt, siehe docs/engine_fortschritt.md).
pub fn default_params() -> Params {
    let mut p = Params::m1();
    // Per SPRT bestätigte Schalter (siehe docs/engine_fortschritt.md); wird nach jeder Stufe erweitert.
    for k in ["tt", "asp", "ord", "pvs", "chk_ext", "nmp", "rfp", "lmr", "fut", "lmp", "iir", "delta", "qsee"] {
        let _ = p.set(k, 1);
    }
    // Entwicklungshilfe: SPRINGER_PARAMS="tt=1,nmp=1" überschreibt Schalter (Datengenerierung, Tests).
    if let Ok(s) = std::env::var("SPRINGER_PARAMS") {
        for kv in s.split(',') {
            if let Some((k, v)) = kv.split_once('=')
                && let Ok(v) = v.trim().parse::<i32>()
            {
                let _ = p.set(k.trim(), v);
            }
        }
    }
    p
}

fn out_line(s: &str) {
    let out = io::stdout();
    let mut o = out.lock();
    let _ = writeln!(o, "{s}");
    let _ = o.flush();
}

/// Eingebettetes Standardnetz (leer = keins vorhanden → klassische Bewertung).
static DEFAULT_NET: &[u8] = include_bytes!("../nets/default.nnue");

/// Netz aus Datei (`path` nicht leer) oder dem eingebetteten Standardnetz laden.
pub fn load_net(path: &str) -> Option<Arc<Network>> {
    let (bytes, name) = if path.is_empty() {
        if DEFAULT_NET.is_empty() {
            return None;
        }
        (DEFAULT_NET.to_vec(), "default.nnue".to_string())
    } else {
        match std::fs::read(path) {
            Ok(b) => (
                b,
                std::path::Path::new(path)
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default(),
            ),
            Err(e) => {
                out_line(&format!("info string NNUE file not readable: {e}; using classical eval"));
                return None;
            }
        }
    };
    match nnue::load_network(&bytes, &name) {
        Ok(n) => Some(Arc::new(n)),
        Err(e) => {
            out_line(&format!("info string NNUE load failed ({e:?}); using classical eval"));
            None
        }
    }
}

struct Uci {
    board: Board,
    hist: Vec<u64>,
    opts: EngineOptions,
    params: Params,
    shared: Arc<Shared>,
    handle: Option<JoinHandle<()>>,
    debug: bool,
    use_nnue: bool,
    eval_file: String,
}

pub fn run(args: &[String]) {
    crate::attacks::init();
    if let Some(cmd) = args.first() {
        match cmd.as_str() {
            "bench" => {
                let depth = args.get(1).and_then(|s| s.parse().ok());
                // `springer bench [tiefe] [nnue]`: Standard klassisch wie `UseNNUE=false`.
                let net = if args.get(2).map(|s| s.as_str()) == Some("nnue") { load_net("") } else { None };
                bench::run_bench(depth, &default_params(), net);
                return;
            }
            "datagen" => {
                crate::datagen::run(&args[1..]);
                return;
            }
            "nnuedump" => {
                crate::tunedump::run_nnue(&args[1..]);
                return;
            }
            "tunedump" => {
                crate::tunedump::run(&args[1..]);
                return;
            }
            "perft" => {
                let depth: u32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(5);
                let fen = if args.len() > 2 { args[2..].join(" ") } else { START_FEN.to_string() };
                match Board::from_fen(&fen) {
                    Ok(b) => print_perft(&b, depth),
                    Err(e) => eprintln!("{e}"),
                }
                return;
            }
            _ => {}
        }
    }
    let opts = EngineOptions::default();
    let mut u = Uci {
        board: Board::startpos(),
        hist: Vec::new(),
        shared: Arc::new(Shared::new(opts.hash_mb)),
        opts,
        params: default_params(),
        handle: None,
        debug: false,
        use_nnue: false,
        eval_file: String::new(),
    };
    u.rebuild_shared();
    let stdin = io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if !u.handle_line(line.trim()) {
            break;
        }
    }
    u.stop_and_join();
}

fn print_perft(b: &Board, depth: u32) {
    let t = Instant::now();
    let mut total = 0u64;
    for (m, n) in perft::divide(b, depth) {
        out_line(&format!("{}: {}", m.to_uci(), n));
        total += n;
    }
    out_line("");
    out_line(&format!("Nodes searched: {total}"));
    let ms = t.elapsed().as_millis().max(1) as u64;
    out_line(&format!("info string perft time {} nps {}", ms, total * 1000 / ms));
}

impl Uci {
    /// Neue geteilte Struktur (Hash-Größe, Netz); nur im Leerlauf aufrufen.
    fn rebuild_shared(&mut self) {
        let net = if self.use_nnue { load_net(&self.eval_file) } else { None };
        self.shared = Arc::new(Shared::with_net(self.opts.hash_mb, net));
    }

    fn evaltype_line(&self) -> String {
        match &self.shared.net {
            Some(n) => n.evaltype_line(),
            None => eval::evaltype_line(),
        }
    }

    fn stop_and_join(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }

    fn handle_line(&mut self, line: &str) -> bool {
        let mut tokens = line.split_whitespace();
        let Some(cmd) = tokens.next() else {
            return true;
        };
        let rest: Vec<&str> = tokens.collect();
        match cmd {
            "uci" => self.cmd_uci(),
            "isready" => out_line("readyok"),
            "debug" => self.debug = rest.first() == Some(&"on"),
            "setoption" => self.cmd_setoption(&rest),
            "ucinewgame" => {
                self.stop_and_join();
                self.shared.tt.clear();
                self.board = Board::startpos();
                self.hist.clear();
            }
            "position" => {
                self.stop_and_join();
                self.cmd_position(&rest);
            }
            "go" => {
                self.stop_and_join();
                self.cmd_go(&rest);
            }
            "stop" => self.shared.stop.store(true, Ordering::SeqCst),
            "ponderhit" => {}
            "quit" => {
                self.stop_and_join();
                return false;
            }
            "perft" => {
                self.stop_and_join();
                let d = rest.first().and_then(|s| s.parse().ok()).unwrap_or(1);
                print_perft(&self.board, d);
            }
            "bench" => {
                self.stop_and_join();
                bench::run_bench(
                    rest.first().and_then(|s| s.parse().ok()),
                    &self.params,
                    self.shared.net.clone(),
                );
            }
            "eval" => {
                out_line(&eval::trace(&self.board));
                if let Some(n) = &self.shared.net {
                    let acc = n.refresh(&self.board);
                    out_line(&format!(
                        "NNUE-Wert (Sicht Seite am Zug): {} cp",
                        n.evaluate(&acc, self.board.stm)
                    ));
                }
            }
            "evalinfo" => out_line(&self.evaltype_line()),
            "d" => out_line(&self.board.display()),
            _ => {}
        }
        true
    }

    fn cmd_uci(&self) {
        out_line(&format!(
            "id name {ENGINE_NAME} {}",
            env!("CARGO_PKG_VERSION")
        ));
        out_line(&format!("id author {ENGINE_AUTHOR}"));
        out_line("option name Hash type spin default 64 min 1 max 4096");
        out_line("option name Threads type spin default 1 min 1 max 64");
        out_line("option name MultiPV type spin default 1 min 1 max 10");
        out_line("option name UCI_ShowWDL type check default false");
        out_line("option name Clear Hash type button");
        out_line("option name Move Overhead type spin default 10 min 0 max 5000");
        out_line("option name UCI_AnalyseMode type check default false");
        out_line("option name UseNNUE type check default false");
        out_line("option name EvalFile type string default <empty>");
        // Entwicklungsoptionen nur, wenn SPRINGER_DEV gesetzt ist (SPRT-Tests mit fastchess);
        // in der Auslieferung sind sie unsichtbar, werden aber trotzdem akzeptiert.
        if std::env::var_os("SPRINGER_DEV").is_some() {
            for (n, v) in self.params.list() {
                out_line(&format!(
                    "option name {n} type spin default {v} min -100000 max 100000"
                ));
            }
        }
        out_line("uciok");
    }

    fn cmd_setoption(&mut self, t: &[&str]) {
        // setoption name <Name mit Leerzeichen> [value <Wert>]
        let Some(npos) = t.iter().position(|&x| x.eq_ignore_ascii_case("name")) else {
            return;
        };
        let vpos = t.iter().position(|&x| x.eq_ignore_ascii_case("value"));
        let name_end = vpos.unwrap_or(t.len());
        let name = t[npos + 1..name_end].join(" ").to_ascii_lowercase();
        let value = vpos.map(|v| t[v + 1..].join(" ")).unwrap_or_default();
        self.stop_and_join();
        match name.as_str() {
            "hash" => {
                if let Ok(mb) = value.parse::<usize>() {
                    self.opts.hash_mb = mb.clamp(1, 4096);
                    self.rebuild_shared();
                }
            }
            "threads" => {
                if let Ok(n) = value.parse::<usize>() {
                    self.opts.threads = n.clamp(1, 64);
                }
            }
            "multipv" => {
                if let Ok(n) = value.parse::<usize>() {
                    self.opts.multipv = n.clamp(1, 10);
                }
            }
            "uci_showwdl" => self.opts.show_wdl = value.eq_ignore_ascii_case("true"),
            "uci_analysemode" => self.opts.analyse_mode = value.eq_ignore_ascii_case("true"),
            "move overhead" => {
                if let Ok(n) = value.parse::<u64>() {
                    self.opts.move_overhead_ms = n.min(5000);
                }
            }
            "clear hash" => self.shared.tt.clear(),
            "usennue" => {
                self.use_nnue = !value.eq_ignore_ascii_case("false");
                self.rebuild_shared();
            }
            "evalfile" => {
                // Wert behält Groß-/Kleinschreibung des Pfads.
                self.eval_file = t[vpos.map(|v| v + 1).unwrap_or(t.len())..].join(" ");
                if !self.eval_file.is_empty() && self.eval_file != "<empty>" {
                    self.use_nnue = true; // ausdrücklich gewähltes Netz wird verwendet
                } else {
                    self.eval_file.clear();
                }
                self.rebuild_shared();
            }
            // Versteckte Entwicklungsoptionen (Suchschalter für SPRT-Tests).
            other => {
                if let Ok(v) = value.parse::<i32>() {
                    let _ = self.params.set(other, v);
                }
            }
        }
    }

    fn cmd_position(&mut self, t: &[&str]) {
        let i;
        let mut board;
        if t.first() == Some(&"startpos") {
            board = Board::startpos();
            i = 1;
        } else if t.first() == Some(&"fen") {
            let end = t.iter().position(|&x| x == "moves").unwrap_or(t.len());
            let fen = t[1..end].join(" ");
            match Board::from_fen(&fen) {
                Ok(b) => board = b,
                Err(e) => {
                    out_line(&format!("info string invalid fen: {e}"));
                    return;
                }
            }
            i = end;
        } else {
            return;
        }
        let mut hist = Vec::new();
        if t.get(i) == Some(&"moves") {
            for s in &t[i + 1..] {
                match board.parse_uci_move(s) {
                    Some(m) => {
                        hist.push(board.hash);
                        board = board.make_move(m).expect("legal");
                    }
                    None => {
                        out_line(&format!("info string invalid move {s}"));
                        break;
                    }
                }
            }
        }
        self.board = board;
        self.hist = hist;
    }

    fn cmd_go(&mut self, t: &[&str]) {
        let mut lim = GoLimits::default();
        let mut perft_depth = None;
        let mut i = 0;
        let num = |s: Option<&&str>| s.and_then(|x| x.parse::<u64>().ok());
        while i < t.len() {
            match t[i] {
                "perft" => {
                    perft_depth = num(t.get(i + 1)).map(|d| d as u32);
                    i += 1;
                }
                "movetime" => {
                    lim.movetime = num(t.get(i + 1));
                    i += 1;
                }
                "depth" => {
                    lim.depth = num(t.get(i + 1)).map(|d| d as u32);
                    i += 1;
                }
                "nodes" => {
                    lim.nodes = num(t.get(i + 1));
                    i += 1;
                }
                "mate" => {
                    lim.mate = num(t.get(i + 1)).map(|d| d as u32);
                    i += 1;
                }
                "wtime" => {
                    lim.wtime = num(t.get(i + 1));
                    i += 1;
                }
                "btime" => {
                    lim.btime = num(t.get(i + 1));
                    i += 1;
                }
                "winc" => {
                    lim.winc = num(t.get(i + 1));
                    i += 1;
                }
                "binc" => {
                    lim.binc = num(t.get(i + 1));
                    i += 1;
                }
                "movestogo" => {
                    lim.movestogo = num(t.get(i + 1)).map(|d| d as u32);
                    i += 1;
                }
                "infinite" => lim.infinite = true,
                "ponder" => {}
                "searchmoves" => {
                    let mut j = i + 1;
                    while j < t.len() {
                        match self.board.parse_uci_move(t[j]) {
                            Some(m) => lim.searchmoves.push(m),
                            None => break,
                        }
                        j += 1;
                    }
                    i = j - 1;
                }
                _ => {}
            }
            i += 1;
        }
        if let Some(d) = perft_depth {
            print_perft(&self.board, d);
            return;
        }
        if lim.movetime.is_none()
            && lim.depth.is_none()
            && lim.nodes.is_none()
            && lim.mate.is_none()
            && !lim.uses_clock()
        {
            lim.infinite = true;
        }
        self.shared.stop.store(false, Ordering::SeqCst);
        self.shared.nodes.store(0, Ordering::SeqCst);
        let shared = self.shared.clone();
        let evaltype = self.evaltype_line();
        let params = self.params.clone();
        let board = self.board;
        let hist = self.hist.clone();
        let opts = self.opts.clone();
        let handle = std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(move || {
                out_line(&evaltype);
                let r = crate::search::go_smp(&shared, &params, &board, &hist, &lim, &opts, false);
                if lim.infinite {
                    // `go infinite`: erst auf `stop` antworten (UCI-Spezifikation).
                    while !shared.stop.load(Ordering::SeqCst) {
                        std::thread::sleep(std::time::Duration::from_millis(1));
                    }
                }
                if r.best.is_null() {
                    out_line("bestmove (none)");
                } else {
                    out_line(&format!("bestmove {}", r.best.to_uci()));
                }
            })
            .expect("search thread");
        self.handle = Some(handle);
    }
}

