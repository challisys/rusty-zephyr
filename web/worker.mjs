// Load as a module Worker. position is "startpos moves ..." or "fen ... moves ...".
const engine = WebAssembly.instantiateStreaming(fetch(new URL("./rusty_zephyr.wasm", import.meta.url)),
  { env: { now_ms: () => performance.now() } }).then(({ instance }) => instance.exports);
const randomSeed = () => crypto.getRandomValues(new Uint32Array(1))[0];
let gameSeed = randomSeed();
self.onmessage = async ({ data }) => {
  try {
    const api = await engine;
    if (data.newGame) {
      api.new_game();
      gameSeed = data.seed ?? randomSeed();
    }
    const bytes = new TextEncoder().encode(data.position);
    const ptr = api.input_buffer(bytes.length);
    new Uint8Array(api.memory.buffer, ptr, bytes.length).set(bytes);
    const encoded = api.choose_move(ptr, bytes.length, data.milliseconds ?? 800, data.depth ?? 0,
      data.seed ?? gameSeed);
    const n = encoded - 1;
    const square = i => "abcdefgh"[i % 8] + (1 + Math.floor(i / 8));
    const promo = n >>> 12;
    self.postMessage({ id: data.id, move: encoded ? square(n & 63) + square((n >>> 6) & 63) +
      (promo ? String.fromCharCode(promo) : "") : null });
  } catch (error) {
    self.postMessage({ id: data.id, error: String(error) });
  }
};
