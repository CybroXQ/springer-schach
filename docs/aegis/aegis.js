// Loader for the Aegis WebAssembly build. Works in a Web Worker and in Node.
//   const eng = await Aegis.load(urlOrBytes, { hashMb: 16 });
//   eng.setPosition({ fen: "", moves: "e2e4 e7e5" });   // empty fen = start position
//   const r = eng.go({ movetimeMs: 2500, multipv: 3 });  // blocks while searching
//   // r = { depth, nodes, ms, lines: [{ multipv, depth, score: {cp|mate}, pv: [...] }] }
(function (root, factory) {
  if (typeof module === "object" && module.exports) module.exports = factory();
  else root.Aegis = factory();
})(typeof self !== "undefined" ? self : this, function () {
  async function load(src, opts = {}) {
    const bytes = typeof src === "string" ? await (await fetch(src)).arrayBuffer() : src;
    let memory = null;
    const view = () => new DataView(memory.buffer);
    // The few WASI functions the C++ runtime asks for. There is no file system and no environment.
    const wasi = {
      clock_time_get(id, precision, out) {
        const ms = id === 0 ? Date.now() : performance.now();
        view().setBigUint64(out, BigInt(Math.round(ms * 1e6)), true);
        return 0;
      },
      environ_sizes_get(count, size) {
        view().setUint32(count, 0, true);
        view().setUint32(size, 0, true);
        return 0;
      },
      environ_get: () => 0,
      fd_close: () => 0,
      fd_seek: () => 70,
      fd_write(fd, iovs, n, written) {
        let total = 0;
        for (let i = 0; i < n; i++) total += view().getUint32(iovs + 8 * i + 4, true);
        view().setUint32(written, total, true); // output is dropped, results come through ae_result
        return 0;
      },
      proc_exit(code) {
        throw new Error("Engine beendet, Code " + code);
      },
    };
    const { instance } = await WebAssembly.instantiate(bytes, { wasi_snapshot_preview1: wasi });
    const x = instance.exports;
    memory = x.memory;
    x._initialize();
    x.ae_init(opts.hashMb || 16);
    const enc = new TextEncoder();
    const dec = new TextDecoder();

    return {
      hasNet: false,
      newGame() {
        x.ae_new_game();
      },
      setPosition({ fen = "", moves = "" } = {}) {
        const b = enc.encode(fen + "\n" + moves);
        const p = x.ae_input(b.length);
        new Uint8Array(x.memory.buffer, p, b.length).set(b);
        const rc = x.ae_set_position();
        if (rc !== 0) throw new Error("setPosition fehlgeschlagen, Code " + rc);
      },
      go({ movetimeMs = 2500, multipv = 1, depth = 0 } = {}) {
        const n = x.ae_go(movetimeMs, multipv, depth);
        const p = x.ae_result();
        return JSON.parse(dec.decode(new Uint8Array(x.memory.buffer, p, n)));
      },
    };
  }
  return { load };
});
