//! Lane C of Limited Edition Alpha (ENGINE.md 290.3): its artifacts,
//! triggered and taxing enchantments, X spells and other spells against
//! their Oracle text, the Comprehensive Rules and their official rulings
//! (`// ruling: <hash8>`, `data/rulings/alpha.rulings.json`), in Alpha's own
//! card table (`CardDb::alpha`).

use engine::db::{types, AbilitySlot, CardDb, Kw, Mod};
use engine::layers::Until;
use engine::testkit::Scenario;
use engine::{CardIdx, Choice, DecisionKind, Game, PlayerId, Step, Target, Zone};

pub(super) fn db() -> &'static CardDb {
    CardDb::alpha()
}

/// No auto-answers; ten Islands in each library (each test may give its own).
pub(super) fn scen() -> Scenario {
    Scenario::new(db()).spec(|s| s.auto_single = false).library(0, &["Island"; 10]).library(1, &["Island"; 10])
}

fn at_priority(g: &Game) -> bool {
    g.kind() == Some(DecisionKind::Priority)
}

pub(super) fn bf(g: &Game, p: PlayerId, name: &str) -> CardIdx {
    g.card(p, name, Zone::Battlefield)
}

pub(super) fn on_bf(g: &Game, p: PlayerId, name: &str) -> usize {
    g.count_in(p, name, Zone::Battlefield)
}

pub(super) fn in_gy(g: &Game, p: PlayerId, name: &str) -> usize {
    g.count_in(p, name, Zone::Graveyard)
}

pub(super) fn life(g: &Game) -> [i64; 2] {
    [g.life(0), g.life(1)]
}

pub(super) fn pool(g: &Game, p: PlayerId) -> [u8; 6] {
    g.player(p).pool.amt
}

pub(super) fn player(p: PlayerId) -> Choice {
    Choice::Target(Target::Player(p))
}

pub(super) fn opts(g: &Game) -> String {
    format!("{:?}: {}", g.kind(), g.options_desc().join(" | "))
}

pub(super) fn log(g: &Game) -> String {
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
pub(super) fn until_priority(g: &mut Game, answers: &[Choice]) {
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
pub(super) fn resolve(g: &mut Game, answers: &[Choice]) {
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

pub(super) fn can_cast(g: &Game, p: PlayerId, name: &str) -> bool {
    g.has_option(Choice::Cast(g.card(p, name, Zone::Hand)))
}

/// Cast `name` up to its next decision.
pub(super) fn announce(g: &mut Game, p: PlayerId, name: &str) {
    let c = g.card(p, name, Zone::Hand);
    assert!(g.has_option(Choice::Cast(c)), "{name} castable: {}\n{}", opts(g), log(g));
    g.choose(Choice::Cast(c));
}

pub(super) fn cast(g: &mut Game, p: PlayerId, name: &str, answers: &[Choice]) {
    announce(g, p, name);
    until_priority(g, answers);
}

/// Announce X.
pub(super) fn x(n: u8) -> Choice {
    Choice::Number(n)
}

/// Its first activated ability.
fn ability(c: CardIdx) -> Choice {
    Choice::Ability(c, AbilitySlot::Activated(0))
}

pub(super) fn activate(g: &mut Game, c: CardIdx, answers: &[Choice]) {
    assert!(g.has_option(ability(c)), "{} activatable: {}\n{}", g.name(c), opts(g), log(g));
    g.choose(ability(c));
    until_priority(g, answers);
}

/// Pass priority and answer single options (and "no attackers", "no
/// blockers") until `stop`; panics at another decision.
pub(super) fn pass_to(g: &mut Game, stop: impl Fn(&Game) -> bool) {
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
pub(super) fn to_turn_of(g: &mut Game, p: PlayerId) {
    let n = g.turn().number;
    pass_to(g, |g| g.turn().number > n && g.turn().active == p);
}

fn at_step(g: &Game, s: Step) -> bool {
    g.turn().step == s
}

pub(super) fn tapped(g: &Game, c: CardIdx) -> bool {
    g.obj(c).tapped
}

fn untapped_of(g: &Game, p: PlayerId, name: &str) -> usize {
    g.permanents_of(p).filter(|&c| g.name(c) == name && !tapped(g, c)).count()
}

/// Attack with `cs`, then until priority.
pub(super) fn attack(g: &mut Game, cs: &[CardIdx]) {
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

#[test]
fn winter_orb_tapped_as_the_untap_step_begins_limits_nothing() {
    // ruling: 7e8dacba
    // (Winter Orb tapped as its controller's untap step begins: all their lands
    // untap)
    // ruling: 1ea865ce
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

#[test]
fn a_land_creature_counts_for_winter_orb_and_smoke() {
    // ruling: 0570e4ef
    // (a land creature counts as a land and as a creature)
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
#[test]
fn stasis_skips_untap_steps_and_costs_its_upkeep() {
    // ruling: c988a167
    // ruling: f962b05c
    // (no untap step at all)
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

#[test]
fn berserk_destroys_the_attacker_even_if_no_longer_a_creature() {
    // ruling: 96abfaff
    // (it's destroyed even if it's no longer a creature)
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

#[test]
fn karma_counts_that_players_swamps_on_resolution() {
    // ruling: 72ab8d8a
    // (the Swamps are counted as it resolves)
    let mut g = scen().battlefield(0, &["Karma", "Swamp"]).battlefield(1, &["Swamp", "Bayou", "Forest", "Underground Sea"]).start();
    to_turn_of(&mut g, 1);
    g.move_to(bf(&g, 1, "Swamp"), Zone::Graveyard);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [20, 18]);
    to_turn_of(&mut g, 0);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [19, 18]);
}

#[test]
fn black_vise_hurts_the_chosen_player_past_four_cards() {
    // ruling: 2ed05534
    // (one opponent, chosen as it enters)
    // ruling: f92ef9c3
    // (four or fewer cards: nothing)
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
#[test]
fn power_surge_counts_the_lands_untapped_as_the_turn_began() {
    // ruling: a3da7102
    // (before the untap step)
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

#[test]
fn ankh_of_mishra_damages_the_lands_controller() {
    // ruling: b7c27cd5
    // (whenever a land enters, played or not, any player's)
    // ruling: 32bc7e55
    // (its controller as the ability resolves)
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

#[test]
fn howling_mine_gives_each_player_an_extra_draw_while_untapped() {
    // ruling: e16725d0
    // ruling: beb472b4
    // ruling: 1d61b921
    // (tapped: it doesn't trigger; checked again as it resolves)
    // ruling: 7f013c83
    // (it left: whether it was tapped as it last existed)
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

#[test]
fn soul_net_triggers_once_per_creature_that_dies() {
    // ruling: 7f30dd76
    // (one trigger for each creature that dies)
    let mut g = scen().hand(0, &["Wrath of God"]).battlefield(0, &["Soul Net", "Plains", "Plains", "Plains", "Plains", "Swamp", "Swamp", "Hill Giant"]).battlefield(1, &["Grizzly Bears"]).start();
    cast(&mut g, 0, "Wrath of God", &[]);
    resolve(&mut g, &[Choice::Yes, Choice::Yes]);
    assert_eq!(life(&g), [22, 20]);
}

#[test]
fn lifetap_gains_when_an_opponents_forest_becomes_tapped() {
    // ruling: d0387496
    // ruling: 51ab03da
    // (tapped for any reason)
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

#[test]
fn gloom_taxes_white_spells_and_white_enchantments_abilities() {
    // ruling: 991466a5
    // ruling: a4059773
    // ruling: 2c0a8545
    // ruling: 091760cd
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

#[test]
fn nevinyrrals_disk_enters_tapped_and_destroys_itself_too() {
    // ruling: 8c29e6da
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

#[test]
fn pestilence_damages_everything_and_goes_with_no_creatures() {
    // ruling: 581e9315
    // ruling: cf444d7f
    // ruling: 99edd722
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

#[test]
fn earthquake_and_hurricane_hit_players_and_their_creatures() {
    // ruling: 53217e9b
    // ruling: dfab2126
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

#[test]
fn disintegrate_exiles_and_stops_regeneration() {
    // ruling: 38f8f93b
    // (exiled: "dies" abilities don't trigger)
    // ruling: 16195501
    // (even if no damage is dealt)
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

#[test]
fn simulacrum_moves_this_turns_damage() {
    // ruling: 2b2533e2
    // ruling: 7c3e249f
    // ruling: 0f0c6ba6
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

#[test]
fn spell_blast_x_is_the_targets_mana_value() {
    // ruling: fdd47103
    // (the mana value of a spell with {X} includes its X)
    // ruling: 1cfe2d1b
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

#[test]
fn mana_short_taps_the_lands_and_empties_the_pool() {
    // ruling: 4a5c2e6c
    // ruling: f4758f6b
    // ruling: af455af0
    let mut g = scen().hand(0, &["Mana Short"]).battlefield(0, &["Island"; 3]).battlefield(1, &["Forest", "Forest", "Sol Ring"]).pool(1, [0, 0, 0, 0, 0, 2], 0).start();
    cast(&mut g, 0, "Mana Short", &[player(1)]);
    assert_eq!(pool(&g, 1), [0, 0, 0, 0, 0, 2]);
    resolve(&mut g, &[]);
    assert_eq!(pool(&g, 1), [0; 6]);
    assert_eq!((untapped_of(&g, 1, "Forest"), untapped_of(&g, 1, "Sol Ring")), (0, 1));
}

#[test]
fn sacrifice_adds_the_creatures_mana_value() {
    // ruling: 7270052c
    // ruling: 9d9c0ce8
    // ruling: 3a110695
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

#[test]
fn twiddle_taps_or_untaps_on_resolution() {
    // ruling: 383a7dd4
    // (tap or untap is chosen as it resolves)
    // ruling: 7952a9df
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

#[test]
fn volcanic_eruption_counts_the_mountains_put_into_a_graveyard() {
    // ruling: 7af9d3e0
    // (X can be 0)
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

// ---- mana: Mana Flare, Manabarbs, Channel, Sunglasses of Urza, Gloom ---------------------

/// Is a choice of `ActivateMana` with priority offering `c`?
fn can_float(g: &Game, c: Choice) -> bool {
    let mut h = g.clone();
    if !at_priority(&h) || !h.has_option(Choice::Yes) {
        return false;
    }
    h.choose(Choice::Yes);
    h.kind() == Some(DecisionKind::ActivateMana) && h.has_option(c)
}

/// Float mana with priority (CR 605.3a, 117.1d): `first` in `ActivateMana`,
/// then `answers` as they are offered, then back to priority.
fn float(g: &mut Game, first: Choice, answers: &[Choice]) {
    assert!(can_float(g, first), "{first:?}: {}\n{}", opts(g), log(g));
    g.choose(Choice::Yes);
    g.choose(first);
    let mut left = answers;
    for _ in 0..100 {
        match left.first() {
            Some(&c) if g.has_option(c) => {
                left = &left[1..];
                g.choose(c);
            }
            _ if at_priority(g) => break,
            _ if g.kind() == Some(DecisionKind::ActivateMana) => {
                g.choose(Choice::Pass);
            }
            _ => panic!("answers left {left:?}: {}\n{}", opts(g), log(g)),
        }
    }
    assert!(at_priority(g) && left.is_empty(), "{left:?} {}\n{}", opts(g), log(g));
}

/// The pools a land can make floated once, over each choice of its colours.
pub(super) fn floated_pools(g: &Game, c: CardIdx) -> Vec<[u8; 6]> {
    let mut todo = vec![{
        let mut h = g.clone();
        h.choose(Choice::Yes);
        h.choose(Choice::Card(c));
        h
    }];
    let mut out = Vec::new();
    while let Some(mut h) = todo.pop() {
        match h.kind() {
            Some(DecisionKind::ActivateMana) => {
                h.choose(Choice::Pass);
                todo.push(h);
            }
            Some(DecisionKind::Priority) => out.push(pool(&h, h.turn().priority)),
            _ => todo.extend(h.offered().into_iter().map(|o| {
                let mut k = h.clone();
                k.choose(o);
                k
            })),
        }
    }
    out.sort();
    out.dedup();
    out
}

/// "Whenever a player taps a land for mana, that player adds one mana of any
/// type that land produced": a triggered mana ability (CR 605.1b) that
/// resolves at once, without the stack (605.4a), in payments too.
#[test]
fn mana_flare_adds_one_mana_of_a_type_the_land_produced() {
    // ruling: 5133122d
    // (one type of those it produced)
    // ruling: a0202b9b
    // (types, not colours: a colourless land's {C})
    let g = scen().battlefield(0, &["Mana Flare"]).battlefield(0, &["Forest", "Bayou", "Sol Ring"]).start();
    assert_eq!(floated_pools(&g, bf(&g, 0, "Forest")), [[0, 0, 0, 0, 2, 0]]);
    assert_eq!(floated_pools(&g, bf(&g, 0, "Bayou")), [[0, 0, 0, 0, 2, 0], [0, 0, 2, 0, 0, 0]], "two of the colour it made, not one of each");
    assert_eq!(floated_pools(&g, bf(&g, 0, "Sol Ring")), [[0, 0, 0, 0, 0, 2]], "not a land");
    // Two Mana Flares, an opponent's one too.
    let g = scen().battlefield(0, &["Mana Flare", "Forest"]).battlefield(1, &["Mana Flare"]).start();
    assert_eq!(floated_pools(&g, bf(&g, 0, "Forest")), [[0, 0, 0, 0, 3, 0]]);
}

/// The payment search knows of it: what is castable, what it leaves unspent.
#[test]
fn mana_flare_pays_for_spells() {
    let mut g = scen().hand(0, &["Grizzly Bears", "Hill Giant", "Craw Wurm"]).battlefield(0, &["Mana Flare", "Forest", "Forest"]).start();
    assert!(can_cast(&g, 0, "Grizzly Bears") && !can_cast(&g, 0, "Hill Giant") && !can_cast(&g, 0, "Craw Wurm"), "{}", opts(&g));
    cast(&mut g, 0, "Grizzly Bears", &[]);
    assert_eq!((untapped_of(&g, 0, "Forest"), pool(&g, 0)), (1, [0; 6]), "one Forest pays {{1}}{{G}}");
    // {3}{R} from a Mountain and a Swamp; the odd mana stays in the pool.
    let mut g = scen().hand(0, &["Hill Giant"]).battlefield(0, &["Mana Flare", "Mountain", "Swamp"]).start();
    cast(&mut g, 0, "Hill Giant", &[]);
    assert_eq!(pool(&g, 0), [0; 6]);
    let mut g = scen().hand(0, &["Lightning Bolt"]).battlefield(0, &["Mana Flare", "Mountain"]).start();
    cast(&mut g, 0, "Lightning Bolt", &[player(1)]);
    assert_eq!(pool(&g, 0), [0, 0, 0, 1, 0, 0], "the second mana is there, unspent");
    // X: two Mountains and a Forest make six.
    let mut g = scen().hand(0, &["Earthquake"]).battlefield(0, &["Mana Flare", "Mountain", "Mountain", "Forest"]).start();
    announce(&mut g, 0, "Earthquake");
    assert_eq!(g.offered(), (0..=5).map(x).collect::<Vec<_>>());
}

/// Only a land, and only tapped for mana: not one an effect taps.
#[test]
fn mana_flare_needs_the_land_tapped_for_mana() {
    let mut g = scen().battlefield(0, &["Mana Flare", "Icy Manipulator", "Island"]).battlefield(1, &["Forest"]).start();
    let (icy, f) = (bf(&g, 0, "Icy Manipulator"), bf(&g, 1, "Forest"));
    let t = g.tgt(f);
    activate(&mut g, icy, &[t]);
    let left = pool(&g, 0);
    assert_eq!(left, [0, 1, 0, 0, 0, 0], "the Island's two, one paid the {{1}}");
    resolve(&mut g, &[]);
    assert!(tapped(&g, f));
    assert_eq!(pool(&g, 1), [0; 6]);
}

#[test]
fn manabarbs_triggers_for_each_land_tapped_for_mana() {
    // ruling: a62b2fef
    // ruling: 7413cd68
    // ruling: 2709ef46
    // ruling: 1bb0ed49
    // (while casting: the triggers go on the stack above the spell)
    let mut g = scen().hand(0, &["Grizzly Bears"]).battlefield(0, &["Forest", "Forest", "Sol Ring"]).battlefield(1, &["Manabarbs"]).start();
    cast(&mut g, 0, "Grizzly Bears", &[]);
    // The bears paid with the Sol Ring and a Forest, or both Forests.
    let n = 2 - untapped_of(&g, 0, "Forest");
    assert!(n >= 1);
    assert_eq!(g.stack().len(), 1 + n, "{}", log(&g));
    assert!(matches!(g.stack()[0].kind, engine::game::StackKind::Spell { .. }), "the spell is below them");
    assert_eq!(life(&g), [20, 20], "they use the stack");
    g.pass();
    g.pass();
    until_priority(&mut g, &[]);
    assert_eq!((life(&g), g.stack().len()), ([19, 20], n), "each is 1 damage on its own");
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [20 - n as i64, 20]);
}

#[test]
fn manabarbs_triggers_can_be_answered_with_the_mana() {
    // ruling: 15686a40
    // (floated first, the triggers are answered with that mana)
    let mut g = scen().hand(0, &["Lightning Bolt"]).battlefield(0, &["Mountain"]).battlefield(1, &["Manabarbs"]).start();
    let m = bf(&g, 0, "Mountain");
    float(&mut g, Choice::Card(m), &[]);
    assert_eq!((g.stack().len(), pool(&g, 0)), (1, [0, 0, 0, 1, 0, 0]), "{}", log(&g));
    cast(&mut g, 0, "Lightning Bolt", &[player(1)]);
    assert_eq!(g.stack().len(), 2);
    g.pass();
    g.pass();
    until_priority(&mut g, &[]);
    assert_eq!(life(&g), [20, 17], "the spell resolves first");
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [19, 17]);
}

/// A land an effect taps isn't tapped for mana (CR 106.12a); nor is an
/// artifact's mana a land's.
#[test]
fn manabarbs_ignores_other_tapping() {
    let mut g = scen().battlefield(0, &["Manabarbs", "Icy Manipulator", "Sol Ring"]).battlefield(1, &["Forest"]).start();
    let (icy, f) = (bf(&g, 0, "Icy Manipulator"), bf(&g, 1, "Forest"));
    let t = g.tgt(f);
    activate(&mut g, icy, &[t]);
    assert_eq!(g.stack().len(), 1);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [20, 20]);
}

/// "Any time you could activate a mana ability": as a resolving effect asks for
/// a payment too (CR 605.3a), here Power Sink's.
#[test]
fn channel_pays_while_an_effect_resolves() {
    let mut g = scen().hand(0, &["Channel", "Grizzly Bears"]).hand(1, &["Power Sink"]).battlefield(0, &["Forest"; 4]).battlefield(1, &["Island"; 5]).start();
    cast(&mut g, 0, "Channel", &[]);
    resolve(&mut g, &[]);
    cast(&mut g, 0, "Grizzly Bears", &[]);
    let (life0, free) = (g.life(0), untapped_of(&g, 0, "Forest"));
    g.pass();
    cast(&mut g, 1, "Power Sink", &[x(3)]);
    resolve(&mut g, &[Choice::Yes]);
    assert_eq!(on_bf(&g, 0, "Grizzly Bears"), 1, "{}", log(&g));
    assert_eq!(life0 - g.life(0) + (free - untapped_of(&g, 0, "Forest")) as i64, 3, "{}", log(&g));
    assert!(g.life(0) < life0);
}

/// Channel's life payments: with priority, while a spell is cast, and as a
/// resolving effect asks for mana; until end of turn.
#[test]
fn channel_pays_life_for_colourless_mana() {
    // ruling: bcdce91a
    let mut g = scen().hand(0, &["Channel", "Fireball"]).battlefield(0, &["Forest", "Forest", "Mountain"]).life(0, 5).start();
    assert!(!can_float(&g, x(0)));
    cast(&mut g, 0, "Channel", &[]);
    resolve(&mut g, &[]);
    assert!(can_float(&g, x(0)), "{}", opts(&g));
    float(&mut g, x(0), &[x(0)]);
    assert_eq!((life(&g), pool(&g, 0)), ([3, 20], [0, 0, 0, 0, 0, 2]));
    // Two floating, three life: X up to 5, with the life of its 601.2g step.
    announce(&mut g, 0, "Fireball");
    assert_eq!(g.offered(), (0..=5).map(x).collect::<Vec<_>>(), "{}", log(&g));
    let mut h = g.clone();
    until_priority(&mut g, &[x(4), player(1), Choice::Pass]);
    assert_eq!(life(&g), [1, 20], "{}", log(&g));
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [1, 16]);
    // Life may go to 0; then the player loses before anything else (704.5a).
    until_priority(&mut h, &[x(5), player(1)]);
    assert!(h.is_over(), "{}", log(&h));
    // Only this turn.
    to_turn_of(&mut g, 1);
    assert!(!can_float(&g, x(0)));
    pass_to(&mut g, |g| at_priority(g) && g.turn().priority == 0);
    assert!(!can_float(&g, x(0)));
}

/// "Once your life total is 0, you can't pay any more life": while one
/// payment is made (CR 119.4); and Channel's mana is colourless only.
#[test]
fn channel_stops_at_0_life_and_makes_no_colours() {
    let mut g = scen().hand(0, &["Channel", "Lightning Bolt", "Sol Ring"]).battlefield(0, &["Forest", "Forest"]).life(0, 2).start();
    cast(&mut g, 0, "Channel", &[]);
    resolve(&mut g, &[]);
    assert!(can_cast(&g, 0, "Sol Ring") && !can_cast(&g, 0, "Lightning Bolt"), "{}", opts(&g));
    g.choose(Choice::Yes);
    g.choose(x(0));
    assert!(g.has_option(x(0)));
    g.choose(x(0));
    assert!(!g.has_option(x(0)), "{}", opts(&g));
    // The opponent's life isn't theirs to spend.
    let mut g = scen().hand(0, &["Channel"]).battlefield(0, &["Forest", "Forest"]).start();
    cast(&mut g, 0, "Channel", &[]);
    resolve(&mut g, &[]);
    g.pass();
    assert!(!can_float(&g, x(0)));
}

/// "You may spend white mana as though it were red mana."
#[test]
fn sunglasses_of_urza_spend_white_as_red() {
    let mut g = scen().hand(0, &["Lightning Bolt"]).battlefield(0, &["Sunglasses of Urza", "Plains"]).start();
    cast(&mut g, 0, "Lightning Bolt", &[player(1)]);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [20, 17]);
    // Not red as white, nor an opponent's glasses.
    let g = scen().hand(0, &["Savannah Lions"]).battlefield(0, &["Sunglasses of Urza", "Mountain"]).start();
    assert!(!can_cast(&g, 0, "Savannah Lions"));
    let g = scen().hand(0, &["Lightning Bolt"]).battlefield(0, &["Plains"]).battlefield(1, &["Sunglasses of Urza"]).start();
    assert!(!can_cast(&g, 0, "Lightning Bolt"));
    // Floating white mana, and an activated ability's cost: Shivan Dragon's
    // {R}.
    let mut g = scen().battlefield(0, &["Sunglasses of Urza", "Shivan Dragon"]).pool(0, [2, 0, 0, 0, 0, 0], 0).start();
    let d = bf(&g, 0, "Shivan Dragon");
    activate(&mut g, d, &[]);
    assert_eq!(pool(&g, 0), [1, 0, 0, 0, 0, 0]);
    resolve(&mut g, &[]);
    assert_eq!(g.power(d), 6);
    // {X}{R} with red and white both there: each pays as it can.
    let mut g = scen().hand(0, &["Earthquake"]).battlefield(0, &["Sunglasses of Urza", "Plains", "Plains", "Mountain"]).start();
    announce(&mut g, 0, "Earthquake");
    assert_eq!(g.offered(), [x(0), x(1), x(2)]);
}

// ---- Drain Life, Fireball --------------------------------------------------------------------

/// "Spend only black mana on X."
#[test]
fn drain_life_takes_black_mana_for_x_and_caps_the_gain() {
    // ruling: f5c456e4
    let mut g = scen().hand(0, &["Drain Life"]).battlefield(0, &["Swamp", "Swamp", "Swamp", "Mountain", "Mountain", "Mountain"]).battlefield(1, &["Hill Giant", "Grizzly Bears"]).start();
    let (giant, bears) = (bf(&g, 1, "Hill Giant"), bf(&g, 1, "Grizzly Bears"));
    let (tg, tb) = (g.tgt(giant), g.tgt(bears));
    announce(&mut g, 0, "Drain Life");
    assert_eq!(g.offered(), [x(0), x(1), x(2)], "a Mountain pays the {{1}}, never X: {}", opts(&g));
    let h = g.clone();
    until_priority(&mut g, &[x(2), tg]);
    resolve(&mut g, &[]);
    assert_eq!((life(&g), g.obj(giant).damage), ([22, 20], 2));
    let mut k = h.clone();
    until_priority(&mut k, &[x(2), player(1)]);
    resolve(&mut k, &[]);
    assert_eq!(life(&k), [22, 18]);
    // Already damaged: up to its whole toughness.
    let mut k = h.clone();
    k.set_damage(bears, 1);
    until_priority(&mut k, &[x(2), tb]);
    resolve(&mut k, &[]);
    assert_eq!((life(&k), in_gy(&k, 1, "Grizzly Bears")), ([22, 20], 1));
    // No more than the toughness, or the player's life before the damage.
    for (t, want) in [(tb, 22), (player(1), 23)] {
        let mut g = scen().hand(0, &["Drain Life"]).battlefield(0, &["Swamp"; 8]).battlefield(1, &["Hill Giant", "Grizzly Bears"]).life(1, 3).start();
        let t = if t == tb { let b = bf(&g, 1, "Grizzly Bears"); g.tgt(b) } else { t };
        cast(&mut g, 0, "Drain Life", &[x(6), t]);
        g.pass();
        g.pass();
        assert_eq!(g.life(0), want, "{}", log(&g));
    }
}

/// {1} more for each target beyond the first.
#[test]
fn fireball_costs_more_for_each_target_beyond_the_first() {
    // ruling: df16c3be
    // ruling: 7ffd456f
    let names = ["Grizzly Bears", "Hill Giant", "Serra Angel"];
    let mut g = scen().hand(0, &["Fireball"]).battlefield(0, &["Mountain"; 8]).battlefield(1, &names).start();
    let cs = names.map(|n| bf(&g, 1, n));
    let ts = cs.map(|c| g.tgt(c));
    announce(&mut g, 0, "Fireball");
    assert_eq!(g.offered(), (0..=7).map(x).collect::<Vec<_>>());
    let base = g.clone();
    until_priority(&mut g, &[x(5), ts[0], ts[1], ts[2]]);
    assert_eq!(untapped_of(&g, 0, "Mountain"), 0, "{{7}}{{R}}");
    assert_eq!(g.mana_value_now(g.card(0, "Fireball", Zone::Stack)), 6);
    let mut h = g.clone();
    resolve(&mut g, &[]);
    assert_eq!(cs.map(|c| g.obj(c).damage), [1, 1, 1]);
    // One target gone: divided among those still legal.
    h.move_to(cs[0], Zone::Graveyard);
    resolve(&mut h, &[]);
    assert_eq!(cs.map(|c| h.obj(c).damage)[1..], [2, 2]);
    // X = 7 leaves nothing for a second target; X = 6 for one.
    let mut h = base.clone();
    until_priority(&mut h, &[x(7), ts[0]]);
    assert_eq!(h.stack()[0].targets.len(), 1);
    let mut h = base.clone();
    h.choose(x(6));
    h.choose(ts[0]);
    h.choose(ts[1]);
    assert!(!h.has_option(ts[2]), "{}", opts(&h));
}

#[test]
fn fireball_with_more_targets_than_x_or_none() {
    // ruling: f58d690e
    // ruling: e6594e90
    let names = ["Grizzly Bears", "Hill Giant", "Serra Angel"];
    let mut g = scen().hand(0, &["Fireball"]).battlefield(0, &["Mountain"; 5]).battlefield(1, &names).start();
    let cs = names.map(|n| bf(&g, 1, n));
    let ts = cs.map(|c| g.tgt(c));
    let mut h = g.clone();
    cast(&mut g, 0, "Fireball", &[x(2), ts[0], ts[1], ts[2]]);
    let mut k = g.clone();
    resolve(&mut g, &[]);
    assert_eq!(cs.map(|c| g.obj(c).damage), [0, 0, 0]);
    // Two of them legal as it resolves: 1 each.
    k.move_to(cs[2], Zone::Graveyard);
    resolve(&mut k, &[]);
    assert_eq!([k.obj(cs[0]).damage, k.obj(cs[1]).damage], [1, 1]);
    // No target: no increase, no damage.
    announce(&mut h, 0, "Fireball");
    h.choose(x(4));
    assert!(h.has_option(Choice::Pass), "{}", opts(&h));
    h.choose(Choice::Pass);
    until_priority(&mut h, &[]);
    assert!(h.stack()[0].targets.is_empty());
    resolve(&mut h, &[]);
    assert_eq!((life(&h), in_gy(&h, 0, "Fireball")), ([20, 20], 1));
}

/// Any number of targets means any number: past 64 too.
#[test]
fn fireball_with_seventy_targets() {
    let mut g = scen().hand(0, &["Fireball"]).battlefield(0, &["Sol Ring"; 75]).battlefield(0, &["Mountain"]).battlefield(1, &["Grizzly Bears"; 70]).start();
    let bears: Vec<CardIdx> = g.permanents_of(1).collect();
    announce(&mut g, 0, "Fireball");
    // 70: "31 or more", then the rest's base-32 digits (ENGINE.md 100.1).
    for d in [31, 1, 7] {
        g.choose(x(d));
    }
    for &b in &bears {
        let t = g.tgt(b);
        assert!(g.has_option(t), "{}", opts(&g));
        g.choose(t);
    }
    until_priority(&mut g, &[]);
    assert_eq!(g.stack()[0].targets.len(), 70);
    g.move_to(bears[69], Zone::Graveyard);
    resolve(&mut g, &[]);
    assert!(bears[..69].iter().all(|&b| g.obj(b).damage == 1), "70 over 69, rounded down");
}

// ---- Power Sink, Drain Power --------------------------------------------------------------------

/// "Counter target spell unless its controller pays {X}. If that player
/// doesn't, they tap all lands with mana abilities they control and lose all
/// unspent mana."
#[test]
fn power_sink_counters_taps_and_drains_unless_paid() {
    // ruling: 4d49188d
    // ruling: 960c3954
    // ruling: 32f14609
    let g0 = scen().hand(0, &["Grizzly Bears"]).hand(1, &["Power Sink"]).battlefield(0, &["Forest"; 4]).battlefield(0, &["Sol Ring", "Manabarbs"]).battlefield(1, &["Island"; 4]).start();
    let mut g = g0.clone();
    cast(&mut g, 0, "Grizzly Bears", &[]);
    while g.stack().len() > 1 {
        g.pass();
        g.pass();
        until_priority(&mut g, &[]);
    }
    g.pass();
    let before = (untapped_of(&g, 0, "Forest"), life(&g));
    cast(&mut g, 1, "Power Sink", &[x(2)]);
    while g.stack().len() > 2 {
        g.pass();
        g.pass();
        until_priority(&mut g, &[]);
    }
    g.pass();
    g.pass();
    assert!(g.has_option(Choice::Yes) && g.has_option(Choice::Pass), "{}", opts(&g));
    let mut h = g.clone();
    g.choose(Choice::Pass);
    until_priority(&mut g, &[]);
    assert_eq!((in_gy(&g, 0, "Grizzly Bears"), untapped_of(&g, 0, "Forest")), (1, 0));
    assert_eq!(g.life(0), before.1[0], "not tapped for mana: Manabarbs is silent");
    assert_eq!(untapped_of(&g, 0, "Sol Ring"), untapped_of(&h, 0, "Sol Ring"), "lands only");
    assert_eq!(pool(&g, 0), [0; 6]);
    // Paid: nothing else happens.
    h.choose(Choice::Yes);
    until_priority(&mut h, &[]);
    resolve(&mut h, &[]);
    assert_eq!(on_bf(&h, 0, "Grizzly Bears"), 1, "{}", log(&h));
    assert!(untapped_of(&h, 0, "Forest") < before.0 || untapped_of(&h, 0, "Sol Ring") == 0);
}

/// X no one can pay; X = 0 is paid or not all the same; unspent mana goes.
#[test]
fn power_sink_when_it_cant_be_paid() {
    let mut g = scen().hand(0, &["Grizzly Bears"]).hand(1, &["Power Sink"]).battlefield(0, &["Forest"; 3]).pool(0, [0, 0, 0, 0, 2, 2], 0).battlefield(1, &["Island"; 8]).start();
    cast(&mut g, 0, "Grizzly Bears", &[]);
    g.pass();
    cast(&mut g, 1, "Power Sink", &[x(7)]);
    resolve(&mut g, &[]);
    assert_eq!((in_gy(&g, 0, "Grizzly Bears"), untapped_of(&g, 0, "Forest"), pool(&g, 0)), (1, 0, [0; 6]), "{}", log(&g));
}

/// "Target player activates a mana ability of each land they control. Then
/// that player loses all unspent mana and you add the mana lost this way."
#[test]
fn drain_power_takes_the_mana_of_the_targets_lands() {
    // ruling: 728fd349
    // (the target player chooses the ability and its colours)
    // ruling: b07eb1f1
    // ruling: 85acd52e
    let mut g = scen().hand(0, &["Drain Power"]).hand(1, &["Lightning Bolt"]).battlefield(0, &["Island", "Island"]).battlefield(1, &["Bayou", "Forest", "Mountain", "Sol Ring"]).pool(1, [0, 0, 0, 0, 0, 1], 0).start();
    let (bayou, forest) = (bf(&g, 1, "Bayou"), bf(&g, 1, "Forest"));
    cast(&mut g, 0, "Drain Power", &[player(1)]);
    // Lands tapped in response give nothing.
    let mut h = g.clone();
    h.pass();
    cast(&mut h, 1, "Lightning Bolt", &[player(0)]);
    g.pass();
    g.pass();
    assert_eq!(g.kind(), Some(DecisionKind::ChoosePermanent), "{}\n{}", opts(&g), log(&g));
    assert_eq!(g.pending_decision().unwrap().player, 0, "the order is the spell's controller's (CR 608.2f)");
    assert_eq!(g.offered().len(), 3, "each land, the Sol Ring not: {}", opts(&g));
    g.choose(Choice::Card(bayou));
    assert_ne!(g.kind(), Some(DecisionKind::ChoosePermanent), "which colour: {}", opts(&g));
    assert_eq!((g.offered().len(), g.pending_decision().unwrap().player), (2, 1), "{}", opts(&g));
    let colours = g.offered();
    let mut pools: Vec<[u8; 6]> = colours
        .into_iter()
        .map(|c| {
            let mut k = g.clone();
            k.choose(c);
            resolve(&mut k, &[Choice::Card(forest)]);
            assert_eq!(pool(&k, 1), [0; 6]);
            assert_eq!((untapped_of(&k, 1, "Forest"), untapped_of(&k, 1, "Sol Ring")), (0, 1));
            pool(&k, 0)
        })
        .collect();
    pools.sort();
    assert_eq!(pools, [[0, 0, 0, 1, 2, 1], [0, 0, 1, 1, 1, 1]], "with the mana that was floating");
    resolve(&mut h, &[]);
    let p = pool(&h, 0);
    assert_eq!(p.iter().map(|&n| n as u32).sum::<u32>(), 1 + 2, "the Mountain's mana paid the Bolt: {p:?}");
}

/// You may target yourself, and Mana Flare sees the lands tapped for mana.
#[test]
fn drain_power_on_yourself_and_with_mana_flare() {
    // ruling: a88711e6
    let mut g = scen().hand(0, &["Drain Power"]).battlefield(0, &["Island", "Mana Flare", "Mountain"]).start();
    let isl = bf(&g, 0, "Island");
    float(&mut g, Choice::Card(isl), &[]);
    cast(&mut g, 0, "Drain Power", &[player(0)]);
    resolve(&mut g, &[]);
    assert_eq!(pool(&g, 0), [0, 0, 0, 2, 0, 0], "{}", log(&g));
}

// ---- Library of Leng, Natural Selection --------------------------------------------------------

fn top(g: &Game, p: PlayerId, n: usize) -> Vec<&str> {
    g.player(p).library.iter().rev().take(n).map(|&c| g.name(c)).collect()
}

fn hand_len(g: &Game, p: PlayerId) -> usize {
    g.player(p).hand.len()
}

/// The names the pending decision offers (cards), and whether it may pass.
fn offered_names(g: &Game) -> (Vec<&str>, bool) {
    let mut v = Vec::new();
    for c in g.offered() {
        if let Choice::Card(c) = c {
            v.push(g.name(c));
        }
    }
    (v, g.has_option(Choice::Pass))
}

/// "If an effect causes you to discard a card, discard it, but you may put it
/// on top of your library instead of into your graveyard", and "You have no
/// maximum hand size."
#[test]
fn library_of_leng_puts_a_discarded_card_on_top() {
    // ruling: 66bee779
    // (an opponent's effect too; the discard is forced)
    // ruling: a5d4b221
    // ruling: 9d583627
    // (it isn't revealed)
    let mut g = scen().battlefield(0, &["Disrupting Scepter", "Swamp", "Swamp", "Swamp"]).battlefield(1, &["Library of Leng"]).hand(1, &["Grizzly Bears", "Hill Giant"]).start();
    let sc = bf(&g, 0, "Disrupting Scepter");
    activate(&mut g, sc, &[player(1)]);
    g.pass();
    g.pass();
    let d = g.pending_decision().unwrap();
    assert_eq!((d.kind, d.player), (DecisionKind::Discard, 1), "no choice but to discard: {}", opts(&g));
    assert!(!g.has_option(Choice::Pass));
    let bears = g.card(1, "Grizzly Bears", Zone::Hand);
    g.choose(Choice::Card(bears));
    assert_eq!((g.kind(), offered_names(&g)), (Some(DecisionKind::PutOnTop), (vec!["Grizzly Bears"], true)));
    let mut h = g.clone();
    g.choose(Choice::Card(bears));
    assert_eq!((top(&g, 1, 1), hand_len(&g, 1), g.player(1).graveyard.len()), (vec!["Grizzly Bears"], 1, 0));
    assert!(!g.knows(0, bears) && g.knows(1, bears), "not revealed");
    h.choose(Choice::Pass);
    assert_eq!((in_gy(&h, 1, "Grizzly Bears"), hand_len(&h, 1)), (1, 1));
}

#[test]
fn library_of_leng_decides_for_each_of_several_cards() {
    // ruling: 846e423b
    // (each card on its own, in any order)
    // ruling: c4bf066b
    // (randomly discarded cards are looked at first)
    let hand = ["Grizzly Bears", "Hill Giant", "Sol Ring", "Craw Wurm"];
    let mut g = scen().hand(0, &["Mind Twist"]).battlefield(0, &["Swamp"; 5]).battlefield(1, &["Library of Leng"]).hand(1, &hand).start();
    cast(&mut g, 0, "Mind Twist", &[x(3), player(1)]);
    g.pass();
    g.pass();
    assert_eq!((g.kind(), g.pending_decision().unwrap().player), (Some(DecisionKind::PutOnTop), 1), "{}", opts(&g));
    let (names, pass) = offered_names(&g);
    let names: Vec<String> = names.into_iter().map(String::from).collect();
    assert!(names.len() == 3 && pass, "all three seen together: {names:?}");
    assert_eq!((hand_len(&g, 1), g.player(1).graveyard.len()), (4, 0));
    // Two on top, the second of them first; the third to the graveyard.
    let cs: Vec<CardIdx> = names.iter().map(|n| g.card(1, n, Zone::Hand)).collect();
    g.choose(Choice::Card(cs[2]));
    g.choose(Choice::Card(cs[0]));
    g.choose(Choice::Pass);
    assert_eq!(top(&g, 1, 2), [names[0].as_str(), names[2].as_str()]);
    assert_eq!((in_gy(&g, 1, &names[1]), g.player(1).graveyard.len(), hand_len(&g, 1)), (1, 1, 1));
}

#[test]
fn library_of_leng_is_for_effects_and_lifts_the_hand_size() {
    // ruling: 1ed33fd8
    // (a card put into the graveyard from the library isn't discarded)
    let mut g = scen().battlefield(0, &["Library of Leng"]).start();
    let c = *g.player(0).library.last().unwrap();
    g.move_to(c, Zone::Graveyard);
    until_priority(&mut g, &[]);
    assert_eq!(g.obj(c).zone, Zone::Graveyard);
    // The cleanup step's discard isn't an effect's (CR 514.1), and there is
    // none with the Library.
    // Nine cards: no discard in cleanup with the Library, one's own.
    let mut g = scen().battlefield(0, &["Library of Leng"]).hand(0, &["Craw Wurm"; 9]).at(Step::End, 0).start();
    pass_to(&mut g, |g| g.turn().active == 1);
    assert_eq!(hand_len(&g, 0), 9);
    // An opponent's Library: they discard, to the graveyard.
    let mut g = scen().battlefield(1, &["Library of Leng"]).hand(0, &["Craw Wurm"; 9]).at(Step::End, 0).start();
    pass_to(&mut g, |g| g.turn().active == 1);
    assert_eq!((hand_len(&g, 0), in_gy(&g, 0, "Craw Wurm")), (7, 2));
}

/// Wheel of Fortune: both hands at once. With two Libraries the active player
/// says first, and nothing of their hand is seen before the other's choice
/// (CR 101.4); then each draws seven, what was put on top first.
#[test]
fn wheel_of_fortune_with_a_library_of_leng_each() {
    let mut g = scen().hand(0, &["Wheel of Fortune", "Grizzly Bears"]).battlefield(0, &["Library of Leng", "Mountain", "Mountain", "Mountain"]).battlefield(1, &["Library of Leng"]).hand(1, &["Hill Giant", "Sol Ring"]).start();
    let (bears, giant) = (g.card(0, "Grizzly Bears", Zone::Hand), g.card(1, "Hill Giant", Zone::Hand));
    cast(&mut g, 0, "Wheel of Fortune", &[]);
    g.pass();
    g.pass();
    assert_eq!((g.pending_decision().unwrap().player, offered_names(&g)), (0, (vec!["Grizzly Bears"], true)));
    g.choose(Choice::Pass);
    assert_eq!((g.pending_decision().unwrap().player, offered_names(&g)), (1, (vec!["Hill Giant", "Sol Ring"], true)));
    assert_eq!(g.obj(bears).zone, Zone::Hand, "not seen yet");
    assert!(!g.knows(1, bears));
    g.choose(Choice::Card(giant));
    g.choose(Choice::Pass);
    assert_eq!((g.obj(bears).zone, g.obj(giant).zone, in_gy(&g, 1, "Sol Ring")), (Zone::Graveyard, Zone::Hand, 1));
    assert_eq!((hand_len(&g, 0), hand_len(&g, 1)), (7, 7));
}

/// Balance: the discards one by one, each to the top or not.
#[test]
fn balance_with_library_of_leng() {
    let mut g = scen().hand(0, &["Balance"]).battlefield(0, &["Plains", "Plains"]).battlefield(1, &["Library of Leng"]).hand(1, &["Hill Giant", "Sol Ring"]).start();
    let (giant, ring) = (g.card(1, "Hill Giant", Zone::Hand), g.card(1, "Sol Ring", Zone::Hand));
    cast(&mut g, 0, "Balance", &[]);
    resolve(&mut g, &[Choice::Card(ring), Choice::Card(ring), Choice::Card(giant), Choice::Pass]);
    assert_eq!((top(&g, 1, 1), in_gy(&g, 1, "Hill Giant"), hand_len(&g, 1)), (vec!["Sol Ring"], 1, 0), "{}", log(&g));
}

/// "Look at the top three cards of target player's library, then put them back
/// in any order. You may have that player shuffle."
#[test]
fn natural_selection_orders_the_targets_top_three() {
    // ruling: 7b46906b
    for p in [0, 1] {
        let mut g = scen().hand(0, &["Natural Selection"]).battlefield(0, &["Forest"]).library(p, &["Grizzly Bears", "Hill Giant", "Sol Ring", "Island", "Forest", "Swamp"]).start();
        let before: Vec<CardIdx> = g.player(p).library.iter().rev().take(3).copied().collect();
        cast(&mut g, 0, "Natural Selection", &[player(p)]);
        g.pass();
        g.pass();
        assert_eq!((g.kind(), g.pending_decision().unwrap().player), (Some(DecisionKind::PutOnTop), 0), "{}", opts(&g));
        assert_eq!(g.offered().len(), 3);
        assert!(before.iter().all(|&c| g.knows(0, c) && !g.knows(1, c)));
        // The first put back ends up third.
        let order = [before[1], before[0], before[2]];
        for c in order {
            if g.kind() == Some(DecisionKind::PutOnTop) {
                g.choose(Choice::Card(c));
            }
        }
        assert_eq!(g.kind(), Some(DecisionKind::YesNo), "may shuffle: {}", opts(&g));
        let mut h = g.clone();
        g.choose(Choice::Pass);
        let lib: Vec<CardIdx> = g.player(p).library.iter().rev().take(3).copied().collect();
        assert_eq!(lib, [order[2], order[1], order[0]]);
        assert!(lib.iter().all(|&c| g.knows(0, c) && !g.knows(1, c)));
        h.choose(Choice::Yes);
        assert!(h.player(p).library.iter().all(|&c| !h.knows(0, c) && !h.knows(1, c)), "shuffled");
        g.check_knowledge().unwrap();
        h.check_knowledge().unwrap();
    }
}

/// The owner knew its top card (Library of Leng's); after another player's
/// Natural Selection it doesn't know where it is. With fewer than three cards
/// all of them are looked at; with none nothing is asked but the shuffle.
#[test]
fn natural_selection_hides_the_order_from_the_owner() {
    let mut g = scen().hand(0, &["Natural Selection"]).battlefield(0, &["Disrupting Scepter", "Swamp", "Swamp", "Swamp", "Forest"]).battlefield(1, &["Library of Leng"]).hand(1, &["Grizzly Bears"]).start();
    let (sc, bears) = (bf(&g, 0, "Disrupting Scepter"), g.card(1, "Grizzly Bears", Zone::Hand));
    activate(&mut g, sc, &[player(1)]);
    resolve(&mut g, &[Choice::Card(bears), Choice::Card(bears)]);
    assert!(g.knows(1, bears) && top(&g, 1, 1) == ["Grizzly Bears"]);
    cast(&mut g, 0, "Natural Selection", &[player(1)]);
    resolve(&mut g, &[Choice::Card(bears)]);
    assert_eq!(top(&g, 1, 3)[2], "Grizzly Bears");
    assert!(g.knows(0, bears) && !g.knows(1, bears));
    for n in [0, 1, 2] {
        let s = Scenario::new(db()).spec(|s| s.auto_single = false).library(0, &["Island"; 10]);
        let mut g = s.hand(0, &["Natural Selection"]).battlefield(0, &["Forest"]).library(1, &vec!["Swamp"; n]).start();
        cast(&mut g, 0, "Natural Selection", &[player(1)]);
        resolve(&mut g, &[]);
        assert_eq!(g.player(1).library.len(), n);
    }
}
