use cozy_chess::{util::display_uci_move, Board};
use rusty_zephyr::{book::opening, driver::*, position::*, search::*};
#[test]
fn ts_oracle() {
    for line in include_str!("oracle.tsv").lines() {
        let v: Vec<_> = line.split('\t').collect();
        let (b, h) = parse_position(v[0]).unwrap();
        assert_eq!(evaluate(&b, false).to_string(), v[1], "eval {}", v[0]);
        assert_eq!(mobility(&b, false).to_string(), v[2], "mobility {}", v[0]);
        let mut moves: Vec<_> = root_moves(&b)
            .into_iter()
            .map(|m| display_uci_move(&b, m).to_string())
            .collect();
        moves.sort();
        assert_eq!(moves.join(","), v[3], "legal {}", v[0]);
        let book = if b.fullmove_number() <= 5 {
            opening(&b, v[4].parse().unwrap(), false)
        } else {
            None
        };
        if b.fullmove_number() <= 5 {
            assert_eq!(
                book.map(|m| display_uci_move(&b, m).to_string())
                    .as_deref()
                    .unwrap_or("-"),
                v[5],
                "book {}",
                v[0]
            )
        }
        if v[6] != "-" {
            let mut score = 0;
            run(
                &b,
                &h,
                &mut [Engine::new(16)],
                &Config {
                    depth: 2,
                    book: false,
                    ..Default::default()
                },
                |i| score = i.score,
            );
            assert_eq!(score.to_string(), v[6], "depth 2 {}", v[0]);
        }
    }
}
fn perft(b: &Board, d: u8) -> u64 {
    if d == 0 {
        return 1;
    }
    let mut sum = 0;
    b.generate_moves(|g| {
        if d == 1 {
            sum += g.len() as u64
        } else {
            for m in g {
                let mut c = b.clone();
                c.play_unchecked(m);
                sum += perft(&c, d - 1)
            }
        }
        false
    });
    sum
}
#[test]
fn published_perft() {
    let expected = [197281, 4085603, 43238, 422333, 2103487, 3894594];
    for (row, count) in include_str!("oracle.tsv")
        .lines()
        .filter(|l| !l.split('\t').next().unwrap().contains(" moves "))
        .zip(expected)
    {
        assert_eq!(
            perft(
                &parse_position(row.split('\t').next().unwrap()).unwrap().0,
                4
            ),
            count
        )
    }
}

#[test]
fn isolated_trial_terms() {
    let (pawn_ending, _) = parse_position("fen k7/8/4P3/4K3/8/8/8/8 w - - 0 1").unwrap();
    assert!(evaluate(&pawn_ending, true) > evaluate(&pawn_ending, false));
    let (attack, _) = parse_position("fen 6k1/5ppp/8/7Q/2B5/8/8/4K3 w - - 0 1").unwrap();
    assert!(mobility(&attack, true) > mobility(&attack, false));
    let (spanish, _) =
        parse_position("startpos moves e2e4 e7e5 g1f3 b8c6 f1b5 a7a6 b5a4 g8f6 e1g1 f8e7").unwrap();
    assert!(opening(&spanish, 42, false).is_none());
    assert!(opening(&spanish, 42, true).is_some());
}

#[test]
fn repetition_only_counts_legal_en_passant_rights() {
    let position = |s: &str| parse_position(s).unwrap().0;
    let pinned = position("fen k3r3/8/8/3pP3/8/8/8/4K3 w - d6 0 2");
    let no_right = position("fen k3r3/8/8/3pP3/8/8/8/4K3 w - - 0 2");
    assert_eq!(key(&pinned), key(&no_right));
    let legal = position("fen k7/8/8/3pP3/8/8/8/4K3 w - d6 0 2");
    let declined = position("fen k7/8/8/3pP3/8/8/8/4K3 w - - 0 2");
    assert_ne!(key(&legal), key(&declined));
}

#[test]
fn mate_precedes_claimable_draw() {
    let (b, mut h) = parse_position("fen 7k/6Q1/6K1/8/8/8/8/8 b - - 100 81").unwrap();
    assert_eq!(
        Engine::new(1).search(&b, &mut h, 3, -INF, INF, 1, false),
        Ok(-MATE + 1)
    );
}

#[test]
fn reversible_history_and_pawn_reset() {
    let line = "startpos moves g1f3 g8f6 f3g1 f6g8 g1f3 g8f6 f3g1 f6g8";
    let (b, mut h) = parse_position(line).unwrap();
    assert_eq!(h.iter().filter(|&&k| k == key(&b)).count(), 2);
    assert_eq!(
        Engine::new(1).search(&b, &mut h, 3, -INF, INF, 1, false),
        Ok(0)
    );
    assert!(parse_position(&format!("{line} e2e4"))
        .unwrap()
        .1
        .is_empty());
}
