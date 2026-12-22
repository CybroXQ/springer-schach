"""Layout-Parser: liest die Parameter-Offsets aus engine/src/eval.rs (einzige Quelle der Wahrheit)."""
import ast
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

def _arith(node, env):
    """Sicherer Auswerter fuer ganzzahlige Konstantenausdruecke (nur + - * // und Namen aus env)."""
    if isinstance(node, ast.Constant) and isinstance(node.value, int):
        return node.value
    if isinstance(node, ast.Name):
        return env[node.id]
    if isinstance(node, ast.BinOp):
        a, b = _arith(node.left, env), _arith(node.right, env)
        if isinstance(node.op, ast.Add):
            return a + b
        if isinstance(node.op, ast.Sub):
            return a - b
        if isinstance(node.op, ast.Mult):
            return a * b
        if isinstance(node.op, (ast.FloorDiv, ast.Div)):
            return a // b
    raise ValueError("nicht unterstuetzter Ausdruck: " + ast.dump(node))


def parse_layout():
    src = (ROOT / "engine/src/eval.rs").read_text(encoding="utf-8")
    env = {}
    for m in re.finditer(r"pub const (\w+): usize = ([^;]+);", src):
        name, expr = m.group(1), m.group(2).strip()
        # Fehler werden bewusst NICHT verschluckt: ein unlesbares Layout wuerde falsche Parameter schreiben.
        env[name] = _arith(ast.parse(expr, mode="eval").body, env)
    return env

def write_params(path, params, pid):
    """params: Liste (mg, eg) je Parameter. Schreibt engine/src/eval_params.rs."""
    lines = ["//! Bewertungsparameter (GENERIERT von training/engine/*.py – nicht von Hand editieren).",
             "//! Startwerte Material/Feldtabellen: PeSTO (R. Friederich, CPW, CC BY-SA 3.0), danach Texel-getunt.",
             "",
             f'pub const PARAMS_ID: &str = "{pid}";',
             "",
             f"pub const PARAMS: [[i32; 2]; {len(params)}] = ["]
    for i in range(0, len(params), 8):
        lines.append("    " + " ".join(f"[{int(a)}, {int(b)}]," for a, b in params[i:i + 8]))
    lines.append("];")
    Path(path).write_text("\n".join(lines) + "\n", encoding="utf-8")
