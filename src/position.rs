use crate::tables::{ATTACK, PST_EG, PST_MG};
use cozy_chess::{util::parse_uci_move, *};

pub type History = Vec<u64>;

pub fn captured(b: &Board, m: Move) -> Option<Piece> {
    if b.color_on(m.to) == Some(b.side_to_move()) {
        return None;
    }
    b.piece_on(m.to).or_else(|| {
        (b.piece_on(m.from) == Some(Piece::Pawn) && m.from.file() != m.to.file())
            .then_some(Piece::Pawn)
    })
}
pub fn legal_ep(b: &Board) -> bool {
    b.en_passant().is_some()
        && b.generate_moves(|group| {
            group.piece == Piece::Pawn
                && group
                    .into_iter()
                    .any(|m| m.from.file() != m.to.file() && b.piece_on(m.to).is_none())
        })
}
pub fn key(b: &Board) -> u64 {
    if b.en_passant().is_some() && !legal_ep(b) {
        b.hash_without_ep()
    } else {
        b.hash()
    }
}
pub fn parse_position(s: &str) -> Result<(Board, History), String> {
    let s = s.trim().strip_suffix(" moves").unwrap_or(s);
    let (start, moves) = s.trim().split_once(" moves ").unwrap_or((s.trim(), ""));
    let mut board = if start == "startpos" {
        Board::default()
    } else {
        start
            .trim_start_matches("fen ")
            .parse()
            .map_err(|_| "invalid FEN")?
    };
    let mut history = Vec::new();
    for word in moves.split_whitespace() {
        let m = parse_uci_move(&board, word).map_err(|_| "invalid move")?;
        let old = key(&board);
        board.try_play(m).map_err(|_| "illegal move")?;
        if board.halfmove_clock() == 0 {
            history.clear()
        } else {
            history.push(old)
        }
    }
    Ok((board, history))
}
pub fn insufficient(b: &Board) -> bool {
    if !(b.pieces(Piece::Pawn) | b.pieces(Piece::Rook) | b.pieces(Piece::Queen)).is_empty() {
        return false;
    }
    let bishops = b.pieces(Piece::Bishop);
    let knights = b.pieces(Piece::Knight);
    let dark = BitBoard(0xaa55aa55aa55aa55);
    (bishops | knights).len() <= 1
        || (knights.is_empty() && ((bishops & dark).is_empty() || (bishops & !dark).is_empty()))
}
const PASS_MASK: [[u64; 64]; 2] = {
    let mut result = [[0; 64]; 2];
    let mut s = 0;
    while s < 64 {
        let file = s % 8;
        let line = 0x0101010101010101u64 << file;
        let files =
            line | if file > 0 { line >> 1 } else { 0 } | if file < 7 { line << 1 } else { 0 };
        let rank = s / 8;
        result[0][s] = if rank < 7 {
            files & (u64::MAX << ((rank + 1) * 8))
        } else {
            0
        };
        result[1][s] = files & ((1u64 << (rank * 8)) - 1);
        s += 1;
    }
    result
};
pub fn evaluate(b: &Board, king_distance: bool) -> i32 {
    let mut mg = 0;
    let mut eg = 0;
    let mut phase = 0;
    for color in Color::ALL {
        let sign = if color == Color::White { 1 } else { -1 };
        let enemy = b.colored_pieces(!color, Piece::Pawn);
        for piece in Piece::ALL {
            let pieces = b.colored_pieces(color, piece);
            phase += pieces.len() as i32 * [0, 155, 305, 405, 1050, 0][piece as usize];
            for sq in pieces {
                let idx = sq as usize ^ if color == Color::Black { 56 } else { 0 };
                mg += sign * PST_MG[piece as usize][idx];
                eg += sign * PST_EG[piece as usize][idx];
                if piece == Piece::Pawn {
                    if enemy.0 & PASS_MASK[color as usize][sq as usize] == 0 {
                        mg += sign * [0, 0, 4, 8, 15, 25, 40, 0][idx / 8];
                        eg += sign * [0, 4, 8, 15, 28, 50, 85, 0][idx / 8];
                        if king_distance
                            && (b.occupied() & !(b.pieces(Piece::King) | b.pieces(Piece::Pawn)))
                                .is_empty()
                        {
                            let file = sq.file() as i32;
                            let block_rank = sq.rank() as i32 + sign;
                            let distance = |king: Square| {
                                (king.file() as i32 - file as i32)
                                    .abs()
                                    .max((king.rank() as i32 - block_rank).abs())
                            };
                            eg += sign
                                * (idx as i32 / 8)
                                * 2
                                * (distance(b.king(!color)) - distance(b.king(color)));
                        }
                    }
                }
            }
        }
    }
    let phase = (phase - 435).clamp(0, 4820);
    let score = (mg * phase + eg * (4820 - phase)) / 4820;
    if b.side_to_move() == Color::White {
        score
    } else {
        -score
    }
}
pub fn attacks(b: &Board, s: Square, p: Piece, c: Color) -> BitBoard {
    match p {
        Piece::Pawn => get_pawn_attacks(s, c),
        Piece::Knight => get_knight_moves(s),
        Piece::Bishop => get_bishop_moves(s, b.occupied()),
        Piece::Rook => get_rook_moves(s, b.occupied()),
        Piece::Queen => get_bishop_moves(s, b.occupied()) | get_rook_moves(s, b.occupied()),
        Piece::King => get_king_moves(s),
    }
}
pub fn mobility(b: &Board, king_attack: bool) -> i32 {
    let mut total = 0;
    for color in Color::ALL {
        let zone = get_king_moves(b.king(!color));
        let mut attackers = 0;
        let mut score = 0;
        for p in Piece::ALL {
            let weights = &ATTACK[p as usize];
            for s in b.colored_pieces(color, p) {
                let targets = attacks(b, s, p, color);
                if king_attack && p != Piece::King && !(targets & zone).is_empty() {
                    attackers += 1
                }
                score += weights[0] * (targets & !b.occupied()).len() as i32;
                for t in targets & b.occupied() {
                    let i = b.piece_on(t).unwrap() as usize + 1;
                    score += weights[i + if b.color_on(t) == Some(color) { 6 } else { 0 }];
                }
            }
        }
        if king_attack && attackers >= 2 {
            score += 8 * attackers * (attackers - 1)
        }
        total += if color == Color::White { score } else { -score };
    }
    total
}
