#!/usr/bin/env python3
"""NNUE-Training (Stufe 9): (768 -> H) x2 -> 1, SCReLU, PyTorch (CUDA, sonst CPU).

Daten: Ausgabe von `springer nnuedump` (68 Byte je Stellung) aus eigenem Selbstspiel.
Ziel: t = lam * sigmoid(score_stm/400) + (1-lam) * ergebnis_stm ; Verlust MSE(sigmoid(out), t).
Export im eigenen Format (siehe engine/src/nnue.rs): quantisiert QA=255, QB=64, SCALE=400.

  python training/engine/train_nnue.py daten.bin --epochs 30 --out engine/nets/netz1.nnue
Mehrere Dateien: daten1.bin,daten2.bin
"""
import argparse
import hashlib
import struct
import time
from pathlib import Path

import numpy as np
import torch
import torch.nn as nn
import torch.nn.functional as F

HIDDEN = 256
QA, QB, SCALE = 255, 64, 400
REC = np.dtype([("idx", "<u2", (32,)), ("stm", "u1"), ("res", "u1"), ("score", "<i2")])


class Net(nn.Module):
    def __init__(self, h=HIDDEN):
        super().__init__()
        self.ft = nn.Embedding(769, h, padding_idx=768)
        self.ft_b = nn.Parameter(torch.zeros(h))
        self.out = nn.Linear(2 * h, 1)
        nn.init.normal_(self.ft.weight, 0.0, 0.05)
        with torch.no_grad():
            self.ft.weight[768].zero_()
            self.out.weight.mul_(0.2)

    qat = False

    @staticmethod
    def fq(w, scale):
        # Fake-Quantisierung mit Straight-Through-Schaetzer
        return w + ((w * scale).round() / scale - w).detach()

    def accum(self, idx):
        if self.qat:
            return F.embedding(idx, self.fq(self.ft.weight, QA)).sum(dim=1) + self.fq(self.ft_b, QA)
        return self.ft(idx).sum(dim=1) + self.ft_b

    def forward(self, idx_w, idx_b, stm):
        aw = self.accum(idx_w)
        ab = self.accum(idx_b)
        us = torch.where(stm[:, None] == 0, aw, ab)
        them = torch.where(stm[:, None] == 0, ab, aw)
        x = torch.cat([us.clamp(0, 1) ** 2, them.clamp(0, 1) ** 2], dim=1)
        if self.qat:
            return (x @ self.fq(self.out.weight, QB).t()).squeeze(1) + self.fq(self.out.bias, QA * QB)
        return self.out(x).squeeze(1)


def black_view(idx):
    """Weiß-Sicht-Index -> Schwarz-Sicht-Index (Farbe tauschen, Feld spiegeln); 768 bleibt."""
    pad = idx == 768
    f = idx % 64
    pt = (idx // 64) % 6
    rel = idx // 384
    out = ((1 - rel) * 6 + pt) * 64 + (f ^ 56)
    return torch.where(pad, torch.full_like(idx, 768), out)


def load(paths):
    arrs = [np.fromfile(p, dtype=REC) for p in paths.split(",")]
    return np.concatenate(arrs)


def quantize_export(net, path):
    h = net.ft.weight.shape[1]
    ftw = (net.ft.weight[:768].detach().cpu().numpy() * QA).round().clip(-32767, 32767).astype("<i2")
    ftb = (net.ft_b.detach().cpu().numpy() * QA).round().clip(-32767, 32767).astype("<i2")
    ow = (net.out.weight.detach().cpu().numpy().reshape(-1) * QB).round().clip(-32767, 32767).astype("<i2")
    ob = int(round(float(net.out.bias.detach().cpu()) * QA * QB))
    body = ftw.tobytes() + ftb.tobytes() + ow.tobytes() + struct.pack("<i", ob)
    header = b"SPRNNUE1" + struct.pack("<5I", 1, h, QA, QB, SCALE) + hashlib.sha256(body).digest()
    Path(path).parent.mkdir(parents=True, exist_ok=True)
    Path(path).write_bytes(header + body)
    return hashlib.sha256(body).hexdigest()[:12]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("data")
    ap.add_argument("--epochs", type=int, default=30)
    ap.add_argument("--batch", type=int, default=16384)
    ap.add_argument("--lr", type=float, default=1e-3)
    ap.add_argument("--lam", type=float, default=0.75)
    ap.add_argument("--val", type=float, default=0.02)
    ap.add_argument("--out", default="engine/nets/netz.nnue")
    ap.add_argument("--qat", action="store_true", help="quantisierungsbewusstes Training (Fake-Quant)")
    ap.add_argument("--init", default=None, help="vorheriges Torch-Netz (.pt) weitertrainieren")
    a = ap.parse_args()
    dev = torch.device("cuda" if torch.cuda.is_available() else "cpu")
    data = load(a.data)
    n = len(data)
    print("Stellungen:", n, "Geraet:", dev, flush=True)
    idx_w = torch.from_numpy(data["idx"].astype(np.int64)).to(dev)
    stm = torch.from_numpy(data["stm"].astype(np.int64)).to(dev)
    res_w = torch.from_numpy(data["res"].astype(np.float32) / 2.0).to(dev)
    score_w = torch.from_numpy(data["score"].astype(np.float32)).to(dev)
    sign = torch.where(stm == 0, 1.0, -1.0)
    score_stm = score_w * sign
    res_stm = torch.where(stm == 0, res_w, 1.0 - res_w)
    target = a.lam * torch.sigmoid(score_stm / SCALE) + (1 - a.lam) * res_stm
    g = torch.Generator().manual_seed(7)
    perm = torch.randperm(n, generator=g).to(dev)
    nval = max(1, int(n * a.val))
    val_ids, train_ids = perm[:nval], perm[nval:]
    net = Net().to(dev)
    if a.init:
        net.load_state_dict(torch.load(a.init, map_location=dev))
    net.qat = a.qat
    opt = torch.optim.AdamW(net.parameters(), lr=a.lr, weight_decay=0.0)
    steps_per_epoch = (len(train_ids) + a.batch - 1) // a.batch
    sched = torch.optim.lr_scheduler.CosineAnnealingLR(opt, T_max=a.epochs * steps_per_epoch, eta_min=a.lr * 0.02)

    def batch_out(ids):
        iw = idx_w[ids]
        ib = black_view(iw)
        return net(iw, ib, stm[ids])

    def val_loss():
        net.eval()
        tot = 0.0
        with torch.no_grad():
            for i in range(0, nval, 65536):
                ids = val_ids[i:i + 65536]
                tot += F.mse_loss(torch.sigmoid(batch_out(ids)), target[ids], reduction="sum").item()
        net.train()
        return tot / nval

    t0 = time.time()
    for ep in range(1, a.epochs + 1):
        sh = train_ids[torch.randperm(len(train_ids), device=dev)]
        tot = 0.0
        for i in range(0, len(sh), a.batch):
            ids = sh[i:i + a.batch]
            loss = F.mse_loss(torch.sigmoid(batch_out(ids)), target[ids])
            opt.zero_grad(set_to_none=True)
            loss.backward()
            opt.step()
            sched.step()
            with torch.no_grad():  # Wertebereich für die i16-Quantisierung
                net.ft.weight.clamp_(-1.9, 1.9)
                net.ft_b.clamp_(-1.9, 1.9)
                net.out.weight.clamp_(-1.9, 1.9)
                net.ft.weight[768].zero_()
            tot += loss.item() * len(ids)
        print(f"Epoche {ep}/{a.epochs}: train {tot / len(sh):.5f} val {val_loss():.5f} ({time.time() - t0:.0f}s)", flush=True)
    Path(a.out).parent.mkdir(parents=True, exist_ok=True)
    if a.qat:  # float-Modell = quantisiertes Netz (Gewichte auf das Raster runden)
        with torch.no_grad():
            net.ft.weight.copy_((net.ft.weight * QA).round() / QA)
            net.ft_b.copy_((net.ft_b * QA).round() / QA)
            net.out.weight.copy_((net.out.weight * QB).round() / QB)
            net.out.bias.copy_((net.out.bias * QA * QB).round() / (QA * QB))
    torch.save(net.state_dict(), Path(a.out).with_suffix(".pt"))
    sha = quantize_export(net, a.out)
    print("Netz geschrieben:", a.out, "sha256[:12] =", sha)


if __name__ == "__main__":
    main()
