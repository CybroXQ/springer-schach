//! UCI-Integrationstest (Geruest Agent 4, Eigentuemer Agent 6).
//! Startet die Binary und prueft den minimalen Dialog uci/isready/quit.

use std::io::Write;
use std::process::{Command, Stdio};

#[test]
fn uci_handshake_and_quit() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_springer"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("engine binary must start");
    child
        .stdin
        .as_mut()
        .expect("stdin")
        .write_all(b"uci\nisready\nunknowncommand foo\nquit\n")
        .expect("write commands");
    let output = child
        .wait_with_output()
        .expect("engine must exit after quit");
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "exit status: {:?}", output.status);
    assert!(
        text.lines().any(|l| l.starts_with("id name Springer")),
        "{text}"
    );
    assert!(text.lines().any(|l| l.starts_with("id author ")), "{text}");
    assert!(text.lines().any(|l| l == "uciok"), "{text}");
    assert!(text.lines().any(|l| l == "readyok"), "{text}");
}
