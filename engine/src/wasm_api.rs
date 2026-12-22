//! WebAssembly-Schnittstelle (nur `wasm32`): reine `extern "C"`-Exporte, keine zusätzlichen Crates.
//!
//! Ablauf im JS-Lader (siehe `engine/wasm/springer.js`):
//! 1. Import `env.sp_now_ms` bereitstellen (`performance.now()`), Modul instanziieren.
//! 2. `sp_init(hash_mb)`.
//! 3. Texte übergeben: `p = sp_alloc(n)`, Bytes in den Speicher schreiben, `sp_set_position(fen_p, fen_n, mv_p, mv_n)`;
//!    leeres FEN = Grundstellung, `moves` = UCI-Züge getrennt durch Leerzeichen.
//! 4. `n = sp_go(movetime_ms, multipv, depth)`, Ergebnis-JSON bei `sp_result_ptr()` (n Bytes, UTF-8).
//!
//! Die Suche läuft ohne Threads auf dem aufrufenden Thread (im Browser in einem Web-Worker aufrufen).

use crate::board::Board;
use crate::search::{EngineOptions, Params, SearchResult, Shared, go_smp, score_to_uci};
use crate::time::GoLimits;
use std::sync::{Arc, Mutex};

struct State {
    board: Board,
    hist: Vec<u64>,
    shared: Arc<Shared>,
    params: Params,
    out: Vec<u8>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    let mut g = STATE.lock().ok()?;
    g.as_mut().map(f)
}

/// Speicher für Textübergabe vom JS reservieren.
#[unsafe(no_mangle)]
pub extern "C" fn sp_alloc(n: usize) -> *mut u8 {
    let mut v: Vec<u8> = Vec::with_capacity(n.max(1));
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// Mit `sp_alloc` reservierten Speicher wieder freigeben.
///
/// # Safety
/// `p` und `n` müssen exakt einem früheren `sp_alloc(n)`-Aufruf entsprechen.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sp_free(p: *mut u8, n: usize) {
    // SAFETY: laut Vertrag stammt (p, n) aus `sp_alloc` (Kapazität n.max(1), Länge 0).
    drop(unsafe { Vec::from_raw_parts(p, 0, n.max(1)) });
}

/// # Safety
/// `p` muss auf `n` gültige, initialisierte Bytes zeigen (Puffer aus `sp_alloc`, vom Aufrufer beschrieben).
unsafe fn text(p: *const u8, n: usize) -> String {
    if p.is_null() || n == 0 {
        return String::new();
    }
    // SAFETY: laut Vertrag der Funktion zeigt `p` auf `n` gültige Bytes.
    let s = unsafe { std::slice::from_raw_parts(p, n) };
    String::from_utf8_lossy(s).into_owned()
}

/// Engine initialisieren (Hash in MB, eingebettetes Netz laden). Gibt 1 zurück, wenn ein Netz aktiv ist.
#[unsafe(no_mangle)]
pub extern "C" fn sp_init(hash_mb: u32) -> u32 {
    // Standard wie auf dem Desktop: klassische Bewertung (NNUE nur per `sp_set_nnue(1)`).
    let net = None;
    let has = crate::uci::load_net("").is_some() as u32; // 1 = eingebettetes Netz vorhanden
    let st = State {
        board: Board::startpos(),
        hist: Vec::new(),
        shared: Arc::new(Shared::with_net(hash_mb.clamp(1, 256) as usize, net)),
        params: crate::uci::default_params(),
        out: Vec::new(),
    };
    if let Ok(mut g) = STATE.lock() {
        *g = Some(st);
    }
    has
}

/// Stellung setzen. Rückgabe 0 = ok, 1 = FEN ungültig, 2 = Zug ungültig (Stellung bis dahin gesetzt), 3 = nicht initialisiert.
///
/// # Safety
/// `fen_p`/`mv_p` müssen auf je `fen_n`/`mv_n` gültige Bytes zeigen (Puffer aus `sp_alloc`) oder null sein.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sp_set_position(fen_p: *const u8, fen_n: usize, mv_p: *const u8, mv_n: usize) -> u32 {
    // SAFETY: Aufrufvertrag der Exporte: JS übergibt mit `sp_alloc` reservierte, beschriebene Puffer.
    let fen = unsafe { text(fen_p, fen_n) };
    let moves = unsafe { text(mv_p, mv_n) };
    with_state(|st| {
        let mut board = if fen.trim().is_empty() {
            Board::startpos()
        } else {
            match Board::from_fen(fen.trim()) {
                Ok(b) => b,
                Err(_) => return 1,
            }
        };
        let mut hist = Vec::new();
        let mut rc = 0;
        for s in moves.split_whitespace() {
            match board.parse_uci_move(s).and_then(|m| board.make_move(m).map(|nb| (m, nb))) {
                Some((_, nb)) => {
                    hist.push(board.hash);
                    board = nb;
                }
                None => {
                    rc = 2;
                    break;
                }
            }
        }
        st.board = board;
        st.hist = hist;
        rc
    })
    .unwrap_or(3)
}

/// NNUE ein-/ausschalten (1 = eingebettetes Netz, 0 = klassisch). Gibt 1 zurück, wenn NNUE aktiv ist.
#[unsafe(no_mangle)]
pub extern "C" fn sp_set_nnue(on: u32) -> u32 {
    with_state(|st| {
        let net = if on != 0 { crate::uci::load_net("") } else { None };
        let active = net.is_some() as u32;
        st.shared = Arc::new(Shared::with_net(16, net));
        active
    })
    .unwrap_or(0)
}

/// Neue Partie: Hash-Tabelle leeren.
#[unsafe(no_mangle)]
pub extern "C" fn sp_new_game() {
    with_state(|st| st.shared.tt.clear());
}

fn json(r: &SearchResult, ms: u64) -> String {
    let mut s = format!(
        "{{\"best\":\"{}\",\"depth\":{},\"nodes\":{},\"ms\":{},\"lines\":[",
        if r.best == crate::types::Move::NULL { "(none)".to_string() } else { r.best.to_uci() },
        r.depth,
        r.nodes,
        ms
    );
    for (i, l) in r.lines.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        let sc = score_to_uci(l.score); // "cp 15" oder "mate 3"
        let mut it = sc.split(' ');
        let (kind, val) = (it.next().unwrap_or("cp"), it.next().unwrap_or("0"));
        s.push_str(&format!(
            "{{\"multipv\":{},\"depth\":{},\"seldepth\":{},\"score\":{{\"{}\":{}}},\"pv\":[",
            i + 1,
            l.depth,
            l.seldepth,
            kind,
            val
        ));
        for (j, m) in l.pv.iter().enumerate() {
            if j > 0 {
                s.push(',');
            }
            s.push_str(&format!("\"{}\"", m.to_uci()));
        }
        s.push_str("]}");
    }
    s.push_str("]}");
    s
}

/// Suche starten. `movetime_ms` = 0 → nur Tiefenlimit; `depth` = 0 → kein Tiefenlimit (dann braucht es movetime).
/// Rückgabe: Länge des JSON-Ergebnisses (siehe `sp_result_ptr`), 0 bei Fehler.
#[unsafe(no_mangle)]
pub extern "C" fn sp_go(movetime_ms: u32, multipv: u32, depth: u32) -> usize {
    with_state(|st| {
        let mut lim = GoLimits::default();
        if movetime_ms > 0 {
            lim.movetime = Some(movetime_ms as u64);
        }
        if depth > 0 {
            lim.depth = Some(depth);
        }
        if movetime_ms == 0 && depth == 0 {
            lim.depth = Some(12);
        }
        let opts = EngineOptions {
            hash_mb: 16,
            threads: 1,
            multipv: multipv.clamp(1, 10) as usize,
            show_wdl: false,
            move_overhead_ms: 0,
            analyse_mode: true,
        };
        st.shared.stop.store(false, std::sync::atomic::Ordering::SeqCst);
        let t0 = crate::time::Stamp::now();
        let r = go_smp(&st.shared, &st.params, &st.board, &st.hist, &lim, &opts, true);
        let ms = t0.elapsed().as_millis() as u64;
        st.out = json(&r, ms).into_bytes();
        st.out.len()
    })
    .unwrap_or(0)
}

/// Zeiger auf das UTF-8-JSON des letzten `sp_go`.
#[unsafe(no_mangle)]
pub extern "C" fn sp_result_ptr() -> *const u8 {
    with_state(|st| st.out.as_ptr()).unwrap_or(std::ptr::null())
}
