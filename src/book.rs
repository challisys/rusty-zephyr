use crate::position::legal_ep;
use cozy_chess::{util::parse_uci_move, *};
use std::{collections::HashMap, sync::OnceLock};

pub fn mix(mut n: u32) -> u32 {
    n = (n ^ (n >> 16)).wrapping_mul(0x7feb352d);
    n = (n ^ (n >> 15)).wrapping_mul(0x846ca68b);
    n ^ (n >> 16)
}
fn ts_key(b: &Board) -> u64 {
    let mut lo = 0;
    let mut hi = 0;
    let mut salt = |i: u32| {
        lo ^= mix(i + 1);
        hi ^= mix(i.wrapping_add(0x9e3779b9))
    };
    salt(768 + b.side_to_move() as u32);
    let mut rights = 0;
    for color in Color::ALL {
        let r = b.castle_rights(color);
        rights |=
            ((r.short.is_some() as u32) | ((r.long.is_some() as u32) << 1)) << (2 * color as u32);
        for piece in Piece::ALL {
            for s in b.colored_pieces(color, piece) {
                salt(s as u32 * 12 + color as u32 * 6 + piece as u32)
            }
        }
    }
    salt(770 + rights);
    if let Some(f) = b.en_passant() {
        if legal_ep(b) {
            salt(786 + f as u32)
        }
    }
    ((hi as u64 & 0x1fffff) << 32) | lo as u64
}
type Book = HashMap<u64, Vec<(u16, u32)>>;
fn decode(data: &[u8]) -> Book {
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut digit = [0u8; 256];
    for (i, c) in alphabet.iter().enumerate() {
        digit[*c as usize] = i as u8
    }
    let mut book = Book::new();
    let mut i = 0;
    let mut digits = [0; 9];
    while i < data.len() {
        let shared = (data[i] - b'0') as usize;
        i += 1;
        for d in &mut digits[shared..] {
            *d = digit[data[i] as usize];
            i += 1
        }
        let key = digits.iter().fold(0u64, |k, d| 64 * k + *d as u64);
        let mut read = || {
            let n = digit[data[i] as usize];
            i += 1;
            n
        };
        let count = read();
        let mut choices = Vec::new();
        let mut total = 0;
        for _ in 0..count {
            let code = read() as u16 * 64 + read() as u16;
            let mut shift = 0;
            loop {
                let d = read();
                total += ((d % 32) as u32) << shift;
                if d < 32 {
                    break;
                }
                shift += 5
            }
            choices.push((code, total));
        }
        book.insert(key, choices);
    }
    book
}
pub fn opening(b: &Board, seed: u32, extended: bool) -> Option<Move> {
    static BOOK: OnceLock<Book> = OnceLock::new();
    static EXTRA: OnceLock<Book> = OnceLock::new();
    if b.fullmove_number() > if extended { 8 } else { 5 } {
        return None;
    }
    let k = ts_key(b);
    let base = BOOK.get_or_init(|| decode(include_bytes!("book.txt")));
    let choices = base.get(&k).or_else(|| {
        extended
            .then(|| {
                EXTRA
                    .get_or_init(|| decode(include_bytes!("extra-book.txt")))
                    .get(&k)
            })
            .flatten()
    })?;
    let roll = mix(seed ^ k as u32 ^ (k >> 32) as u32) as u64 * choices.last()?.1 as u64;
    let code = choices
        .iter()
        .find(|(_, total)| roll < (*total as u64) << 32)?
        .0;
    let s = format!(
        "{}{}",
        Square::index((code / 64) as usize),
        Square::index((code % 64) as usize)
    );
    let m = parse_uci_move(b, &s).ok()?;
    b.is_legal(m).then_some(m)
}
