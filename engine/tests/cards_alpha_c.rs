//! Lane C of Limited Edition Alpha (ENGINE.md 290.3): its artifacts,
//! triggered and taxing enchantments, X spells and other spells against
//! their Oracle text, the Comprehensive Rules and their official rulings
//! (`// ruling: <hash8>`, `data/rulings/alpha.rulings.json`), in Alpha's own
//! card table (`CardDb::alpha`).

use engine::db::{types, AbilitySlot, CardDb, Kw, Mod};
use engine::layers::Until;
use engine::testkit::Scenario;
use engine::{CardIdx, Choice, DecisionKind, Game, PlayerId, Step, Target, Zone};

fn db() -> &'static CardDb {
    CardDb::alpha()
}

/// No auto-answers; ten Islands in each library (each test may give its own).
fn scen() -> Scenario {
    Scenario::new(db()).spec(|s| s.auto_single = false).library(0, &["Island"; 10]).library(1, &["Island"; 10])
}

fn at_priority(g: &Game) -> bool {
    g.kind() == Some(DecisionKind::Priority)
}

fn bf(g: &Game, p: PlayerId, name: &str) -> CardIdx {
    g.card(p, name, Zone::Battlefield)
}

fn on_bf(g: &Game, p: PlayerId, name: &str) -> usize {
    g.count_in(p, name, Zone::Battlefield)
}

fn in_gy(g: &Game, p: PlayerId, name: &str) -> usize {
    g.count_in(p, name, Zone::Graveyard)
}

fn life(g: &Game) -> [i64; 2] {
    [g.life(0), g.life(1)]
}

fn pool(g: &Game, p: PlayerId) -> [u8; 6] {
    g.player(p).pool.amt
}

fn player(p: PlayerId) -> Choice {
    Choice::Target(Target::Player(p))
}

fn opts(g: &Game) -> String {
    format!("{:?}: {}", g.kind(), g.options_desc().join(" | "))
}

fn log(g: &Game) -> String {
    g.log_lines().join("\n")
}

/// One decision: the next of `answers` if it is offered, else `PASS` for a
/// cast's own mana step and at priority (`YES` there is the mana abilities'),
/// else the first option.
fn step(g: &mut Game, left: &mut &[Choice]) {
    let c = match left.first() {
        Some(&c) if g.has_option(c) && !(at_priority(g) && c == Choice::Yes) => {
            *left = &left[1..];
            c
        }
        _ if matches!(g.kind(), Some(DecisionKind::CastMana | DecisionKind::Priority)) && g.has_option(Choice::Pass) => Choice::Pass,
        _ => g.pending_decision().unwrap().options[0].choice,
    };
    g.choose(c);
}

/// Answer the decisions until priority; every answer must be used.
fn until_priority(g: &mut Game, answers: &[Choice]) {
    let mut left = answers;
    for _ in 0..400 {
        if at_priority(g) || g.is_over() {
            assert!(left.is_empty(), "unused answers {left:?}: {}\n{}", opts(g), log(g));
            return;
        }
        step(g, &mut left);
    }
    panic!("no priority\n{}\n{}", opts(g), log(g));
}

/// Both players pass until the stack is empty, answering with `answers`
/// (all must be used).
fn resolve(g: &mut Game, answers: &[Choice]) {
    let mut left = answers;
    for _ in 0..400 {
        if g.is_over() || at_priority(g) && g.stack().is_empty() {
            assert!(left.is_empty(), "unused answers {left:?}: {}\n{}", opts(g), log(g));
            return;
        }
        step(g, &mut left);
    }
    panic!("the stack doesn't empty\n{}\n{}", opts(g), log(g));
}

fn can_cast(g: &Game, p: PlayerId, name: &str) -> bool {
    g.has_option(Choice::Cast(g.card(p, name, Zone::Hand)))
}

/// Cast `name` up to its next decision.
fn announce(g: &mut Game, p: PlayerId, name: &str) {
    let c = g.card(p, name, Zone::Hand);
    assert!(g.has_option(Choice::Cast(c)), "{name} castable: {}\n{}", opts(g), log(g));
    g.choose(Choice::Cast(c));
}

fn cast(g: &mut Game, p: PlayerId, name: &str, answers: &[Choice]) {
    announce(g, p, name);
    until_priority(g, answers);
}

/// Announce X.
fn x(n: u8) -> Choice {
    Choice::Number(n)
}

/// Its first activated ability.
fn ability(c: CardIdx) -> Choice {
    Choice::Ability(c, AbilitySlot::Activated(0))
}

fn activate(g: &mut Game, c: CardIdx, answers: &[Choice]) {
    assert!(g.has_option(ability(c)), "{} activatable: {}\n{}", g.name(c), opts(g), log(g));
    g.choose(ability(c));
    until_priority(g, answers);
}

/// Pass priority and answer single options (and "no attackers", "no
/// blockers") until `stop`; panics at another decision.
fn pass_to(g: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..10_000 {
        if stop(g) || g.is_over() {
            return;
        }
        if g.has_option(Choice::Pass) {
            g.pass();
            continue;
        }
        let d = g.pending_decision().unwrap_or_else(|| panic!("no decision\n{}", log(g)));
        assert_eq!(d.options.len(), 1, "a real decision: {}\n{}", opts(g), log(g));
        let c = d.options[0].choice;
        g.choose(c);
    }
    panic!("pass_to: no progress\n{}", log(g));
}

/// Pass to the first decision of `p`'s next turn (its untap step's choice or
/// its upkeep).
fn to_turn_of(g: &mut Game, p: PlayerId) {
    let n = g.turn().number;
    pass_to(g, |g| g.turn().number > n && g.turn().active == p);
}

fn at_step(g: &Game, s: Step) -> bool {
    g.turn().step == s
}

fn tapped(g: &Game, c: CardIdx) -> bool {
    g.obj(c).tapped
}

fn untapped_of(g: &Game, p: PlayerId, name: &str) -> usize {
    g.permanents_of(p).filter(|&c| g.name(c) == name && !tapped(g, c)).count()
}

/// Attack with `cs`, then until priority.
fn attack(g: &mut Game, cs: &[CardIdx]) {
    pass_to(g, |g| g.kind() == Some(DecisionKind::DeclareAttackers));
    for &c in cs {
        assert!(g.has_option(Choice::Card(c)), "{}", opts(g));
        g.choose(Choice::Card(c));
    }
    if g.kind() == Some(DecisionKind::DeclareAttackers) {
        g.choose(Choice::Pass);
    }
    until_priority(g, &[]);
}

// ---- Winter Orb, Smoke, Meekstone, Stasis (CR 502.3, 614.10) ---------------

/// The permanents the pending untap choice offers, sorted.
fn offers(g: &Game) -> Vec<CardIdx> {
    assert_eq!(g.kind(), Some(DecisionKind::ChoosePermanent), "{}\n{}", opts(g), log(g));
    let mut v: Vec<CardIdx> = g
        .offered()
        .into_iter()
        .map(|c| match c {
            Choice::Card(c) => c,
            other => panic!("{other:?}"),
        })
        .collect();
    v.sort();
    v
}

fn tap_all(g: &mut Game) {
    for c in g.battlefield().to_vec() {
        g.set_tapped(c, true);
    }
}

/// "As long as Winter Orb is untapped, players can't untap more than one land
/// during their untap steps": the active player determines which (CR 502.3).
/// The other permanents untap.
#[test]
fn cr_502_3_winter_orb_untaps_one_chosen_land() {
    let mut g = scen().battlefield(0, &["Winter Orb"]).battlefield(1, &["Island", "Forest", "Grizzly Bears", "Sol Ring"]).start();
    let (isl, forest) = (bf(&g, 1, "Island"), bf(&g, 1, "Forest"));
    for c in [isl, forest, bf(&g, 1, "Grizzly Bears"), bf(&g, 1, "Sol Ring")] {
        g.set_tapped(c, true);
    }
    to_turn_of(&mut g, 1);
    assert_eq!(offers(&g), [isl, forest], "exactly the lands; one must be chosen");
    g.choose(Choice::Card(forest));
    assert!(!tapped(&g, forest) && tapped(&g, isl));
    assert!(!tapped(&g, bf(&g, 1, "Grizzly Bears")) && !tapped(&g, bf(&g, 1, "Sol Ring")));
    assert!(at_step(&g, Step::Upkeep));
}

/// With one tapped land nothing is limited: no question.
#[test]
fn winter_orb_with_one_tapped_land_asks_nothing() {
    let mut g = scen().battlefield(0, &["Winter Orb"]).battlefield(1, &["Island", "Forest"]).start();
    let isl = bf(&g, 1, "Island");
    g.set_tapped(isl, true);
    to_turn_of(&mut g, 1);
    assert!(at_step(&g, Step::Upkeep) && !tapped(&g, isl));
}

// ruling: 7e8dacba (Winter Orb tapped as its controller's untap step begins:
// all their lands untap)
// ruling: 1ea865ce
#[test]
fn winter_orb_tapped_as_the_untap_step_begins_limits_nothing() {
    let mut g = scen().battlefield(0, &["Winter Orb", "Island", "Forest", "Swamp"]).at(Step::End, 1).start();
    tap_all(&mut g);
    to_turn_of(&mut g, 0);
    assert!(at_step(&g, Step::Upkeep), "{}", opts(&g));
    assert!(g.battlefield().iter().all(|&c| !tapped(&g, c)));
}

/// "Players can't untap more than one creature during their untap steps."
#[test]
fn smoke_untaps_one_chosen_creature() {
    let mut g = scen().battlefield(0, &["Smoke"]).battlefield(1, &["Hill Giant", "Grizzly Bears", "Island"]).start();
    let (giant, bears, isl) = (bf(&g, 1, "Hill Giant"), bf(&g, 1, "Grizzly Bears"), bf(&g, 1, "Island"));
    for c in [giant, bears, isl] {
        g.set_tapped(c, true);
    }
    to_turn_of(&mut g, 1);
    assert_eq!(offers(&g), [giant, bears]);
    g.choose(Choice::Card(bears));
    assert!(tapped(&g, giant) && !tapped(&g, bears) && !tapped(&g, isl));
}

/// Both limits at once: one land and one creature, each chosen.
#[test]
fn winter_orb_and_smoke_together() {
    let names = ["Hill Giant", "Grizzly Bears", "Island", "Forest"];
    let mut g = scen().battlefield(0, &["Smoke", "Winter Orb"]).battlefield(1, &names).start();
    let v = names.map(|n| bf(&g, 1, n));
    for c in v {
        g.set_tapped(c, true);
    }
    to_turn_of(&mut g, 1);
    assert_eq!(offers(&g), v);
    g.choose(Choice::Card(v[0]));
    assert_eq!(offers(&g), v[2..]);
    g.choose(Choice::Card(v[3]));
    assert_eq!(v.map(|c| tapped(&g, c)), [false, true, true, false]);
}

// ruling: 0570e4ef (a land creature counts as a land and as a creature)
#[test]
fn a_land_creature_counts_for_winter_orb_and_smoke() {
    let names = ["Forest", "Island", "Grizzly Bears"];
    let mut g = scen().battlefield(0, &["Smoke", "Winter Orb"]).battlefield(1, &names).start();
    let v = names.map(|n| bf(&g, 1, n));
    g.add_effect_until_eot(v[0], Mod::Types { add: types::CREATURE, subtypes: vec![], replace: false }, 0);
    g.add_effect_until_eot(v[0], Mod::SetPt(1, 1), 0);
    for e in g.effects_mut() {
        e.until = Until::Forever;
    }
    for c in v {
        g.set_tapped(c, true);
    }
    to_turn_of(&mut g, 1);
    assert_eq!(offers(&g), v);
    let mut h = g.clone();
    // The land creature alone uses up both.
    g.choose(Choice::Card(v[0]));
    assert!(at_step(&g, Step::Upkeep));
    assert_eq!(v.map(|c| tapped(&g, c)), [false, true, true]);
    // Or the other creature, and then only the other land can still untap.
    h.choose(Choice::Card(v[2]));
    assert!(at_step(&h, Step::Upkeep), "{}", opts(&h));
    assert_eq!(v.map(|c| tapped(&h, c)), [true, false, false]);
}

/// "Creatures with power 3 or greater don't untap during their controllers'
/// untap steps"; they aren't among Smoke's candidates either.
#[test]
fn meekstone_keeps_the_big_tapped_and_out_of_smokes_choice() {
    let mut g = scen().battlefield(0, &["Meekstone", "Smoke"]).battlefield(1, &["Hill Giant", "Grizzly Bears", "Elvish Archers", "Craw Wurm"]).start();
    tap_all(&mut g);
    to_turn_of(&mut g, 1);
    let w = [bf(&g, 1, "Grizzly Bears"), bf(&g, 1, "Elvish Archers")];
    assert_eq!(offers(&g), w);
    g.choose(Choice::Card(w[0]));
    assert!(tapped(&g, bf(&g, 1, "Hill Giant")) && tapped(&g, bf(&g, 1, "Craw Wurm")));
    assert!(tapped(&g, w[1]) && !tapped(&g, w[0]));
}

/// Stasis: "Players skip their untap steps." (CR 614.10.) "At the beginning of
/// your upkeep, sacrifice this enchantment unless you pay {U}."
// ruling: c988a167
// ruling: f962b05c (no untap step at all)
#[test]
fn stasis_skips_untap_steps_and_costs_its_upkeep() {
    let mut g = scen().battlefield(0, &["Stasis", "Island"]).battlefield(1, &["Forest", "Winter Orb", "Swamp"]).start();
    tap_all(&mut g);
    to_turn_of(&mut g, 1);
    assert!(at_step(&g, Step::Upkeep), "no choice: the step is skipped");
    assert!(tapped(&g, bf(&g, 1, "Forest")));
    let isl = bf(&g, 0, "Island");
    g.set_tapped(isl, false);
    to_turn_of(&mut g, 0);
    assert!(at_step(&g, Step::Upkeep));
    let mut h = g.clone();
    resolve(&mut g, &[Choice::Yes]);
    assert_eq!(on_bf(&g, 0, "Stasis"), 1, "{}", log(&g));
    assert!(tapped(&g, isl));
    pass_to(&mut h, |h| !at_priority(h) && h.has_option(Choice::Yes));
    h.pass();
    until_priority(&mut h, &[]);
    assert_eq!(on_bf(&h, 0, "Stasis"), 0);
}

// ---- Berserk (CR 506.7) -----------------------------------------------------

/// "Cast this spell only before the combat damage step": upkeep to the
/// declare blockers step, not later (CR 506.7); with no attackers, not after
/// the declare attackers step.
#[test]
fn cr_506_7_berserk_before_the_combat_damage_step() {
    let mut g = scen().hand(0, &["Berserk"]).battlefield(0, &["Grizzly Bears", "Forest"]).at(Step::Upkeep, 0).start();
    assert!(can_cast(&g, 0, "Berserk"));
    let bears = bf(&g, 0, "Grizzly Bears");
    attack(&mut g, &[bears]);
    assert!(can_cast(&g, 0, "Berserk"), "declare attackers");
    pass_to(&mut g, |g| at_step(g, Step::DeclareBlockers) && at_priority(g) && g.turn().priority == 0);
    assert!(can_cast(&g, 0, "Berserk"), "declare blockers");
    pass_to(&mut g, |g| at_step(g, Step::CombatDamage) && at_priority(g));
    assert!(!can_cast(&g, 0, "Berserk"));
    pass_to(&mut g, |g| at_step(g, Step::Main2));
    assert!(!can_cast(&g, 0, "Berserk"));
    // The next turn it can be cast again.
    to_turn_of(&mut g, 1);
    pass_to(&mut g, |g| at_priority(g) && g.turn().priority == 0);
    assert!(can_cast(&g, 0, "Berserk"), "{}", opts(&g));
    // No attackers: until the declare attackers step ends.
    let mut g = scen().hand(0, &["Berserk"]).battlefield(0, &["Grizzly Bears", "Forest"]).start();
    assert!(can_cast(&g, 0, "Berserk"));
    pass_to(&mut g, |g| matches!(g.turn().step, Step::EndCombat | Step::Main2) && at_priority(g));
    assert!(!can_cast(&g, 0, "Berserk"));
}

/// "Target creature gains trample and gets +X/+0 until end of turn, where X is
/// its power. At the beginning of the next end step, destroy that creature if
/// it attacked this turn."
#[test]
fn berserk_doubles_and_destroys_an_attacker() {
    let mut g = scen().hand(0, &["Berserk", "Giant Growth"]).battlefield(0, &["Grizzly Bears", "Forest", "Forest"]).start();
    let bears = bf(&g, 0, "Grizzly Bears");
    let t = g.tgt(bears);
    cast(&mut g, 0, "Giant Growth", &[t]);
    resolve(&mut g, &[]);
    attack(&mut g, &[bears]);
    cast(&mut g, 0, "Berserk", &[t]);
    resolve(&mut g, &[]);
    assert_eq!((g.power(bears), g.toughness(bears)), (10, 5));
    assert!(g.has_kw(bears, Kw::Trample));
    to_turn_of(&mut g, 1);
    assert_eq!(life(&g), [20, 10]);
    assert_eq!(in_gy(&g, 0, "Grizzly Bears"), 1);
}

#[test]
fn berserk_on_a_creature_that_doesnt_attack_destroys_nothing() {
    let mut g = scen().hand(0, &["Berserk"]).battlefield(0, &["Forest", "Hill Giant"]).start();
    let giant = bf(&g, 0, "Hill Giant");
    cast(&mut g, 0, "Berserk", &[]);
    resolve(&mut g, &[]);
    assert_eq!(g.power(giant), 6);
    to_turn_of(&mut g, 1);
    assert_eq!(on_bf(&g, 0, "Hill Giant"), 1);
    assert_eq!(g.power(giant), 3);
}

// ruling: 96abfaff (it's destroyed even if it's no longer a creature)
#[test]
fn berserk_destroys_the_attacker_even_if_no_longer_a_creature() {
    let mut g = scen().hand(0, &["Berserk"]).battlefield(0, &["Forest", "Hill Giant"]).start();
    let giant = bf(&g, 0, "Hill Giant");
    attack(&mut g, &[giant]);
    cast(&mut g, 0, "Berserk", &[]);
    resolve(&mut g, &[]);
    g.add_effect_until_eot(giant, Mod::BecomeTypes { types: types::ARTIFACT, subtypes: vec![] }, 0);
    assert!(!g.is_creature(giant));
    to_turn_of(&mut g, 1);
    assert_eq!(in_gy(&g, 0, "Hill Giant"), 1, "{}", log(&g));
}

// ---- damage at upkeeps -------------------------------------------------------

/// "At the beginning of each player's upkeep, this deals 1 damage to that
/// player."
#[test]
fn copper_tablet_deals_one_each_upkeep() {
    let mut g = scen().battlefield(0, &["Copper Tablet"]).start();
    to_turn_of(&mut g, 1);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [20, 19]);
    to_turn_of(&mut g, 0);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [19, 19]);
}

// ruling: 72ab8d8a (the Swamps are counted as it resolves)
#[test]
fn karma_counts_that_players_swamps_on_resolution() {
    let mut g = scen().battlefield(0, &["Karma", "Swamp"]).battlefield(1, &["Swamp", "Bayou", "Forest", "Underground Sea"]).start();
    to_turn_of(&mut g, 1);
    g.move_to(bf(&g, 1, "Swamp"), Zone::Graveyard);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [20, 18]);
    to_turn_of(&mut g, 0);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [19, 18]);
}

// ruling: 2ed05534 (one opponent, chosen as it enters)
// ruling: f92ef9c3 (four or fewer cards: nothing)
#[test]
fn black_vise_hurts_the_chosen_player_past_four_cards() {
    for (n, lost) in [(3, 0), (4, 0), (5, 1), (7, 3)] {
        let mut g = scen().hand(0, &["Black Vise", "Forest", "Forest", "Forest", "Forest", "Forest"]).battlefield(0, &["Mountain"]).hand(1, &vec!["Forest"; n]).start();
        cast(&mut g, 0, "Black Vise", &[]);
        resolve(&mut g, &[]);
        to_turn_of(&mut g, 1);
        assert_eq!(g.stack().len(), 1);
        resolve(&mut g, &[]);
        assert_eq!(life(&g), [20, 20 - lost], "{n} cards");
    }
    // Not its controller's upkeep.
    let mut g = scen().hand(0, &["Black Vise", "Forest", "Forest", "Forest", "Forest", "Forest"]).battlefield(0, &["Mountain"]).start();
    cast(&mut g, 0, "Black Vise", &[]);
    resolve(&mut g, &[]);
    to_turn_of(&mut g, 0);
    assert!(at_step(&g, Step::Upkeep) && g.stack().is_empty());
}

/// "At the beginning of each player's upkeep, this deals X damage to that
/// player, where X is the number of untapped lands they controlled at the
/// beginning of this turn."
// ruling: a3da7102 (before the untap step)
#[test]
fn power_surge_counts_the_lands_untapped_as_the_turn_began() {
    let mut g = scen().battlefield(0, &["Power Surge", "Mountain"]).battlefield(1, &["Forest", "Forest", "Forest"]).start();
    let f = bf(&g, 1, "Forest");
    g.set_tapped(f, true);
    to_turn_of(&mut g, 1);
    assert!(!tapped(&g, f), "untapped since");
    assert_eq!(g.stack().len(), 1);
    g.move_to(f, Zone::Graveyard);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [20, 18]);
    to_turn_of(&mut g, 0);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [19, 18]);
}

// ---- lands entering and leaving ---------------------------------------------

// ruling: b7c27cd5 (whenever a land enters, played or not, any player's)
// ruling: 32bc7e55 (its controller as the ability resolves)
#[test]
fn ankh_of_mishra_damages_the_lands_controller() {
    let mut g = scen().hand(0, &["Forest"]).battlefield(0, &["Ankh of Mishra"]).start();
    let c = g.card(0, "Forest", Zone::Hand);
    let mut other = g.clone();
    other.move_to(c, Zone::Battlefield);
    until_priority(&mut other, &[]);
    other.pass();
    until_priority(&mut other, &[]);
    g.choose(Choice::Play(c));
    until_priority(&mut g, &[]);
    let h = g.clone();
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [18, 20]);
    // Another player's by then: that player's damage.
    let mut g = h.clone();
    g.take_control(c, 1);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [20, 18]);
    // Gone: its controller as it last was.
    let mut g = h.clone();
    g.take_control(c, 1);
    g.move_to(c, Zone::Graveyard);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [20, 18]);
}

#[test]
fn dingus_egg_damages_the_controller_of_a_land_put_into_a_graveyard() {
    let mut g = scen().hand(0, &["Armageddon"]).battlefield(0, &["Dingus Egg", "Plains", "Plains", "Plains", "Plains"]).battlefield(1, &["Forest", "Forest"]).start();
    cast(&mut g, 0, "Armageddon", &[]);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [12, 16]);
}

// ---- Howling Mine -------------------------------------------------------------

// ruling: e16725d0
// ruling: beb472b4
// ruling: 1d61b921 (tapped: it doesn't trigger; checked again as it resolves)
// ruling: 7f013c83 (it left: whether it was tapped as it last existed)
#[test]
fn howling_mine_gives_each_player_an_extra_draw_while_untapped() {
    let build = || scen().battlefield(0, &["Howling Mine"]).start();
    let mut g = build();
    let mine = bf(&g, 0, "Howling Mine");
    let hand = |g: &Game, p: PlayerId| g.player(p).hand.len();
    pass_to(&mut g, |g| g.turn().active == 1 && at_step(g, Step::Draw));
    assert_eq!((hand(&g, 1), g.stack().len()), (1, 1));
    let h = g.clone();
    resolve(&mut g, &[]);
    assert_eq!(hand(&g, 1), 2);
    pass_to(&mut g, |g| g.turn().active == 0 && at_step(g, Step::Draw));
    resolve(&mut g, &[]);
    assert_eq!(hand(&g, 0), 2);
    // Tapped before it resolves: nothing.
    let mut g = h.clone();
    g.set_tapped(mine, true);
    resolve(&mut g, &[]);
    assert_eq!(hand(&g, 1), 1);
    // Destroyed untapped: the card is drawn; tapped: not.
    let mut g = h.clone();
    g.move_to(mine, Zone::Graveyard);
    resolve(&mut g, &[]);
    assert_eq!(hand(&g, 1), 2);
    let mut g = h.clone();
    g.set_tapped(mine, true);
    g.move_to(mine, Zone::Graveyard);
    resolve(&mut g, &[]);
    assert_eq!(hand(&g, 1), 1);
    // Tapped as the step begins: it doesn't trigger.
    let mut g = build();
    g.set_tapped(mine, true);
    pass_to(&mut g, |g| g.turn().active == 1 && at_step(g, Step::Draw));
    assert!(g.stack().is_empty());
}

// ---- you may pay {1}: gain 1 life ---------------------------------------------

/// "Whenever a player casts a <colour> spell, you may pay {1}. If you do, you
/// gain 1 life."
#[test]
fn the_five_colour_artifacts() {
    let spells = [
        ("Crystal Rod", "Merfolk of the Pearl Trident", "Island"),
        ("Iron Star", "Mons's Goblin Raiders", "Mountain"),
        ("Ivory Cup", "Savannah Lions", "Plains"),
        ("Throne of Bone", "Scathe Zombies", "Swamp"),
        ("Wooden Sphere", "Shanodin Dryads", "Forest"),
    ];
    let arts: Vec<&str> = spells.iter().map(|s| s.0).collect();
    for (art, spell, land) in spells {
        let mut g = scen().hand(0, &[spell, "Sol Ring"]).battlefield(0, &[land; 4]).battlefield(1, &arts).battlefield(1, &["Swamp"]).start();
        cast(&mut g, 0, "Sol Ring", &[]);
        assert_eq!(g.stack().len(), 1, "a colourless spell triggers none");
        resolve(&mut g, &[]);
        cast(&mut g, 0, spell, &[]);
        assert_eq!(g.stack().len(), 2, "{art}: only it triggers");
        let mut h = g.clone();
        resolve(&mut g, &[Choice::Yes]);
        assert_eq!(life(&g), [20, 21], "{art}");
        assert_eq!(untapped_of(&g, 1, "Swamp"), 0);
        pass_to(&mut h, |h| !at_priority(h) && h.has_option(Choice::Yes));
        h.pass();
        resolve(&mut h, &[]);
        assert_eq!((life(&h), untapped_of(&h, 1, "Swamp")), ([20, 20], 1), "{art}");
    }
}

// ruling: 7f30dd76 (one trigger for each creature that dies)
#[test]
fn soul_net_triggers_once_per_creature_that_dies() {
    let mut g = scen().hand(0, &["Wrath of God"]).battlefield(0, &["Soul Net", "Plains", "Plains", "Plains", "Plains", "Swamp", "Swamp", "Hill Giant"]).battlefield(1, &["Grizzly Bears"]).start();
    cast(&mut g, 0, "Wrath of God", &[]);
    resolve(&mut g, &[Choice::Yes, Choice::Yes]);
    assert_eq!(life(&g), [22, 20]);
}

// ruling: d0387496
// ruling: 51ab03da (tapped for any reason)
#[test]
fn lifetap_gains_when_an_opponents_forest_becomes_tapped() {
    let mut g = scen().battlefield(0, &["Lifetap", "Forest", "Icy Manipulator", "Island"]).hand(1, &["Grizzly Bears"]).battlefield(1, &["Forest", "Bayou"]).at(Step::Main1, 1).start();
    cast(&mut g, 1, "Grizzly Bears", &[]);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [22, 20]);
    // Not your own Forest; an opponent's tapped by an effect too.
    let mut g = scen().battlefield(0, &["Lifetap", "Icy Manipulator", "Forest"]).battlefield(1, &["Bayou"]).start();
    let (icy, bayou) = (bf(&g, 0, "Icy Manipulator"), bf(&g, 1, "Bayou"));
    let t = g.tgt(bayou);
    activate(&mut g, icy, &[t]);
    resolve(&mut g, &[]);
    assert!(tapped(&g, bayou));
    assert_eq!(life(&g), [21, 20]);
}

// ---- counterspells ----------------------------------------------------------

#[test]
fn deathgrip_and_lifeforce_counter_their_colours() {
    let mut g = scen().hand(0, &["Grizzly Bears", "Scathe Zombies"]).battlefield(0, &["Bayou"; 5]).battlefield(1, &["Deathgrip", "Lifeforce", "Bayou", "Bayou", "Bayou", "Bayou"]).start();
    let (grip, force) = (bf(&g, 1, "Deathgrip"), bf(&g, 1, "Lifeforce"));
    cast(&mut g, 0, "Grizzly Bears", &[]);
    g.pass();
    assert!(g.has_option(ability(grip)) && !g.has_option(ability(force)), "{}", opts(&g));
    activate(&mut g, grip, &[]);
    resolve(&mut g, &[]);
    assert_eq!(in_gy(&g, 0, "Grizzly Bears"), 1);
    cast(&mut g, 0, "Scathe Zombies", &[]);
    g.pass();
    assert!(!g.has_option(ability(grip)));
    activate(&mut g, force, &[]);
    resolve(&mut g, &[]);
    assert_eq!(in_gy(&g, 0, "Scathe Zombies"), 1);
}

// ---- Gloom --------------------------------------------------------------------

// ruling: 991466a5
// ruling: a4059773
// ruling: 2c0a8545
// ruling: 091760cd
#[test]
fn gloom_taxes_white_spells_and_white_enchantments_abilities() {
    let mut g = scen().hand(0, &["Savannah Lions", "Grizzly Bears"]).battlefield(0, &["Savannah"; 3]).battlefield(1, &["Gloom"]).start();
    assert!(!can_cast(&g, 0, "Savannah Lions") && can_cast(&g, 0, "Grizzly Bears"), "{}", opts(&g));
    g.move_to(bf(&g, 1, "Gloom"), Zone::Graveyard);
    assert!(can_cast(&g, 0, "Savannah Lions"));
    // Two Glooms: {6} more.
    for (n, ok) in [(6, false), (7, true)] {
        let g = scen().hand(0, &["Savannah Lions"]).battlefield(0, &vec!["Plains"; n]).battlefield(1, &["Gloom", "Gloom"]).start();
        assert_eq!(can_cast(&g, 0, "Savannah Lions"), ok, "{n}");
    }
    // An ability of a black enchantment: no more; made white: {3} more.
    for (white, n, ok) in [(false, 1, true), (true, 3, false), (true, 4, true)] {
        let mut g = scen().battlefield(0, &["Pestilence"]).battlefield(0, &vec!["Swamp"; n]).battlefield(1, &["Gloom", "Hill Giant"]).start();
        let pest = bf(&g, 0, "Pestilence");
        if white {
            g.add_effect_until_eot(pest, Mod::Colors(1), 0);
        }
        assert_eq!(g.has_option(ability(pest)), ok, "{white} {n}: {}", opts(&g));
        if ok {
            activate(&mut g, pest, &[]);
            assert_eq!(untapped_of(&g, 0, "Swamp"), 0);
        }
    }
}

// ---- mass destruction -----------------------------------------------------------

// ruling: 8c29e6da
#[test]
fn nevinyrrals_disk_enters_tapped_and_destroys_itself_too() {
    let mut g = scen().hand(0, &["Nevinyrral's Disk"]).battlefield(0, &["Plains", "Plains", "Plains", "Plains", "Hill Giant"]).battlefield(1, &["Karma", "Sol Ring", "Swamp", "Grizzly Bears"]).start();
    cast(&mut g, 0, "Nevinyrral's Disk", &[]);
    resolve(&mut g, &[]);
    let disk = bf(&g, 0, "Nevinyrral's Disk");
    assert!(tapped(&g, disk) && !g.has_option(ability(disk)));
    to_turn_of(&mut g, 0);
    resolve(&mut g, &[]);
    activate(&mut g, disk, &[]);
    resolve(&mut g, &[]);
    let mut left: Vec<&str> = g.battlefield().iter().map(|&c| g.name(c)).collect();
    left.sort();
    assert_eq!(left, ["Plains", "Plains", "Plains", "Plains", "Swamp"]);
}

#[test]
fn flashfires_and_tsunami_destroy_by_land_type() {
    let mut g = scen().hand(0, &["Flashfires", "Tsunami"]).battlefield(0, &["Taiga"; 8]).battlefield(1, &["Plains", "Tundra", "Island", "Swamp"]).start();
    cast(&mut g, 0, "Flashfires", &[]);
    resolve(&mut g, &[]);
    assert_eq!(["Plains", "Tundra", "Island", "Swamp"].map(|n| on_bf(&g, 1, n)), [0, 0, 1, 1]);
    cast(&mut g, 0, "Tsunami", &[]);
    resolve(&mut g, &[]);
    assert_eq!((on_bf(&g, 1, "Island"), on_bf(&g, 1, "Swamp"), on_bf(&g, 0, "Taiga")), (0, 1, 8));
}

// ---- Pestilence -------------------------------------------------------------------

// ruling: 581e9315
// ruling: cf444d7f
// ruling: 99edd722
#[test]
fn pestilence_damages_everything_and_goes_with_no_creatures() {
    let mut g = scen().battlefield(0, &["Pestilence", "Swamp", "Swamp", "Swamp"]).battlefield(1, &["Grizzly Bears"]).start();
    let pest = bf(&g, 0, "Pestilence");
    activate(&mut g, pest, &[]);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [19, 19]);
    // A creature there at the end step: it stays.
    let mut h = g.clone();
    to_turn_of(&mut h, 1);
    assert_eq!(on_bf(&h, 0, "Pestilence"), 1);
    activate(&mut g, pest, &[]);
    resolve(&mut g, &[]);
    assert_eq!((life(&g), in_gy(&g, 1, "Grizzly Bears")), ([18, 18], 1));
    pass_to(&mut g, |g| at_step(g, Step::End));
    assert_eq!(g.stack().len(), 1);
    // Checked again as it resolves (CR 603.4).
    let mut h = g.clone();
    let bears = h.card(1, "Grizzly Bears", Zone::Graveyard);
    h.move_to(bears, Zone::Battlefield);
    resolve(&mut h, &[]);
    assert_eq!(on_bf(&h, 0, "Pestilence"), 1);
    resolve(&mut g, &[]);
    assert_eq!(on_bf(&g, 0, "Pestilence"), 0);
}

// ---- X and fixed damage ---------------------------------------------------------------

// ruling: 53217e9b
// ruling: dfab2126
#[test]
fn earthquake_and_hurricane_hit_players_and_their_creatures() {
    let names = ["Scryb Sprites", "Grizzly Bears", "Hill Giant", "Serra Angel"];
    let mut g = scen().hand(0, &["Earthquake", "Hurricane"]).battlefield(0, &["Taiga"; 8]).battlefield(1, &names).start();
    cast(&mut g, 0, "Earthquake", &[x(2)]);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [18, 18]);
    assert_eq!(names.map(|n| on_bf(&g, 1, n)), [1, 0, 1, 1]);
    cast(&mut g, 0, "Hurricane", &[x(4)]);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [14, 14]);
    assert_eq!(names.map(|n| on_bf(&g, 1, n)), [0, 0, 1, 0]);
}

#[test]
fn psionic_blast_and_stream_of_life() {
    let mut g = scen().hand(0, &["Psionic Blast", "Stream of Life"]).battlefield(0, &["Tropical Island"; 8]).start();
    cast(&mut g, 0, "Psionic Blast", &[player(1)]);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [18, 16]);
    cast(&mut g, 0, "Stream of Life", &[x(4), player(0)]);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [22, 16]);
}

/// Psionic Blast whose target is gone doesn't resolve: no damage to you
/// (CR 608.2b).
#[test]
fn psionic_blast_without_its_target_does_nothing() {
    let mut g = scen().hand(0, &["Psionic Blast"]).battlefield(0, &["Island"; 3]).battlefield(1, &["Hill Giant"]).start();
    let giant = bf(&g, 1, "Hill Giant");
    let t = g.tgt(giant);
    cast(&mut g, 0, "Psionic Blast", &[t]);
    g.move_to(giant, Zone::Graveyard);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [20, 20]);
}

// ruling: 38f8f93b (exiled: "dies" abilities don't trigger)
// ruling: 16195501 (even if no damage is dealt)
#[test]
fn disintegrate_exiles_and_stops_regeneration() {
    let mut g = scen().hand(0, &["Disintegrate"]).hand(1, &["Lightning Bolt"]).battlefield(0, &["Mountain"; 4]).battlefield(1, &["Hill Giant", "Soul Net", "Mountain", "Swamp"]).start();
    let giant = bf(&g, 1, "Hill Giant");
    let t = g.tgt(giant);
    g.regeneration_shield(giant);
    let mut h = g.clone();
    cast(&mut g, 0, "Disintegrate", &[x(3), t]);
    g.pass();
    g.pass();
    until_priority(&mut g, &[]);
    assert_eq!(g.count_in(1, "Hill Giant", Zone::Exile), 1, "{}", log(&g));
    assert!(g.stack().is_empty(), "Soul Net doesn't see it die");
    // Less than lethal: exiled if it would die later this turn, its
    // regeneration off.
    cast(&mut h, 0, "Disintegrate", &[x(0), t]);
    resolve(&mut h, &[]);
    let mut later = h.clone();
    h.pass();
    cast(&mut h, 1, "Lightning Bolt", &[t]);
    resolve(&mut h, &[]);
    assert_eq!(h.count_in(1, "Hill Giant", Zone::Exile), 1, "{}", log(&h));
    // Not the turn after.
    to_turn_of(&mut later, 1);
    later.regeneration_shield(giant);
    cast(&mut later, 1, "Lightning Bolt", &[t]);
    resolve(&mut later, &[]);
    assert_eq!(on_bf(&later, 1, "Hill Giant"), 1, "regenerated: {}", log(&later));
}

// ruling: 2b2533e2
// ruling: 7c3e249f
// ruling: 0f0c6ba6
#[test]
fn simulacrum_moves_this_turns_damage() {
    let mut g = scen().hand(0, &["Simulacrum"]).hand(1, &["Lightning Bolt"]).battlefield(0, &["Swamp", "Swamp", "Craw Wurm"]).battlefield(1, &["Mountain", "Hill Giant"]).start();
    let wurm = bf(&g, 0, "Craw Wurm");
    g.pass();
    cast(&mut g, 1, "Lightning Bolt", &[player(0)]);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [17, 20]);
    pass_to(&mut g, |g| at_priority(g) && g.turn().priority == 0);
    announce(&mut g, 0, "Simulacrum");
    if g.kind() != Some(DecisionKind::CastMana) {
        assert_eq!(g.offered(), [g.tgt(wurm)], "a creature you control");
    }
    until_priority(&mut g, &[]);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [20, 20]);
    assert_eq!(g.obj(wurm).damage, 3);
    // Damage of an earlier turn doesn't count.
    let mut g = scen().hand(0, &["Simulacrum"]).hand(1, &["Lightning Bolt"]).battlefield(0, &["Swamp", "Swamp", "Craw Wurm"]).battlefield(1, &["Mountain"]).at(Step::Main2, 1).start();
    cast(&mut g, 1, "Lightning Bolt", &[player(0)]);
    resolve(&mut g, &[]);
    pass_to(&mut g, |g| g.turn().active == 0 && at_step(g, Step::Main1));
    cast(&mut g, 0, "Simulacrum", &[]);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [17, 20]);
}

// ---- Spell Blast, Mana Short, Sacrifice, removal ---------------------------------------

// ruling: fdd47103 (the mana value of a spell with {X} includes its X)
// ruling: 1cfe2d1b
#[test]
fn spell_blast_x_is_the_targets_mana_value() {
    let mut g = scen().hand(0, &["Earthquake"]).hand(1, &["Spell Blast"]).battlefield(0, &["Taiga"; 6]).battlefield(1, &["Island"; 6]).start();
    cast(&mut g, 0, "Earthquake", &[x(1)]);
    g.pass();
    announce(&mut g, 1, "Spell Blast");
    assert_eq!(g.offered(), [x(2)], "the only X with a target: {}", opts(&g));
    until_priority(&mut g, &[x(2)]);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [20, 20]);
    assert_eq!(in_gy(&g, 0, "Earthquake"), 1);
    // Too expensive to match: not castable.
    let mut g = scen().hand(0, &["Earthquake"]).hand(1, &["Spell Blast"]).battlefield(0, &["Mountain"; 6]).battlefield(1, &["Island"; 5]).start();
    cast(&mut g, 0, "Earthquake", &[x(4)]);
    g.pass();
    assert!(!can_cast(&g, 1, "Spell Blast"), "{}", opts(&g));
}

// ruling: 4a5c2e6c
// ruling: f4758f6b
// ruling: af455af0
#[test]
fn mana_short_taps_the_lands_and_empties_the_pool() {
    let mut g = scen().hand(0, &["Mana Short"]).battlefield(0, &["Island"; 3]).battlefield(1, &["Forest", "Forest", "Sol Ring"]).pool(1, [0, 0, 0, 0, 0, 2], 0).start();
    cast(&mut g, 0, "Mana Short", &[player(1)]);
    assert_eq!(pool(&g, 1), [0, 0, 0, 0, 0, 2]);
    resolve(&mut g, &[]);
    assert_eq!(pool(&g, 1), [0; 6]);
    assert_eq!((untapped_of(&g, 1, "Forest"), untapped_of(&g, 1, "Sol Ring")), (0, 1));
}

// ruling: 7270052c
// ruling: 9d9c0ce8
// ruling: 3a110695
#[test]
fn sacrifice_adds_the_creatures_mana_value() {
    let mut g = scen().hand(0, &["Sacrifice"]).battlefield(0, &["Swamp", "Craw Wurm", "Grizzly Bears"]).start();
    let wurm = bf(&g, 0, "Craw Wurm");
    cast(&mut g, 0, "Sacrifice", &[Choice::Card(wurm)]);
    assert_eq!(in_gy(&g, 0, "Craw Wurm"), 1);
    resolve(&mut g, &[]);
    assert_eq!(pool(&g, 0), [0, 0, 6, 0, 0, 0]);
    let g = scen().hand(0, &["Sacrifice"]).battlefield(0, &["Swamp"]).start();
    assert!(!can_cast(&g, 0, "Sacrifice"), "no creature to sacrifice");
}

#[test]
fn terror_and_tunnel_cant_be_regenerated() {
    let mut g = scen().hand(0, &["Terror", "Tunnel"]).battlefield(0, &["Badlands"; 3]).battlefield(1, &["Hill Giant", "Black Knight", "Wall of Stone", "Obsianus Golem"]).start();
    let (giant, wall) = (bf(&g, 1, "Hill Giant"), bf(&g, 1, "Wall of Stone"));
    g.regeneration_shield(giant);
    g.regeneration_shield(wall);
    announce(&mut g, 0, "Terror");
    let t = g.tgt(giant);
    assert_eq!(g.offered(), [t, g.tgt(wall)], "nonartifact, nonblack: {}", opts(&g));
    until_priority(&mut g, &[t]);
    resolve(&mut g, &[]);
    assert_eq!(in_gy(&g, 1, "Hill Giant"), 1);
    cast(&mut g, 0, "Tunnel", &[]);
    resolve(&mut g, &[]);
    assert_eq!(in_gy(&g, 1, "Wall of Stone"), 1);
}

// ruling: 383a7dd4 (tap or untap is chosen as it resolves)
// ruling: 7952a9df
#[test]
fn twiddle_taps_or_untaps_on_resolution() {
    let mut g = scen().hand(0, &["Twiddle"]).battlefield(0, &["Island"]).battlefield(1, &["Forest"]).start();
    let f = bf(&g, 1, "Forest");
    let t = g.tgt(f);
    cast(&mut g, 0, "Twiddle", &[t]);
    pass_to(&mut g, |g| !at_priority(g));
    let choices = g.offered();
    assert!(choices.len() >= 2, "{}", opts(&g));
    let mut seen = Vec::new();
    for c in choices {
        for was in [false, true] {
            let mut h = g.clone();
            h.set_tapped(f, was);
            h.choose(c);
            until_priority(&mut h, &[]);
            seen.push((was, tapped(&h, f)));
        }
    }
    for e in [(false, true), (true, false)] {
        assert!(seen.contains(&e), "{seen:?}");
    }
}

// ---- Volcanic Eruption -----------------------------------------------------------------

// ruling: 7af9d3e0 (X can be 0)
#[test]
fn volcanic_eruption_counts_the_mountains_put_into_a_graveyard() {
    let g0 = scen().hand(0, &["Volcanic Eruption"]).battlefield(0, &["Island"; 5]).battlefield(1, &["Mountain", "Badlands", "Forest", "Hill Giant"]).start();
    let (m, v) = (bf(&g0, 1, "Mountain"), bf(&g0, 1, "Badlands"));
    let mut g = g0.clone();
    cast(&mut g, 0, "Volcanic Eruption", &[x(2)]);
    assert_eq!(g.stack()[0].targets.len(), 2);
    let mut h = g.clone();
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [18, 18]);
    assert_eq!((g.obj(m).zone, g.obj(v).zone, g.obj(bf(&g, 1, "Hill Giant")).damage), (Zone::Graveyard, Zone::Graveyard, 2));
    // One regenerates: one Mountain was put into a graveyard.
    h.regeneration_shield(m);
    resolve(&mut h, &[]);
    assert_eq!(life(&h), [19, 19]);
    // X = 0.
    let mut g = g0.clone();
    cast(&mut g, 0, "Volcanic Eruption", &[x(0)]);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [20, 20]);
}

/// X is no more than there are Mountains to target (a cast is offered what can
/// be completed, CR 601.2c).
#[test]
fn volcanic_eruption_x_is_capped_by_the_mountains() {
    let mut g = scen().hand(0, &["Volcanic Eruption"]).battlefield(0, &["Island"; 8]).battlefield(1, &["Mountain"]).start();
    announce(&mut g, 0, "Volcanic Eruption");
    assert_eq!(g.offered(), [x(0), x(1)], "{}", opts(&g));
}
