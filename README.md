# Rusty Zephyr

Rusty Zephyr is a CPU chess engine written in Rust by Mike Challis. It runs in a chess GUI through UCI and in a browser through WebAssembly. Both use the same opening book, evaluator and search. [Play in your browser](https://play-chess.mike-challis67.workers.dev/) · [Challenge the Lichess bot, **mikec666**](https://lichess.org/@/mikec666)

Give Zephyr a white queen on d1, a black rook on d5 and a black pawn on e6. The rook is worth about five pawns and sits on the queen’s file. Should she take it? Even with the search set to **one ply**, Zephyr sees what happens after `Qxd5 exd5`. In the example below it plays **Qg4+** instead. That small decision shows how three parts of the engine work together. Move ordering gets the capture examined early, quiescence follows the recapture, and the main search still gives the queen check its turn. [Try the position](#try-the-position)

[Chess features](#chess-features) · [Search algorithms](#search-algorithms) · [Rust optimisations](#rust-optimisations) · [Measured improvements](#measured-improvements) · [Build and use](#build-and-use)

## Chess features

### An opening book with room for variety

Zephyr knows **2,720 opening positions**. From the starting board, `1.e4` has weight 100 and `1.d4` has weight 50. With a randomly chosen seed that gives the king pawn roughly two games out of three. The same principle applies to Black’s replies. A book entry belongs to a position, so different move orders can reach the same continuations.

The book runs through Black’s fifth move. A missing entry sends the position straight to search, even on move two. Each selected book move must pass a legality check. For reproducible analysis, set `MATCH_BOOK_SEED` to a 32-bit unsigned integer before starting the native engine. A fixed-depth search bypasses the book entirely. [Opening-book implementation](src/book.rs)

### An evaluation that changes as pieces come off

Zephyr scores each piece on its square twice, once for a middlegame and once for an endgame. Those tables contain material value as well as the value of placement. The remaining knights, bishops, rooks and queens determine the blend. Trading queens can therefore change the value of a king’s square before either king has moved. Black uses the same tables with the ranks flipped. [Piece-square tables](src/tables.rs)

Passed pawns get a separate term. Zephyr checks for enemy pawns ahead on the same file and both neighbouring files. A clear path past those pawns earns an increasing bonus as promotion approaches. The figures below are centipawns **in addition to** the pawn’s piece-square score.

| Passed pawn on its… | Middlegame bonus | Endgame bonus |
| --- | ---: | ---: |
| Fifth rank | 15 | 28 |
| Sixth rank | 25 | 50 |
| Seventh rank | 40 | 85 |

Piece activity also depends on what a piece can reach. An open square, an enemy piece and a friendly piece each use a different attack or defence weight. A bishop can become more valuable without moving. Push the pawn blocking its diagonal and the evaluator sees the squares and pieces beyond it. [Evaluation and attack maps](src/position.rs)

### Rules that affect the search

Zephyr handles castling, en passant and promotion to a queen, rook, bishop or knight. It distinguishes mate from stalemate, recognises insufficient material such as bare kings or a lone minor piece against a king, and tracks threefold repetition and the fifty-move rule. A mating move takes precedence over a draw claim on the same turn.

One subtle case is a pinned pawn. An en passant target can appear in the FEN even when taking that pawn would expose the king. In that case the en passant marker does not change the legal moves, so Zephyr gives the position the same repetition key as the board without the marker. When analysing a game, supply its move history so the engine can count earlier occurrences. [Rules regression tests](tests/parity.rs)

## Search algorithms

### Iterative deepening and alpha-beta

Zephyr starts one half-move deep, finishes that search, then tries another ply. The best move from the last completed iteration goes first at the next depth. This gives the engine an answer it can play at any point and a promising move against which to test the alternatives.

Inside the tree it uses **negamax with alpha-beta pruning**. Suppose one candidate already secures a pawn. While examining another candidate, Zephyr finds an opponent reply that wins the pawn back. If that reply is enough to put the second candidate below the first, the engine can stop searching the rest of that branch. A good first move makes many later comparisons cheaper. [Root search](src/driver.rs) · [Recursive search](src/search.rs)

### Move ordering

| Priority | What Zephyr tries | Why it helps |
| --- | --- | --- |
| 1 | The move stored for this position | A previous visit may already have found the strongest reply. |
| 2 | Captures, ranked by victim value and attacker cost | A pawn taking a queen usually deserves an early look. |
| 3 | Non-capturing promotions | A quiet push to the last rank can change the material balance immediately. |
| 4 | Two *killer moves* per ply | A quiet reply that refuted one candidate may refute a sibling candidate. |
| 5 | Other quiet moves, ranked by history | A move that repeatedly causes a cutoff earns credit. A cutoff at depth six adds 36, one at depth two adds four. |

### Selective depth and tactical search

**Late-move reductions.** From the fourth move in the ordered list, an eligible quiet move can receive a one-ply reduction. At depth four or more, the eighth and later candidates can lose two plies on their first examination. The reduced search tests whether this move can beat the current best score. If it can, Zephyr searches it again at full depth. Captures, promotions, castling, checks and moves played to escape check retain their depth.

**Null-move pruning.** If the static evaluation already reaches the cutoff score, Zephyr can give the opponent a hypothetical free turn and run a shallower search. A position strong enough to survive that test often needs little more work. The engine guards against misleading results. The moving side must have a piece other than a king or pawn, its king must be out of check, and the search must have room before the fifty-move boundary. It also avoids the test near mate scores.

**Quiescence search.** At the nominal depth limit, Zephyr follows captures and promotions until evaluating the material makes sense. In check, it considers every legal evasion, including blocks and king moves. This is how it sees the pawn recapture in the opening example at depth one. Scores for forced mates include distance, favouring a quicker mate when winning and the longest resistance when losing. [Move ordering, reductions and quiescence](src/search.rs)

## Rust optimisations

| Part of the engine | Implementation | What it saves |
| --- | --- | --- |
| Board and move generation | cozy-chess represents sets of squares as 64-bit bitboards. Zephyr clones the compact board for a child and applies a move from the legal generator. | The parent board stays available for the next candidate without an undo step. |
| Passed-pawn detection | Compile-time masks cover the three relevant files ahead of every pawn square for both colours. | One bitwise intersection answers whether an enemy pawn obstructs passed-pawn status. |
| Move buffers | Each worker reuses one move vector per ply, clearing it before generating the next list. | Sibling nodes reuse the allocation in a heavily repeated part of the search. |
| Transposition table | Each hash bucket holds two entries with depth, best move, score and bound type. A collision in a full bucket favours retaining the deeper entry. | A sufficient-depth hit can return an exact score or cause a cutoff. Even a shallower hit can suggest a move to try first. |
| Quiescence evaluation | Mobility and attack pressure are computed on entry to quiescence and carried through that exchange sequence. Material, piece placement and passed pawns are evaluated on the new board. | Fewer attack maps are rebuilt. The trade-off is that a newly opened line keeps the old mobility contribution for that sequence. |
| Deadline checks | Each worker checks its stop flag and node budget on entry to a node, and polls the clock every 64 nodes. | Time limits stay responsive while most nodes avoid a clock read. |

Reusing a cached score needs particular care in chess. Two identical boards can have different prospects if one side is about to claim a repetition. Zephyr checks the half-move clock and reversible move history before reusing a stored bound. It also adjusts cached mate scores for the distance from the current root. [Position keys](src/position.rs) · [Hash table and search buffers](src/search.rs)

### Parallel search and time management

The native engine defaults to **two CPU workers and a 16 MB hash budget**. The lead worker searches the previous best root move first. The workers then claim remaining candidates from an atomic counter and share the strongest root score found so far. Each worker owns its move buffers, history and hash table. Only a fully completed iteration supplies a new best move. The browser build runs the same search with one worker and an 8 MB hash setting, off the page’s main thread. [Native root splitting](src/driver.rs) · [WebAssembly entry point](src/wasm.rs)

With a clock, Zephyr budgets from time remaining, expected moves to the next time control and 75% of the increment. With 60 seconds, a two-second increment and the default 25 moves to go, the target is **3.9 seconds**. After finishing a depth, Zephyr can stop once it has spent 65% of that target. A hard deadline limits an expensive next iteration, and a small reserve leaves time to return the move. Under a fixed node budget the native engine uses one worker. [Clock allocation](src/main.rs)

## Measured improvements

The clearest improvement over the original TypeScript engine is how quickly the Rust port reaches the same depth. In a warmed benchmark of **14 depth-four searches**, both engines used two workers. Total wall time fell from **5.034 seconds to 0.300 seconds**. That is **16.8× faster on this workload**, including the UCI round trips and game-state resets. The comparison measures the whole port. Board representation, compiler, memory layout and worker implementation all changed. [Benchmark figures](results/report.md#fixed-depth-speed)

A separate single-worker check asked whether that extra speed had changed the answers. Across **28 positions at depth four**, the ports agreed on the best move and the score in all 28. The saved results include the positions and node counts, so individual differences in search work can be inspected. [Position-by-position results](results/score-parity.json)

### Optional tuning experiments

The native UCI option `Trial` lets you change one decision at a time. The default is `baseline`. The four alternatives are available for anyone who wants to explore their effect on a particular position. All four remained optional after testing. [Experiment results](results/report.md#feature-decisions)

| Setting | What changes |
| --- | --- |
| `exchange` | Plays out legal recaptures on a capture square, accounting for pins and promotions. Apparently losing captures move down the search order, so a sacrifice can still be investigated. |
| `king-attack` | Rewards several pieces attacking squares around the enemy king. With two attackers the bonus is 16, with three it rises to 48. |
| `king-distance` | In pure pawn endings, compares each king’s distance to the square in front of a passer. An advanced pawn gains more from having its own king nearer that square. |
| `book` | Adds 1,200 positions and extends the opening repertoire through Black’s eighth move. |

## Build and use

With stable Rust and Cargo installed, run the following from the repository root.

```sh
cargo build --release --locked
cargo run --release --locked --bin rusty-zephyr
```

To play in a chess GUI, register `target/release/rusty-zephyr` as a UCI engine. On Windows the filename ends in `.exe`. The engine accepts starting positions or FENs with a move list, clock and increment controls, fixed time, depth and node limits, mate searches, restricted root moves, infinite analysis and pondering. During search it reports the score, depth, nodes, elapsed time and principal variation. Set `Threads` from 1–8 and `Hash` from 1–256 MB. [UCI implementation](src/main.rs)

### Try the position

The position from the introduction has just five pieces. Enter these commands in the running engine. The first search asks Zephyr to price the capture. The second lets it choose freely.

```text
uci
setoption name Threads value 1
isready
position fen 6k1/8/4p3/3r4/8/8/8/3Q2K1 w - - 0 1
go depth 1 searchmoves d1d5
```

Wait for `bestmove d1d5`, then enter `go depth 1`. In the baseline build the forced capture scores **−62 centipawns** for White. With the restriction lifted the engine chooses **d1g4 (Qg4+)**, scoring **+431**. Both searches use the same depth and the same board. The difference is whether White has to take the rook.

### Use the browser engine

Serve the files in `web/` together over HTTP, with `application/wasm` for the binary. The module worker accepts a UCI position and returns a move in coordinate notation. Send the full move list to preserve repetition history and set `newGame` on the first request of each game. [Browser worker](web/worker.mjs)

```js
const engine = new Worker("./web/worker.mjs", { type: "module" });
engine.onmessage = ({ data }) => console.log(data.move, data.error);
engine.postMessage({
  id: 1, newGame: true, position: "startpos moves e2e4", milliseconds: 800
});
```

### Verify a build

```sh
cargo test --release --locked
cargo build --release --locked
node --test tests/uci.test.mjs
node tests/wasm-smoke.mjs
```

The Rust suite checks evaluation, book choices, repetition and legal moves, including six reference move-generation counts to depth four. The UCI tests drive the native executable, and the browser smoke test exercises the compiled module and its message handler. Release builds use link-time optimisation and one code-generation unit. The Windows build script also supports CPU-specific instructions and an optional compiler profile. [Release fingerprints](results/build.json) · [Build script](build.ps1)

Mike Challis authored Zephyr. The engine uses cozy-chess by analog-hors, piece-square tables and attack weights adapted from Thomas Jahn’s MinimalChess 0.6, and opening frequencies derived from Crafty’s opening PGNs. [Third-party notices](web/NOTICE.txt)
