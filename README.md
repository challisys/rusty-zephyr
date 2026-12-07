# Rusty Zephyr

Rusty Zephyr is Mike Challis's classical chess engine. It plays standard chess on the CPU and runs as a native UCI engine or as a WebAssembly worker in a browser. On Lichess it plays under the name **mikec666**. [Play Rusty Zephyr on Lichess](https://lichess.org/@/mikec666)

With White, Zephyr's opening book gives `1.e4` twice the weight of `1.d4`. A few moves later it may trade queens, grab a pawn or spend its time calculating a forcing attack. Those decisions come from a search of legal continuations. The features that steer it are visible in the source, down to the bonus for a passed pawn one step from promotion. You can also see the decisions it made under a real clock in the games included here. [Match report and downloadable games](results/report.md)

## Two games to replay

**Trading queens to reach an active ending.** In game one of the Rust versus TypeScript match, Zephyr had White. After `1.e4 e5 2.Nf3 d6 3.d4 Nf6` it started calculating on move four. On move eight it played `8.Qe3+ Qe7 9.Qxe7+ Bxe7`. Look at the next two White moves, `10.Bf4` and `11.Bxc7`. With the queens off, the bishop could collect a pawn. Later the white rook reached the seventh rank, and the game ended with `52.Rd7#`. The PGN records Zephyr's score and completed depth alongside the moves, so you can follow when its modest advantage became a forecast of mate. [Replay game one in the match PGN](results/port/games.pgn)

**Taking a pawn while the opposing rook swings across.** In a rated 3+2 game against Cowabunga-Bot, Zephyr played Black in a Semi-Slav. After `14...Bxc3+ 15.bxc3 Qa5 16.O-O Qxc3`, its queen had captured the pawn on c3. White answered with `17.Rd3` and later `19.Rg3`, bringing the rook from the queenside to the king's doorstep. To see the price of that raid, follow the same rook to g4 and g6. White's queen came in behind it and delivered mate on move 38. [Replay Cowabunga-Bot–mikec666 on Lichess](https://lichess.org/MUBaPM1W)

## Opening repertoire

The standard book contains **2,720 positions** derived from Crafty's opening PGNs. It can supply moves for either side through Black's fifth move. Every entry stores one or more continuations with weights. From the starting position the weights are 100 for the king pawn and 50 for the queen pawn. Once a game leaves a recorded position, Zephyr calculates its move. A later transposition can take it back into the book while the move limit still permits.

Zephyr makes its selection from the position and a game seed. That gives repeated matches opening variety and lets a tester give two engines the same draw from the book when their colors are reversed. Set the environment variable `MATCH_BOOK_SEED` to an unsigned 32-bit integer to reproduce the native engine's choice. Each book move is checked for legality before play. Fixed-depth, node-limited and restricted-move searches bypass the book, so you can ask what Zephyr calculates even on its first move. [Opening selection](src/book.rs)

## What Zephyr values on the board

| Feature | Effect on a move decision |
| --- | --- |
| Material and piece placement | Each piece has a score for each square in the middlegame and another in the endgame. Moving a piece can change the evaluation even when nothing is captured. Black uses the same tables with the ranks reversed. |
| Game phase | The remaining knights, bishops, rooks and queens determine how the two sets of scores are blended. A queen trade changes the weight given to endgame placement immediately. There is no fixed move number at which the ending begins. |
| Passed pawns | For every pawn Zephyr checks the squares ahead on its own file and the two neighboring files for enemy pawns. A passer earns more as it advances. On its sixth rank the extra bonus is 25 in the middlegame and 50 in the endgame. On its seventh it is 40 and 85, respectively, before blending. |
| Mobility and pressure | The engine distinguishes reaching an empty square, attacking an enemy piece and defending a friendly one. The weight depends on both pieces. Opening a diagonal can therefore change a bishop's contribution even when the bishop stays put. |
| King placement and safety | The baseline considers the king's square, the pieces and squares under attack, and the checks and evasions in its search. Castling changes all three. A separate experiment gives extra weight to several pieces attacking the king's neighborhood. |
| Promotion and mate | Zephyr generates queen, rook, bishop and knight promotions. It searches promotions at tactical leaves, including quiet pawn pushes to the last rank. Mate scores include distance, so the engine prefers a quicker forced win and can distinguish lines that delay a forced loss. |

The tactical evaluation makes one deliberate compromise. When the regular search reaches its depth limit, Zephyr measures mobility and pressure once. It carries that value through the ensuing exchange sequence while updating material, placement and passed pawns on each new board. This saves repeated attack calculations and means that a newly opened line can receive a fuller assessment at the next completed depth. [Position evaluation](src/position.rs) · [Tables and attack weights](src/tables.rs)

## How it chooses a move

1. **Find a move at a shallow depth.** Zephyr searches one half-move, then two, then three, continuing while the limits permit. It tries the previous iteration's winner first. A completed iteration provides a move it can play if the clock cuts off the next one.
2. **Test the opponent's best reply.** Alpha-beta search evaluates a move against the replies available to the other side. Once a reply shows that a candidate cannot improve on an alternative already found, Zephyr can stop examining that branch. Trying promising moves early buys time for other candidates.
3. **Order moves using earlier work.** A move saved for the position gets first priority. Captures are ordered by the value of the victim and the cost of the attacker. Promotions also receive priority. For quiet moves, Zephyr remembers two moves per search ply that previously caused a cutoff, called *killer moves*. A history score gives credit to quiet moves that repeatedly did so, with more weight for deeper cutoffs.
4. **Spend less time on late quiet moves.** A quiet move well down the list can get a shallower first look. If it challenges the best score, the engine searches it again at the regular depth. Checks, evasions, castles, captures and promotions are protected from this reduction. In selected positions Zephyr also tries a hypothetical pass, called a *null move*, to see whether its advantage survives giving the opponent the turn. It disables that shortcut in check, in king-and-pawn-only material for the moving side, and near the fifty-move boundary.
5. **Finish the tactical sequence.** At the nominal horizon, a queen taking a rook may look excellent one ply before the queen is recaptured. Quiescence search follows captures and promotions beyond that horizon. If the side to move is in check it examines every legal evasion, including a quiet block or a king move.
6. **Reuse analysis when moves transpose.** Different move orders can reach the same board. A hash table stores depth, best move and an exact score or bound. Before reusing a score, Zephyr also checks its reversible-history context. A visually identical board can have a different value if a draw by repetition or the fifty-move rule is close. [Search implementation](src/search.rs)

## Clocks and native workers

By default two CPU workers search the moves available in the current position. The lead worker examines the previous best move first. Both workers then draw remaining moves from a common queue and share the best root score. Each keeps its own hash table and move-ordering history. An interrupted iteration leaves the last completed result in place. If no iteration finishes, Zephyr already has a legal fallback move. [Search driver](src/driver.rs)

With a game clock, Zephyr budgets from the time remaining, the increment and the number of moves to the next time control. In the absence of a moves-to-go count it uses 25. For example, with 60 seconds and a two-second increment, its initial target is 3.9 seconds. After a completed depth it can stop once 65% of that target has elapsed. A hard deadline caps longer searches, and a reserve helps leave enough time to send the move. Fixed move time, fixed depth and fixed node count are available for analysis. Node-limited searches use one worker to keep a single node budget. [UCI and clock handling](src/main.rs)

## Rules and draws

Zephyr uses cozy-chess bitboards and legal move generation for ordinary moves, pins, checks, castling, en passant and all promotion choices. Its search recognizes mate and stalemate. It scores threefold repetition and 100 half-moves without a pawn move or capture as draws. Checkmate takes precedence when the final move also reaches that half-move boundary.

For insufficient material it recognizes bare kings, a lone bishop or knight against a bare king, and bishop-only material with every bishop on the same square color. For repetition it counts an en passant right only when a legal en passant capture exists. A pawn pinned to its king can make that distinction matter. Supply the moves leading to a position when analyzing repetitions. A standalone FEN contains the half-move clock but cannot describe earlier occurrences of the same board. [Rules and regression positions](tests/parity.rs)

## Build and play locally

From the repository root, with stable Rust and Cargo installed, run:

```sh
cargo build --release --locked
cargo run --release --locked --bin rusty-zephyr
```

In a chess GUI, add the resulting executable as a **UCI** engine. Its path is `target/release/rusty-zephyr` on Linux or macOS and `target/release/rusty-zephyr.exe` on Windows. To try a position by hand, enter the following lines into the running engine. White has a mate in one.

```text
uci
isready
ucinewgame
position fen 7k/8/5KQ1/8/8/8/8/8 w - - 0 1
go depth 2
```

The winning reply is `bestmove g6g7`, or **Qg7#**. For a game in progress, send a line such as `position startpos moves e2e4 e7e5 g1f3`, then `go wtime 60000 btime 60000 winc 2000 binc 2000`. The clocks are in milliseconds. During search, `info` lines report depth, score in centipawns or moves to mate, node count, elapsed time, nodes per second and the principal variation. The principal variation is the sequence of replies the search currently expects.

| UCI control | Use |
| --- | --- |
| `Threads` | 1–8 native workers, default 2. Set with `setoption name Threads value 1` for a single-worker comparison. |
| `Hash` | Requested table budget in MB, 1–256, default 16. It is divided among workers, with a minimum allocation of 1 MB per worker. |
| `Trial` | Selects one of the five configurations in the next section. The default is `baseline`. |
| `go depth`, `go nodes`, `go movetime` | Analyze a fixed number of plies, a node budget or a time allowance. |
| `go mate`, `go searchmoves` | Limit the mate horizon or restrict the root candidates, for example `go depth 5 searchmoves e2e4 d2d4` from the starting position. |
| `go infinite`, `stop`, `go ponder`, `ponderhit` | Control open-ended analysis and pondering. On a ponder hit, Zephyr starts a timed search using the saved clock settings. |

## Optional playing experiments

Each trial changes one part of the baseline, which makes it possible to play both sides from the same opening and study the difference. Select one before a search, for example with `setoption name Trial value exchange`.

| Trial | What changes |
| --- | --- |
| `baseline` | Original weighted repertoire, tapered evaluation and capture ordering described above. |
| `exchange` | Examines legal recaptures on the target square and moves apparently losing captures down the move list. The exchange test accounts for pins, king safety and promotion replies. The search can still consider a sacrifice. |
| `king-attack` | Counts non-king pieces attacking a square next to the enemy king. Two or more attackers earn a bonus that grows with their number. |
| `king-distance` | In pure pawn endings, compares both kings' distances to the square directly ahead of a passed pawn. The bonus grows as the pawn advances, rewarding a king positioned to support its runner. |
| `book` | Adds 1,200 recorded positions and extends book eligibility through Black's eighth move. A base-book entry still takes precedence where present. |

## What the matches measured

The Rust port scored **48 wins, 2 draws and 0 losses** against the TypeScript Zephyr it was ported from. Each engine used two workers, 16 MB of hash, and **3 seconds plus 0.03 seconds per move**. The 50 games used 25 opening seeds, each played with colors reversed. Mean completed search depth outside depth-zero moves was 8.30 plies for Rust and 5.26 for TypeScript. On a separate set of 28 positions, the single-worker engines agreed on every best move and score at depth four. [Games and clock settings](results/port/match.json) · [Position-by-position comparison](results/score-parity.json)

Each optional playing feature faced the baseline for 200 games at the same clock. The extended book scored highest of the four at 104.5/200. None met the experiment's threshold for a strength improvement after correction for the four comparisons. Separate worker-count matches scored 44/100 for one worker against two and 88.5/200 for four workers against two. These are results against named opponents at a particular time control. The Lichess profile carries the bot's current ratings by time control. [Full match tables, methods and PGNs](results/report.md) · [Lichess profile](https://lichess.org/@/mikec666)

## Browser integration

Serve the two engine files in `web/` together over HTTP, with `application/wasm` as the MIME type for the module. The module worker runs the CPU search off the page's main thread. It shares the native engine's Rust code and uses a single worker with an 8 MB hash setting.

```js
const engine = new Worker("./web/worker.mjs", { type: "module" });
engine.onmessage = ({ data }) => console.log(data.id, data.move, data.error);
engine.postMessage({
  id: 1,
  newGame: true,
  position: "startpos moves e2e4 e7e5",
  milliseconds: 800,
  seed: 42
});
```

Send the complete move history on subsequent requests and use `newGame: true` on the first request for each game. The worker retains its opening seed between requests. A successful reply contains the request ID and a UCI move, or `null` for a terminal position. Supplying a positive `depth` disables book selection for that request. [Worker implementation](web/worker.mjs)

## Verification and credits

```sh
cargo test --release --locked
cargo build --release --locked
node --test tests/uci.test.mjs
node tests/wasm-smoke.mjs
```

The Rust tests compare legal moves, evaluation, mobility, seeded openings and selected depth-two scores with saved observations from the TypeScript engine. Six reference positions also check the number of legal move sequences to depth four, including **197,281** from the initial board. The UCI tests exercise the executable through its text protocol. The WebAssembly smoke test checks the shipped module and worker messaging, including the mate-in-one example above. On Windows, `./build.ps1` builds and tests both targets with Node.js and the Rust target installed by `rustup target add wasm32-unknown-unknown`. [Release build fingerprints](results/build.json)

Mike Challis authored Zephyr. Board representation and legal move generation use cozy-chess by analog-hors. Piece-square tables and attack weights are adapted from Thomas Jahn's MinimalChess 0.6. The embedded opening frequencies derive from Crafty's opening PGNs. [Third-party notices](web/NOTICE.txt)
