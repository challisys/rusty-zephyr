# Rusty Zephyr match results

Each seed was played twice from the normal starting position with colors reversed. Each side received 3 seconds plus 0.03 seconds per move and a 16 MB hash budget. One game ran at a time. Each feature played against the original two-worker Rust engine.

| Candidate | Games | Wins–draws–losses | Points | Paired p | Mean depth, candidate / control | Flags, candidate / control |
|---|---:|---:|---:|---:|---:|---:|
| [Rust 4 workers vs Rust 2](threads/games.pgn) | 200 | 66–45–89 | 88.5 | 0.07683 | 8.69 / 8.71 | 3 / 1 |
| [Rust 1 worker vs Rust 2](single/games.pgn) | 100 | 29–30–41 | 44 | 0.17 | 8.60 / 8.79 | 0 / 2 |
| [Rust vs TypeScript, 2 workers each](port/games.pgn) | 50 | 48–2–0 | 49 | 5.96e-08 | 8.30 / 5.26 | 0 / 0 |
| [Losing-capture ordering](exchange/games.pgn) | 200 | 67–48–85 | 91 | 0.1655 | 8.84 / 8.95 | 0 / 3 |
| [Multiple attackers near the king](king-attack/games.pgn) | 200 | 67–54–79 | 94 | 0.3608 | 8.85 / 8.87 | 2 / 3 |
| [King distance in pawn endings](king-distance/games.pgn) | 200 | 72–49–79 | 96.5 | 0.6267 | 8.83 / 8.82 | 1 / 0 |
| [Extended weighted opening book](book/games.pgn) | 200 | 81–47–72 | 104.5 | 0.5555 | 8.96 / 8.93 | 1 / 1 |

Depth averages include moves on which the engine reported a positive completed depth. Time forfeits count in the score. Each p-value comes from an exact two-sided test that flips the sign of the score margin for an entire color-reversed pair.

The Rust port scored 98% against TypeScript. The score corresponds to +676 Elo against this opponent at this clock.

## Feature decisions

| Feature | Holm-adjusted p | Decision |
|---|---:|---|
| Losing-capture ordering | 0.662 | Keep baseline |
| Multiple attackers near the king | 1 | Keep baseline |
| King distance in pawn endings | 1 | Keep baseline |
| Extended weighted opening book | 1 | Keep baseline |

## Fixed-depth speed

Each engine was warmed up, then given the same depth-four positions. Wall time includes the UCI protocol and game-state reset.

| Engine | Searches | Total wall time | Engine-reported time to depth 4 |
|---|---:|---:|---:|
| TypeScript, 2 workers | 14 | 5.034 s | 4.905 s |
| Rust, 2 workers | 14 | 0.300 s | 0.197 s |
| Rust, 4 workers | 14 | 0.279 s | 0.173 s |

In a separate single-worker depth-4 comparison, Rust matched TypeScript on 28/28 scores and 28/28 best moves. [Position results](score-parity.json)

## Recorded Lichess clocks

Two complete historical 3+2 games were replayed one decision at a time. Each engine received the recorded move history and clock. The table covers the positions on which all three configurations searched.

| Engine | Positions | Average completed depth |
|---|---:|---:|
| TypeScript, 2 workers | 55 | 9.15 |
| Rust, 2 workers | 55 | 11.69 |
| Rust, 4 workers | 55 | 11.62 |

The PGNs contain the individual games and move-by-move search depths. Each match directory also contains its engine hashes, clock, worker counts and seed list.
