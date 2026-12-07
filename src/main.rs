use cozy_chess::{
    util::{display_uci_move, parse_uci_move},
    Board, Color,
};
use rusty_zephyr::{
    driver::{run, Config},
    position::parse_position,
    search::{Engine, Trial, MATE},
};
use std::{
    io::{self, BufRead},
    sync::{
        atomic::{AtomicBool, AtomicU8, Ordering},
        Arc,
    },
    thread::{self, JoinHandle},
    time::{SystemTime, UNIX_EPOCH},
};

fn seed() -> u32 {
    std::env::var("MATCH_BOOK_SEED")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .subsec_nanos()
        })
}
fn config(words: &[&str], board: &Board, seed: u32) -> Config {
    let value = |name: &str| {
        words
            .windows(2)
            .find(|w| w[0] == name)
            .and_then(|w| w[1].parse::<u64>().ok())
    };
    let mut c = Config {
        seed,
        ..Default::default()
    };
    if let Some(d) = value("depth") {
        c.depth = d.clamp(1, 64) as u8;
        c.book = false
    }
    if let Some(n) = value("mate").filter(|&n| n > 0) {
        c.depth = c
            .depth
            .min(n.saturating_mul(2).saturating_sub(1).clamp(1, 64) as u8);
        c.book = false;
    }
    if let Some(n) = value("nodes") {
        c.nodes = n;
        c.book = false
    }
    if let Some(i) = words.iter().position(|&w| w == "searchmoves") {
        c.only = Some(
            words[i + 1..]
                .iter()
                .map_while(|w| parse_uci_move(board, w).ok())
                .collect(),
        );
        c.book = false
    }
    if let Some(t) = value("movetime") {
        c.hard = t as f64
    } else if let Some(t) = value(if board.side_to_move() == Color::White {
        "wtime"
    } else {
        "btime"
    }) {
        let inc = value(if board.side_to_move() == Color::White {
            "winc"
        } else {
            "binc"
        })
        .unwrap_or(0);
        let reserve = (t / 10).clamp(15, 200);
        let available = t.saturating_sub(reserve);
        let target = (t as f64 / value("movestogo").filter(|v| *v > 0).unwrap_or(25) as f64
            + 0.75 * inc as f64) as u64;
        c.soft = target
            .max(if inc == 0 { 50.min(t / 2) } else { 0 })
            .min(available) as f64;
        c.hard = (3. * c.soft).min(available as f64);
    } else if !words.contains(&"infinite")
        && value("depth").is_none()
        && value("mate").is_none()
        && c.depth == 64
        && c.nodes == u64::MAX
    {
        c.hard = 1000.
    }
    if words.contains(&"infinite") {
        c.book = false
    }
    c
}
const HOLD: u8 = 0;
const PLAY: u8 = 1;
const DISCARD: u8 = 2;

struct Job {
    worker: JoinHandle<Vec<Engine>>,
    output: Arc<AtomicU8>,
}

fn finish(job: &mut Option<Job>, pool: &mut Vec<Engine>, stop: &AtomicBool, publish: bool) {
    if let Some(j) = job.take() {
        j.output
            .store(if publish { PLAY } else { DISCARD }, Ordering::Release);
        stop.store(true, Ordering::Relaxed);
        j.worker.thread().unpark();
        *pool = j.worker.join().expect("search worker failed");
    }
}

fn start_job(
    b: Board,
    h: Vec<u64>,
    mut engines: Vec<Engine>,
    mut cfg: Config,
    waiting: bool,
) -> Job {
    let output = Arc::new(AtomicU8::new(if waiting { HOLD } else { PLAY }));
    let state = output.clone();
    if waiting {
        cfg.soft = f64::INFINITY;
        cfg.hard = f64::INFINITY;
        cfg.book = false;
    }
    let worker = thread::spawn(move || {
        let count = if cfg.nodes < u64::MAX {
            1
        } else {
            engines.len()
        };
        let mut reported = false;
        let best = run(&b, &h, &mut engines[..count], &cfg, |i| {
            reported = true;
            let score = if i.score.abs() >= MATE - 128 {
                format!(
                    "mate {}",
                    i.score.signum() * ((MATE - i.score.abs() + 1) / 2)
                )
            } else {
                format!("cp {}", i.score)
            };
            let mut position = b.clone();
            let mut pv = Vec::with_capacity(i.pv.len());
            for m in i.pv {
                pv.push(display_uci_move(&position, m).to_string());
                position.play_unchecked(m);
            }
            let ms = i.elapsed.round() as u64;
            let nps = 1000 * i.nodes / ms.max(1);
            println!(
                "info depth {} score {} nodes {} time {} nps {} pv {}",
                i.depth,
                score,
                i.nodes,
                ms,
                nps,
                pv.join(" ")
            );
        });
        while state.load(Ordering::Acquire) == HOLD {
            thread::park()
        }
        if state.load(Ordering::Acquire) == PLAY {
            if !reported && best.is_some() {
                println!("info depth 0")
            }
            let mv = best
                .map(|m| display_uci_move(&b, m).to_string())
                .unwrap_or_else(|| "0000".into());
            println!("bestmove {mv}");
        }
        engines
    });
    Job { worker, output }
}

fn main() {
    let (mut board, mut path) = parse_position("startpos").unwrap();
    const DEFAULT_THREADS: usize = 2;
    const DEFAULT_HASH_MB: usize = 16;
    let (mut workers, mut mb) = (DEFAULT_THREADS, DEFAULT_HASH_MB);
    let mut trial = Trial::Baseline;
    let mut game_seed = seed();
    let mut pool = Vec::new();
    let mut job = None;
    let mut ponder = None;
    let stop = Arc::new(AtomicBool::new(false));
    for line in io::stdin().lock().lines().map_while(Result::ok) {
        let words: Vec<_> = line.split_whitespace().collect();
        let Some(&cmd) = words.first() else { continue };
        if matches!(
            cmd,
            "quit" | "stop" | "ucinewgame" | "position" | "setoption" | "go"
        ) {
            finish(&mut job, &mut pool, &stop, cmd != "quit");
            ponder = None;
        }
        match cmd {
            "uci" => {
                println!("id name Rusty Zephyr");
                println!("id author Mike Challis");
                println!("option name Threads type spin default {DEFAULT_THREADS} min 1 max 8");
                println!("option name Hash type spin default {DEFAULT_HASH_MB} min 1 max 256");
                println!("option name Trial type combo default baseline var baseline var exchange var king-attack var king-distance var book");
                println!("uciok");
            }
            "setoption" if words.len() == 5 => match words[2].to_ascii_lowercase().as_str() {
                "threads" => {
                    if let Some(n) = words[4]
                        .parse::<usize>()
                        .ok()
                        .filter(|n| (1..=8).contains(n))
                    {
                        workers = n;
                        pool.clear()
                    }
                }
                "hash" => {
                    if let Some(n) = words[4]
                        .parse::<usize>()
                        .ok()
                        .filter(|n| (1..=256).contains(n))
                    {
                        mb = n;
                        pool.clear()
                    }
                }
                "trial" => {
                    trial = match words[4] {
                        "exchange" => Trial::Exchange,
                        "king-attack" => Trial::KingAttack,
                        "king-distance" => Trial::KingDistance,
                        "book" => Trial::Book,
                        "baseline" => Trial::Baseline,
                        _ => continue,
                    };
                    pool.clear();
                }
                _ => {}
            },
            "isready" => {
                if pool.is_empty() && job.is_none() {
                    pool = (0..workers)
                        .map(|_| Engine::new((mb / workers).max(1)))
                        .collect()
                }
                println!("readyok");
            }
            "ucinewgame" => {
                pool.clear();
                game_seed = seed()
            }
            "position" => {
                match parse_position(line.trim_start().strip_prefix("position").unwrap()) {
                    Ok(p) => (board, path) = p,
                    Err(e) => println!("info string {e}"),
                }
            }
            "go" | "ponderhit" => {
                let cfg = if cmd == "ponderhit" {
                    let Some(c) = ponder.take() else { continue };
                    finish(&mut job, &mut pool, &stop, false);
                    c
                } else {
                    config(&words, &board, game_seed)
                };
                let waiting = words.contains(&"ponder") || words.contains(&"infinite");
                if words.contains(&"ponder") {
                    ponder = Some(cfg.clone())
                }
                if pool.is_empty() {
                    pool = (0..workers)
                        .map(|_| Engine::new((mb / workers).max(1)))
                        .collect()
                }
                stop.store(false, Ordering::Relaxed);
                for e in &mut pool {
                    e.limits.stop = stop.clone();
                    e.trial = trial
                }
                job = Some(start_job(
                    board.clone(),
                    path.clone(),
                    std::mem::take(&mut pool),
                    cfg,
                    waiting,
                ));
            }
            "quit" => break,
            _ => {}
        }
    }
    finish(&mut job, &mut pool, &stop, false)
}
