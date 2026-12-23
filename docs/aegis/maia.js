// Inference for the Maia-1 networks (CSSLab/maia-chess, GPL-3.0): Leela "classical 112 plane" input,
// 6 residual blocks of 64 filters with squeeze-and-excitation, convolutional policy head. No search.
// SPDX-License-Identifier: GPL-3.0-or-later
//   const net = Maia.load(unzippedBytes);
//   const moves = net.policy(fens, legalUci)   // fens: current position first, then earlier ones; -> [{uci, p}] best first
(function (root, factory) {
  if (typeof module === "object" && module.exports) module.exports = factory();
  else root.Maia = factory();
})(typeof self !== "undefined" ? self : this, function () {
  function fields(b) {
    const out = [];
    let p = 0;
    const varint = () => {
      let r = 0, s = 1, x;
      do {
        x = b[p++];
        r += (x & 127) * s;
        s *= 128;
      } while (x & 128);
      return r;
    };
    while (p < b.length) {
      const key = varint(), no = Math.floor(key / 8), wt = key % 8;
      if (wt === 0) out.push([no, varint()]);
      else if (wt === 2) {
        const n = varint();
        out.push([no, b.subarray(p, p + n)]);
        p += n;
      } else if (wt === 5) p += 4;
      else p += 8;
    }
    return out;
  }
  const get = (msg, no) => {
    const f = msg.find(([n]) => n === no);
    return f ? f[1] : null;
  };
  // Layer {1: min, 2: max (float32), 3: uint16 values}
  function layer(bytes) {
    if (!bytes) return null;
    let p = 0, min = 0, max = 0, raw = null;
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    while (p < bytes.length) {
      const key = bytes[p++];
      if (key === 0x0d || key === 0x15) {
        if (key === 0x0d) min = view.getFloat32(p, true);
        else max = view.getFloat32(p, true);
        p += 4;
      } else {
        let n = 0, s = 1, x;
        do {
          x = bytes[p++];
          n += (x & 127) * s;
          s *= 128;
        } while (x & 128);
        raw = bytes.subarray(p, p + n);
        p += n;
      }
    }
    const out = new Float32Array(raw.length / 2);
    for (let i = 0; i < out.length; i++) {
      const t = (raw[2 * i] | (raw[2 * i + 1] << 8)) / 65535;
      out[i] = min * (1 - t) + max * t;
    }
    return out;
  }

  // convolution block with batch normalisation folded into weights and biases
  function convBlock(bytes) {
    const m = fields(bytes);
    const w = layer(get(m, 1));
    let b = layer(get(m, 2));
    const means = layer(get(m, 3));
    if (means) {
      const vars = layer(get(m, 4)), gammas = layer(get(m, 5)), betas = layer(get(m, 6));
      const out = means.length, per = w.length / out;
      b = new Float32Array(out);
      for (let o = 0; o < out; o++) {
        const g = (gammas ? gammas[o] : 1) / Math.sqrt(vars[o] + 1e-5);
        for (let i = 0; i < per; i++) w[o * per + i] *= g;
        b[o] = (betas ? betas[o] : 0) - g * means[o];
      }
    }
    return { w, b };
  }

  const pad = new Float32Array(112 * 100); // input planes with a zero border
  function conv({ w, b }, x, nIn, nOut, size) {
    const out = new Float32Array(nOut * 64);
    if (size === 1) throw new Error("not used");
    pad.fill(0, 0, nIn * 100);
    for (let i = 0; i < nIn; i++)
      for (let r = 0; r < 8; r++) for (let f = 0; f < 8; f++) pad[i * 100 + (r + 1) * 10 + f + 1] = x[i * 64 + r * 8 + f];
    let wi = 0;
    for (let o = 0; o < nOut; o++) {
      const base = o * 64;
      out.fill(b[o], base, base + 64);
      for (let i = 0; i < nIn; i++) {
        for (let k = 0; k < 9; k++) {
          const weight = w[wi++];
          if (weight === 0) continue;
          let p = i * 100 + 10 * ((k / 3) | 0) + (k % 3);
          let q = base;
          for (let r = 0; r < 8; r++, p += 10, q += 8) {
            out[q] += weight * pad[p];
            out[q + 1] += weight * pad[p + 1];
            out[q + 2] += weight * pad[p + 2];
            out[q + 3] += weight * pad[p + 3];
            out[q + 4] += weight * pad[p + 4];
            out[q + 5] += weight * pad[p + 5];
            out[q + 6] += weight * pad[p + 6];
            out[q + 7] += weight * pad[p + 7];
          }
        }
      }
    }
    return out;
  }
  const relu = (x) => {
    for (let i = 0; i < x.length; i++) if (x[i] < 0) x[i] = 0;
    return x;
  };

  // one residual block: conv, conv, squeeze-and-excitation (scale and shift per channel), add, relu
  function residual(block, x) {
    const h = conv(block.conv2, relu(conv(block.conv1, x, 64, 64, 3)), 64, 64, 3);
    const { w1, b1, w2, b2 } = block.se;
    const pooled = new Float32Array(64);
    for (let c = 0; c < 64; c++) {
      let s = 0;
      for (let i = 0; i < 64; i++) s += h[c * 64 + i];
      pooled[c] = s / 64;
    }
    const mid = new Float32Array(b1.length);
    for (let j = 0; j < mid.length; j++) {
      let s = b1[j];
      for (let c = 0; c < 64; c++) s += w1[j * 64 + c] * pooled[c];
      mid[j] = s > 0 ? s : 0;
    }
    const excite = new Float32Array(128);
    for (let k = 0; k < 128; k++) {
      let s = b2[k];
      for (let j = 0; j < mid.length; j++) s += w2[k * mid.length + j] * mid[j];
      excite[k] = s;
    }
    for (let c = 0; c < 64; c++) {
      const gamma = 1 / (1 + Math.exp(-excite[c])), beta = excite[c + 64];
      for (let i = c * 64; i < c * 64 + 64; i++) {
        const v = gamma * h[i] + beta + x[i];
        h[i] = v > 0 ? v : 0;
      }
    }
    return h;
  }

  const PIECES = "pnbrqk";
  function board(fen) {
    const out = [];
    const rows = fen.split(" ")[0].split("/");
    for (let r = 0; r < 8; r++) {
      let f = 0;
      for (const ch of rows[r]) {
        if (ch >= "1" && ch <= "8") f += Number(ch);
        else out.push({ sq: (7 - r) * 8 + f++, white: ch === ch.toUpperCase(), type: PIECES.indexOf(ch.toLowerCase()) });
      }
    }
    return out;
  }

  // 8 positions x (6 own + 6 opponent pieces + repeated) + 8 constant planes, seen from the side to move
  function encode(fens) {
    const x = new Float32Array(112 * 64);
    const [, turn, castle = "-", , half = "0"] = fens[0].split(" ");
    const black = turn === "b";
    const keys = fens.map((f) => f.split(" ").slice(0, 3).join(" "));
    for (let h = 0; h < Math.min(8, fens.length); h++) {
      for (const { sq, white, type } of board(fens[h])) {
        const own = white !== black;
        x[(h * 13 + (own ? 0 : 6) + type) * 64 + (black ? sq ^ 56 : sq)] = 1;
      }
      if (keys.indexOf(keys[h], h + 1) >= 0) x.fill(1, (h * 13 + 12) * 64, (h * 13 + 13) * 64);
    }
    const rights = [black ? "q" : "Q", black ? "k" : "K", black ? "Q" : "q", black ? "K" : "k"];
    rights.forEach((c, i) => {
      if (castle.includes(c)) x.fill(1, (104 + i) * 64, (105 + i) * 64);
    });
    if (black) x.fill(1, 108 * 64, 109 * 64);
    x.fill(Number(half) / 99, 109 * 64, 110 * 64);
    x.fill(1, 111 * 64, 112 * 64);
    return x;
  }

  // Index of a move in the 73 policy planes: 56 queen-like moves, 8 knight moves, 9 under-/marked promotions.
  const QUEEN = [[0, 1], [1, 1], [1, 0], [1, -1], [0, -1], [-1, -1], [-1, 0], [-1, 1]];
  const KNIGHT = [[1, 2], [2, 1], [2, -1], [1, -2], [-1, -2], [-2, -1], [-2, 1], [-1, 2]];
  function moveIndex(uci, black, castling) {
    const f0 = uci.charCodeAt(0) - 97, f1 = uci.charCodeAt(2) - 97;
    let r0 = uci.charCodeAt(1) - 49, r1 = uci.charCodeAt(3) - 49;
    if (black) {
      r0 = 7 - r0;
      r1 = 7 - r1;
    }
    let df = f1 - f0;
    const dr = r1 - r0;
    if (castling) df = df > 0 ? 3 : -4; // Leela writes castling as "king takes own rook"
    let plane;
    const promo = uci[4];
    if (promo && promo !== "n") plane = 64 + (df + 1) * 3 + "rbq".indexOf(promo);
    else if (df !== 0 && dr !== 0 && Math.abs(df) !== Math.abs(dr)) plane = 56 + KNIGHT.findIndex(([a, b]) => a === df && b === dr);
    else {
      const dir = QUEEN.findIndex(([a, b]) => a === Math.sign(df) && b === Math.sign(dr));
      plane = dir * 7 + Math.max(Math.abs(df), Math.abs(dr)) - 1;
    }
    return plane * 64 + r0 * 8 + f0;
  }

  function load(bytes) {
    const weights = fields(get(fields(bytes), 10));
    const input = convBlock(get(weights, 1));
    const blocks = weights
      .filter(([n]) => n === 2)
      .map(([, v]) => {
        const m = fields(v), se = fields(get(m, 3));
        return {
          conv1: convBlock(get(m, 1)),
          conv2: convBlock(get(m, 2)),
          se: { w1: layer(get(se, 1)), b1: layer(get(se, 2)), w2: layer(get(se, 3)), b2: layer(get(se, 4)) },
        };
      });
    const policy1 = convBlock(get(weights, 11));
    const policy2 = convBlock(get(weights, 3));
    return {
      policy(fens, legal, temperature = 1) {
        let t = relu(conv(input, encode(fens), 112, 64, 3));
        for (const b of blocks) t = residual(b, t);
        const out = conv(policy2, relu(conv(policy1, t, 64, 64, 3)), 64, 80, 3);
        const [placement, turn] = fens[0].split(" ");
        const black = turn === "b";
        const pieces = new Map(board(placement).map((p) => [p.sq, p]));
        const logits = legal.map((uci) => {
          const from = uci.charCodeAt(0) - 97 + 8 * (uci.charCodeAt(1) - 49);
          const castling = pieces.get(from)?.type === 5 && Math.abs(uci.charCodeAt(2) - uci.charCodeAt(0)) === 2;
          return out[moveIndex(uci, black, castling)] / temperature;
        });
        const top = Math.max(...logits);
        const exp = logits.map((l) => Math.exp(l - top));
        const sum = exp.reduce((a, b) => a + b, 0);
        return legal.map((uci, i) => ({ uci, p: exp[i] / sum })).sort((a, b) => b.p - a.p);
      },
    };
  }
  return { load };
});
