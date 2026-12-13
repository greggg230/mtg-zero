//! The history's memo (ENGINE.md 286.10; `history_encode::write_history_memo`): a row written through the memo is
//! the row written afresh, bit for bit, across what a search does to a game - clones, worlds dealt for either
//! viewer with different seeds (another world's identities, `hist_order` sorting a run otherwise), steps down a
//! line, back to the root, a shorter line after a longer one - and along the real game.

use engine::az::eoe::MtgEoeAz;
use engine::az::history_encode::{history_memo_stats, set_history_memo, MemoStats};
use engine::az::v9::MtgV9Az;
use zero_search::game::{make_bot, SearchGame};
use zero_search::rng::Rng;
use zero_search::tail::TailBuf;

type Row = (Vec<u32>, Vec<u16>, Vec<u32>, Vec<u32>);

/// `viewer`'s row of `g`, through the memo or afresh: the head's and the sealed tail's floats as bits.
fn row<G: SearchGame>(g: &G, viewer: usize, memo: bool) -> Row {
    set_history_memo(memo);
    let mut head = vec![0.0f32; G::NUM_FEATURES];
    let mut tb = TailBuf::new(G::TAILS);
    g.encode_row(viewer, &mut head, &mut tb);
    tb.seal();
    let bits = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<u32>>();
    // (the driver's buffer, the history's tokens kept sparse - zero-core docs/az.md 88.6: the same row densified)
    let mut ts = TailBuf::with_sparse(G::TAILS, G::SPARSE_SEGS);
    let mut h2 = vec![0.0f32; G::NUM_FEATURES];
    g.encode_row(viewer, &mut h2, &mut ts);
    ts.seal();
    let mut dv = Vec::new();
    ts.dense_into(&mut dv);
    assert!(bits(&h2) == bits(&head) && ts.seg() == tb.seg() && ts.slot() == tb.slot() && bits(&dv) == bits(tb.val()), "the sparse buffer's row differs from the dense one");
    (bits(&head), tb.seg().to_vec(), tb.slot().to_vec(), bits(tb.val()))
}

/// Both viewers' rows of `g` through the memo equal the fresh ones (-> rows compared).
fn same_rows<G: SearchGame>(g: &G, what: &str) -> u64 {
    for v in 0..2 {
        let (a, b) = (row(g, v, true), row(g, v, false));
        assert!(a == b, "{what}: P{v}'s row through the memo differs from the fresh row");
    }
    2
}

/// Self-play of `games` games (heuristic bots); at every other decision a search-like sequence from the root.
fn check<G: SearchGame>(name: &str, spec: &str, games: u64) -> (u64, MemoStats) {
    let sp = G::parse_spec(spec).unwrap();
    let mut rng = Rng::new(286_10);
    let mut rows = 0u64;
    let s0 = history_memo_stats();
    for s in 0..games {
        let mut g = G::new_game(&sp, 2, 286_100 + s).unwrap();
        let mut bots = [make_bot::<G>(&sp, "heuristic", s).unwrap(), make_bot::<G>(&sp, "heuristic", s + 9).unwrap()];
        let (mut l, mut ck) = (Vec::new(), Vec::new());
        let mut dec = 0u64;
        while let Some(p) = g.to_move() {
            rows += same_rows(&g, &format!("{name} game {s} decision {dec}"));
            if dec % 2 == 0 {
                for sim in 0..6u64 {
                    // a world for the decider, or for the other player (its rows: another world's identities)
                    let mut w = g.clone();
                    w.determinize(if sim % 3 == 2 { 1 - p } else { p }, &mut rng);
                    for depth in 0..=(sim % 4) {
                        rows += same_rows(&w, &format!("{name} game {s} decision {dec} sim {sim} depth {depth}"));
                        if w.to_move().is_none() {
                            break;
                        }
                        w.legal_actions(&mut l);
                        let a = l[(rng.next_u64() % l.len() as u64) as usize];
                        if w.step(a, &mut ck).is_err() {
                            break;
                        }
                    }
                }
            }
            g.legal_actions(&mut l);
            let a = bots[p].choose(&g, &l);
            g.step(a, &mut ck).unwrap();
            dec += 1;
        }
    }
    let s1 = history_memo_stats();
    let d = MemoStats {
        rows: s1.rows - s0.rows,
        reused: s1.reused - s0.reused,
        written: s1.written - s0.written,
        reordered: s1.reordered - s0.reordered,
        rekeyed: s1.rekeyed - s0.rekeyed,
    };
    println!("HISTORY MEMO {name}: {rows} rows compared; {d:?}");
    (rows, d)
}

#[test]
fn the_memo_writes_the_fresh_rows() {
    let names = engine::az::constructed::Decklist::izzet_delver().main_names();
    let delver = serde_json::json!({"max_turns": 60, "constructed": true, "decks": {"p0": names, "p1": names}}).to_string();
    let (r1, d1) = check::<MtgV9Az>("delver", &delver, 2);
    let (r2, d2) = check::<MtgV9Az>("cube", r#"{"max_turns": 60}"#, 2);
    let eoe = r#"{"sealed": {"set": "eoe", "collation": "arena", "best_share": 0.5}, "max_turns": 60}"#;
    let (r3, d3) = check::<MtgEoeAz>("eoe", eoe, 2);
    set_history_memo(true);
    assert!(r1 + r2 + r3 > 2_000, "{}", r1 + r2 + r3);
    for d in [d1, d2, d3] {
        // (the memo was used, mostly reused, and met other worlds' orders)
        assert!(d.rows > 300 && d.reused > 10 * d.written, "{d:?}");
    }
    assert!(d1.reordered + d2.reordered + d3.reordered > 0, "no row sorted a run otherwise");
}

/// The encode time of a search's leaf rows through the memo and afresh (`COST_GAMES` games a pool, default 3): at
/// every decision 8 leaves (a clone, a world for the decider, 0-3 random steps), each leaf's decider's row timed
/// through the memo and afresh in turn (which first alternates). The row's head and every other tail segment
/// included, `TailBuf::seal` included.
#[test]
#[ignore]
fn history_memo_cost() {
    fn run<G: SearchGame>(name: &str, spec: &str, games: u64) {
        let sp = G::parse_spec(spec).unwrap();
        let mut rng = Rng::new(7);
        let mut head = vec![0.0f32; G::NUM_FEATURES];
        let mut tb = TailBuf::new(G::TAILS);
        let (mut t_on, mut t_off, mut rows) = (std::time::Duration::ZERO, std::time::Duration::ZERO, 0u64);
        for s in 0..games {
            let mut g = G::new_game(&sp, 2, 286_200 + s).unwrap();
            let mut bots = [make_bot::<G>(&sp, "heuristic", s).unwrap(), make_bot::<G>(&sp, "heuristic", s + 9).unwrap()];
            let (mut l, mut ck) = (Vec::new(), Vec::new());
            while let Some(p) = g.to_move() {
                for sim in 0..8u64 {
                    let mut w = g.clone();
                    w.determinize(p, &mut rng);
                    for _ in 0..sim % 4 {
                        w.legal_actions(&mut l);
                        let a = l[(rng.next_u64() % l.len() as u64) as usize];
                        if w.step(a, &mut ck).is_err() || w.to_move().is_none() {
                            break;
                        }
                    }
                    let Some(v) = w.to_move() else { continue };
                    for k in 0..2 {
                        let on = (k == 0) ^ (rows % 2 == 1);
                        set_history_memo(on);
                        let a = std::time::Instant::now();
                        head.fill(0.0);
                        tb.clear();
                        w.encode_row(v, &mut head, &mut tb);
                        tb.seal();
                        if on {
                            t_on += a.elapsed();
                        } else {
                            t_off += a.elapsed();
                        }
                    }
                    rows += 1;
                }
                g.legal_actions(&mut l);
                let a = bots[p].choose(&g, &l);
                g.step(a, &mut ck).unwrap();
            }
        }
        set_history_memo(true);
        let us = |t: std::time::Duration| t.as_secs_f64() * 1e6 / rows as f64;
        println!(
            "HISTORY MEMO COST {name}: {rows} leaf rows; encode a row afresh {:.2} us, through the memo {:.2} us (x{:.2})",
            us(t_off),
            us(t_on),
            us(t_on) / us(t_off)
        );
    }
    let games: u64 = std::env::var("COST_GAMES").ok().and_then(|s| s.parse().ok()).unwrap_or(3);
    let names = engine::az::constructed::Decklist::izzet_delver().main_names();
    let delver = serde_json::json!({"max_turns": 60, "constructed": true, "decks": {"p0": names, "p1": names}}).to_string();
    run::<MtgV9Az>("delver", &delver, games);
    run::<MtgV9Az>("cube", r#"{"max_turns": 60}"#, games);
    run::<MtgEoeAz>("eoe", r#"{"sealed": {"set": "eoe", "collation": "arena", "best_share": 0.5}, "max_turns": 60}"#, games);
}
