//! The deck choice by an evaluator (ENGINE.md 112): the exported evaluator's scorer against torch's scores (the
//! fixtures `tests/data/scorer_*.json`, made by `python -m mtgz.sealed.scorer fixtures`), its loud refusals, the spec
//! key, the choice (the best candidate of the seat's own pool, no decision, a function of the seed and the file), the
//! prior of a choosing seat (its samples choose as the seat does), and the game log (the evaluator's sha256 and score
//! beside the chosen deck; the game replays from its spec line). The colour floor (ENGINE.md 282, `pair_floor`): its
//! key, its draws (the explore draw untouched, the pair seat the evaluator's best of a drawn colour set) and its log.
//! The card floor (ENGINE.md 285, `card_floor`): its key, the target draw (by coverage weight), the builder's forced
//! builds (the five-colour cards included), the card seat (the evaluator's best deck holding its target; explore and
//! pair seats untouched), the candidates' JSON, the log and the evaluation spec. Balanced colour pairs (ENGINE.md 295,
//! `pair_balance`): the key and its refusals, the uniform target pair, the balanced seat (the evaluator's pick of the first
//! pool dealt with its pair; explore and card seats untouched), the cap, the candidates' JSON, the log, the evaluation spec.

use engine::az::eoe::MtgEoeAz;
use engine::az::hidden_decks::{check_sample, DeckPrior, DeckWant, SealedPrior};
use engine::az::sealed::{self, builder, scorer, Mode, SealedSpec, SeatPick};
use engine::az::{MtgAz, MtgSpec};
use engine::rng::Rng;
use zero_search::game::SearchGame;

fn data(name: &str) -> String {
    format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR")).replace('\\', "/")
}

fn ids(names: &[serde_json::Value]) -> Vec<u16> {
    names.iter().map(|n| sealed::db().expect_id(n.as_str().unwrap()).unwrap()).collect()
}

fn choice_spec(kind: &str, k: u8, explore: f64, extra: &str) -> MtgSpec {
    let path = data(&format!("scorer_{kind}.json"));
    MtgSpec::parse(&format!(
        r#"{{"sealed": {{"set": "eoe", "collation": "paper", "deck_choice": {{"k": {k}, "explore": {explore}, "by": "evaluator", "evaluator": "{path}"{extra}}}}}, "max_turns": 30}}"#
    ))
    .unwrap()
}

/// The fixtures: `python -m mtgz.sealed.scorer fixtures` (random evaluators of every kind, exported by
/// `mtgz.sealed.evaluator`'s `Evaluator.export`, and torch's scores of 48 decks).
const FIXTURES: [&str; 4] = ["linear", "set", "pair", "pair_linear"];

#[test]
fn the_scorer_scores_as_torch_does() {
    let check: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(data("scorer_check.json")).unwrap()).unwrap();
    let decks: Vec<Vec<u16>> = check["decks"].as_array().unwrap().iter().map(|d| ids(d.as_array().unwrap())).collect();
    assert!(decks.len() >= 40);
    for name in FIXTURES {
        let path = data(&format!("scorer_{name}.json"));
        let s = scorer::load(&path, sealed::db()).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(s.sha256, scorer::sha256(&bytes), "the sha256 of the bytes");
        match name {
            "pair" => assert_eq!((s.kind, s.field_decks()), (scorer::Kind::Pair { base: scorer::Base::Set { d: 4, k: 3, hidden: 8 }, dim: 3 }, 24)),
            "pair_linear" => assert_eq!((s.kind, s.field_decks()), (scorer::Kind::Pair { base: scorer::Base::Linear, dim: 0 }, 24)),
            _ => assert_eq!(s.field_decks(), 0),
        }
        let want: Vec<f64> = check[name].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
        let mut worst = 0.0f64;
        for (d, w) in decks.iter().zip(&want) {
            let got = s.score(d).unwrap();
            worst = worst.max((got - w).abs());
        }
        println!("{name}: {} decks, the largest |engine - torch| {worst:.2e}", decks.len());
        assert!(worst < 1e-5, "{name}: {worst}");
        // the deck's order does not matter, and the spread of the scores is real (a fixture that tests something)
        let mut rev = decks[0].clone();
        rev.reverse();
        assert_eq!(s.score(&rev).unwrap(), s.score(&decks[0]).unwrap());
        let (lo, hi) = want.iter().fold((1.0f64, 0.0f64), |(a, b), &x| (a.min(x), b.max(x)));
        assert!(hi - lo > 0.05, "{name}: the fixture's scores spread {lo}..{hi}");
        let again = scorer::load(&path, sealed::db()).unwrap();
        assert!(std::sync::Arc::ptr_eq(&s, &again) || again.sha256 == s.sha256, "read once per process (or again, the same)");
    }
}

#[test]
fn the_scorer_refuses_what_it_cannot_score() {
    let db = sealed::db();
    let base: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(data("scorer_set.json")).unwrap()).unwrap();
    let pair: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(data("scorer_pair.json")).unwrap()).unwrap();
    let bad = |v0: &serde_json::Value, f: &dyn Fn(&mut serde_json::Value), what: &str| {
        let mut v = v0.clone();
        f(&mut v);
        let e = scorer::Scorer::parse(v.to_string().as_bytes(), "x.json", db).unwrap_err();
        assert!(e.contains(what), "{what}: {e}");
    };
    let pop = |v: &mut serde_json::Value| v.as_array_mut().unwrap().pop().map(|_| ()).unwrap();
    bad(&base, &|v| v["format"] = serde_json::json!("other"), "not an mtgz-deck-evaluator-export");
    bad(&base, &|v| v["version"] = serde_json::json!(2), "version");
    bad(&base, &|v| v["kind"] = serde_json::json!("triple"), "kind \"triple\"");
    bad(&base, &|v| v["features"]["names"][3] = serde_json::json!("x"), "deck features");
    bad(&base, &|v| v["features"]["std"][0] = serde_json::json!(0.0), "std");
    bad(&base, &|v| v["cards"]["names"][0] = serde_json::json!("No Such Card"), "not a card of the EoE table");
    bad(&base, &|v| v["cards"]["names"][1] = v["cards"]["names"][0].clone(), "twice");
    bad(&base, &|v| v["cards"]["land"][0] = serde_json::json!(0.5), "not 0 or 1");
    bad(&base, &|v| pop(&mut v["cards"]["mv"]), "cards.mv");
    bad(&base, &|v| pop(&mut v["members"][0]["wc"]), "wc");
    bad(&base, &|v| pop(&mut v["members"][1]["emb"]), "emb");
    bad(&base, &|v| v["members"][0]["b1"] = serde_json::json!([1.0]), "b1");
    bad(&base, &|v| v["members"] = serde_json::json!([]), "no members");
    bad(&base, &|v| v["hyper"] = serde_json::json!({}), "hyper.d");
    bad(&pair, &|v| v["field"] = serde_json::Value::Null, "without a stored field");
    bad(&pair, &|v| v["field"]["decks"][0][0] = serde_json::json!([9999, 1]), "field deck 0");
    bad(&pair, &|v| v["hyper"]["base"] = serde_json::json!("deep"), "hyper.base");
    bad(&pair, &|v| v["members"][0]["strength"]["bias"] = serde_json::json!(0.5), "no bias");
    bad(&pair, &|v| pop(&mut v["members"][0]["W"]), "W");
    let e = scorer::load(&data("no_such_scorer.json"), db).unwrap_err();
    assert!(e.contains("no_such_scorer"), "{e}");
    // a card out of the table: an error at scoring, never a dropped card; Paradox Haze is in the registry's order but
    // not the table's (`in_table` 0)
    let mut v = base.clone();
    let name = v["cards"]["names"][0].as_str().unwrap().to_string();
    v["cards"]["in_table"][0] = serde_json::json!(0.0);
    let s = scorer::Scorer::parse(v.to_string().as_bytes(), "short.json", db).unwrap();
    let card = db.expect_id(&name).unwrap();
    assert!(!s.has(card) && s.score(&[card; 40]).unwrap_err().contains("not in its table"));
    let names: Vec<&str> = base["cards"]["names"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect();
    let haze = names.iter().position(|&n| n == "Paradox Haze").expect("Paradox Haze has its line");
    assert_eq!(base["cards"]["in_table"][haze].as_f64(), Some(0.0));
}

#[test]
fn the_evaluator_choice_key_parses_and_refuses() {
    for kind in ["linear", "set", "pair"] {
        let s = choice_spec(kind, 8, 0.25, "");
        let sl = s.sealed.as_deref().unwrap();
        let dc = sl.deck_choice.as_ref().unwrap();
        let e = dc.evaluator().expect("by an evaluator");
        assert_eq!((dc.k, dc.explore.0, e.temperature, dc.seats), (8, 0.25, 0.0, [true, true]));
        assert_eq!(e.scorer.path, data(&format!("scorer_{kind}.json")));
        assert_eq!(SealedSpec::parse(&sl.to_json()).unwrap(), *sl, "the JSON round trip");
        let j = sl.to_json();
        assert_eq!(j["deck_choice"]["evaluator_sha"], serde_json::json!(e.scorer.sha_hex()));
        assert_eq!(j["deck_choice"]["by"], "evaluator");
    }
    // the value choice's JSON as before (no key of the evaluator's), seats only when not both
    let v = MtgSpec::parse(r#"{"sealed": {"set": "eoe", "collation": "arena", "deck_choice": {"k": 4}}}"#).unwrap();
    assert_eq!(v.sealed.as_deref().unwrap().to_json()["deck_choice"], serde_json::json!({"k": 4, "explore": 0.1}));
    let v = MtgSpec::parse(r#"{"sealed": {"set": "eoe", "collation": "arena", "deck_choice": {"k": 4, "by": "value", "seats": [1]}}}"#).unwrap();
    let dc = v.sealed.as_deref().unwrap().deck_choice.clone().unwrap();
    assert_eq!((dc.seats, dc.evaluator().is_none()), ([false, true], true));
    assert_eq!(v.sealed.as_deref().unwrap().to_json()["deck_choice"], serde_json::json!({"k": 4, "explore": 0.1, "seats": [1]}));
    // a pinned sha256, a temperature
    let sha = scorer::sha256(&std::fs::read(data("scorer_set.json")).unwrap());
    let ok = choice_spec("set", 4, 0.0, &format!(r#", "evaluator_sha": "{}", "temperature": 0.02, "seats": [0]"#, scorer::hex(&sha)));
    let dc = ok.sealed.as_deref().unwrap().deck_choice.clone().unwrap();
    assert_eq!((dc.evaluator().unwrap().temperature, dc.seats), (0.02, [true, false]));
    let path = data("scorer_set.json");
    let refused = |dc: String, what: &str| {
        let e = MtgSpec::parse(&format!(r#"{{"sealed": {{"set": "eoe", "collation": "arena", "deck_choice": {dc}}}}}"#)).unwrap_err();
        assert!(e.contains(what), "{dc}: {e}");
    };
    refused(format!(r#"{{"by": "evaluator", "evaluator": "{path}", "evaluator_sha": "{}"}}"#, "0".repeat(64)), "not the spec's");
    refused(r#"{"by": "evaluator"}"#.into(), "needs \"evaluator\"");
    refused(format!(r#"{{"evaluator": "{path}"}}"#), "deck choice by an evaluator's");
    refused(r#"{"by": "network"}"#.into(), "by must be");
    refused(r#"{"by": "evaluator", "evaluator": "C:/no/such/file.json"}"#.into(), "file.json");
    refused(format!(r#"{{"by": "evaluator", "evaluator": "{path}", "temperature": -1}}"#), "temperature");
    refused(format!(r#"{{"by": "evaluator", "evaluator": "{path}", "seats": [0, 0]}}"#), "seats");
    refused(format!(r#"{{"by": "evaluator", "evaluator": "{path}", "seats": [2]}}"#), "seats");
    refused(format!(r#"{{"by": "evaluator", "evaluator": "{path}", "evaluator_sha": "abc"}}"#), "64 hex");
}

#[test]
fn the_evaluator_chooses_the_best_candidate_of_the_seats_own_pool() {
    let db = sealed::db();
    for kind in ["linear", "set", "pair"] {
        let s = choice_spec(kind, 8, 0.25, "");
        let sl = s.sealed.as_deref().unwrap();
        let dc = sl.deck_choice.as_ref().unwrap();
        let sc = &dc.evaluator().unwrap().scorer;
        let (mut chosen, mut explored, mut not_first) = (0, 0, 0);
        for seed in 0..40u64 {
            let a = MtgAz::new(&s, seed).unwrap();
            assert!(a.deck_choice().is_none() && !a.value_choice(), "no decision: the game begins");
            let b = MtgAz::new(&s, seed).unwrap();
            for p in 0..2u8 {
                assert_eq!(a.m.deck(p), b.m.deck(p), "a function of the seed and the file");
                let (cands, ps) = sl.candidates(seed, p).unwrap().unwrap();
                let how = a.m.how[p as usize].unwrap();
                assert_eq!(how.pool_seed, ps);
                match sealed::explore_pick(seed, p, dc.explore.0, dc.k) {
                    Some(j) => {
                        explored += 1;
                        assert_eq!((how.mode, how.candidate, how.evaluator, how.score), (Mode::Explore, Some(j), None, None));
                        assert_eq!(a.m.deck(p), cands[j as usize].deck);
                    }
                    None => {
                        chosen += 1;
                        let scores: Vec<f64> = cands.iter().map(|c| sc.score(&c.deck).unwrap()).collect();
                        let j = (0..scores.len()).fold(0, |b, i| if scores[i] > scores[b] { i } else { b });
                        not_first += (j != 0) as u32;
                        assert_eq!((how.mode, how.candidate, how.evaluator), (Mode::Chosen, Some(j as u8), Some(sc.sha256)));
                        assert_eq!(how.score.map(f64::from_bits), Some(scores[j]));
                        assert_eq!(a.m.deck(p), cands[j].deck);
                        // the game is played with it: the starting library and hand are the chosen deck
                        let g = &a.g;
                        let mut d: Vec<u16> = g.player(p).library.iter().chain(g.player(p).hand.iter()).map(|&c| g.obj(c).def).collect();
                        d.sort_unstable();
                        assert_eq!(d, cands[j].deck);
                    }
                }
            }
            assert_eq!(a.m.deck_priors[0].as_ref().unwrap().name(), "sealed+evaluator");
        }
        println!("{kind}: {chosen} seats chose ({not_first} not the best guess), {explored} explored");
        assert!(chosen > 40 && explored > 5 && not_first > 5, "{chosen} {explored} {not_first}");
        // no hidden information: a seat's choice reads its own pool only (the other seat given two different pools)
        for seed in 0..12u64 {
            let other: Vec<serde_json::Value> = SealedSpec::parse(&serde_json::json!({"set": "eoe", "collation": "paper"}))
                .unwrap()
                .pool_of(seed + 100, 1)
                .unwrap()
                .unwrap()
                .0
                .iter()
                .map(|&d| serde_json::json!(db.def(d).name))
                .collect();
            let mut v: serde_json::Value = serde_json::from_str(&format!(r#"{{"sealed": {}, "max_turns": 30}}"#, sl.to_json())).unwrap();
            let x = MtgAz::new(&MtgSpec::parse(&v.to_string()).unwrap(), seed).unwrap();
            v["sealed"]["p1"] = serde_json::json!({"pool": other});
            let y = MtgAz::new(&MtgSpec::parse(&v.to_string()).unwrap(), seed).unwrap();
            assert_eq!(x.m.deck(0), y.m.deck(0), "seed {seed}: seat 0's choice does not see seat 1's pool");
            assert_eq!(x.m.how[0], y.m.how[0]);
        }
    }
    // `seats`: only seat 0 chooses; seat 1 plays the spec's seat (here the best guess: best_share 1)
    let s = MtgSpec::parse(&format!(
        r#"{{"sealed": {{"set": "eoe", "collation": "paper", "best_share": 1.0, "deck_choice": {{"k": 8, "explore": 0.0, "by": "evaluator", "evaluator": "{}", "seats": [0]}}}}}}"#,
        data("scorer_set.json")
    ))
    .unwrap();
    let sl = s.sealed.as_deref().unwrap();
    for seed in 0..10u64 {
        let a = MtgAz::new(&s, seed).unwrap();
        assert_eq!(a.m.how[0].unwrap().mode, Mode::Chosen);
        assert_eq!(a.m.how[1].unwrap().mode, Mode::Best);
        assert_eq!(a.m.deck(1), sl.seat(seed, 1).unwrap().0.deck);
        assert!(sl.candidates(seed, 1).unwrap().is_none());
        assert_eq!(a.m.deck_priors[0].as_ref().unwrap().name(), "sealed+evaluator");
        assert_eq!(a.m.deck_priors[1].as_ref().unwrap().name(), "sealed", "seat 1's prior: the mixed field's");
    }
}

#[test]
fn the_temperature_draws_by_the_softmax_of_the_scores() {
    let scores = [0.50, 0.52, 0.47, 0.52];
    assert_eq!(sealed::pick_by_score(&scores, 0.0, &mut Rng::new(1)), 1, "argmax: the first of the best");
    let t = 0.02;
    let w: Vec<f64> = scores.iter().map(|s| ((s - 0.52) / t).exp()).collect();
    let z: f64 = w.iter().sum();
    let mut n = [0u32; 4];
    let mut rng = Rng::new(7);
    let draws = 40_000;
    for _ in 0..draws {
        n[sealed::pick_by_score(&scores, t, &mut rng)] += 1;
    }
    for i in 0..4 {
        let p = w[i] / z;
        let se = (p * (1.0 - p) / draws as f64).sqrt();
        assert!((n[i] as f64 / draws as f64 - p).abs() < 4.0 * se + 1e-9, "{i}: {} vs {p}", n[i]);
    }
    // a temperature in a game: the seat's own generator, the same pick from the same seed
    let s = choice_spec("set", 8, 0.0, r#", "temperature": 0.05"#);
    let picks: Vec<Option<u8>> = (0..20u64).map(|seed| MtgAz::new(&s, seed).unwrap().m.how[0].unwrap().candidate).collect();
    let again: Vec<Option<u8>> = (0..20u64).map(|seed| MtgAz::new(&s, seed).unwrap().m.how[0].unwrap().candidate).collect();
    assert_eq!(picks, again);
}

/// A choosing seat's prior (ENGINE.md 112, 277.7): named `sealed+evaluator`, it records the seat's choice, but the
/// stated model (ENGINE.md 277) does not read it - one fitted parameter set stands for the field - so it samples as
/// the plain prior, draw for draw, and keeps the contract on shown cards of real chosen decks, mostly in their colours
/// (until 277 the prior made the seat's own choice among its candidates of a pool: those assertions went with it).
#[test]
fn the_prior_of_a_choosing_seat_chooses_as_the_seat_does() {
    let db = sealed::db();
    let s = choice_spec("set", 8, 0.0, "");
    let sl = s.sealed.as_deref().unwrap();
    let prior = SealedPrior::of_seat(sl, 0);
    assert_eq!(prior.name(), "sealed+evaluator");
    let plain = SealedPrior::of_spec(sl);
    let empty = DeckWant { db, n: 40, shown: &[], companion: None, tilt: None, pick: None, seen: None };
    for i in 0..24u64 {
        let got = prior.sample(&empty, &mut Rng::new(i));
        check_sample(&prior, &empty, &got).unwrap();
        assert_eq!(got, plain.sample(&empty, &mut Rng::new(i)), "sample {i}: the choice is not a model input");
    }
    let cols = |v: &[u16]| v.iter().filter(|&&d| !db.def(d).is(engine::db::types::LAND)).fold(0u8, |m, &d| m | db.def(d).colors) & 31;
    let (mut inside, mut many) = (0, 0);
    for seed in 0..60u64 {
        let real = MtgAz::new(&s, seed).unwrap().m.deck(0);
        let k = (seed % 21) as usize;
        let mut shown: Vec<u16> = real.iter().copied().step_by(2).take(k).collect();
        shown.sort_unstable();
        let want = DeckWant { db, n: 40, shown: &shown, companion: None, tilt: None, pick: None, seen: None };
        let got = prior.sample(&want, &mut Rng::new(seed));
        check_sample(&prior, &want, &got).unwrap();
        if k >= 8 {
            many += 1;
            inside += ((cols(&got.deck) & !cols(&real)).count_ones() <= 1) as u32;
        }
    }
    println!("shown cards of real chosen decks, 8+ shown: {inside} of {many} samples in the real deck's colours and a splash at most");
    assert!(inside * 10 >= many * 9, "{inside} of {many}");
}

#[test]
fn the_game_log_records_the_evaluator_and_replays() {
    // (one test: the game log's sink is process-wide. ENGINE.md 282: the colour floor's pair seats too.)
    the_game_log_of("", 4, 0, 0);
    the_game_log_of(r#", "pair_floor": 0.6"#, 8, 2, 0);
    // (ENGINE.md 285: the card floor's card seats - mode "card", the target named, a forced build's candidate K.. -
    // replayed from the spec line, whose counts are part of it)
    the_game_log_of(r#", "pair_floor": 0.2, "card_floor": {"share": 0.9, "target": 0.6, "counts": {"Cerebral Download": [0, 50], "Lotus Field": [9, 10]}}"#, 12, 0, 4);
    // (ENGINE.md 288: a seat whose pool is drawn for its colours replays from the spec line and the seed)
    the_game_log_of(&format!(r#", "pair_floor": 0.3, "pool_colors": [null, "{}"]"#, rare_pair()), 6, 0, 0);
    // (ENGINE.md 295: balanced seats - mode "balanced", the pair, redraws and capped - replay from the spec line and the seed)
    the_game_log_of(r#", "card_floor": {"share": 0.3}, "pair_balance": {"max_pools": 200}"#, 8, 0, 1);
}

fn the_game_log_of(extra: &str, n: u64, min_pair: u32, min_card: u32) {
    let dir = std::env::temp_dir().join(format!("mtgz-deck-scorer-log-{}-{}", std::process::id(), extra.len()));
    let path = dir.join("games.jsonl");
    let _ = std::fs::remove_dir_all(&dir);
    let s = choice_spec("set", 6, 0.25, extra);
    let sl = s.sealed.as_deref().unwrap();
    let sha = sl.deck_choice.as_ref().unwrap().evaluator().unwrap().scorer.sha_hex();
    engine::az::game_log::set(Some(path.to_str().unwrap())).unwrap();
    let mut rng = Rng::new(5);
    let mut hows = Vec::new();
    for seed in 0..n {
        let mut g = MtgEoeAz::new_game(&s, 2, seed).unwrap();
        hows.push(g.0.m.how);
        let mut keys = Vec::new();
        while g.to_move().is_some() {
            let mut l = Vec::new();
            g.legal_actions(&mut l);
            g.step(l[rng.below(l.len() as u32) as usize], &mut keys).unwrap();
        }
    }
    engine::az::game_log::set(None).unwrap();
    let lines: Vec<serde_json::Value> = std::fs::read_to_string(&path).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let spec_line = lines.iter().find(|x| x.get("sealed").is_some()).unwrap();
    assert_eq!(spec_line["sealed"]["deck_choice"]["evaluator_sha"], serde_json::json!(sha), "the spec line names the file and its sha256");
    let games: Vec<&serde_json::Value> = lines.iter().filter(|l| l.get("seats").is_some()).collect();
    assert_eq!(games.len() as u64, n);
    let (mut chosen, mut pair, mut card, mut balanced) = (0, 0, 0, 0);
    for (seed, (l, how)) in games.iter().zip(&hows).enumerate() {
        for p in 0..2 {
            let h = how[p].unwrap();
            let seat = &l["seats"][p];
            assert_eq!(seat["mode"], h.mode.name());
            assert_eq!(seat["candidate"], serde_json::json!(h.candidate));
            match h.card {
                Some(c) => {
                    assert_eq!(h.mode, Mode::Card);
                    assert_eq!(seat["card"], serde_json::json!(sealed::db().def(c).name), "the target named");
                    assert!(seat["deck"].get(&sealed::db().def(c).name).is_some(), "the deck holds its target");
                }
                None => assert!(seat.get("card").is_none() && h.mode != Mode::Card),
            }
            match h.balance {
                Some(b) => {
                    assert_eq!(h.mode, Mode::Balanced);
                    let want = serde_json::json!([builder::letters(b.pair), b.redraws, b.capped]);
                    assert_eq!(serde_json::json!([seat["pair"], seat["redraws"], seat["capped"]]), want, "the balanced seat's deal");
                    balanced += 1;
                }
                None => assert!(seat.get("redraws").is_none() && seat.get("pair").is_none() && h.mode != Mode::Balanced),
            }
            if h.mode == Mode::Chosen || h.mode == Mode::Pair || h.mode == Mode::Card || h.mode == Mode::Balanced {
                chosen += (h.mode == Mode::Chosen) as u32;
                pair += (h.mode == Mode::Pair) as u32;
                card += (h.mode == Mode::Card) as u32;
                assert_eq!(seat["evaluator"], serde_json::json!(sha), "the evaluator's sha256 beside the chosen deck");
                assert!((seat["score"].as_f64().unwrap() - f64::from_bits(h.score.unwrap())).abs() < 1e-12);
            } else {
                assert!(seat.get("evaluator").is_none());
            }
        }
        // the exact replay from the spec line (which names the evaluator file and pins its sha256), the seed and the actions
        let mut sp = lines.iter().find(|x| x.get("sealed").is_some() && x["spec"] == l["spec"]).unwrap().as_object().unwrap().clone();
        sp.remove("v");
        sp.remove("spec");
        let rs = MtgSpec::parse(&serde_json::Value::Object(sp).to_string()).unwrap();
        let mut r = MtgEoeAz::new_game(&rs, 2, seed as u64).unwrap();
        assert_eq!(r.0.m.how, *how, "the same choice from the spec line");
        let n = l["n_actions"].as_u64().unwrap() as usize;
        let raw = l["actions"].as_str().unwrap();
        let acts = decode_actions(raw);
        assert_eq!(acts.len(), n);
        for &a in &acts {
            r.step(a, &mut Vec::new()).unwrap();
        }
        assert!(r.to_move().is_none());
        assert_eq!(serde_json::json!([r.result()[0], r.result()[1]]), l["result"]);
    }
    assert!((chosen >= 1 || balanced >= 1) && pair >= min_pair && card >= min_card, "{chosen} {pair} {card}");
    assert_eq!(balanced >= 1, extra.contains("pair_balance"), "balanced seats only with the key: {balanced}");
    assert_eq!(spec_line["sealed"]["deck_choice"].get("pair_balance").is_some(), extra.contains("pair_balance"), "the key only when on");
    assert_eq!(spec_line["sealed"]["deck_choice"].get("pair_floor").is_some(), extra.contains("pair_floor"), "the key only with a floor");
    assert_eq!(spec_line["sealed"]["deck_choice"].get("card_floor").is_some(), min_card > 0, "the key only with a floor");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The actions of a game line (little-endian u16, standard base64).
fn decode_actions(s: &str) -> Vec<u16> {
    let val = |c: u8| -> u32 {
        match c {
            b'A'..=b'Z' => (c - b'A') as u32,
            b'a'..=b'z' => (c - b'a' + 26) as u32,
            b'0'..=b'9' => (c - b'0' + 52) as u32,
            b'+' => 62,
            b'/' => 63,
            _ => panic!("not base64: {c}"),
        }
    };
    let mut out = Vec::new();
    for ch in s.as_bytes().chunks(4) {
        let pad = ch.iter().filter(|&&c| c == b'=').count();
        let n = ch.iter().take(4 - pad).enumerate().fold(0u32, |n, (i, &c)| n | val(c) << (18 - 6 * i));
        for k in 0..3 - pad {
            out.push((n >> (16 - 8 * k)) as u8);
        }
    }
    out.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect()
}

/// What the deck choice by an evaluator costs (ENGINE.md 112; `cargo test --release -p engine --test deck_scorer
/// choice_cost -- --ignored --nocapture`): a game's creation with K = 32 candidates chosen by each fixture evaluator
/// against the value choice's (the candidates, no scoring), and a new request's K-sample deal of the choosing prior
/// against the mixed field's.
#[test]
#[ignore]
fn choice_cost() {
    let db = sealed::db();
    let time = |f: &mut dyn FnMut()| {
        let t = std::time::Instant::now();
        f();
        t.elapsed().as_secs_f64()
    };
    let n = 40u64;
    let value = MtgSpec::parse(r#"{"sealed": {"set": "eoe", "collation": "arena", "best_share": 0.5, "deck_choice": {"k": 32, "explore": 0.1}}, "max_turns": 60}"#).unwrap();
    let mut out = vec![("value choice (candidates only)".to_string(), time(&mut || (0..n).for_each(|s| drop(MtgAz::new(&value, s).unwrap()))) / n as f64)];
    // (the fixtures, and `DECK_SCORER=<file>`: a real evaluator's, e.g. run 1's v1 set)
    let mut files: Vec<(String, String)> = ["linear", "set"].iter().map(|k| (k.to_string(), data(&format!("scorer_{k}.json")))).collect();
    if let Ok(p) = std::env::var("DECK_SCORER") {
        files.push(("DECK_SCORER".into(), p));
    }
    for (kind, file) in files {
        let s = MtgSpec::parse(&format!(
            r#"{{"sealed": {{"set": "eoe", "collation": "arena", "best_share": 0.5, "deck_choice": {{"k": 32, "explore": 0.1, "by": "evaluator", "evaluator": "{file}"}}}}, "max_turns": 60}}"#
        ))
        .unwrap();
        out.push((format!("evaluator choice ({kind})"), time(&mut || (0..n).for_each(|x| drop(MtgAz::new(&s, x).unwrap()))) / n as f64));
        let sl = s.sealed.as_deref().unwrap();
        let sc = sl.deck_choice.as_ref().unwrap().evaluator().unwrap().scorer.clone();
        let deck = MtgAz::new(&s, 0).unwrap().m.deck(0);
        out.push((format!("one score ({kind})"), time(&mut || (0..1000).for_each(|_| { std::hint::black_box(sc.score(&deck).unwrap()); })) / 1000.0));
        let prior = SealedPrior::of_seat(sl, 0);
        let plain = SealedPrior::of_spec(sl);
        let pools: Vec<Vec<u16>> = (0..32u64).map(|i| sl.pool_of(5000 + i, 0).unwrap().unwrap().0).collect();
        for (name, pr) in [(format!("a request's 32 deals, choosing prior ({kind})"), &prior as &dyn DeckPrior), ("a request's 32 deals, mixed field's prior".to_string(), &plain as &dyn DeckPrior)] {
            let real = MtgAz::new(&s, 1).unwrap().m.deck(0);
            let shown: Vec<u16> = real.iter().copied().step_by(3).take(6).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
            let want = DeckWant { db, n: 40, shown: &shown, companion: None, tilt: None, pick: None, seen: None };
            let mut rng = Rng::new(3);
            out.push((name, time(&mut || pools.iter().for_each(|p| { let _ = p; drop(pr.sample(&want, &mut rng)) })) / 32.0 * 32.0));
        }
    }
    for (what, secs) in out {
        println!("{what}: {:.3} ms", secs * 1e3);
    }
}

/// The hidden decklists' prior per game (ENGINE.md 112; `cargo test --release -p engine --test deck_scorer
/// prior_cost_per_game -- --ignored --nocapture`, `DECK_SCORER=<an exported evaluator>` for a real one, else the
/// set fixture): heuristic games of eoe-2's spec (the value choice: the mixed field's prior) and of eoe-2e's (the
/// evaluator's choice: the choosing prior), the decider dealing one world at every decision as its search's first
/// deal does - the time of the deals (each new request's K decks drawn, then the memo's) and the requests per game.
#[test]
#[ignore]
fn prior_cost_per_game() {
    use zero_search::game::make_bot;
    let path = std::env::var("DECK_SCORER").unwrap_or_else(|_| data("scorer_set.json"));
    let n = std::env::var("PRIOR_COST_GAMES").ok().map_or(16u64, |v| v.parse().unwrap());
    let specs = [
        ("value choice: the mixed field's prior", r#"{"sealed": {"set": "eoe", "collation": "arena", "best_share": 0.5, "deck_choice": {"k": 32, "explore": 1.0}}, "max_turns": 60}"#.to_string()),
        ("evaluator choice: the choosing prior", format!(r#"{{"sealed": {{"set": "eoe", "collation": "arena", "best_share": 0.5, "deck_choice": {{"k": 32, "explore": 0.1, "by": "evaluator", "evaluator": "{path}"}}}}, "max_turns": 60}}"#)),
    ];
    for (name, js) in &specs {
        let sp = MtgSpec::parse(js).unwrap();
        let (mut secs, mut decisions, mut turns) = (0.0f64, 0u64, 0u64);
        for s in 0..n {
            let mut g = MtgEoeAz::new_game(&sp, 2, 900 + s).unwrap();
            let mut bots = [make_bot::<MtgEoeAz>(&sp, "heuristic", s).unwrap(), make_bot::<MtgEoeAz>(&sp, "heuristic", s + 1).unwrap()];
            let (mut keys, mut legal) = (Vec::new(), Vec::new());
            let mut zr = zero_search::rng::Rng::new(s);
            while let Some(p) = g.to_move() {
                g.legal_actions(&mut legal);
                let t = std::time::Instant::now();
                let mut w = g.clone();
                w.determinize(p, &mut zr);
                secs += t.elapsed().as_secs_f64();
                decisions += 1;
                let a = bots[p].choose(&g, &legal);
                g.step(a, &mut keys).unwrap();
            }
            turns += g.0.rounds() as u64;
        }
        println!("{name}: {:.1} ms of deals a game ({} decisions, {:.1} rounds a game; {n} games)", secs * 1e3 / n as f64, decisions / n, turns as f64 / n as f64);
    }
}

/// The randomised builder's and the best guess's time per build on arena pools (ENGINE.md 112: the spells' weights
/// computed once per build; `cargo test --release -p engine --test deck_scorer builder_cost -- --ignored --nocapture`).
#[test]
#[ignore]
fn builder_cost() {
    let db = sealed::db();
    let sl = SealedSpec::parse(&serde_json::json!({"set": "eoe", "collation": "arena"})).unwrap();
    let pools: Vec<Vec<u16>> = (0..50u64).map(|i| sl.pool_of(7000 + i, 0).unwrap().unwrap().0).collect();
    let mut rng = Rng::new(1);
    let t = std::time::Instant::now();
    for p in &pools {
        for _ in 0..40 {
            std::hint::black_box(builder::build(db, p, &sl.builder, &mut rng));
        }
    }
    println!("build: {:.1} us", t.elapsed().as_secs_f64() * 1e6 / 2000.0);
    let t = std::time::Instant::now();
    for p in &pools {
        for _ in 0..40 {
            std::hint::black_box(builder::best_guess(db, p, &sl.builder));
        }
    }
    println!("best guess: {:.1} us", t.elapsed().as_secs_f64() * 1e6 / 2000.0);
}

/// `"seats"` with the value choice (107.2's decision, ENGINE.md 112.2): only seat 1 chooses - the decision is seat 1's,
/// seat 0 plays the spec's seat - and its choice starts the game.
#[test]
fn the_seats_key_with_the_value_choice() {
    let s = MtgSpec::parse(r#"{"sealed": {"set": "eoe", "collation": "paper", "deck_choice": {"k": 4, "explore": 0.0, "seats": [1]}}, "max_turns": 30}"#).unwrap();
    let sl = s.sealed.as_deref().unwrap();
    for seed in 0..6u64 {
        let mut a = MtgAz::new(&s, seed).unwrap();
        let c = a.deck_choice().expect("seat 1 chooses");
        assert_eq!((c.decider(), c.n), (1, 1));
        assert_eq!(a.m.how[0].unwrap().mode, Mode::Explore, "seat 0: the spec's seat (no best_share: the randomised build)");
        assert_eq!(a.m.deck(0), sl.seat(seed, 0).unwrap().0.deck);
        let mut l = Vec::new();
        a.legal_actions(&mut l);
        assert_eq!(l.len(), 4);
        a.step(l[2], &mut Vec::new()).unwrap();
        assert!(a.deck_choice().is_none());
        assert_eq!(a.m.deck(1), sl.candidates(seed, 1).unwrap().unwrap().0[2].deck);
        assert_eq!(a.m.how[1].unwrap().mode, Mode::Chosen);
    }
}

/// ENGINE.md 279: the farm's spec names the evaluator by its content address (`sha256:<hex>`), resolved from the
/// process's asset store (zero_search::assets, filled by a worker from its job's reference set): the same scorer, so
/// the same decks, as the path; an address the store does not hold, or a store holding other bytes, is an error.
#[test]
fn a_content_addressed_evaluator_chooses_as_its_file() {
    let path = data("scorer_pair.json");
    let bytes = std::fs::read(&path).unwrap();
    let sha = scorer::hex(&scorer::sha256(&bytes));
    let addr = format!("sha256:{sha}");
    let spec = |ev: &str| {
        MtgSpec::parse(&format!(
            r#"{{"sealed": {{"set": "eoe", "collation": "paper", "deck_choice": {{"k": 6, "explore": 0.25, "by": "evaluator", "evaluator": "{ev}", "evaluator_sha": "{sha}"}}}}, "max_turns": 30}}"#
        ))
    };
    // not in the store yet: loud
    let e = spec(&addr).unwrap_err();
    assert!(e.contains("no such asset"), "{e}");
    assert_eq!(zero_search::assets::put(bytes.clone()), sha);
    let (a, b) = (spec(&path).unwrap(), spec(&addr).unwrap());
    let ea = a.sealed.as_deref().unwrap().deck_choice.as_ref().unwrap().evaluator().unwrap().scorer.sha_hex();
    let eb = b.sealed.as_deref().unwrap().deck_choice.as_ref().unwrap().evaluator().unwrap().scorer.sha_hex();
    assert_eq!((ea.as_str(), eb.as_str()), (sha.as_str(), sha.as_str()));
    for seed in 0..24u64 {
        let (x, y) = (MtgAz::new(&a, seed).unwrap(), MtgAz::new(&b, seed).unwrap());
        for p in 0..2u8 {
            assert_eq!(x.m.deck(p), y.m.deck(p), "seed {seed} seat {p}");
            assert_eq!(x.m.how[p as usize], y.m.how[p as usize], "seed {seed} seat {p}");
        }
    }
    // the address names those bytes only (a well-formed address of other content is not in the store)
    let e = spec(&format!("sha256:{}", "ab".repeat(32))).unwrap_err();
    assert!(e.contains("no such asset") || e.contains("not the spec's"), "{e}");
}

#[test]
fn the_pair_floor_key_parses_and_refuses() {
    let s = choice_spec("set", 8, 0.1, r#", "pair_floor": 0.3"#);
    let sl = s.sealed.as_deref().unwrap();
    assert_eq!(sl.deck_choice.as_ref().unwrap().pair_floor.0, 0.3);
    assert_eq!(SealedSpec::parse(&sl.to_json()).unwrap(), *sl, "the JSON round trip");
    assert_eq!(sl.to_json()["deck_choice"]["pair_floor"], serde_json::json!(0.3));
    // off (absent or 0): the spec's JSON exactly as before the key
    let off = choice_spec("set", 8, 0.1, "");
    let zero = choice_spec("set", 8, 0.1, r#", "pair_floor": 0"#);
    assert!(off.sealed.as_deref().unwrap().to_json()["deck_choice"].get("pair_floor").is_none());
    assert_eq!(zero.sealed.as_deref().unwrap().to_json(), off.sealed.as_deref().unwrap().to_json());
    let path = data("scorer_set.json");
    let refused = |dc: String, what: &str| {
        let e = MtgSpec::parse(&format!(r#"{{"sealed": {{"set": "eoe", "collation": "arena", "deck_choice": {dc}}}}}"#)).unwrap_err();
        assert!(e.contains(what), "{dc}: {e}");
    };
    refused(r#"{"k": 4, "pair_floor": 0.2}"#.into(), "pair_floor is the deck choice by an evaluator's");
    refused(format!(r#"{{"by": "evaluator", "evaluator": "{path}", "pair_floor": 1.5}}"#), "pair_floor must be a probability");
    refused(format!(r#"{{"by": "evaluator", "evaluator": "{path}", "pair_floor": "x"}}"#), "pair_floor must be a probability");
    // the value choice's 0 is accepted (off)
    MtgSpec::parse(r#"{"sealed": {"set": "eoe", "collation": "arena", "deck_choice": {"k": 4, "pair_floor": 0}}}"#).unwrap();
}

#[test]
fn the_pair_pick_draws_a_present_colour_set_uniformly() {
    // no draw at 0; at 1 always a mask of the candidates', each distinct one about equally often
    assert!((0..200u64).all(|s| sealed::pair_pick(s, 0, 0.0, &[3, 5]).is_none()));
    let colors = [0b00011u8, 0b00011, 0b00011, 0b00011, 0b00110, 0b01100, 0b00110];
    let mut n = std::collections::BTreeMap::new();
    for s in 0..6000u64 {
        let m = sealed::pair_pick(s, (s % 2) as u8, 1.0, &colors).unwrap();
        *n.entry(m).or_insert(0u32) += 1;
    }
    assert_eq!(n.keys().copied().collect::<Vec<u8>>(), vec![0b00011, 0b00110, 0b01100], "the distinct sets, not weighted by copies");
    assert!(n.values().all(|&c| (1800..2200).contains(&c)), "{n:?}");
    // the floor's share
    let k = (0..20_000u64).filter(|&s| sealed::pair_pick(s, 1, 0.25, &colors).is_some()).count();
    assert!((4600..5400).contains(&k), "{k}");
    // a function of the seed and the seat
    assert_eq!(sealed::pair_pick(77, 0, 0.5, &colors), sealed::pair_pick(77, 0, 0.5, &colors));
}

#[test]
fn the_pair_floor_plays_the_evaluators_best_of_a_drawn_colour_set() {
    for kind in ["linear", "set", "pair"] {
        let on = choice_spec(kind, 8, 0.1, r#", "pair_floor": 0.4"#);
        let off = choice_spec(kind, 8, 0.1, "");
        let sl = on.sealed.as_deref().unwrap();
        let dc = sl.deck_choice.as_ref().unwrap();
        let sc = &dc.evaluator().unwrap().scorer;
        let (mut pair, mut chosen, mut explored, mut not_best) = (0, 0, 0, 0);
        let mut sets = std::collections::BTreeSet::new();
        for seed in 0..60u64 {
            let a = MtgAz::new(&on, seed).unwrap();
            let b = MtgAz::new(&on, seed).unwrap();
            let o = MtgAz::new(&off, seed).unwrap();
            assert!(a.deck_choice().is_none(), "no decision");
            for p in 0..2u8 {
                let how = a.m.how[p as usize].unwrap();
                assert_eq!((a.m.deck(p), a.m.how[p as usize]), (b.m.deck(p), b.m.how[p as usize]), "a function of the seed and the file");
                let (cands, _) = sl.candidates(seed, p).unwrap().unwrap();
                let colors: Vec<u8> = cands.iter().map(|c| c.colors).collect();
                let scores: Vec<f64> = cands.iter().map(|c| sc.score(&c.deck).unwrap()).collect();
                let pick = dc.pick(seed, p, &colors, &sl.pool_of(seed, p).unwrap().unwrap().0);
                match pick {
                    SeatPick::Explore(j) => {
                        explored += 1;
                        assert_eq!((how.mode, how.candidate), (Mode::Explore, Some(j)));
                        // the explore draw is untouched by the floor
                        assert_eq!((o.m.how[p as usize], o.m.deck(p)), (a.m.how[p as usize], a.m.deck(p)));
                    }
                    SeatPick::Pair(m) => {
                        pair += 1;
                        sets.insert(m);
                        assert!(colors.contains(&m));
                        let j = (0..8).filter(|&j| colors[j] == m).fold(None, |b: Option<usize>, i| match b {
                            Some(b) if scores[b] >= scores[i] => Some(b),
                            _ => Some(i),
                        });
                        let j = j.unwrap();
                        assert_eq!((how.mode, how.candidate, how.evaluator, how.colors), (Mode::Pair, Some(j as u8), Some(sc.sha256), m));
                        assert_eq!(how.score.map(f64::from_bits), Some(scores[j]));
                        assert_eq!(a.m.deck(p), cands[j].deck);
                        // what the seat would have chosen without the floor
                        let o_how = o.m.how[p as usize].unwrap();
                        assert_eq!(o_how.mode, Mode::Chosen);
                        not_best += (o_how.candidate != how.candidate) as u32;
                        assert!(scores[j] <= f64::from_bits(o_how.score.unwrap()));
                    }
                    SeatPick::Choose => {
                        chosen += 1;
                        // a chosen seat chooses exactly as without the floor
                        assert_eq!((o.m.how[p as usize], o.m.deck(p)), (a.m.how[p as usize], a.m.deck(p)));
                        assert_eq!(how.mode, Mode::Chosen);
                    }
                    SeatPick::Card(_) => unreachable!("no card floor"),
                }
            }
        }
        println!("{kind}: {pair} pair seats ({not_best} not the unforced choice) over {} colour sets, {chosen} chose, {explored} explored", sets.len());
        assert!(pair > 25 && chosen > 40 && explored > 3 && not_best > 5 && sets.len() >= 5, "{pair} {chosen} {explored} {not_best} {sets:?}");
    }
    // floor 1: every seat that does not explore is a pair seat; the hidden prior is the choosing seat's
    let all = choice_spec("set", 8, 0.1, r#", "pair_floor": 1.0"#);
    for seed in 0..20u64 {
        let a = MtgAz::new(&all, seed).unwrap();
        for p in 0..2u8 {
            let m = a.m.how[p as usize].unwrap().mode;
            assert!(m == Mode::Pair || m == Mode::Explore, "seed {seed}: {m:?}");
        }
    }
}

#[test]
fn the_candidates_json_names_a_pair_seats_colours() {
    let spec = |extra: &str| {
        format!(
            r#"{{"sealed": {{"set": "eoe", "collation": "paper", "deck_choice": {{"k": 8, "explore": 0.1, "by": "evaluator", "evaluator": "{}"{extra}}}}}}}"#,
            data("scorer_set.json")
        )
    };
    let (mut pair, mut seen) = (0, 0);
    for seed in 0..30u64 {
        let off: serde_json::Value = serde_json::from_str(&sealed::candidates_json(&spec(""), seed).unwrap()).unwrap();
        let on: serde_json::Value = serde_json::from_str(&sealed::candidates_json(&spec(r#", "pair_floor": 0.5"#), seed).unwrap()).unwrap();
        let s = MtgSpec::parse(&spec(r#", "pair_floor": 0.5"#)).unwrap();
        let a = MtgAz::new(&s, seed).unwrap();
        for p in 0..2usize {
            assert!(off[p].get("pair").is_none(), "no key without a floor");
            assert_eq!(on[p]["explore"], off[p]["explore"]);
            let how = a.m.how[p].unwrap();
            match on[p]["pair"].as_str() {
                Some(letters) => {
                    pair += 1;
                    assert_eq!(how.mode, Mode::Pair);
                    assert_eq!(letters, builder::letters(how.colors));
                    assert_eq!(on[p]["chosen"], serde_json::json!(how.candidate));
                }
                None => {
                    seen += 1;
                    if on[p]["explore"].is_null() {
                        assert_eq!((how.mode, &on[p]["chosen"]), (Mode::Chosen, &off[p]["chosen"]));
                    }
                }
            }
        }
    }
    assert!(pair > 10 && seen > 10, "{pair} {seen}");
}

#[test]
fn the_evaluation_spec_drops_the_pair_floor() {
    // ENGINE.md 282.5: evaluation plays the evaluator's own pick (explore, k, the evaluator kept)
    let on = choice_spec("set", 8, 0.1, r#", "pair_floor": 0.3"#);
    let off = choice_spec("set", 8, 0.1, "");
    let json = |s: &MtgSpec| format!(r#"{{"sealed": {}, "max_turns": 30}}"#, s.sealed.as_deref().unwrap().to_json());
    let e: serde_json::Value = serde_json::from_str(&MtgSpec::eval_json(&json(&on)).unwrap()).unwrap();
    assert!(e["sealed"]["deck_choice"].get("pair_floor").is_none());
    assert_eq!(e["sealed"]["deck_choice"]["explore"], serde_json::json!(0.1));
    assert_eq!(MtgSpec::eval_json(&json(&on)).unwrap(), MtgSpec::eval_json(&json(&off)).unwrap());
    let ev = MtgSpec::parse(&MtgSpec::eval_json(&json(&on)).unwrap()).unwrap();
    assert_eq!(ev.sealed.as_deref().unwrap().deck_choice.as_ref().unwrap().pair_floor.0, 0.0);
}

// ---- The card floor (ENGINE.md 285) ----

fn id(name: &str) -> u16 {
    sealed::db().expect_id(name).unwrap()
}

#[test]
fn the_card_floor_key_parses_and_refuses() {
    let s = choice_spec("set", 8, 0.1, r#", "card_floor": {"share": 0.15, "counts": {"Cerebral Download": [3, 100], "Mana Confluence": [40, 40]}}"#);
    let sl = s.sealed.as_deref().unwrap();
    let f = sl.deck_choice.as_ref().unwrap().card_floor.as_ref().unwrap();
    assert_eq!((f.share.0, f.target), (0.15, sealed::CARD_FLOOR_TARGET));
    let mut want = vec![(id("Cerebral Download"), 3, 100), (id("Mana Confluence"), 40, 40)];
    want.sort_unstable();
    assert_eq!(f.counts, want);
    assert_eq!(SealedSpec::parse(&sl.to_json()).unwrap(), *sl, "the JSON round trip");
    assert_eq!(sl.to_json()["deck_choice"]["card_floor"]["counts"]["Cerebral Download"], serde_json::json!([3, 100]));
    // the weight: the deficit max(0, target - m / n); a card the counts lack: coverage 0; no counts at all: 1 each
    assert_eq!(f.coverage(id("Cerebral Download")), 0.03);
    assert!((f.weight(id("Cerebral Download")) - (0.1 - 0.03)).abs() < 1e-15);
    assert_eq!(f.weight(id("Mana Confluence")), 0.0);
    assert_eq!((f.coverage(id("Sliver Overlord")), f.weight(id("Sliver Overlord"))), (0.0, 0.1));
    let uniform = choice_spec("set", 8, 0.1, r#", "card_floor": {"share": 0.15}"#);
    let u = uniform.sealed.as_deref().unwrap().deck_choice.as_ref().unwrap().card_floor.clone().unwrap();
    assert_eq!((u.weight(id("Mana Confluence")), u.weight(id("Sliver Overlord"))), (1.0, 1.0));
    // off (absent or share 0): the spec's JSON exactly as before the key
    let off = choice_spec("set", 8, 0.1, "");
    let zero = choice_spec("set", 8, 0.1, r#", "card_floor": {"share": 0, "counts": {"Lotus Field": [1, 2]}}"#);
    assert!(off.sealed.as_deref().unwrap().to_json()["deck_choice"].get("card_floor").is_none());
    assert_eq!(zero.sealed.as_deref().unwrap().to_json(), off.sealed.as_deref().unwrap().to_json());
    assert_eq!(zero, off);
    let path = data("scorer_set.json");
    let refused = |cf: &str, what: &str| {
        let dc = format!(r#"{{"by": "evaluator", "evaluator": "{path}", "card_floor": {cf}}}"#);
        let e = MtgSpec::parse(&format!(r#"{{"sealed": {{"set": "eoe", "collation": "arena", "deck_choice": {dc}}}}}"#)).unwrap_err();
        assert!(e.contains(what), "{cf}: {e}");
    };
    refused(r#"{"share": 1.5}"#, "card_floor.share must be a probability");
    refused(r#"{"counts": {}}"#, "card_floor needs \"share\"");
    refused(r#"{"share": 0.1, "target": 0}"#, "card_floor.target must be a number in (0, 1]");
    refused(r#"{"share": 0.1, "target": 2}"#, "card_floor.target must be a number in (0, 1]");
    refused(r#"{"share": 0.1, "counts": {"Lotus Field": [3, 2]}}"#, "must be [in decks, pool copies]");
    refused(r#"{"share": 0.1, "counts": {"Lotus Field": [3]}}"#, "must be [in decks, pool copies]");
    refused(r#"{"share": 0.1, "counts": {"No Such Card": [0, 2]}}"#, "card_floor.counts");
    refused(r#"{"share": 0.1, "weights": {}}"#, "unknown sealed.deck_choice.card_floor key");
    refused(r#"0.1"#, "card_floor must be an object");
    let e = MtgSpec::parse(r#"{"sealed": {"set": "eoe", "collation": "arena", "deck_choice": {"k": 4, "card_floor": {"share": 0.2}}}}"#).unwrap_err();
    assert!(e.contains("card_floor is the deck choice by an evaluator's"), "{e}");
    // the value choice's share 0 is accepted (off)
    MtgSpec::parse(r#"{"sealed": {"set": "eoe", "collation": "arena", "deck_choice": {"k": 4, "card_floor": {"share": 0}}}}"#).unwrap();
}

#[test]
fn the_card_pick_draws_a_pool_card_by_its_coverage_weight() {
    let s = choice_spec(
        "set",
        8,
        0.1,
        r#", "card_floor": {"share": 1, "target": 0.3, "counts": {"Cerebral Download": [0, 199], "Mana Confluence": [199, 199], "Lotus Field": [20, 100]}}"#,
    );
    let f = s.sealed.as_deref().unwrap().deck_choice.as_ref().unwrap().card_floor.clone().unwrap();
    // a pool of four distinct cards, one in two copies: the draw is over distinct cards, by weight (not copies) - the
    // deficits 0.3 (Cerebral Download), 0 (Mana Confluence: never drawn), 0.1 (Lotus Field), 0.3 (a card not counted)
    let (a, b, c, d) = (id("Cerebral Download"), id("Mana Confluence"), id("Lotus Field"), id("Sliver Overlord"));
    let pool = [b, a, c, a, d];
    let w = [f.weight(a), f.weight(b), f.weight(c), f.weight(d)];
    assert_eq!(w.map(|x| (x * 1e9).round() / 1e9), [0.3, 0.0, 0.1, 0.3]);
    let tot: f64 = w.iter().sum();
    let mut n = std::collections::BTreeMap::new();
    let draws = 30_000u64;
    for seed in 0..draws {
        *n.entry(sealed::card_pick(seed, (seed % 2) as u8, &f, &pool).unwrap()).or_insert(0u64) += 1;
    }
    for (card, wi) in [a, b, c, d].iter().zip(w) {
        let got = *n.get(card).unwrap_or(&0) as f64 / draws as f64;
        assert!((got - wi / tot).abs() < 0.012, "{}: {got} vs {}", sealed::db().def(*card).name, wi / tot);
    }
    assert!(!n.contains_key(&b), "a card at or over the target is never drawn: {n:?}");
    // a pool with no card under the target: no card seat
    assert!((0..500u64).all(|s| sealed::card_pick(s, 0, &f, &[b, b]).is_none()));
    // the share; no draw at share 0 (the key off); a function of the seed and the seat
    let mut half = f.clone();
    half.share = engine::az::Share(0.25);
    let k = (0..20_000u64).filter(|&s| sealed::card_pick(s, 1, &half, &pool).is_some()).count();
    assert!((4600..5400).contains(&k), "{k}");
    assert_eq!(sealed::card_pick(77, 0, &half, &pool), sealed::card_pick(77, 0, &half, &pool));
    let differs = (0..200u64).filter(|&s| sealed::card_pick(s, 0, &f, &pool) != sealed::card_pick(s, 1, &f, &pool)).count();
    assert!(differs > 50, "the seats draw apart: {differs}");
}

#[test]
fn the_forced_build_holds_its_card_and_is_a_legal_build_of_the_pool() {
    use engine::az::sealed::collation::Collation;
    let db = sealed::db();
    let st = builder::Settings::default();
    let basics: Vec<u16> = builder::basic_names().iter().map(|n| id(n)).collect();
    let mut checked = 0;
    let mut offcolour = 0;
    for seed in 0..40u64 {
        let mut pool = sealed::generated_pool(db, Collation::Arena, 6, seed).unwrap();
        // the two five-colour cards the builder never plays (ENGINE.md 285.1) in every pool too
        pool.push(id("Sliver Overlord"));
        pool.push(id("Infinite Guideline Station"));
        pool.sort_unstable();
        let mut cards = pool.clone();
        cards.dedup();
        for (i, &card) in cards.iter().enumerate().filter(|(i, _)| i % 3 == (seed % 3) as usize || db.def(cards[*i]).colors.count_ones() >= 3) {
            let b = builder::build_forced(db, &pool, &st, card, &mut Rng::new(seed * 1000 + i as u64));
            let again = builder::build_forced(db, &pool, &st, card, &mut Rng::new(seed * 1000 + i as u64));
            assert_eq!(b, again, "deterministic");
            assert!(b.deck.contains(&card), "{} left out", db.def(card).name);
            assert_eq!(b.deck.len(), 40);
            // the deck's nonbasics and the sideboard are exactly the pool
            let mut back: Vec<u16> = b.deck.iter().copied().filter(|d| !basics.contains(d)).chain(b.sideboard.iter().copied()).collect();
            back.sort_unstable();
            assert_eq!(back, pool, "{}: deck + sideboard = the pool", db.def(card).name);
            let ok = builder::forced_sets(db, db.def(card));
            assert!(ok[b.colors as usize], "{}: colours {} outside its sets", db.def(card).name, builder::letters(b.colors));
            if !builder::playable(db.def(card), b.colors | b.splash) && !db.def(card).is(engine::db::types::LAND) {
                offcolour += 1;
            }
            checked += 1;
        }
    }
    println!("{checked} forced builds, {offcolour} with an uncastable-in-colours target (the five-colour cards)");
    assert!(checked > 500 && offcolour >= 80, "{checked} {offcolour}");
    // the five-colour cards: no mono or pair casts them, so every pair is allowed (each shares two colours)
    let ok = builder::forced_sets(db, db.def(id("Sliver Overlord")));
    assert_eq!(ok.iter().filter(|&&x| x).count(), 10);
    // a mono card: its mono and the four pairs holding its colour
    let ok = builder::forced_sets(db, db.def(id("Cerebral Download")));
    assert_eq!(ok.iter().filter(|&&x| x).count(), 5);
    assert!(ok[0b00010] && ok[0b00011] && !ok[0b00101]);
    // the default builder never plays them, the forced build always does
    let pool = {
        let mut p = sealed::generated_pool(db, Collation::Arena, 6, 3).unwrap();
        p.push(id("Infinite Guideline Station"));
        p.sort_unstable();
        p
    };
    assert!((0..200u64).all(|s| !builder::build(db, &pool, &st, &mut Rng::new(s)).deck.contains(&id("Infinite Guideline Station"))));
}

#[test]
fn the_forced_land_is_kept_when_the_lands_are_cut() {
    use engine::az::sealed::collation::Collation;
    let db = sealed::db();
    let st = builder::Settings { lands: (10, 10), ..Default::default() };
    // a pool with many nonbasic lands: lands - 7 = 3 slots; the forced one always among them
    let mut pool = sealed::generated_pool(db, Collation::Arena, 6, 11).unwrap();
    let prior = SealedPrior::new(Collation::Arena, 6, Default::default());
    let lands: Vec<u16> = prior
        .support()
        .iter()
        .copied()
        .filter(|&i| db.def(i).is(engine::db::types::LAND) && !builder::basic_names().contains(&db.def(i).name.as_str()))
        .collect();
    assert!(lands.len() >= 6, "{}", lands.len());
    pool.extend(&lands);
    pool.sort_unstable();
    for (i, &l) in lands.iter().enumerate() {
        for s in 0..6u64 {
            let b = builder::build_forced(db, &pool, &st, l, &mut Rng::new(s * 31 + i as u64));
            assert!(b.deck.contains(&l), "{} cut", db.def(l).name);
        }
    }
}

#[test]
fn the_card_floor_plays_the_evaluators_best_deck_holding_a_drawn_card() {
    for kind in ["linear", "set", "pair"] {
        let on = choice_spec(kind, 8, 0.1, r#", "pair_floor": 0.2, "card_floor": {"share": 0.5}"#);
        let pair_only = choice_spec(kind, 8, 0.1, r#", "pair_floor": 0.2"#);
        let sl = on.sealed.as_deref().unwrap();
        let dc = sl.deck_choice.as_ref().unwrap();
        let sc = &dc.evaluator().unwrap().scorer;
        let (mut card, mut forced, mut natural, mut chosen) = (0, 0, 0, 0);
        let mut targets = std::collections::BTreeSet::new();
        for seed in 0..60u64 {
            let a = MtgAz::new(&on, seed).unwrap();
            let b = MtgAz::new(&on, seed).unwrap();
            let o = MtgAz::new(&pair_only, seed).unwrap();
            for p in 0..2u8 {
                let how = a.m.how[p as usize].unwrap();
                assert_eq!((a.m.deck(p), a.m.how[p as usize]), (b.m.deck(p), b.m.how[p as usize]), "a function of the seed");
                let (cands, _, pool) = sl.candidates_of_pool(seed, p).unwrap().unwrap();
                let colors: Vec<u8> = cands.iter().map(|c| c.colors).collect();
                match dc.pick(seed, p, &colors, &pool) {
                    SeatPick::Explore(_) | SeatPick::Pair(_) => {
                        // the explore and pair seats exactly as without the card floor
                        assert_eq!((o.m.how[p as usize], o.m.deck(p)), (a.m.how[p as usize], a.m.deck(p)));
                    }
                    SeatPick::Choose => {
                        chosen += 1;
                        assert_eq!((o.m.how[p as usize], o.m.deck(p)), (a.m.how[p as usize], a.m.deck(p)));
                    }
                    SeatPick::Card(t) => {
                        card += 1;
                        targets.insert(t);
                        assert_eq!(o.m.how[p as usize].unwrap().mode, Mode::Chosen, "a card seat comes out of the chosen seats");
                        let fb = sl.forced_candidates(seed, p, &pool, t);
                        assert_eq!(fb.len(), sealed::FORCED_BUILDS as usize);
                        let all: Vec<&builder::Build> = cands.iter().chain(fb.iter()).collect();
                        let scores: Vec<f64> = all.iter().map(|c| sc.score(&c.deck).unwrap()).collect();
                        let holds = |j: usize| j >= 8 || all[j].deck.contains(&t);
                        let best = (0..all.len()).filter(|&j| holds(j)).map(|j| scores[j]).fold(f64::NEG_INFINITY, f64::max);
                        let j = (0..all.len()).find(|&j| holds(j) && scores[j] == best).unwrap();
                        assert_eq!((how.mode, how.candidate, how.card, how.evaluator), (Mode::Card, Some(j as u8), Some(t), Some(sc.sha256)));
                        assert_eq!(how.score.map(f64::from_bits), Some(best));
                        assert_eq!(a.m.deck(p), all[j].deck);
                        assert!(a.m.deck(p).contains(&t));
                        if j >= 8 {
                            forced += 1;
                        } else {
                            natural += 1;
                        }
                    }
                }
            }
        }
        println!("{kind}: {card} card seats ({natural} a natural candidate, {forced} a forced build) over {} targets, {chosen} chose", targets.len());
        assert!(card > 25 && chosen > 15 && forced > 3 && targets.len() > 15, "{card} {chosen} {forced} {targets:?}");
    }
    // share 1, no pair floor: every seat that does not explore is a card seat
    let all = choice_spec("set", 8, 0.1, r#", "card_floor": {"share": 1.0}"#);
    for seed in 0..20u64 {
        let a = MtgAz::new(&all, seed).unwrap();
        for p in 0..2u8 {
            let m = a.m.how[p as usize].unwrap().mode;
            assert!(m == Mode::Card || m == Mode::Explore, "seed {seed}: {m:?}");
        }
        assert_eq!(a.m.deck_priors[0].as_ref().unwrap().name(), "sealed+evaluator");
    }
}

#[test]
fn the_candidates_json_names_a_card_seats_target_and_its_forced_builds() {
    let spec = |extra: &str| {
        format!(
            r#"{{"sealed": {{"set": "eoe", "collation": "paper", "deck_choice": {{"k": 8, "explore": 0.1, "by": "evaluator", "evaluator": "{}"{extra}}}}}}}"#,
            data("scorer_set.json")
        )
    };
    let on_s = spec(r#", "card_floor": {"share": 0.5}"#);
    let (mut card, mut seen) = (0, 0);
    for seed in 0..30u64 {
        let off: serde_json::Value = serde_json::from_str(&sealed::candidates_json(&spec(""), seed).unwrap()).unwrap();
        let on: serde_json::Value = serde_json::from_str(&sealed::candidates_json(&on_s, seed).unwrap()).unwrap();
        let a = MtgAz::new(&MtgSpec::parse(&on_s).unwrap(), seed).unwrap();
        for p in 0..2usize {
            assert!(off[p].get("card").is_none() && off[p].get("forced").is_none(), "no keys without a floor");
            assert_eq!(on[p]["explore"], off[p]["explore"]);
            let how = a.m.how[p].unwrap();
            let n = on[p]["candidates"].as_array().unwrap().len();
            match on[p]["card"].as_str() {
                Some(name) => {
                    card += 1;
                    assert_eq!((how.mode, how.card), (Mode::Card, Some(id(name))));
                    assert_eq!((n, on[p]["forced"].as_u64()), (8 + sealed::FORCED_BUILDS as usize, Some(sealed::FORCED_BUILDS as u64)));
                    assert_eq!(on[p]["chosen"], serde_json::json!(how.candidate));
                    let j = how.candidate.unwrap() as usize;
                    assert!(on[p]["candidates"][j]["deck"].as_array().unwrap().iter().any(|c| c == name));
                    assert_eq!(on[p]["candidates"].as_array().unwrap()[..8], off[p]["candidates"].as_array().unwrap()[..], "the K candidates first");
                }
                None => {
                    seen += 1;
                    assert_eq!((n, on[p]["forced"].as_u64()), (8, Some(0)));
                    assert_eq!(on[p]["candidates"], off[p]["candidates"]);
                    if on[p]["explore"].is_null() {
                        assert_eq!((how.mode, &on[p]["chosen"]), (Mode::Chosen, &off[p]["chosen"]));
                    }
                }
            }
        }
    }
    assert!(card > 10 && seen > 10, "{card} {seen}");
}

#[test]
fn the_evaluation_spec_drops_the_card_floor() {
    // ENGINE.md 285: evaluation plays the evaluator's own pick, as 282.5
    let on = choice_spec("set", 8, 0.1, r#", "pair_floor": 0.3, "card_floor": {"share": 0.15, "counts": {"Lotus Field": [1, 2]}}"#);
    let off = choice_spec("set", 8, 0.1, "");
    let json = |s: &MtgSpec| format!(r#"{{"sealed": {}, "max_turns": 30}}"#, s.sealed.as_deref().unwrap().to_json());
    let e: serde_json::Value = serde_json::from_str(&MtgSpec::eval_json(&json(&on)).unwrap()).unwrap();
    assert!(e["sealed"]["deck_choice"].get("card_floor").is_none());
    assert_eq!(MtgSpec::eval_json(&json(&on)).unwrap(), MtgSpec::eval_json(&json(&off)).unwrap());
    let ev = MtgSpec::parse(&MtgSpec::eval_json(&json(&on)).unwrap()).unwrap();
    assert!(ev.sealed.as_deref().unwrap().deck_choice.as_ref().unwrap().card_floor.is_none());
}

// ---- Pools of a colour pair (ENGINE.md 288) ----

/// The main colours (letters, two) the test evaluator picks in a few of its pools: at least 2 of 200, the rarest such.
fn rare_pair() -> String {
    let s = choice_spec("set", 8, 0.0, "");
    let sl = s.sealed.as_deref().unwrap();
    let e = sl.deck_choice.as_ref().unwrap().evaluator().unwrap();
    let mut n = std::collections::BTreeMap::new();
    for seed in 0..200u64 {
        let (cands, _) = sl.candidates(seed, 0).unwrap().unwrap();
        let decks: Vec<&[u16]> = cands.iter().map(|c| &c.deck[..]).collect();
        *n.entry(cands[e.choose(&decks, seed, 0).unwrap().0 as usize].colors).or_insert(0u32) += 1;
    }
    let (m, _) = n.into_iter().filter(|(m, k)| m.count_ones() == 2 && *k >= 2).min_by_key(|&(m, k)| (k, m)).unwrap();
    builder::letters(m)
}

#[test]
fn the_pool_colors_key_parses_and_refuses() {
    for (given, text) in [("WG", "WG"), ("GW", "WG"), ("!GU", "!UG"), ("R", "R")] {
        let s = choice_spec("set", 8, 0.1, &format!(r#", "pool_colors": [null, "{given}"]"#));
        let j = s.sealed.as_deref().unwrap().to_json();
        let v: serde_json::Value = serde_json::from_str(&j.to_string()).unwrap();
        assert_eq!(v["deck_choice"]["pool_colors"], serde_json::json!([null, text]));
        assert_eq!(SealedSpec::parse(&v).unwrap().to_json().to_string(), j.to_string(), "the round trip");
    }
    // off: not in the JSON
    let on_null = choice_spec("set", 8, 0.1, r#", "pool_colors": [null, null]"#).sealed.unwrap().to_json().to_string();
    assert_eq!(on_null, choice_spec("set", 8, 0.1, "").sealed.unwrap().to_json().to_string());
    assert!(!on_null.contains("pool_colors"));
    let bad = |dc: &str, rest: &str, msg: &str| {
        let e = MtgSpec::parse(&format!(r#"{{"sealed": {{"set": "eoe", "collation": "paper"{rest}, "deck_choice": {dc}}}}}"#)).unwrap_err();
        assert!(e.contains("pool_colors") && e.contains(msg), "{e}");
    };
    let ev = |x: &str| format!(r#"{{"k": 8, "by": "evaluator", "evaluator": "{}", "pool_colors": {x}}}"#, data("scorer_set.json"));
    for (x, msg) in [(r#""WG""#, "list of two"), (r#"["WG"]"#, "list of two"), (r#"["WX", null]"#, "letters of WUBRG"), (r#"["WW", null]"#, "twice"), (r#"["", null]"#, "one or two"), (r#"["WUG", null]"#, "one or two"), (r#"["!", null]"#, "one or two"), (r#"[3, null]"#, "not colours")] {
        bad(&ev(x), "", msg);
    }
    bad(r#"{"k": 8, "pool_colors": ["WG", null]}"#, "", "by an evaluator's");
    bad(&ev(r#"["WG", null], "temperature": 0.5"#), "", "temperature 0");
    bad(&ev(r#"["WG", null], "seats": [1]"#), "", "seat 0 does not choose");
}

#[test]
fn a_seats_pool_is_drawn_until_the_evaluators_pick_has_the_colours() {
    let c = rare_pair();
    let mask = sealed::PoolColors::parse(&c).unwrap().mask;
    let floors = r#", "pair_floor": 0.3, "card_floor": {"share": 0.3, "counts": {}}"#;
    let off = choice_spec("set", 8, 0.2, floors);
    let slo = off.sealed.as_deref().unwrap();
    for not in [false, true] {
        let want = format!("{}{c}", if not { "!" } else { "" });
        let on = choice_spec("set", 8, 0.2, &format!(r#"{floors}, "pool_colors": ["{want}", null]"#));
        let sl = on.sealed.as_deref().unwrap();
        let dc = sl.deck_choice.as_ref().unwrap();
        let e = dc.evaluator().unwrap();
        // the pick of one pool, recomputed: the first best score
        let best = |seed: u64, g: u64| {
            let (cands, ps, pool) = slo.candidates_of_pool(seed, 0).unwrap().unwrap();
            let s: Vec<f64> = cands.iter().map(|b| e.scorer.score(&b.deck).unwrap()).collect();
            let j = (0..s.len()).fold(0, |a, j| if s[j] > s[a] { j } else { a });
            let _ = g;
            (cands[j].clone(), j, s[j], ps, pool)
        };
        let (mut zero, mut later) = (0, 0);
        for seed in 0..60u64 {
            let (t, cands, ps, pool) = sl.pool_draw(seed, 0).unwrap().unwrap();
            for u in 0..t {
                assert_eq!(best(sealed::draw_seed(seed, 0, u), seed).0.colors == mask, not, "seed {seed}: pool {u} passed over");
            }
            let (b, j, score, bps, bpool) = best(sealed::draw_seed(seed, 0, t), seed);
            assert!((b.colors == mask) != not);
            assert_eq!((&ps, &pool), (&bps, &bpool), "seed {seed}: the pool of draw {t}");
            assert_eq!(cands[j].deck, b.deck);
            let g = MtgAz::new(&on, seed).unwrap();
            let h = g.m.how[0].unwrap();
            assert_eq!((h.mode, h.candidate, h.colors, h.card), (Mode::Chosen, Some(j as u8), b.colors, None), "seed {seed}: the evaluator's own pick, no floor");
            assert_eq!((h.score.map(f64::from_bits), h.evaluator, h.pool_seed), (Some(score), Some(e.scorer.sha256), ps));
            let mut d = b.deck.clone();
            d.sort_unstable();
            let mut got = g.m.deck(0).to_vec();
            got.sort_unstable();
            assert_eq!(got, d, "seed {seed}: the deck played");
            // the other seat: its own pool, deck and mode as without the key
            let o = MtgAz::new(&off, seed).unwrap();
            assert_eq!(g.m.how[1], o.m.how[1]);
            assert_eq!(g.m.deck(1), o.m.deck(1));
            // and the opponent's model of the drawn seat is the field's: the prior does not know the key
            for p in 0..2u8 {
                let (a, b) = (SealedPrior::of_seat(sl, p), SealedPrior::of_seat(slo, p));
                let empty = DeckWant { db: sealed::db(), n: 40, shown: &[], companion: None, tilt: None, pick: None, seen: None };
                assert_eq!(a.name(), b.name());
                assert_eq!(a.sample(&empty, &mut Rng::new(seed)), b.sample(&empty, &mut Rng::new(seed)));
            }
            zero += (t == 0) as u32;
            later += (t > 0) as u32;
        }
        assert!(if not { zero > 40 } else { later > 40 }, "{want}: {zero} first pools, {later} later ones");
    }
}

#[test]
fn a_first_pool_that_fits_is_the_game_without_the_key() {
    // draw 0 is the game's own seed: where the first pool fits (and no floor or explore would have moved the seat), every
    // encoded row of the game and of its determinized worlds is the plain spec's - nothing tells a player of the key
    let c = rare_pair();
    let on = choice_spec("set", 8, 0.0, &format!(r#", "pool_colors": ["!{c}", null]"#));
    let off = choice_spec("set", 8, 0.0, "");
    let mut same = 0;
    for seed in 0..12u64 {
        if on.sealed.as_deref().unwrap().pool_draw(seed, 0).unwrap().unwrap().0 != 0 {
            continue;
        }
        same += 1;
        let (mut a, mut b) = (MtgEoeAz::new_game(&on, 2, seed).unwrap(), MtgEoeAz::new_game(&off, 2, seed).unwrap());
        let mut rng = Rng::new(seed);
        for step in 0..150u64 {
            assert_eq!(a.to_move(), b.to_move());
            let Some(p) = a.to_move() else { break };
            let enc = |g: &MtgEoeAz| {
                let mut head = vec![0.0; <MtgEoeAz as SearchGame>::NUM_FEATURES];
                let mut t = zero_search::tail::TailBuf::new(<MtgEoeAz as SearchGame>::TAILS);
                g.encode_row(p, &mut head, &mut t);
                let bits = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
                t.seal();
                (bits(&head), t.seg().to_vec(), t.slot().to_vec(), bits(t.val()))
            };
            assert_eq!(enc(&a), enc(&b), "seed {seed} step {step}");
            if step % 25 == 0 {
                let (mut x, mut y) = (a.clone(), b.clone());
                x.determinize(p, &mut zero_search::rng::Rng::new(step));
                y.determinize(p, &mut zero_search::rng::Rng::new(step));
                assert_eq!((0..2).map(|q| x.0.m.deck(q).to_vec()).collect::<Vec<_>>(), (0..2).map(|q| y.0.m.deck(q).to_vec()).collect::<Vec<_>>());
                assert_eq!(enc(&x), enc(&y));
            }
            let mut l = Vec::new();
            a.legal_actions(&mut l);
            let act = l[rng.below(l.len() as u32) as usize];
            a.step(act, &mut Vec::new()).unwrap();
            b.step(act, &mut Vec::new()).unwrap();
        }
    }
    assert!(same >= 6, "{same} games whose first pool fits");
}

#[test]
fn colours_the_evaluator_never_picks_are_an_error() {
    // (the cap: a build has two main colours with the fixture's pools, so one colour alone is never the pick; K = 2 and
    // the linear scorer for time)
    let s = choice_spec("linear", 2, 0.0, r#", "pool_colors": ["W", null]"#);
    let e = s.sealed.as_deref().unwrap().pool_draw(1, 0).err();
    if let Some(e) = e {
        assert!(e.contains("none of 20000 pools") && e.contains("main colours W"), "{e}");
        assert!(MtgAz::new(&s, 1).err().unwrap().contains("none of 20000 pools"), "the game is refused, never another deck");
    } else {
        panic!("a mono-white pick was found: choose another never-picked set for this test");
    }
}

#[test]
fn the_evaluation_spec_drops_the_pool_colours() {
    let on = choice_spec("set", 8, 0.1, r#", "pool_colors": ["WG", null]"#);
    let off = choice_spec("set", 8, 0.1, "");
    let json = |s: &MtgSpec| format!(r#"{{"sealed": {}, "max_turns": 30}}"#, s.sealed.as_deref().unwrap().to_json());
    assert_eq!(MtgSpec::eval_json(&json(&on)).unwrap(), MtgSpec::eval_json(&json(&off)).unwrap());
}

// ---- Balanced colour pairs (ENGINE.md 295) ----

#[test]
fn the_pair_balance_key_parses_and_refuses() {
    let max = |extra: &str| choice_spec("set", 8, 0.1, extra).sealed.as_deref().unwrap().deck_choice.as_ref().unwrap().pair_balance;
    assert_eq!(max(r#", "pair_balance": true"#), Some(sealed::PAIR_BALANCE_MAX_POOLS));
    assert_eq!(max(r#", "pair_balance": {}"#), Some(1000));
    assert_eq!(max(r#", "pair_balance": {"max_pools": 7}"#), Some(7));
    assert_eq!(max(r#", "pair_balance": false"#), None);
    assert_eq!(max(""), None);
    for extra in [r#", "pair_balance": true"#, r#", "pair_balance": {"max_pools": 7}, "card_floor": {"share": 0.2}"#] {
        let j = choice_spec("set", 8, 0.1, extra).sealed.unwrap().to_json();
        assert!(j["deck_choice"]["pair_balance"]["max_pools"].is_u64());
        assert_eq!(SealedSpec::parse(&j).unwrap().to_json().to_string(), j.to_string(), "the round trip");
    }
    // off: not in the JSON, the spec as before
    let off = choice_spec("set", 8, 0.1, r#", "pair_balance": false"#).sealed.unwrap().to_json().to_string();
    assert_eq!(off, choice_spec("set", 8, 0.1, "").sealed.unwrap().to_json().to_string());
    assert!(!off.contains("pair_balance"));
    let bad = |dc: &str, msg: &str| {
        let e = MtgSpec::parse(&format!(r#"{{"sealed": {{"set": "eoe", "collation": "paper", "deck_choice": {dc}}}}}"#)).unwrap_err();
        assert!(e.contains("pair_balance") && e.contains(msg), "{e}");
    };
    let ev = |x: &str| format!(r#"{{"k": 8, "by": "evaluator", "evaluator": "{}", "pair_balance": {x}}}"#, data("scorer_set.json"));
    for (x, msg) in [("0", "must be true"), (r#"{"max_pools": 0}"#, "n >= 1"), (r#"{"max_pools": -3}"#, "n >= 1"), (r#"{"max_pools": 2.5}"#, "n >= 1"), (r#"{"cap": 3}"#, "unknown")] {
        bad(&ev(x), msg);
    }
    bad(r#"{"k": 8, "pair_balance": true}"#, "by an evaluator's");
    bad(&ev(r#"true, "pair_floor": 0.3"#), "pair_floor must be 0");
    bad(&ev(r#"true, "pool_colors": ["WG", null]"#), "one or the other");
    // a choosing seat whose pool is given has no pools to deal
    let e = MtgSpec::parse(&format!(
        r#"{{"sealed": {{"set": "eoe", "collation": "paper", "p1": {{"pool": []}}, "deck_choice": {}}}}}"#,
        ev("true")
    ))
    .unwrap_err();
    assert!(e.contains("pair_balance: seat 1's pool is given"), "{e}");
    // pair_floor 0 is off, and accepted beside it
    assert_eq!(max(r#", "pair_balance": true, "pair_floor": 0"#), Some(1000));
}

#[test]
fn the_target_pair_is_uniform_over_the_ten_pairs() {
    assert!(sealed::PAIRS.windows(2).all(|w| w[0] < w[1]) && sealed::PAIRS.iter().all(|m| m.count_ones() == 2 && *m < 32));
    let mut n = std::collections::BTreeMap::new();
    let mut differ = 0;
    for seed in 0..20_000u64 {
        let (a, b) = (sealed::balance_pair(seed, 0), sealed::balance_pair(seed, 1));
        *n.entry(a).or_insert(0u32) += 1;
        differ += (a != b) as u32;
        assert_eq!(a, sealed::balance_pair(seed, 0), "a function of the seed and the seat");
    }
    assert_eq!(n.len(), 10);
    assert!(n.values().all(|&k| (1800..=2200).contains(&k)), "{n:?}");
    assert!(differ > 17_000, "the seats draw apart: {differ}");
}

#[test]
fn the_candidates_colours_without_building_them() {
    // a passed-over pool is refused on its candidates' colours alone: they must be the builds' own (every K, both seats,
    // the default builder's mono tries and softmax included)
    let s = choice_spec("linear", 32, 0.0, "");
    let sl = s.sealed.as_deref().unwrap();
    let mut mono = 0;
    for seed in 0..60u64 {
        for p in 0..2u8 {
            let (v, _, pool) = sl.candidates_of_pool(seed, p).unwrap().unwrap();
            let want: Vec<u8> = v.iter().map(|b| b.colors).collect();
            assert_eq!(sl.colors_of(seed, p, 32, &pool), want, "seed {seed}: P{p}");
            mono += want.iter().filter(|c| c.count_ones() == 1).count();
        }
    }
    println!("{mono} one-colour builds among them");
}

/// The evaluator's pick (the first best) among `v`.
fn pick_of(e: &sealed::EvalChoice, v: &[builder::Build]) -> (usize, f64) {
    let s: Vec<f64> = v.iter().map(|b| e.scorer.score(&b.deck).unwrap()).collect();
    let j = (0..s.len()).fold(0, |a, j| if s[j] > s[a] { j } else { a });
    (j, s[j])
}

#[test]
fn a_balanced_seat_plays_the_evaluators_pick_of_the_first_pool_dealt_with_its_pair() {
    let floors = r#", "card_floor": {"share": 0.3, "counts": {}}"#;
    let off = choice_spec("set", 8, 0.2, floors);
    let on = choice_spec("set", 8, 0.2, &format!(r#"{floors}, "pair_balance": {{"max_pools": 400}}"#));
    let (slo, sl) = (off.sealed.as_deref().unwrap(), on.sealed.as_deref().unwrap());
    let e = sl.deck_choice.as_ref().unwrap().evaluator().unwrap();
    let (mut balanced, mut redrawn, mut capped, mut other) = (0, 0, 0, 0);
    let mut pairs = std::collections::BTreeSet::new();
    for seed in 0..40u64 {
        let g = MtgAz::new(&on, seed).unwrap();
        let o = MtgAz::new(&off, seed).unwrap();
        assert_eq!(MtgAz::new(&on, seed).unwrap().m.how, g.m.how, "seed {seed}: deterministic");
        for p in 0..2u8 {
            let d = sl.seat_draw(seed, p).unwrap().unwrap();
            let h = g.m.how[p as usize].unwrap();
            let ho = o.m.how[p as usize].unwrap();
            if ho.mode != Mode::Chosen {
                // an explore or card seat: exactly as without the key
                assert_eq!((h, g.m.deck(p)), (ho, o.m.deck(p)), "seed {seed}: P{p} {:?}", ho.mode);
                assert_eq!(d.balance, None);
                other += 1;
                continue;
            }
            let b = d.balance.expect("a choosing seat is balanced");
            assert_eq!(b.pair, sealed::balance_pair(seed, p));
            assert_eq!(h.balance, Some(b));
            assert_eq!(h.mode, Mode::Balanced);
            balanced += 1;
            pairs.insert(b.pair);
            let upto = if b.capped { 400 } else { b.redraws };
            for t in 0..upto.min(40) {
                let (v, _) = slo.candidates(sealed::draw_seed(seed, p, t), p).unwrap().unwrap();
                assert_ne!(v[pick_of(e, &v).0].colors, b.pair, "seed {seed}: P{p}'s pool {t} was passed over");
            }
            if b.capped {
                // the first pool's own pick: the deck without the key, marked
                capped += 1;
                assert_eq!(b.redraws, 399);
                assert_eq!((h.candidate, h.pool_seed, h.score, g.m.deck(p)), (ho.candidate, ho.pool_seed, ho.score, o.m.deck(p)));
            } else {
                redrawn += (b.redraws > 0) as u32;
                let (v, ps) = slo.candidates(sealed::draw_seed(seed, p, b.redraws), p).unwrap().unwrap();
                let (j, score) = pick_of(e, &v);
                assert_eq!(v[j].colors, b.pair);
                assert_eq!((h.candidate, h.pool_seed, h.score.map(f64::from_bits), h.colors), (Some(j as u8), ps, Some(score), b.pair));
                assert_eq!(h.evaluator, Some(e.scorer.sha256));
                assert_eq!(g.m.deck(p), v[j].deck, "seed {seed}: P{p}'s deck");
                assert_eq!((&d.builds, d.pool_seed), (&v, ps));
                if b.redraws == 0 {
                    assert_eq!((g.m.deck(p), h.pool_seed), (o.m.deck(p), ho.pool_seed), "the first pool fits: the game's own");
                }
            }
        }
    }
    println!("{balanced} balanced ({redrawn} redrawn, {capped} capped), {other} explore or card seats, {} pairs", pairs.len());
    assert!(balanced >= 30 && redrawn >= 15 && other >= 10 && pairs.len() >= 6, "{balanced} {redrawn} {other} {pairs:?}");
}

#[test]
fn the_cap_plays_the_first_pools_own_pick() {
    // max_pools 1: only the first pool, so a seat whose pick is not its pair is capped with no redraws
    let on = choice_spec("set", 8, 0.0, r#", "pair_balance": {"max_pools": 1}"#);
    let off = choice_spec("set", 8, 0.0, "");
    let (mut capped, mut fits) = (0, 0);
    for seed in 0..30u64 {
        let (g, o) = (MtgAz::new(&on, seed).unwrap(), MtgAz::new(&off, seed).unwrap());
        for p in 0..2usize {
            let (h, ho) = (g.m.how[p].unwrap(), o.m.how[p].unwrap());
            let b = h.balance.unwrap();
            assert_eq!(b.redraws, 0);
            assert_eq!(b.capped, ho.colors != b.pair);
            assert_eq!((h.mode, g.m.deck(p as u8), h.candidate, h.score), (Mode::Balanced, o.m.deck(p as u8), ho.candidate, ho.score));
            capped += b.capped as u32;
            fits += !b.capped as u32;
        }
    }
    assert!(capped > 30 && fits >= 1, "{capped} {fits}");
}

#[test]
fn the_candidates_json_names_a_balanced_seats_deal() {
    let spec = |extra: &str| {
        format!(
            r#"{{"sealed": {{"set": "eoe", "collation": "paper", "deck_choice": {{"k": 8, "explore": 0.3, "by": "evaluator", "evaluator": "{}"{extra}}}}}}}"#,
            data("scorer_set.json")
        )
    };
    let on_s = spec(r#", "pair_balance": {"max_pools": 300}"#);
    let s = MtgSpec::parse(&on_s).unwrap();
    let mut n = 0;
    for seed in 0..20u64 {
        let off: serde_json::Value = serde_json::from_str(&sealed::candidates_json(&spec(""), seed).unwrap()).unwrap();
        let on: serde_json::Value = serde_json::from_str(&sealed::candidates_json(&on_s, seed).unwrap()).unwrap();
        let a = MtgAz::new(&s, seed).unwrap();
        for p in 0..2usize {
            assert!(off[p].get("balanced").is_none(), "no key without balanced pairs");
            assert_eq!(on[p]["explore"], off[p]["explore"]);
            let how = a.m.how[p].unwrap();
            assert_eq!(on[p]["pool_seed"], serde_json::json!(how.pool_seed));
            match how.balance {
                Some(b) => {
                    n += 1;
                    assert_eq!(on[p]["balanced"], serde_json::json!({"pair": builder::letters(b.pair), "redraws": b.redraws, "capped": b.capped}));
                    assert_eq!(on[p]["chosen"], serde_json::json!(how.candidate));
                }
                None => assert!(on[p]["balanced"].is_null() && !on[p]["explore"].is_null()),
            }
        }
    }
    assert!(n > 15, "{n}");
}

#[test]
fn the_evaluation_spec_drops_pair_balance() {
    let on = choice_spec("set", 8, 0.1, r#", "pair_balance": true"#);
    let off = choice_spec("set", 8, 0.1, "");
    let json = |s: &MtgSpec| format!(r#"{{"sealed": {}, "max_turns": 30}}"#, s.sealed.as_deref().unwrap().to_json());
    assert_eq!(MtgSpec::eval_json(&json(&on)).unwrap(), MtgSpec::eval_json(&json(&off)).unwrap());
}

/// What a balanced seat costs (ENGINE.md 295.4; `PAIR_BALANCE_EVALUATOR=<an exported evaluator> cargo test --release -p
/// engine --test deck_scorer pair_balance_cost -- --ignored --nocapture`): on an arena K = 32 spec, the evaluator's
/// natural pick shares, one pool's deal (pool, K builds, scores) and the mean pools a balanced seat deals.
#[test]
#[ignore]
fn pair_balance_cost() {
    let Ok(path) = std::env::var("PAIR_BALANCE_EVALUATOR") else {
        println!("PAIR_BALANCE_EVALUATOR unset: skipped");
        return;
    };
    let n: u64 = std::env::var("PAIR_BALANCE_SEATS").ok().map_or(400, |v| v.parse().unwrap());
    let spec = |extra: &str| {
        MtgSpec::parse(&format!(
            r#"{{"sealed": {{"set": "eoe", "collation": "arena", "best_share": 0.5, "deck_choice": {{"k": 32, "explore": 0.0, "by": "evaluator", "evaluator": "{path}"{extra}}}}}}}"#
        ))
        .unwrap()
    };
    let (off, on) = (spec(""), spec(r#", "pair_balance": {"max_pools": 1000}"#));
    let (slo, sl) = (off.sealed.as_deref().unwrap(), on.sealed.as_deref().unwrap());
    let e = slo.deck_choice.as_ref().unwrap().evaluator().unwrap();
    // the natural picks, and one pool's deal timed in its parts
    let mut shares = std::collections::BTreeMap::new();
    let (mut t_pool, mut t_colors, mut t_build, mut t_score) = (0.0, 0.0, 0.0, 0.0);
    let m = 4 * n;
    for seed in 0..m {
        let t0 = std::time::Instant::now();
        let (pool, _) = slo.pool_of(1_000_000 + seed, 0).unwrap().unwrap();
        t_pool += t0.elapsed().as_secs_f64();
        let t0 = std::time::Instant::now();
        std::hint::black_box(slo.colors_of(1_000_000 + seed, 0, 32, &pool));
        t_colors += t0.elapsed().as_secs_f64();
        let t0 = std::time::Instant::now();
        let (v, _) = slo.candidates(1_000_000 + seed, 0).unwrap().unwrap();
        let t1 = std::time::Instant::now();
        let (j, _) = pick_of(e, &v);
        t_build += (t1 - t0).as_secs_f64();
        t_score += t1.elapsed().as_secs_f64();
        *shares.entry(builder::letters(v[j].colors)).or_insert(0u32) += 1;
    }
    let mut sh: Vec<(String, u32)> = shares.into_iter().collect();
    sh.sort_by_key(|x| std::cmp::Reverse(x.1));
    println!("natural picks of {m} pools: {}", sh.iter().map(|(k, c)| format!("{k} {:.2}%", 100.0 * *c as f64 / m as f64)).collect::<Vec<_>>().join(", "));
    println!(
        "one pool: the pool {:.2} ms, its 32 candidates' colours {:.2} ms; the pool and its 32 builds {:.2} ms, their scores {:.2} ms",
        1e3 * t_pool / m as f64, 1e3 * t_colors / m as f64, 1e3 * t_build / m as f64, 1e3 * t_score / m as f64
    );
    // balanced seats: pools dealt and time
    let (mut pools, mut capped) = (0u64, 0u32);
    let t0 = std::time::Instant::now();
    for seed in 0..n {
        let b = sl.seat_draw(seed, 0).unwrap().unwrap().balance.unwrap();
        pools += b.redraws as u64 + 1;
        capped += b.capped as u32;
    }
    let dt = t0.elapsed().as_secs_f64();
    println!(
        "{n} balanced seats: {:.1} pools a seat, {capped} capped, {:.1} ms a seat ({:.2} ms a pool; a pool without a candidate of the pair is not built)",
        pools as f64 / n as f64,
        1e3 * dt / n as f64,
        1e3 * dt / pools as f64
    );
}
