"""Erzeugt die Startparameter (PeSTO + Handwerte) und schreibt engine/src/eval_params.rs."""
import re, sys
sys.path.insert(0, str(__import__("pathlib").Path(__file__).parent))
from layout import parse_layout, write_params, ROOT

L = parse_layout()
src = (ROOT / "training/engine/pesto_start.rs.txt").read_text(encoding="utf-8")

def arr(name):
    m = re.search(r"pub const " + name + r": \[i32; \d+\] = \[(.*?)\];", src, re.S)
    return [int(x) for x in re.findall(r"-?\d+", m.group(1))]

mgv, egv = arr("MG_VALUE"), arr("EG_VALUE")
names = ["PAWN", "KNIGHT", "BISHOP", "ROOK", "QUEEN", "KING"]
P = [[0, 0] for _ in range(L["N_PARAMS"])]
for pt in range(5):
    P[L["MAT"] + pt] = [mgv[pt], egv[pt]]
for pt, n in enumerate(names):
    mg, eg = arr("MG_" + n), arr("EG_" + n)
    for rs in range(64):
        P[L["PST"] + pt * 64 + rs] = [mg[rs ^ 56], eg[rs ^ 56]]
for i in range(9):  P[L["MOB_N"] + i] = [4 * (i - 4), 4 * (i - 4)]
for i in range(14): P[L["MOB_B"] + i] = [3 * (i - 6), 4 * (i - 6)]
for i in range(15): P[L["MOB_R"] + i] = [2 * (i - 7), 4 * (i - 7)]
for i in range(28): P[L["MOB_Q"] + i] = [1 * (i - 13), 2 * (i - 13)]
for r, (a, b) in enumerate([(0, 0), (2, 5), (5, 10), (10, 20), (20, 40), (35, 70), (60, 110), (0, 0)]):
    P[L["PASSED"] + r] = [a, b]
for r in range(8): P[L["PASSED_FREE"] + r] = [2 * r, 4 * r]
for r in range(8): P[L["CONNECTED"] + r] = [r * 2, r * 2]
P[L["DOUBLED"]] = [-10, -20]; P[L["ISOLATED"]] = [-8, -12]; P[L["BACKWARD"]] = [-6, -8]
P[L["BISHOP_PAIR"]] = [25, 45]; P[L["ROOK_OPEN"]] = [25, 10]; P[L["ROOK_SEMI"]] = [12, 8]
P[L["ROOK_7TH"]] = [15, 25]; P[L["OUTPOST_N"]] = [20, 10]
P[L["SHIELD_NEAR"]] = [12, 0]; P[L["SHIELD_FAR"]] = [6, 0]; P[L["KING_OPEN"]] = [-15, 0]
for i, v in enumerate([3, 3, 4, 6]): P[L["KING_ATT"] + i] = [v, 0]
P[L["THREAT_PAWN"]] = [30, 20]; P[L["THREAT_PAWN"] + 1] = [40, 25]; P[L["THREAT_PAWN"] + 2] = [50, 30]
P[L["TEMPO"]] = [15, 5]
write_params(ROOT / "engine/src/eval_params.rs", P, "v1-init")
print("geschrieben:", len(P), "Parameter")
