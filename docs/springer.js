// JS-Lader für Springer (WebAssembly). Funktioniert im Browser (am besten in einem Web-Worker) und in Node.
// Verwendung:
//   const eng = await Springer.load(bytesOderUrl, { hashMb: 16 });
//   eng.setPosition({ fen: "", moves: "e2e4 e7e5" });      // fen leer = Grundstellung
//   const r = eng.go({ movetimeMs: 2500, multipv: 3 });     // blockiert während der Suche
//   // r = { best, depth, nodes, ms, lines: [{ multipv, depth, score: {cp|mate}, pv: [...] }] }
(function (root, factory) {
  if (typeof module === "object" && module.exports) module.exports = factory();
  else root.Springer = factory();
})(typeof self !== "undefined" ? self : this, function () {
  const now = () => (typeof performance !== "undefined" ? performance.now() : Date.now());

  async function load(src, opts = {}) {
    let bytes = src;
    if (typeof src === "string") {
      if (typeof fetch === "function" && /^(https?:|\.|\/)/.test(src) && typeof window !== "undefined" || typeof importScripts === "function") {
        bytes = await (await fetch(src)).arrayBuffer();
      } else {
        bytes = require("fs").readFileSync(src);
      }
    }
    const { instance } = await WebAssembly.instantiate(bytes, { env: { sp_now_ms: () => now() } });
    const x = instance.exports;
    const enc = new TextEncoder();
    const dec = new TextDecoder();

    function put(s) {
      const b = enc.encode(s);
      const p = x.sp_alloc(b.length);
      new Uint8Array(x.memory.buffer, p, b.length).set(b);
      return [p, b.length];
    }
    const hasNet = x.sp_init(opts.hashMb || 16) === 1;
    return {
      hasNet,
      newGame() { x.sp_new_game(); },
      // NNUE ein-/ausschalten (Standard aus = klassische Bewertung); gibt true zurück, wenn aktiv.
      setNnue(on) { return x.sp_set_nnue(on ? 1 : 0) === 1; },
      setPosition({ fen = "", moves = "" } = {}) {
        const [fp, fn] = put(fen);
        const [mp, mn] = put(moves);
        const rc = x.sp_set_position(fp, fn, mp, mn);
        x.sp_free(fp, fn); x.sp_free(mp, mn);
        if (rc !== 0) throw new Error("setPosition fehlgeschlagen, Code " + rc);
      },
      go({ movetimeMs = 2500, multipv = 1, depth = 0 } = {}) {
        const n = x.sp_go(movetimeMs, multipv, depth);
        if (!n) throw new Error("go fehlgeschlagen");
        const p = x.sp_result_ptr();
        return JSON.parse(dec.decode(new Uint8Array(x.memory.buffer, p, n)));
      },
    };
  }
  return { load };
});
