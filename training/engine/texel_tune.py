#!/usr/bin/env python3
"""Texel-Tuning der klassischen Bewertung (Stufe 8).

Eingabe: .bin aus `springer tunedump` (Merkmalsvektoren, Daten nur aus unserem Selbstspiel).
Modell: eval = (phase*mg + (24-phase)*eg)/24, mg/eg linear in den Parametern.
Verlust: mittlerer quadratischer Fehler zwischen Ergebnis und sigmoid(K*eval/400).
K wird einmal gefittet und dann fest gehalten. Optimierer: Adam (voller Batch, GPU/CPU).
Ausgabe: engine/src/eval_params.rs (generiert).

  python training/engine/texel_tune.py daten.bin --iters 600 --out-id v1-t1
"""
import argparse
import struct
import sys
from pathlib import Path

import numpy as np
import torch

sys.path.insert(0, str(Path(__file__).parent))
from layout import ROOT, parse_layout, write_params


def load_bin(path):
    raw = np.fromfile(path, dtype=np.uint8)
    n, npar = struct.unpack("<II", raw[:8].tobytes())
    o = 8
    res = raw[o:o + 4 * n].view("<f4"); o += 4 * n
    score = raw[o:o + 2 * n].view("<i2"); o += 2 * n
    phase = raw[o:o + n]; o += n
    nnz = raw[o:o + 2 * n].view("<u2").astype(np.int64); o += 2 * n
    tot = int(nnz.sum())
    idx = raw[o:o + 2 * tot].view("<u2").astype(np.int64); o += 2 * tot
    coef = raw[o:o + 2 * tot].view("<i2").astype(np.float32)
    return n, npar, res.copy(), score.copy(), phase.copy(), nnz, idx, coef


def read_current_params(npar):
    """Aktuelle Parameter aus eval_params.rs lesen."""
    import re
    txt = (ROOT / "engine/src/eval_params.rs").read_text(encoding="utf-8")
    body = txt.split("pub const PARAMS:")[-1]
    vals = [int(y) for pair in re.findall(r"\[(-?\d+), (-?\d+)\]", body) for y in pair]
    arr = np.array(vals, dtype=np.float32).reshape(-1, 2)
    assert arr.shape[0] == npar, (arr.shape, npar)
    return arr


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("data")
    ap.add_argument("--iters", type=int, default=500)
    ap.add_argument("--lr", type=float, default=1.5)
    ap.add_argument("--val", type=float, default=0.1)
    ap.add_argument("--out-id", default="v1-tuned")
    ap.add_argument("--dry", action="store_true", help="eval_params.rs nicht schreiben")
    ap.add_argument("--max", type=int, default=0)
    a = ap.parse_args()
    dev = torch.device("cuda" if torch.cuda.is_available() else "cpu")
    print("Geraet:", dev)
    n, npar, res, score, phase, nnz, idx, coef = load_bin(a.data)
    layout = parse_layout()
    assert npar == layout["N_PARAMS"], "Layout passt nicht zu den Daten"
    if a.max and a.max < n:
        n2 = a.max
        tot = int(nnz[:n2].sum())
        res, score, phase, nnz, idx, coef = res[:n2], score[:n2], phase[:n2], nnz[:n2], idx[:tot], coef[:tot]
        n = n2
    print("Stellungen:", n, "Merkmale:", len(idx))
    rng = np.random.default_rng(1)
    is_val = rng.random(n) < a.val
    offs = np.concatenate([[0], np.cumsum(nnz)])
    pos_of = np.repeat(np.arange(n), nnz)

    def build(mask):
        keep = mask[pos_of]
        rows = np.cumsum(mask) - 1
        r = rows[pos_of[keep]]
        m = int(mask.sum())
        crow = np.concatenate([[0], np.cumsum(np.bincount(r, minlength=m))])
        X = torch.sparse_csr_tensor(torch.from_numpy(crow).to(dev), torch.from_numpy(idx[keep]).to(dev),
                                    torch.from_numpy(coef[keep]).to(dev), size=(m, npar), dtype=torch.float32)
        # transponiert (npar x m) für den Gradienten
        ii = torch.from_numpy(idx[keep]).to(dev)
        jj = torch.from_numpy(r).to(dev)
        vv = torch.from_numpy(coef[keep]).to(dev)
        XT = torch.sparse_coo_tensor(torch.stack([ii, jj]), vv, size=(npar, m)).coalesce().to_sparse_csr()
        return X, XT, torch.from_numpy(res[mask]).to(dev), torch.from_numpy(phase[mask].astype(np.float32)).to(dev)

    Xt, XTt, Rt, Pt = build(~is_val)
    Xv, XTv, Rv, Pv = build(is_val)
    cur = read_current_params(npar)
    theta = torch.tensor(cur, device=dev, dtype=torch.float32).clone()  # (npar, 2)

    def evalx(X, P, th):
        mg = torch.mv(X, th[:, 0])
        eg = torch.mv(X, th[:, 1])
        return (mg * P + eg * (24 - P)) / 24.0

    # K fitten (grobes Raster + Verfeinerung)
    def err(K, X, P, R, th):
        s = evalx(X, P, th)
        return torch.mean((R - torch.sigmoid(K * s / 400.0 * 2.302585)) ** 2).item()

    best = min(((err(k, Xt, Pt, Rt, theta), k) for k in np.arange(0.2, 3.01, 0.05)))
    K = float(best[1])
    for k in np.arange(K - 0.05, K + 0.05, 0.005):
        e = err(k, Xt, Pt, Rt, theta)
        if e < best[0]:
            best = (e, k)
    K = float(best[1])
    print(f"K = {K:.3f}, Start-Fehler train {best[0]:.6f}, val {err(K, Xv, Pv, Rv, theta):.6f}")

    th = theta.clone().requires_grad_(False)
    m = torch.zeros_like(th)
    v = torch.zeros_like(th)
    b1, b2, eps = 0.9, 0.999, 1e-8
    c = K * 2.302585 / 400.0
    mtrain = Xt.shape[0]
    for it in range(1, a.iters + 1):
        s = evalx(Xt, Pt, th)
        sg = torch.sigmoid(c * s)
        g_s = (-2.0 * (Rt - sg) * sg * (1 - sg) * c) / mtrain       # dE/ds
        g_mg = torch.mv(XTt, g_s * Pt / 24.0)
        g_eg = torch.mv(XTt, g_s * (24 - Pt) / 24.0)
        g = torch.stack([g_mg, g_eg], dim=1)
        m = b1 * m + (1 - b1) * g
        v = b2 * v + (1 - b2) * g * g
        mh = m / (1 - b1 ** it)
        vh = v / (1 - b2 ** it)
        lr = a.lr * (0.3 + 0.7 * (1 - it / a.iters))
        th = th - lr * mh / (vh.sqrt() + eps)
        if it % 25 == 0 or it == a.iters:
            print(f"iter {it}: train {err(K, Xt, Pt, Rt, th):.6f} val {err(K, Xv, Pv, Rv, th):.6f}", flush=True)
    out = np.rint(th.cpu().numpy()).astype(int)
    print("Fertig. Fehler val nach Rundung:", err(K, Xv, Pv, Rv, torch.tensor(out, dtype=torch.float32, device=dev)))
    if not a.dry:
        write_params(ROOT / "engine/src/eval_params.rs", [tuple(x) for x in out], a.out_id)
        print("eval_params.rs geschrieben (ID", a.out_id, ")")


if __name__ == "__main__":
    main()
