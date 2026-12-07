use crate::position::*;
use cozy_chess::*;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
pub const INF: i32 = 1000000000;
pub const MATE: i32 = 100000;
pub const VALUE: [i32; 6] = [100, 320, 330, 500, 900, 0];

#[derive(Default, Clone, Copy, PartialEq)]
pub enum Trial {
    #[default]
    Baseline,
    Exchange,
    KingAttack,
    KingDistance,
    Book,
}
pub fn now() -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        #[link(wasm_import_module = "env")]
        extern "C" {
            fn now_ms() -> f64;
        }
        unsafe { now_ms() }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::{sync::OnceLock, time::Instant};
        static START: OnceLock<Instant> = OnceLock::new();
        START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
    }
}
#[derive(Clone, Copy, Default)]
struct Entry {
    key: u64,
    context: u64,
    score: i32,
    depth: u8,
    flag: u8,
    mv: Option<Move>,
}
#[derive(Clone)]
pub struct Limits {
    pub deadline: f64,
    pub nodes: u64,
    pub stop: Arc<AtomicBool>,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            deadline: f64::INFINITY,
            nodes: u64::MAX,
            stop: Arc::default(),
        }
    }
}
pub struct Engine {
    moves: Vec<Vec<((i32, u16), Move)>>,
    table: Vec<[Entry; 2]>,
    killers: [[Option<Move>; 2]; 130],
    history: Box<[[[i32; 64]; 64]; 2]>,
    pub nodes: u64,
    pub limits: Limits,
    pub trial: Trial,
}
pub type ResultScore = Result<i32, ()>;
fn ts_order(b: &Board, m: Move) -> usize {
    let from = m.from as usize;
    let to = m.to as usize;
    let dx = m.to.file() as i32 - m.from.file() as i32;
    let dy = m.to.rank() as i32 - m.from.rank() as i32;
    let index = match b.piece_on(m.from).unwrap() {
        Piece::Pawn => {
            let d = (to as i32 - from as i32).abs();
            let dir = match d {
                8 => 0,
                16 => 1,
                7 => 2,
                _ => 3,
            };
            dir * 4
                + m.promotion
                    .map_or(0, |p| Piece::Queen as usize - p as usize)
        }
        Piece::Knight => to,
        Piece::King if b.color_on(m.to) == Some(b.side_to_move()) => {
            if dx > 0 {
                64
            } else {
                65
            }
        }
        Piece::King => to,
        _ => {
            let ray = match (dx.signum(), dy.signum()) {
                (-1, -1) => 0,
                (-1, 1) => 1,
                (1, -1) => 2,
                (1, 1) => 3,
                (-1, 0) => 4,
                (1, 0) => 5,
                (0, -1) => 6,
                _ => 7,
            };
            ray * 8 + dx.abs().max(dy.abs()) as usize
        }
    };
    from * 80 + index
}
pub fn root_moves(b: &Board) -> Vec<Move> {
    let mut moves = Vec::new();
    b.generate_moves(|g| {
        moves.extend(g);
        false
    });
    moves.sort_unstable_by_key(|&m| ts_order(b, m));
    moves
}
fn least_recapture(b: &Board, target: Square) -> Option<Move> {
    let side = b.side_to_move();
    let diagonal = get_bishop_moves(target, b.occupied());
    let straight = get_rook_moves(target, b.occupied());
    let attackers = [
        get_pawn_attacks(target, !side),
        get_knight_moves(target),
        diagonal,
        straight,
        diagonal | straight,
        get_king_moves(target),
    ];
    for piece in Piece::ALL {
        for from in attackers[piece as usize] & b.colored_pieces(side, piece) {
            let promotion = (piece == Piece::Pawn
                && matches!(target.rank(), Rank::First | Rank::Eighth))
            .then_some(Piece::Queen);
            let m = Move {
                from,
                to: target,
                promotion,
            };
            // Pinned pieces and defended king captures can look like geometric attackers.
            if b.is_legal(m) {
                return Some(m);
            }
        }
    }
    None
}
fn losing_exchange(b: &Board, m: Move, attacker: Piece, victim: Piece) -> bool {
    // If the first recapture already breaks even, the mover can decline the rest.
    // A pawn recapturing on its promotion rank can also gain a queen.
    let promotion_gain = m.promotion.map_or(0, |p| VALUE[p as usize] - 100);
    let first_gain = VALUE[victim as usize] + promotion_gain;
    let enemy = !b.side_to_move();
    let promotion_rank = if enemy == Color::White {
        Rank::Eighth
    } else {
        Rank::First
    };
    let promotion_reply = m.to.rank() == promotion_rank
        && !(get_pawn_attacks(m.to, !enemy) & b.colored_pieces(enemy, Piece::Pawn)).is_empty();
    if attacker == Piece::King
        || first_gain
            >= VALUE[m.promotion.unwrap_or(attacker) as usize]
                + if promotion_reply { 800 } else { 0 }
    {
        return false;
    }
    let mut pos = b.clone();
    let target = m.to;
    let mut gain = [0; 32];
    gain[0] = first_gain;
    pos.play_unchecked(m);
    let mut n = 0;
    while n < 31 {
        let Some(r) = least_recapture(&pos, target) else {
            break;
        };
        n += 1;
        gain[n] = VALUE[pos.piece_on(target).unwrap() as usize] + r.promotion.map_or(0, |_| 800)
            - gain[n - 1];
        pos.play_unchecked(r);
    }
    while n > 0 {
        gain[n - 1] = gain[n - 1].min(-gain[n]);
        n -= 1
    }
    gain[0] < 0
}
impl Engine {
    pub(crate) fn pv_move(&self, b: &Board, path: &[u64], depth: u8) -> Option<Move> {
        let k = key(b);
        self.table[k as usize & (self.table.len() - 1)]
            .iter()
            .find(|e| {
                e.flag == 1 && e.key == k && e.depth >= depth && e.context == context_for(b, path)
            })
            .and_then(|e| e.mv)
            .filter(|&m| b.is_legal(m))
    }
    pub fn new(mb: usize) -> Self {
        let capacity = mb.max(1) * 1024 * 1024 / std::mem::size_of::<[Entry; 2]>();
        let buckets = 1usize << capacity.ilog2();
        Self {
            moves: (0..130).map(|_| Vec::with_capacity(48)).collect(),
            table: vec![[Entry::default(); 2]; buckets.max(1)],
            killers: [[None; 2]; 130],
            history: Box::new([[[0; 64]; 64]; 2]),
            nodes: 0,
            limits: Limits::default(),
            trial: Trial::Baseline,
        }
    }
    fn enter(&mut self) -> Result<(), ()> {
        if self.nodes >= self.limits.nodes
            || self.limits.stop.load(Ordering::Relaxed)
            || (self.nodes & 63 == 0 && now() >= self.limits.deadline)
        {
            return Err(());
        }
        self.nodes += 1;
        Ok(())
    }
    fn ordered(&mut self, b: &Board, ply: usize, tt: Option<Move>, tactical: bool) -> usize {
        let moves = &mut self.moves[ply];
        moves.clear();
        let enemy = b.colors(!b.side_to_move());
        b.generate_moves(|mut group| {
            if tactical {
                let mut targets = enemy;
                if group.piece == Piece::Pawn {
                    targets |= Rank::First.bitboard() | Rank::Eighth.bitboard();
                    if let Some(file) = b.en_passant() {
                        let rank = if b.side_to_move() == Color::White {
                            Rank::Sixth
                        } else {
                            Rank::Third
                        };
                        let ep = Square::new(file, rank);
                        if group.from.file() != file {
                            targets |= ep.bitboard()
                        }
                    }
                }
                group.to &= targets;
            }
            for m in group {
                let cap = captured(b, m);
                let score = if Some(m) == tt {
                    1000000000
                } else if let Some(p) = cap {
                    let mut s = 100000000 + VALUE[p as usize] * 100 - VALUE[group.piece as usize];
                    if self.trial == Trial::Exchange && losing_exchange(b, m, group.piece, p) {
                        s -= 150000000
                    }
                    s
                } else if let Some(p) = m.promotion {
                    50000000 + VALUE[p as usize]
                } else if self.killers[ply].contains(&Some(m)) {
                    10000000
                } else {
                    self.history[b.side_to_move() as usize][m.from as usize][m.to as usize]
                };
                moves.push(((-score, ts_order(b, m) as u16), m));
            }
            false
        });
        moves.sort_unstable_by_key(|v| v.0);
        moves.len()
    }
    fn evaluate(&self, b: &Board) -> i32 {
        evaluate(b, self.trial == Trial::KingDistance)
    }
    pub fn search(
        &mut self,
        b: &Board,
        path: &mut History,
        depth: i32,
        alpha: i32,
        beta: i32,
        ply: usize,
        null: bool,
    ) -> ResultScore {
        if depth <= 0 {
            return self.quiet(
                b,
                path,
                alpha,
                beta,
                ply,
                mobility(b, self.trial == Trial::KingAttack),
            );
        }
        self.enter()?;
        let k = key(b);
        let checked = !b.checkers().is_empty();
        if draw(b, path, k) {
            return Ok(if checked && !has_move(b) {
                -MATE + ply as i32
            } else {
                0
            });
        }
        let context = context_for(b, path);
        let slot = k as usize & (self.table.len() - 1);
        let entry = self.table[slot]
            .iter()
            .find(|e| e.flag != 0 && e.key == k)
            .copied()
            .unwrap_or_default();
        if !null && entry.flag != 0 && entry.depth >= depth as u8 && entry.context == context {
            let score = from_table(entry.score, ply as i32);
            match entry.flag {
                1 => return Ok(score),
                2 if score <= alpha => return Ok(alpha),
                3 if score >= beta => return Ok(beta),
                _ => {}
            }
        }
        if !null
            && depth >= 3
            && beta.abs() < MATE - 128
            && b.halfmove_clock() as i32 + depth < 100
            && !checked
            && !(b.colors(b.side_to_move()) & !(b.pieces(Piece::Pawn) | b.pieces(Piece::King)))
                .is_empty()
            && self.evaluate(b) >= beta
        {
            let mut child = b.null_move().unwrap();
            child.set_halfmove_clock(b.halfmove_clock());
            let score = -self.search(
                &child,
                &mut Vec::new(),
                depth - 3,
                -beta,
                1 - beta,
                ply + 1,
                true,
            )?;
            if score >= beta {
                return Ok(if has_move(b) { beta } else { 0 });
            }
        }
        let mut best = -INF;
        let mut best_move = None;
        let mut a = alpha;
        path.push(k);
        let result = (|| {
            for index in 0..self.ordered(b, ply, entry.mv, false) {
                let m = self.moves[ply][index].1;
                let quiet = captured(b, m).is_none() && m.promotion.is_none();
                let mut child = b.clone();
                child.play_unchecked(m);
                if depth >= 2
                    && !checked
                    && index >= 3
                    && quiet
                    && b.color_on(m.to) != Some(b.side_to_move())
                    && child.checkers().is_empty()
                {
                    let reduction = if depth >= 4 && index >= 7 { 2 } else { 1 };
                    if -self.search(
                        &child,
                        path,
                        depth - 1 - reduction,
                        -a - 1,
                        -a,
                        ply + 1,
                        null,
                    )? <= a
                    {
                        continue;
                    }
                }
                let score = -self.search(&child, path, depth - 1, -beta, -a, ply + 1, null)?;
                if score > best {
                    best = score;
                    best_move = Some(m)
                }
                a = a.max(score);
                if a >= beta {
                    if quiet {
                        if self.killers[ply][0] != Some(m) {
                            self.killers[ply] = [Some(m), self.killers[ply][0]]
                        }
                        self.history[b.side_to_move() as usize][m.from as usize][m.to as usize] +=
                            depth * depth
                    }
                    break;
                }
            }
            Ok(())
        })();
        path.pop();
        result?;
        if best_move.is_none() {
            return Ok(if checked { -MATE + ply as i32 } else { 0 });
        }
        if !null {
            let bucket = &mut self.table[slot];
            let index = bucket
                .iter()
                .position(|e| e.key == k || e.flag == 0)
                .unwrap_or(if bucket[1].depth < bucket[0].depth {
                    1
                } else {
                    0
                });
            let e = &mut bucket[index];
            if e.key != k || e.context != context || e.depth <= depth as u8 {
                *e = Entry {
                    key: k,
                    context,
                    score: from_table(best, -(ply as i32)),
                    depth: depth as u8,
                    flag: if best <= alpha {
                        2
                    } else if best >= beta {
                        3
                    } else {
                        1
                    },
                    mv: best_move,
                }
            }
        }
        Ok(best)
    }
    fn quiet(
        &mut self,
        b: &Board,
        path: &mut History,
        mut a: i32,
        beta: i32,
        ply: usize,
        mob: i32,
    ) -> ResultScore {
        self.enter()?;
        let k = key(b);
        let checked = !b.checkers().is_empty();
        if !has_move(b) {
            return Ok(if checked { -MATE + ply as i32 } else { 0 });
        }
        if draw(b, path, k) {
            return Ok(0);
        }
        if ply >= 128 {
            return Ok(self.evaluate(b));
        }
        if !checked {
            let stand = self.evaluate(b)
                + if b.side_to_move() == Color::White {
                    mob
                } else {
                    -mob
                };
            if stand >= beta {
                return Ok(beta);
            }
            a = a.max(stand)
        }
        path.push(k);
        let result = (|| {
            for index in 0..self.ordered(b, ply, None, !checked) {
                let m = self.moves[ply][index].1;
                let mut child = b.clone();
                child.play_unchecked(m);
                let score = -self.quiet(&child, path, -beta, -a, ply + 1, mob)?;
                if score >= beta {
                    return Ok(beta);
                }
                a = a.max(score)
            }
            Ok(a)
        })();
        path.pop();
        result
    }
}
fn has_move(b: &Board) -> bool {
    b.generate_moves(|_| true)
}
fn context_for(b: &Board, path: &[u64]) -> u64 {
    path.iter()
        .rev()
        .take(b.halfmove_clock() as usize)
        .fold(b.halfmove_clock() as u64, |a, x| {
            a.rotate_left(9).wrapping_mul(0x9e3779b1) ^ x
        })
}
fn draw(b: &Board, path: &[u64], k: u64) -> bool {
    b.halfmove_clock() >= 100
        || insufficient(b)
        || path
            .iter()
            .rev()
            .take(b.halfmove_clock() as usize)
            .filter(|&&old| old == k)
            .nth(1)
            .is_some()
}
fn from_table(s: i32, ply: i32) -> i32 {
    if s >= MATE - 128 {
        s - ply
    } else if s <= -MATE + 128 {
        s + ply
    } else {
        s
    }
}

#[cfg(test)]
mod exchange_tests {
    use super::*;
    use cozy_chess::util::parse_uci_move;

    // Enumerate every legal move and recurse, independently of the fast attacker masks.
    fn recapture_gain(b: &Board, square: Square) -> i32 {
        let mut best: Option<(Piece, Square, Move)> = None;
        b.generate_moves(|group| {
            if group.to.has(square) {
                let candidate = Move {
                    from: group.from,
                    to: square,
                    promotion: (group.piece == Piece::Pawn
                        && matches!(square.rank(), Rank::First | Rank::Eighth))
                    .then_some(Piece::Queen),
                };
                if best.is_none_or(|(p, s, _)| (group.piece, group.from) < (p, s)) {
                    best = Some((group.piece, group.from, candidate));
                }
            }
            false
        });
        let Some((_, _, m)) = best else { return 0 };
        let value = VALUE[b.piece_on(square).unwrap() as usize] + m.promotion.map_or(0, |_| 800);
        let mut next = b.clone();
        next.play_unchecked(m);
        (value - recapture_gain(&next, square)).max(0)
    }

    #[test]
    fn capture_order_matches_full_exchange_sequence() {
        let mut count = 0;
        for row in include_str!("../tests/oracle.tsv").lines() {
            let (b, _) = parse_position(row.split('\t').next().unwrap()).unwrap();
            for m in root_moves(&b) {
                let Some(victim) = captured(&b, m) else {
                    continue;
                };
                let mut next = b.clone();
                next.play_unchecked(m);
                let score = VALUE[victim as usize]
                    + m.promotion.map_or(0, |p| VALUE[p as usize] - 100)
                    - recapture_gain(&next, m.to);
                assert_eq!(
                    losing_exchange(&b, m, b.piece_on(m.from).unwrap(), victim),
                    score < 0
                );
                count += 1;
            }
        }
        assert!(count > 200);
    }

    #[test]
    fn pinned_recaptures_and_promotion_replies() {
        for (fen, uci, loses) in [
            ("4k3/8/2p5/3b4/8/8/8/3RK3 w - - 0 1", "d1d5", true),
            ("2k5/8/2p5/3b4/8/8/8/2RRK3 w - - 0 1", "d1d5", false),
            ("7k/8/8/8/8/8/pR5K/1r6 w - - 0 1", "b2b1", true),
        ] {
            let b: Board = fen.parse().unwrap();
            let m = parse_uci_move(&b, uci).unwrap();
            assert_eq!(
                losing_exchange(&b, m, b.piece_on(m.from).unwrap(), captured(&b, m).unwrap()),
                loses
            );
        }
    }
}
