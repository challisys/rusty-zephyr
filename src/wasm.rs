use crate::{
    driver::{run, Config},
    position::parse_position,
    search::Engine,
};
use cozy_chess::util::display_uci_move;
use std::cell::RefCell;

thread_local! { static ENGINE: RefCell<Engine> = RefCell::new(Engine::new(8)); }

#[no_mangle]
pub extern "C" fn new_game() {
    ENGINE.with(|engine| *engine.borrow_mut() = Engine::new(8));
}

// The JS worker writes a UCI position into this owned buffer, then transfers it back.
#[no_mangle]
pub extern "C" fn input_buffer(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()) as *mut u8
}
#[no_mangle]
pub unsafe extern "C" fn choose_move(
    ptr: *mut u8,
    len: usize,
    ms: u32,
    depth: u8,
    seed: u32,
) -> u32 {
    let bytes = Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len));
    let Ok(input) = std::str::from_utf8(&bytes) else {
        return 0;
    };
    let Ok((b, h)) = parse_position(input) else {
        return 0;
    };
    let cfg = Config {
        depth: if depth == 0 { 64 } else { depth.min(64) },
        hard: ms as f64,
        book: depth == 0,
        seed,
        ..Default::default()
    };
    let chosen = ENGINE.with(|engine| {
        run(
            &b,
            &h,
            std::slice::from_mut(&mut *engine.borrow_mut()),
            &cfg,
            |_| {},
        )
    });
    let Some(m) = chosen else {
        return 0;
    };
    let text = display_uci_move(&b, m).to_string();
    let t = text.as_bytes();
    let square = |i: usize| (t[i] - b'a') as u32 + 8 * (t[i + 1] - b'1') as u32;
    1 + square(0) + 64 * square(2) + 4096 * t.get(4).copied().unwrap_or(0) as u32
}
