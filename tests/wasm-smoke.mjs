import assert from 'node:assert/strict';
import fs from 'node:fs';
const bytes=fs.readFileSync(new URL('../web/rusty_zephyr.wasm',import.meta.url));
const {instance:{exports:api}}=await WebAssembly.instantiate(bytes,{env:{now_ms:()=>performance.now()}});
api.new_game();
function choose(position,depth,seed=1){
  const input=new TextEncoder().encode(position),ptr=api.input_buffer(input.length);
  new Uint8Array(api.memory.buffer,ptr,input.length).set(input);
  const result=api.choose_move(ptr,input.length,1000,depth,seed);
  if(!result)return null;
  const n=result-1,sq=i=>'abcdefgh'[i%8]+(1+Math.floor(i/8));
  return sq(n&63)+sq((n>>>6)&63)+((n>>>12)?String.fromCharCode(n>>>12):'');
}
const rows=fs.readFileSync(new URL('./oracle.tsv',import.meta.url),'utf8').trim().split(/\r?\n/);
for(const row of rows.slice(0,9)){
  const [position,,,legal,seed,book]=row.split('\t');
  const move=choose(position,0,Number(seed));
  assert.ok(legal.split(',').includes(move));
  if(book!=='-')assert.equal(move,book);
}
assert.equal(choose('fen 7k/6Q1/6K1/8/8/8/8/8 b - - 0 1',2),null);
assert.equal(choose('fen 7k/8/5KQ1/8/8/8/8/8 w - - 0 1',2),'g6g7');

// Exercise the website's message handler with the compiled WASM and browser response type.
const originalFetch = globalThis.fetch;
const replies = [];
try {
  globalThis.self = { postMessage: value => replies.push(value) };
  globalThis.fetch = async url => {
    assert.equal(url.href, new URL('../web/rusty_zephyr.wasm', import.meta.url).href);
    return new Response(bytes, { headers: { 'Content-Type': 'application/wasm' } });
  };
  await import('../web/worker.mjs');
  const opening = choose('startpos', 0, 42);
  const requests = [
    { id: 1, newGame: true, position: 'startpos', seed: 42 },
    { id: 2, position: 'startpos' },
    { id: 3, position: 'fen 7k/8/5KQ1/8/8/8/8/8 w - - 0 1', depth: 2 },
    { id: 4, position: 'fen 7k/6Q1/6K1/8/8/8/8/8 b - - 0 1', depth: 2 },
  ];
  for (const data of requests) await self.onmessage({ data });
  assert.deepEqual(replies, [
    { id: 1, move: opening }, { id: 2, move: opening },
    { id: 3, move: 'g6g7' }, { id: 4, move: null },
  ]);
} finally {
  globalThis.fetch = originalFetch;
  delete globalThis.self;
}
console.log('WebAssembly book, legal move, mate, terminal position and worker messaging passed.');
