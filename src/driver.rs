use crate::{
    book,
    position::{key, History},
    search::*,
};
use cozy_chess::{Board, Move};
use std::sync::{
    atomic::{AtomicI32, AtomicUsize, Ordering},
    Mutex,
};
#[derive(Clone)]
pub struct Config {
    pub depth: u8,
    pub soft: f64,
    pub hard: f64,
    pub nodes: u64,
    pub book: bool,
    pub seed: u32,
    pub only: Option<Vec<Move>>,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            depth: 64,
            soft: f64::INFINITY,
            hard: f64::INFINITY,
            nodes: u64::MAX,
            book: true,
            seed: 0,
            only: None,
        }
    }
}
#[derive(Clone)]
pub struct Info {
    pub depth: u8,
    pub score: i32,
    pub nodes: u64,
    pub elapsed: f64,
    pub best: Move,
    pub pv: Vec<Move>,
}
fn principal_line(
    root: &Board,
    path: &History,
    engines: &[Engine],
    best: Move,
    depth: u8,
) -> Vec<Move> {
    let mut line = vec![best];
    let mut board = root.clone();
    let mut history = path.clone();
    let mut mv = best;
    for remaining in (1..depth).rev() {
        history.push(key(&board));
        board.play_unchecked(mv);
        let Some(reply) = engines
            .iter()
            .find_map(|e| e.pv_move(&board, &history, remaining))
        else {
            break;
        };
        line.push(reply);
        mv = reply;
    }
    line
}
pub fn run(
    board: &Board,
    path: &History,
    engines: &mut [Engine],
    cfg: &Config,
    mut report: impl FnMut(Info),
) -> Option<Move> {
    let start = now();
    let mut moves = root_moves(board);
    if let Some(only) = &cfg.only {
        moves.retain(|m| only.contains(m))
    }
    let mut best = *moves.first()?;
    if cfg.hard <= 0. {
        return Some(best);
    }
    if cfg.book && cfg.only.is_none() {
        if let Some(m) = book::opening(board, cfg.seed, engines[0].trial == Trial::Book) {
            return Some(m);
        }
    }
    for e in engines.iter_mut() {
        e.nodes = 0;
        e.limits.deadline = start + cfg.hard;
        e.limits.nodes = cfg.nodes
    }
    let mut history = path.clone();
    history.push(key(board));
    for depth in 1..=cfg.depth {
        let search_move = |e: &mut Engine, m: Move, bound: i32, h: &mut History| {
            let mut child = board.clone();
            child.play_unchecked(m);
            e.search(&child, h, depth as i32 - 1, -INF, -bound, 1, false)
                .map(|v| -v)
        };
        let Ok(first) = search_move(&mut engines[0], best, -INF, &mut history) else {
            break;
        };
        let previous = best;
        let bound = AtomicI32::new(first);
        let winner = Mutex::new((first, best));
        let cursor = AtomicUsize::new(0);
        let complete = std::sync::atomic::AtomicBool::new(true);
        let work = |engine: &mut Engine| {
            let mut history = history.clone();
            loop {
                let i = cursor.fetch_add(1, Ordering::Relaxed);
                if i >= moves.len() || !complete.load(Ordering::Relaxed) {
                    break;
                }
                let m = moves[i];
                if m == previous {
                    continue;
                }
                let a = bound.load(Ordering::Relaxed);
                let Ok(score) = search_move(engine, m, a, &mut history) else {
                    complete.store(false, Ordering::Relaxed);
                    break;
                };
                if score > a {
                    let mut current = winner.lock().unwrap();
                    if score > current.0 {
                        *current = (score, m);
                        bound.store(score, Ordering::Relaxed)
                    }
                }
            }
        };
        #[cfg(not(target_arch = "wasm32"))]
        if engines.len() > 1 {
            std::thread::scope(|scope| {
                let (leader, helpers) = engines.split_first_mut().unwrap();
                for e in helpers {
                    scope.spawn(|| work(e));
                }
                work(leader)
            });
        } else {
            work(&mut engines[0])
        }
        #[cfg(target_arch = "wasm32")]
        work(&mut engines[0]);
        if !complete.into_inner() {
            break;
        }
        let (score, m) = winner.into_inner().unwrap();
        best = m;
        let elapsed = now() - start;
        report(Info {
            depth,
            score,
            best,
            pv: principal_line(board, path, engines, best, depth),
            nodes: engines.iter().map(|e| e.nodes).sum(),
            elapsed,
        });
        if score.abs() >= MATE - 128 || elapsed >= 0.65 * cfg.soft {
            break;
        }
    }
    Some(best)
}
