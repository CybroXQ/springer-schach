// Agent 8 – Web-Worker der Handy-Seite: lädt Springer (WebAssembly) und rechnet, ohne die Oberfläche zu blockieren.
// Klassischer Worker (kein Modul): springer.js ist ein UMD-Lader von Agent 6A. Nachrichten:
//   → {typ:"start", wasm:"springer.wasm", wasmSimd:"springer_simd.wasm", hashMb:16}   ← {typ:"bereit", simd, netz} | {typ:"fehler", text}
//   → {id, typ:"los", fen, zuege:"e2e4 e7e5", ms, multipv, tiefe}                      ← {id, typ:"ergebnis", r} | {id, typ:"fehler", text}
// Die Suche blockiert den Worker bis zum Zeitlimit und lässt sich nicht unterbrechen (Grenze der WASM-Schnittstelle).
importScripts("springer.js");

// Kleines Modul mit einer SIMD-Anweisung; validiert genau dann, wenn der Browser WASM-SIMD kann.
const SIMD_PROBE = new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0, 1, 5, 1, 96, 0, 1, 123, 3, 2, 1, 0, 10, 10, 1, 8, 0, 65, 0, 253, 15, 253, 98, 11]);
let engine = null;

self.onmessage = async (e) => {
  const m = e.data;
  try {
    if (m.typ === "start") {
      let simd = false;
      try {
        simd = WebAssembly.validate(SIMD_PROBE);
      } catch {
        simd = false;
      }
      const datei = simd && m.wasmSimd ? m.wasmSimd : m.wasm;
      try {
        engine = await self.Springer.load(datei, { hashMb: m.hashMb || 16 });
      } catch (fehler) {
        if (datei === m.wasm) throw fehler;
        simd = false; // SIMD-Datei ließ sich trotz Probe nicht laden: Fallback
        engine = await self.Springer.load(m.wasm, { hashMb: m.hashMb || 16 });
      }
      self.postMessage({ typ: "bereit", simd, netz: !!engine.hasNet });
    } else if (m.typ === "los") {
      if (!engine) throw new Error("Engine nicht geladen");
      engine.setPosition({ fen: m.fen || "", moves: m.zuege || "" });
      const r = engine.go({ movetimeMs: m.ms || 1000, multipv: m.multipv || 1, depth: m.tiefe || 0 });
      self.postMessage({ id: m.id, typ: "ergebnis", r });
    } else if (m.typ === "neu") {
      if (engine) engine.newGame();
    }
  } catch (fehler) {
    self.postMessage({ id: m.id, typ: "fehler", text: String((fehler && fehler.message) || fehler) });
  }
};
