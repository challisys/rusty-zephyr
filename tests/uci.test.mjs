// Port of the TypeScript UCI regression suite; exercise the native protocol end to end.
import { fileURLToPath } from 'node:url';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { createInterface } from 'node:readline';
import test from 'node:test';

function connect(t) {
  const binary = process.platform === 'win32' ? 'rusty-zephyr.exe' : 'rusty-zephyr';
  const child = spawn(fileURLToPath(new URL('../target/release/' + binary, import.meta.url)), [], { stdio: ['pipe', 'pipe', 'pipe'] });
  const lines = [];
  let changed;
  let errors = '';
  child.stderr.on('data', chunk => { errors += chunk; });
  const done = new Promise(resolve => child.on('close', resolve));
  createInterface({ input: child.stdout }).on('line', line => {
    lines.push(line);
    changed?.();
  });
  const send = line => child.stdin.write(line + '\r\n');
  t.after(async () => {
    if (child.exitCode !== null) return;
    child.kill();
    await done;
  });

  return {
    send, done, lines,
    async wait(pattern, from = 0) {
      const deadline = Date.now() + 4000;
      while (Date.now() < deadline) {
        const match = lines.slice(from).find(line => pattern.test(line));
        if (match) return match;
        await new Promise(resolve => {
          const timeout = setTimeout(resolve, 50);
          changed = () => {
            clearTimeout(timeout);
            resolve();
          };
        });
      }
      assert.fail('Missing ' + pattern + '\n' + lines.join('\n') + '\n' + errors);
    }
  };
}

test('UCI handshake, fixed depth, terminal position and time/node/searchmoves limits', { timeout: 12000 }, async t => {
  const uci = connect(t);
  uci.send('uci');
  await uci.wait(/^uciok$/);
  assert.ok(uci.lines.some(line => /^id name Rusty Zephyr$/.test(line)));
  assert.ok(uci.lines.includes('option name Threads type spin default 2 min 1 max 8'));
  assert.ok(uci.lines.includes('option name Hash type spin default 16 min 1 max 256'));
  uci.send('setoption name Hash value 4');
  uci.send('ucinewgame');
  uci.send('isready');
  await uci.wait(/^readyok$/);

  let from = uci.lines.length;
  uci.send('position fen 6k1/5ppp/8/8/8/8/6PP/4R1K1 w - - 0 1');
  uci.send('go depth 1');
  await uci.wait(/^info depth 1 score mate 1 .* pv e1e8$/, from);
  assert.equal(await uci.wait(/^bestmove /, from), 'bestmove e1e8');

  from = uci.lines.length;
  uci.send('position fen 7k/6Q1/5K2/8/8/8/8/8 b - - 0 1');
  uci.send('go movetime 25');
  assert.equal(await uci.wait(/^bestmove /, from), 'bestmove 0000');

  from = uci.lines.length;
  uci.send('position startpos moves e2e4');
  uci.send('position startpos moves e2e5');
  uci.send('go nodes 1 searchmoves c7c5');
  assert.equal(await uci.wait(/^bestmove /, from), 'bestmove c7c5');

  from = uci.lines.length;
  uci.send('go wtime 0 btime 5 winc 0 binc 0 searchmoves e7e5');
  assert.equal(await uci.wait(/^bestmove /, from), 'bestmove e7e5');
  assert.ok(uci.lines.slice(from).includes('info depth 0'));

  uci.send('quit');
  assert.equal(await uci.done, 0);
});

test('UCI remains responsive during infinite search and emits one bestmove on stop', { timeout: 12000 }, async t => {
  const uci = connect(t);
  uci.send('uci');
  await uci.wait(/^uciok$/);
  uci.send('position startpos');
  uci.send('go infinite');
  await uci.wait(/^info depth /);
  uci.send('isready');
  await uci.wait(/^readyok$/);
  assert.equal(uci.lines.filter(line => line.startsWith('bestmove')).length, 0);
  uci.send('stop');
  uci.send('stop');
  await uci.wait(/^bestmove [a-h][1-8][a-h][1-8]$/);
  uci.send('quit');
  assert.equal(await uci.done, 0);
  assert.equal(uci.lines.filter(line => line.startsWith('bestmove')).length, 1);
});

test('a timed search can be replaced and quit does not wait for its deadline', { timeout: 12000 }, async t => {
  const uci = connect(t);
  uci.send('position startpos moves e2e4');
  uci.send('position startpos moves e2e4 e7e5');
  uci.send('go movetime 250 searchmoves g1f3');
  assert.equal(await uci.wait(/^bestmove /), 'bestmove g1f3');
  const from = uci.lines.length;
  uci.send('go movetime 60000');
  await uci.wait(/^info depth /, from);
  uci.send('quit');
  assert.equal(await uci.done, 0);
});

test('parallel searches respect the root set, combine mate scores and stop once', { timeout: 15000 }, async t => {
  const uci = connect(t);
  uci.send('uci');
  await uci.wait(/^uciok$/);
  const option = uci.lines.find(line => line.startsWith('option name Threads '));
  assert.ok(option);
  const max = Number(option.split(' ').at(-1));
  if (max < 2) return t.skip('requires two logical CPUs');
  uci.send('setoption name Threads value ' + Math.min(max, 4));
  uci.send('setoption name Threads value 1');
  uci.send('setoption name Hash value 4');
  uci.send('setoption name Threads value 2');
  uci.send('isready');
  await uci.wait(/^readyok$/);
  uci.send('position fen 6k1/5ppp/8/8/8/8/6PP/4R1K1 w - - 0 1');
  uci.send('go depth 8 searchmoves e1e2 e1e8');
  await uci.wait(/^info depth 1 score mate 1 .* pv e1e8$/);
  assert.equal(await uci.wait(/^bestmove /), 'bestmove e1e8');
  const from = uci.lines.length;
  uci.send('position startpos');
  uci.send('go infinite searchmoves d2d4 e2e4');
  await uci.wait(/^info depth 2 /, from);
  uci.send('stop');
  uci.send('stop');
  await uci.wait(/^bestmove (e2e4|d2d4)$/, from);
  const timed = uci.lines.length;
  uci.send('go movetime 80 searchmoves d2d4 e2e4');
  await uci.wait(/^bestmove (e2e4|d2d4)$/, timed);
  uci.send('quit');
  assert.equal(await uci.done, 0);
  assert.equal(uci.lines.filter(line => line.startsWith('bestmove')).length, 3);
});

test('partitioned and serial search agree before selective reductions', { timeout: 15000 }, async t => {
  const uci = connect(t);
  uci.send('uci');
  await uci.wait(/^uciok$/);
  const max = Number(uci.lines.find(line => line.startsWith('option name Threads ')).split(' ').at(-1));
  if (max < 2) return t.skip('requires two logical CPUs');
  for (const position of [
    'startpos',
    'fen 8/8/8/r4pPK/8/8/8/7k w - f6 0 2',
    'fen 8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1',
    'fen r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1'
  ]) {
    const scores = [];
    for (const threads of [1, 2]) {
      const from = uci.lines.length;
      uci.send('setoption name Threads value ' + threads);
      uci.send('ucinewgame');
      uci.send('isready');
      await uci.wait(/^readyok$/, from);
      uci.send('position ' + position);
      uci.send('go depth 2');
      const info = await uci.wait(/^info depth 2 score /, from);
      scores.push(info.match(/score (cp|mate) (-?\d+)/)[0]);
      await uci.wait(/^bestmove /, from);
    }
    assert.equal(scores[1], scores[0], position);
  }
  uci.send('quit');
  assert.equal(await uci.done, 0);
});


test('ponder holds a finished move until ponderhit, and go mate limits the horizon', async t=>{
  const uci=connect(t);
  uci.send('position startpos moves');
  uci.send('go ponder depth 1 searchmoves e2e4');
  await uci.wait(/^info depth 1 /);
  uci.send('isready');
  await uci.wait(/^readyok$/);
  assert.ok(!uci.lines.some(l=>l.startsWith('bestmove')));
  uci.send('ponderhit');
  assert.equal(await uci.wait(/^bestmove /),'bestmove e2e4');
  const from=uci.lines.length;
  uci.send('go mate 1 searchmoves d2d4');
  await uci.wait(/^bestmove d2d4$/,from);
  assert.equal(uci.lines.slice(from).filter(l=>l.startsWith('info depth 2 ')).length,0);
  uci.send('quit');assert.equal(await uci.done,0);
});

