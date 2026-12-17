//! Lane D of Limited Edition Alpha (ENGINE.md 290.4): its cards that prevent
//! or redirect damage or replace a draw or a gain of life, against their
//! Oracle text, the Comprehensive Rules and their official rulings
//! (`// ruling: <hash8>`, `data/rulings/alpha.rulings.json`).

use super::cards_alpha_c::*;
use engine::db::{AbilitySlot, Counter, Mod};
use engine::{CardIdx, Choice, DecisionKind, Game, PlayerId, Step, Zone};

/// Activated ability `k` of `c`, then until priority.
fn activate_k(g: &mut Game, c: CardIdx, k: u8, answers: &[Choice]) {
    let a = Choice::Ability(c, AbilitySlot::Activated(k));
    assert!(g.has_option(a), "{} {k}: {}\n{}", g.name(c), opts(g), log(g));
    g.choose(a);
    until_priority(g, answers);
}

fn can_activate(g: &Game, c: CardIdx, k: u8) -> bool {
    g.has_option(Choice::Ability(c, AbilitySlot::Activated(k)))
}

/// Player 0 casts `spell` with `answers`; it resolves.
fn hit(g: &mut Game, p: PlayerId, spell: &str, answers: &[Choice]) {
    cast(g, p, spell, answers);
    resolve(g, &[]);
}

fn at_priority(g: &Game) -> bool {
    g.kind() == Some(DecisionKind::Priority)
}

fn p1p1(g: &Game, c: CardIdx) -> u64 {
    g.counters_on(c, Counter::P1P1) as u64
}

/// Pass to the first decision that isn't a pass or a single option.
fn to_choice(g: &mut Game, kind: DecisionKind) {
    for _ in 0..200 {
        if g.kind() == Some(kind) {
            return;
        }
        assert!(g.has_option(Choice::Pass), "{}\n{}", opts(g), log(g));
        g.pass();
    }
    panic!("no {kind:?}\n{}", log(g));
}

fn end_combat(g: &mut Game) {
    pass_to(g, |g| g.turn().step == Step::EndCombat || g.turn().step == Step::Main2);
}

/// Blocks: (blocker, attacker), then until priority.
fn block(g: &mut Game, pairs: &[(CardIdx, CardIdx)]) {
    for _ in 0..50 {
        if g.kind() == Some(DecisionKind::DeclareBlockers) {
            break;
        }
        g.pass();
    }
    while g.kind() == Some(DecisionKind::DeclareBlockers) {
        let b = g.asked_blocker().unwrap();
        match pairs.iter().find(|x| x.0 == b) {
            Some(x) => g.choose(Choice::Card(x.1)),
            None => g.choose(Choice::Pass),
        };
    }
}

// ---- Circles of Protection (CR 609.7, 615.8, 615.9) --------------------------

/// Each Circle prevents the next damage a source of its colour deals to its
/// controller; the chooser is offered exactly the sources of that colour.
#[test]
fn cr_615_8_the_circles_prevent_one_sources_next_damage() {
    for (circle, bolt, own, land) in [
        ("Circle of Protection: Red", "Lightning Bolt", "Hill Giant", "Mountain"),
        ("Circle of Protection: Blue", "Psionic Blast", "Phantom Monster", "Island"),
    ] {
        let mut g = scen()
            .hand(0, &[bolt])
            .battlefield(0, &[land; 3])
            .battlefield(0, &[own])
            .battlefield(1, &[circle, "Plains", "Grizzly Bears"])
            .start();
        cast(&mut g, 0, bolt, &[player(1)]);
        g.pass();
        let c = bf(&g, 1, circle);
        activate(&mut g, c, &[]);
        to_choice(&mut g, DecisionKind::ChoosePermanent);
        let spell = g.card(0, bolt, Zone::Stack);
        let mut want = vec![g.tgt(bf(&g, 0, own)), g.tgt(spell)];
        let mut have = g.offered();
        want.sort_by_key(|c| format!("{c:?}"));
        have.sort_by_key(|c| format!("{c:?}"));
        assert_eq!(have, want, "{circle}: {}", opts(&g));
        let t = g.tgt(spell);
        resolve(&mut g, &[t]);
        assert_eq!(life(&g)[1], 20, "{circle}\n{}", log(&g));
    }
}

/// White and green sources in combat; the shield is for one time: next
/// turn's damage is dealt.
#[test]
fn the_green_and_white_circles_in_combat() {
    for (circle, attacker, n) in [("Circle of Protection: Green", "Grizzly Bears", 2), ("Circle of Protection: White", "Savannah Lions", 2)] {
        let mut g = scen().battlefield(0, &[attacker]).battlefield(1, &[circle, "Plains"]).start();
        let (a, c) = (bf(&g, 0, attacker), bf(&g, 1, circle));
        attack(&mut g, &[a]);
        g.pass();
        activate(&mut g, c, &[]);
        let t = g.tgt(a);
        resolve(&mut g, &[t]);
        end_combat(&mut g);
        assert_eq!(life(&g)[1], 20, "{}", log(&g));
        to_turn_of(&mut g, 1);
        to_turn_of(&mut g, 0);
        attack(&mut g, &[a]);
        end_combat(&mut g);
        assert_eq!(life(&g)[1], 20 - n, "{}", log(&g));
    }
}

#[test]
fn a_source_is_a_permanent_a_spell_or_an_object_the_stack_refers_to() {
    // ruling: 2c0db2f6
    // (A red permanent that can't deal damage is offered; so are a red spell,
    // the red source of an ability on the stack that left the battlefield, and
    // the red creature an ability on the stack refers to.)
    let mut g = scen()
        .battlefield(0, &["Dwarven Demolition Team", "Orcish Artillery", "Orcish Oriflamme", "Mountain"])
        .battlefield(1, &["Circle of Protection: Red", "Plains", "Swamp", "Island"])
        .hand(0, &["Lightning Bolt"])
        .hand(1, &["Terror"])
        .battlefield(1, &["Swamp"])
        .start();
    let art = bf(&g, 0, "Orcish Artillery");
    let old = g.tgt(art);
    activate(&mut g, art, &[player(1)]);
    cast(&mut g, 0, "Lightning Bolt", &[old]);
    g.pass();
    g.pass();
    assert_eq!(in_gy(&g, 0, "Orcish Artillery"), 1, "{}", log(&g));
    g.pass();
    let c = bf(&g, 1, "Circle of Protection: Red");
    activate(&mut g, c, &[]);
    to_choice(&mut g, DecisionKind::ChoosePermanent);
    assert!(g.has_option(old), "the ability's source as it was: {}", opts(&g));
    let others = ["Dwarven Demolition Team", "Orcish Oriflamme"].map(|n| g.tgt(bf(&g, 0, n)));
    assert!(others.iter().all(|&o| g.has_option(o)), "{}", opts(&g));
    assert_eq!(g.offered().len(), 3, "{}", opts(&g));
    g.choose(old);
    resolve(&mut g, &[]);
    // Orcish Artillery's 2 to player 1 prevented, its 3 to its controller not.
    assert_eq!(life(&g), [17, 20], "{}", log(&g));
}

#[test]
fn a_circle_works_before_any_damage_is_coming() {
    // ruling: 5a9a3532
    let mut g = scen().battlefield(0, &["Prodigal Sorcerer"]).battlefield(1, &["Circle of Protection: Blue", "Plains"]).start();
    let (tim, c) = (bf(&g, 0, "Prodigal Sorcerer"), bf(&g, 1, "Circle of Protection: Blue"));
    g.pass();
    activate(&mut g, c, &[]);
    let t = g.tgt(tim);
    resolve(&mut g, &[t]);
    while g.turn().priority != 0 {
        g.pass();
    }
    activate(&mut g, tim, &[player(1)]);
    resolve(&mut g, &[]);
    assert_eq!(life(&g)[1], 20, "{}", log(&g));
}

/// CR 609.7a: a shield for a permanent spell goes on for the permanent it
/// becomes.
#[test]
fn cr_609_7a_a_permanent_spell_and_the_permanent_it_becomes() {
    let mut g = scen()
        .hand(0, &["Gray Ogre", "Instill Energy"])
        .battlefield(0, &["Mountain", "Mountain", "Mountain", "Forest"])
        .battlefield(1, &["Circle of Protection: Red", "Plains"])
        .start();
    cast(&mut g, 0, "Gray Ogre", &[]);
    g.pass();
    let c = bf(&g, 1, "Circle of Protection: Red");
    activate(&mut g, c, &[]);
    let spell = g.card(0, "Gray Ogre", Zone::Stack);
    let t = g.tgt(spell);
    resolve(&mut g, &[t]);
    let ogre = bf(&g, 0, "Gray Ogre");
    let t = g.tgt(ogre);
    hit(&mut g, 0, "Instill Energy", &[t]);
    attack(&mut g, &[ogre]);
    end_combat(&mut g);
    assert_eq!((life(&g)[1], g.damage_effects().len()), (20, 0), "{}", log(&g));
}

/// CR 609.7b, 615.9: a source no longer of the colour isn't prevented, and the
/// shield isn't used up.
#[test]
fn cr_609_7b_the_source_is_checked_again_when_it_deals_damage() {
    let mut g = scen().battlefield(0, &["Hill Giant", "Hill Giant"]).battlefield(1, &["Circle of Protection: Red", "Plains"]).start();
    let (a, c) = (bf(&g, 0, "Hill Giant"), bf(&g, 1, "Circle of Protection: Red"));
    attack(&mut g, &[a]);
    g.pass();
    activate(&mut g, c, &[]);
    let t = g.tgt(a);
    resolve(&mut g, &[t]);
    g.add_effect_until_eot(a, Mod::Colors(1 << 1), 0);
    end_combat(&mut g);
    assert_eq!(life(&g)[1], 17, "{}", log(&g));
    assert!(!g.damage_effects().is_empty(), "not used up");
}

// ---- the next n damage (CR 615.7) ----------------------------------------------

/// Conservator, Samite Healer, Healing Salve, Guardian Angel: shields by
/// amount, on players and permanents, over several events.
#[test]
fn cr_615_7_shields_count_down_over_events() {
    let mut g = scen()
        .hand(0, &["Lightning Bolt", "Lightning Bolt"])
        .battlefield(0, &["Mountain", "Mountain"])
        .battlefield(1, &["Conservator", "Plains", "Plains", "Plains"])
        .start();
    g.pass();
    let c = bf(&g, 1, "Conservator");
    activate(&mut g, c, &[]);
    resolve(&mut g, &[]);
    while g.turn().priority != 0 {
        g.pass();
    }
    hit(&mut g, 0, "Lightning Bolt", &[player(1)]);
    assert_eq!(life(&g)[1], 19, "{}", log(&g));
    hit(&mut g, 0, "Lightning Bolt", &[player(1)]);
    assert_eq!(life(&g)[1], 16, "{}", log(&g));
}

#[test]
fn healing_salve_gains_life_or_prevents_to_any_target() {
    let board = || scen().hand(0, &["Healing Salve", "Lightning Bolt"]).battlefield(0, &["Plains", "Mountain", "Grizzly Bears"]).start();
    let mut g = board();
    announce(&mut g, 0, "Healing Salve");
    until_priority(&mut g, &[Choice::Number(0), player(1)]);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [20, 23]);
    let mut g = board();
    let bears = bf(&g, 0, "Grizzly Bears");
    let t = g.tgt(bears);
    cast(&mut g, 0, "Healing Salve", &[Choice::Number(1), t]);
    resolve(&mut g, &[]);
    hit(&mut g, 0, "Lightning Bolt", &[t]);
    assert_eq!((on_bf(&g, 0, "Grizzly Bears"), g.obj(bears).damage), (1, 0), "{}", log(&g));
}

#[test]
fn samite_healer_prevents_one() {
    let mut g = scen().hand(0, &["Lightning Bolt"]).battlefield(0, &["Samite Healer", "Mountain", "Hill Giant"]).start();
    let (h, giant) = (bf(&g, 0, "Samite Healer"), bf(&g, 0, "Hill Giant"));
    let t = g.tgt(giant);
    activate(&mut g, h, &[t]);
    resolve(&mut g, &[]);
    hit(&mut g, 0, "Lightning Bolt", &[t]);
    assert_eq!((on_bf(&g, 0, "Hill Giant"), g.obj(giant).damage), (1, 2), "{}", log(&g));
    assert!(g.damage_effects().is_empty());
}

/// A shield ends with the turn (CR 514.2) and with the permanent it is for
/// (CR 400.7).
#[test]
fn shields_end_with_the_turn_or_their_permanent() {
    let mut g = scen().hand(0, &["Unsummon"]).battlefield(0, &["Samite Healer", "Island", "Hill Giant"]).start();
    let (h, giant) = (bf(&g, 0, "Samite Healer"), bf(&g, 0, "Hill Giant"));
    let t = g.tgt(giant);
    activate(&mut g, h, &[t]);
    resolve(&mut g, &[]);
    assert_eq!(g.damage_effects().len(), 1);
    let mut h2 = g.clone();
    hit(&mut g, 0, "Unsummon", &[t]);
    assert!(g.damage_effects().is_empty());
    to_turn_of(&mut h2, 1);
    assert!(h2.damage_effects().is_empty());
}

/// Two attackers' damage at once, 3 to prevent: the shielded player chooses
/// how much of which (CR 615.7).
#[test]
fn cr_615_7_the_player_chooses_which_simultaneous_damage_is_prevented() {
    let board = || {
        let mut g = scen()
            .battlefield(0, &["Hill Giant", "War Mammoth"])
            .battlefield(1, &["Plains", "Conservator", "Plains", "Plains"])
            .start();
        let (a, b) = (bf(&g, 0, "Hill Giant"), bf(&g, 0, "War Mammoth"));
        attack(&mut g, &[a, b]);
        g.pass();
        let c = bf(&g, 1, "Conservator");
        activate(&mut g, c, &[]);
        resolve(&mut g, &[]);
        to_choice(&mut g, DecisionKind::DivideDamage);
        g
    };
    let g = board();
    let d = g.pending_decision().unwrap();
    assert_eq!((d.player, g.offered()), (1, (0..=2).map(Choice::Number).collect()), "{}", opts(&g));
    for k in 0..=2 {
        let mut g = board();
        g.choose(Choice::Number(k));
        assert_eq!(life(&g)[1], 20 - 6 + 2, "{}", log(&g));
    }
}

// ---- Guardian Angel -----------------------------------------------------------

#[test]
fn guardian_angel_prevents_x_then_one_more_for_each_mana_paid() {
    let mut g = scen()
        .hand(0, &["Guardian Angel", "Lightning Bolt", "Lightning Bolt"])
        .battlefield(0, &["Plains", "Plains", "Plains", "Plains", "Mountain", "Mountain", "Hill Giant"])
        .start();
    let giant = bf(&g, 0, "Hill Giant");
    let t = g.tgt(giant);
    cast(&mut g, 0, "Guardian Angel", &[x(1), t]);
    assert!(!g.has_option(Choice::Number(0)), "not before it resolves");
    resolve(&mut g, &[]);
    cast(&mut g, 0, "Lightning Bolt", &[t]);
    // With the Bolt on the stack: the special action, twice; no stack.
    for _ in 0..2 {
        assert!(g.has_option(Choice::Number(0)), "{}", opts(&g));
        g.choose(Choice::Number(0));
        until_priority(&mut g, &[]);
        assert_eq!((g.stack().len(), g.turn().priority), (1, 0), "a special action (CR 116.2c, 116.3)");
    }
    resolve(&mut g, &[]);
    assert_eq!((on_bf(&g, 0, "Hill Giant"), g.obj(giant).damage), (1, 0), "{}", log(&g));
    // Until end of turn.
    to_turn_of(&mut g, 1);
    assert!(!g.has_option(Choice::Number(0)));
}

/// X = 0 still gives the permission; without the target the spell does
/// nothing (CR 608.2b).
#[test]
fn guardian_angel_with_x_0_and_without_its_target() {
    let board = || scen().hand(0, &["Guardian Angel", "Unsummon"]).battlefield(0, &["Plains", "Plains", "Island", "Hill Giant"]).start();
    let mut g = board();
    cast(&mut g, 0, "Guardian Angel", &[x(0), player(0)]);
    resolve(&mut g, &[]);
    assert!(g.has_option(Choice::Number(0)));
    g.choose(Choice::Number(0));
    until_priority(&mut g, &[]);
    assert_eq!(g.damage_effects().len(), 2, "{:?}", g.damage_effects());
    let mut g = board();
    let t = g.tgt(bf(&g, 0, "Hill Giant"));
    cast(&mut g, 0, "Guardian Angel", &[x(0), t]);
    cast(&mut g, 0, "Unsummon", &[t]);
    resolve(&mut g, &[]);
    assert!(!g.has_option(Choice::Number(0)), "{}", log(&g));
}

// ---- Forcefield -----------------------------------------------------------------

#[test]
fn forcefield_lets_1_combat_damage_of_an_unblocked_creature_through() {
    let mut g = scen().battlefield(0, &["Craw Wurm", "Grizzly Bears"]).battlefield(1, &["Forcefield", "Plains"]).start();
    let (w, b, f) = (bf(&g, 0, "Craw Wurm"), bf(&g, 0, "Grizzly Bears"), bf(&g, 1, "Forcefield"));
    attack(&mut g, &[w]);
    pass_to(&mut g, |g| g.turn().step == Step::DeclareBlockers && g.turn().priority == 1);
    activate(&mut g, f, &[]);
    to_choice_or_stack(&mut g);
    assert_eq!(g.offered(), [Choice::Card(w)], "only unblocked creatures, not {}: {}", g.name(b), opts(&g));
    g.choose(Choice::Card(w));
    end_combat(&mut g);
    assert_eq!(life(&g)[1], 19, "{}", log(&g));
}

/// Pass until a choice of a permanent or an empty stack.
fn to_choice_or_stack(g: &mut Game) {
    for _ in 0..20 {
        if g.kind() == Some(DecisionKind::ChoosePermanent) || g.stack().is_empty() {
            return;
        }
        g.pass();
    }
}

#[test]
fn forcefield_doesnt_stop_a_blocked_tramplers_damage() {
    // ruling: 58da25a5
    let mut g = scen().battlefield(0, &["War Mammoth"]).battlefield(1, &["Forcefield", "Plains", "Mons's Goblin Raiders"]).start();
    let (w, b, f) = (bf(&g, 0, "War Mammoth"), bf(&g, 1, "Mons's Goblin Raiders"), bf(&g, 1, "Forcefield"));
    attack(&mut g, &[w]);
    block(&mut g, &[(b, w)]);
    while g.turn().priority != 1 {
        g.pass();
    }
    activate(&mut g, f, &[]);
    to_choice_or_stack(&mut g);
    assert!(g.stack().is_empty(), "no unblocked creature to choose: {}", opts(&g));
    pass_to(&mut g, |g| g.kind() == Some(DecisionKind::AssignDamage) || g.turn().step == Step::EndCombat);
    if g.kind() == Some(DecisionKind::AssignDamage) {
        g.choose(Choice::Number(1));
    }
    end_combat(&mut g);
    assert_eq!(life(&g)[1], 18, "{}", log(&g));
}

/// At most 1 damage isn't prevented: the shield isn't used (CR 609.7b).
#[test]
fn forcefield_on_a_1_power_attacker_isnt_used() {
    let mut g = scen().battlefield(0, &["Mons's Goblin Raiders"]).battlefield(1, &["Forcefield", "Plains"]).start();
    let (w, f) = (bf(&g, 0, "Mons's Goblin Raiders"), bf(&g, 1, "Forcefield"));
    attack(&mut g, &[w]);
    pass_to(&mut g, |g| g.turn().step == Step::DeclareBlockers && g.turn().priority == 1);
    activate(&mut g, f, &[]);
    resolve(&mut g, &[Choice::Card(w)]);
    end_combat(&mut g);
    assert_eq!((life(&g)[1], g.damage_effects().len()), (19, 1), "{}", log(&g));
}

// ---- Reverse Damage ----------------------------------------------------------------

#[test]
fn reverse_damage_gains_the_damage_prevented_once() {
    // ruling: 66977cd8
    let mut g = scen()
        .hand(1, &["Reverse Damage"])
        .battlefield(1, &["Plains"; 3])
        .battlefield(0, &["Prodigal Sorcerer", "Instill Energy"])
        .battlefield(0, &["Craw Wurm"])
        .start();
    let w = bf(&g, 0, "Craw Wurm");
    attack(&mut g, &[w]);
    g.pass();
    cast(&mut g, 1, "Reverse Damage", &[]);
    let t = g.tgt(w);
    resolve(&mut g, &[t]);
    end_combat(&mut g);
    assert_eq!(life(&g), [20, 26], "{}", log(&g));
    assert!(g.damage_effects().is_empty(), "one time");
}

// ---- Jade Monolith -------------------------------------------------------------------

#[test]
fn jade_monolith_takes_a_creatures_damage() {
    let mut g = scen()
        .hand(1, &["Lightning Bolt"])
        .battlefield(1, &["Mountain"])
        .battlefield(0, &["Jade Monolith", "Plains", "Grizzly Bears"])
        .start();
    let (m, b) = (bf(&g, 0, "Jade Monolith"), bf(&g, 0, "Grizzly Bears"));
    let t = g.tgt(b);
    g.pass();
    cast(&mut g, 1, "Lightning Bolt", &[t]);
    g.pass();
    activate(&mut g, m, &[t]);
    let bolt = g.tgt(g.card(1, "Lightning Bolt", Zone::Stack));
    resolve(&mut g, &[bolt]);
    assert_eq!((on_bf(&g, 0, "Grizzly Bears"), life(&g)), (1, [17, 20]), "{}", log(&g));
}

// ---- Personal Incarnation ---------------------------------------------------------------

#[test]
fn personal_incarnations_damage_goes_to_its_owner() {
    let mut g = scen().hand(0, &["Lightning Bolt"]).battlefield(0, &["Personal Incarnation", "Mountain"]).start();
    let c = bf(&g, 0, "Personal Incarnation");
    for _ in 0..2 {
        activate(&mut g, c, &[]);
        resolve(&mut g, &[]);
    }
    let t = g.tgt(c);
    hit(&mut g, 0, "Lightning Bolt", &[t]);
    assert_eq!((g.obj(c).damage, life(&g)), (1, [18, 20]), "{}", log(&g));
}

/// "Only this creature's owner may activate this ability": also while another
/// player controls it, and that player may not (CR 602.2).
#[test]
fn only_the_owner_activates_personal_incarnation() {
    let mut g = scen().battlefield(0, &["Personal Incarnation"]).start();
    let c = bf(&g, 0, "Personal Incarnation");
    g.take_control(c, 1);
    g.refresh_decision();
    assert!(can_activate(&g, c, 0), "its owner: {}", opts(&g));
    activate(&mut g, c, &[]);
    assert_eq!(g.stack().last().unwrap().controller, 0, "the player who activated it controls the ability (CR 113.8)");
    g.pass();
    assert!(!can_activate(&g, c, 0), "its controller: {}", opts(&g));
    resolve(&mut g, &[]);
    assert_eq!(g.damage_effects().len(), 1);
}

#[test]
fn personal_incarnations_owner_loses_half_their_life() {
    // ruling: 794f2c98
    let mut g = scen().life(0, 13).hand(1, &["Terror", "Swords to Plowshares"]).battlefield(0, &["Personal Incarnation"]).start();
    let c = bf(&g, 0, "Personal Incarnation");
    g.take_control(c, 1);
    g.move_to(c, Zone::Graveyard);
    g.refresh_decision();
    g.pass();
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [6, 20], "{}", log(&g));
}

#[test]
fn personal_incarnation_exiled_or_bounced_costs_nothing() {
    // ruling: d342e2d6
    for (spell, land) in [("Swords to Plowshares", "Plains"), ("Unsummon", "Island")] {
        let mut g = scen().life(0, 10).hand(1, &[spell]).battlefield(1, &[land]).battlefield(0, &["Personal Incarnation"]).at(Step::Main1, 1).start();
        let t = g.tgt(bf(&g, 0, "Personal Incarnation"));
        hit(&mut g, 1, spell, &[t]);
        assert_eq!(life(&g)[0], if spell == "Unsummon" { 10 } else { 16 }, "{}", log(&g));
    }
}

#[test]
fn half_of_a_negative_life_total_is_0() {
    // ruling: 72663293
    let mut g = scen().battlefield(0, &["Personal Incarnation", "Lich"]).life(0, -10).start();
    let c = bf(&g, 0, "Personal Incarnation");
    g.move_to(c, Zone::Graveyard);
    g.refresh_decision();
    g.pass();
    resolve(&mut g, &[]);
    assert_eq!((life(&g)[0], g.is_over()), (-10, false), "{}", log(&g));
}

// ---- Rock Hydra ----------------------------------------------------------------------------

#[test]
fn rock_hydra_loses_a_counter_for_each_damage() {
    let mut g = scen().hand(0, &["Rock Hydra", "Lightning Bolt"]).battlefield(0, &["Mountain"; 8]).start();
    cast(&mut g, 0, "Rock Hydra", &[x(5)]);
    resolve(&mut g, &[]);
    let h = bf(&g, 0, "Rock Hydra");
    assert_eq!((p1p1(&g, h), g.power(h), g.toughness(h)), (5, 5, 5));
    let t = g.tgt(h);
    hit(&mut g, 0, "Lightning Bolt", &[t]);
    assert_eq!((p1p1(&g, h), g.obj(h).damage), (2, 0), "{}", log(&g));
}

#[test]
fn rock_hydra_not_cast_has_no_counters() {
    // ruling: 078db90c
    let mut g = scen().hand(0, &["Animate Dead"]).graveyard(0, &["Rock Hydra"]).battlefield(0, &["Swamp", "Swamp"]).start();
    let t = g.tgt(g.card(0, "Rock Hydra", Zone::Graveyard));
    cast(&mut g, 0, "Animate Dead", &[t]);
    resolve(&mut g, &[]);
    assert_eq!((on_bf(&g, 0, "Rock Hydra"), in_gy(&g, 0, "Rock Hydra")), (0, 1), "0/0 dies (704.5f): {}", log(&g));
}

#[test]
fn rock_hydras_x_is_0_on_the_battlefield() {
    // ruling: 9bac7c80
    let mut g = scen().hand(0, &["Rock Hydra"]).battlefield(0, &["Mountain"; 6]).start();
    let c = g.card(0, "Rock Hydra", Zone::Hand);
    cast(&mut g, 0, "Rock Hydra", &[x(4)]);
    assert_eq!(g.mana_value_now(c), 6);
    resolve(&mut g, &[]);
    assert_eq!(g.mana_value_now(c), 2);
}

#[test]
fn rock_hydras_own_prevention_works_any_time_this_turn() {
    // ruling: 29c6d709
    let mut g = hydra(2, &["Mountain"; 2]).hand(0, &["Lightning Bolt"]).start();
    let h = bf(&g, 0, "Rock Hydra");
    activate_k(&mut g, h, 0, &[]);
    resolve(&mut g, &[]);
    assert_eq!(g.damage_effects().len(), 1);
    let t = g.tgt(h);
    cast(&mut g, 0, "Lightning Bolt", &[t]);
    // Two effects on the damage (its own ability, the shield): its controller
    // orders them (CR 616.1). The shield first saves a counter.
    to_choice(&mut g, DecisionKind::ChooseReplacement);
    assert_eq!(g.offered().len(), 2, "{}", opts(&g));
    for k in 0..2 {
        let mut g = g.clone();
        g.choose(Choice::Item(k));
        resolve(&mut g, &[]);
        // (3 damage: 2 by the counters and 1 by the shield, either way.)
        assert_eq!((on_bf(&g, 0, "Rock Hydra"), g.damage_effects().len()), (0, 0), "{}", log(&g));
    }
}

#[test]
fn rock_hydra_grows_only_in_its_controllers_upkeep() {
    let mut g = hydra(2, &["Mountain"; 3]).at(Step::Upkeep, 0).start();
    let h = bf(&g, 0, "Rock Hydra");
    activate_k(&mut g, h, 1, &[]);
    resolve(&mut g, &[]);
    assert_eq!(p1p1(&g, h), 3);
    pass_to(&mut g, |g| g.turn().step == Step::Main1);
    assert!(can_activate(&g, h, 0) == false && !can_activate(&g, h, 1), "{}", opts(&g));
}

/// A Rock Hydra with `n` counters and lands.
fn hydra(n: u64, lands: &[&str]) -> engine::testkit::Scenario {
    scen().battlefield(0, &["Rock Hydra"]).counters(0, "Rock Hydra", Counter::P1P1, n as _).battlefield(0, lands)
}

// ---- Veteran Bodyguard ------------------------------------------------------------------------

/// Unblocked creatures' damage goes to the untapped Bodyguard; a tapped one
/// takes none.
#[test]
fn veteran_bodyguard_takes_unblocked_creatures_damage() {
    for tap in [false, true] {
        let mut g = scen().battlefield(0, &["Grizzly Bears", "Hill Giant"]).battlefield(1, &["Veteran Bodyguard"]).start();
        let (a, b, v) = (bf(&g, 0, "Grizzly Bears"), bf(&g, 0, "Hill Giant"), bf(&g, 1, "Veteran Bodyguard"));
        g.set_tapped(v, tap);
        attack(&mut g, &[a, b]);
        end_combat(&mut g);
        let want = if tap { (15, 1) } else { (20, 0) };
        assert_eq!((life(&g)[1], on_bf(&g, 1, "Veteran Bodyguard")), want, "5 damage to a 2/5: {}", log(&g));
    }
}

#[test]
fn a_blocking_bodyguard_still_takes_the_unblocked_ones_damage() {
    // ruling: 2b68cccf
    let mut g = scen().battlefield(0, &["Mons's Goblin Raiders", "Hill Giant"]).battlefield(1, &["Veteran Bodyguard"]).start();
    let (a, b, v) = (bf(&g, 0, "Mons's Goblin Raiders"), bf(&g, 0, "Hill Giant"), bf(&g, 1, "Veteran Bodyguard"));
    attack(&mut g, &[a, b]);
    block(&mut g, &[(v, a)]);
    end_combat(&mut g);
    assert_eq!((life(&g)[1], g.obj(v).damage, on_bf(&g, 0, "Mons's Goblin Raiders")), (20, 4, 0), "{}", log(&g));
}

#[test]
fn a_blocked_tramplers_damage_isnt_the_bodyguards() {
    // ruling: 685738ed
    let mut g = scen().battlefield(0, &["War Mammoth"]).battlefield(1, &["Veteran Bodyguard", "Mons's Goblin Raiders"]).start();
    let (w, v, r) = (bf(&g, 0, "War Mammoth"), bf(&g, 1, "Veteran Bodyguard"), bf(&g, 1, "Mons's Goblin Raiders"));
    attack(&mut g, &[w]);
    block(&mut g, &[(r, w)]);
    pass_to(&mut g, |g| g.kind() == Some(DecisionKind::AssignDamage));
    g.choose(Choice::Number(1));
    end_combat(&mut g);
    assert_eq!((life(&g)[1], g.obj(v).damage), (18, 0), "{}", log(&g));
}

#[test]
fn several_bodyguards_the_player_decides_each_time() {
    // ruling: af57cdb4
    let mut g = scen().battlefield(0, &["Craw Wurm"]).battlefield(1, &["Veteran Bodyguard", "Veteran Bodyguard"]).start();
    let w = bf(&g, 0, "Craw Wurm");
    attack(&mut g, &[w]);
    to_choice(&mut g, DecisionKind::ChooseReplacement);
    assert_eq!((g.pending_decision().unwrap().player, g.offered().len()), (1, 2), "{}", opts(&g));
    let v: Vec<CardIdx> = g.permanents_of(1).collect();
    for k in 0..2 {
        let mut g = g.clone();
        g.choose(Choice::Item(k as u32));
        end_combat(&mut g);
        assert_eq!((life(&g)[1], g.obj(v[k]).zone, g.obj(v[1 - k]).zone), (20, Zone::Graveyard, Zone::Battlefield), "{}", log(&g));
    }
}

/// "All damage": also what an unblocked creature's ability deals; before
/// blocks are declared it isn't an unblocked creature (CR 509.1h).
#[test]
fn cr_509_1h_the_bodyguard_takes_an_unblocked_creatures_noncombat_damage() {
    for blocks_first in [false, true] {
        let mut g = scen().hand(0, &["Twiddle"]).battlefield(0, &["Prodigal Sorcerer", "Island"]).battlefield(1, &["Veteran Bodyguard"]).start();
        let (tim, v) = (bf(&g, 0, "Prodigal Sorcerer"), bf(&g, 1, "Veteran Bodyguard"));
        attack(&mut g, &[tim]);
        if blocks_first {
            pass_to(&mut g, |g| g.turn().step == Step::DeclareBlockers && g.kind() == Some(DecisionKind::Priority));
        }
        let t = g.tgt(tim);
        cast(&mut g, 0, "Twiddle", &[t]);
        // (Its choice as it resolves: no tapping it, then untapping it.)
        while tapped(&g, tim) {
            let c = if at_priority(&g) { Choice::Pass } else { *g.offered().last().unwrap() };
            g.choose(c);
        }
        resolve(&mut g, &[]);
        activate(&mut g, tim, &[player(1)]);
        resolve(&mut g, &[]);
        assert_eq!((life(&g)[1], g.obj(v).damage), if blocks_first { (20, 1) } else { (19, 0) }, "{}", log(&g));
    }
}

/// The damage redirected to it is damage to a creature: protection from the
/// source's colour prevents it (CR 614.9, 702.16e).
#[test]
fn cr_614_9_redirected_damage_meets_the_new_recipients_protection() {
    let mut g = scen().battlefield(0, &["Scathe Zombies"]).battlefield(1, &["Veteran Bodyguard"]).attached(1, "Black Ward", 1, "Veteran Bodyguard").start();
    let (z, v) = (bf(&g, 0, "Scathe Zombies"), bf(&g, 1, "Veteran Bodyguard"));
    attack(&mut g, &[z]);
    end_combat(&mut g);
    assert_eq!((life(&g)[1], g.obj(v).damage), (20, 0), "{}", log(&g));
}

// ---- several effects at once (CR 616.1) ---------------------------------------------------------

/// Forcefield's shield and the Bodyguard want the same damage: its player
/// chooses; applied first, the Bodyguard takes it all (the shield is about
/// damage to the player and stays); the shield first leaves 1 for it.
#[test]
fn cr_616_1_the_affected_player_orders_prevention_and_redirection() {
    let mut g = scen().battlefield(0, &["Hill Giant"]).battlefield(1, &["Veteran Bodyguard", "Forcefield", "Plains"]).start();
    let (a, v, f) = (bf(&g, 0, "Hill Giant"), bf(&g, 1, "Veteran Bodyguard"), bf(&g, 1, "Forcefield"));
    attack(&mut g, &[a]);
    pass_to(&mut g, |g| g.turn().step == Step::DeclareBlockers && g.turn().priority == 1);
    activate(&mut g, f, &[]);
    resolve(&mut g, &[Choice::Card(a)]);
    to_choice(&mut g, DecisionKind::ChooseReplacement);
    let mut seen = Vec::new();
    for k in 0..2 {
        let mut g = g.clone();
        g.choose(Choice::Item(k));
        end_combat(&mut g);
        assert_eq!(life(&g)[1], 20);
        seen.push((g.obj(v).damage, g.damage_effects().len()));
    }
    seen.sort();
    assert_eq!(seen, [(1, 0), (3, 1)]);
}

/// Earthquake is one event with many recipients: each shield protects its own,
/// and Drain Life's gain counts only the damage dealt.
#[test]
fn one_events_damage_to_each_recipient_is_prevented_apart() {
    let mut g = scen()
        .hand(0, &["Earthquake", "Healing Salve"])
        .battlefield(0, &["Mountain", "Mountain", "Mountain", "Plains", "Hill Giant", "Gray Ogre"])
        .start();
    let giant = bf(&g, 0, "Hill Giant");
    cast(&mut g, 0, "Earthquake", &[x(2)]);
    let t = g.tgt(giant);
    cast(&mut g, 0, "Healing Salve", &[Choice::Number(1), t]);
    resolve(&mut g, &[]);
    assert_eq!((life(&g), g.obj(giant).damage, on_bf(&g, 0, "Gray Ogre")), ([18, 18], 0, 0), "{}", log(&g));
}

#[test]
fn drain_life_gains_only_what_was_dealt() {
    let mut g = scen()
        .hand(0, &["Drain Life"])
        .battlefield(0, &["Swamp"; 6])
        .battlefield(1, &["Conservator", "Plains", "Plains", "Plains"])
        .start();
    cast(&mut g, 0, "Drain Life", &[x(4), player(1)]);
    g.pass();
    let c = bf(&g, 1, "Conservator");
    activate(&mut g, c, &[]);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [22, 18], "{}", log(&g));
}

/// Prevented damage isn't dealt: no "is dealt damage" or "deals damage"
/// trigger (CR 615.1, 120.3).
#[test]
fn prevented_damage_triggers_nothing() {
    let mut g = scen().battlefield(0, &["Hypnotic Specter"]).hand(1, &["Forest"]).battlefield(1, &["Forcefield", "Plains", "Conservator", "Plains", "Plains", "Plains"]).start();
    let (s, c) = (bf(&g, 0, "Hypnotic Specter"), bf(&g, 1, "Conservator"));
    attack(&mut g, &[s]);
    g.pass();
    activate(&mut g, c, &[]);
    resolve(&mut g, &[]);
    end_combat(&mut g);
    assert_eq!((life(&g)[1], g.count_in(1, "Forest", Zone::Hand)), (20, 1), "{}", log(&g));
}

// ---- Lich -------------------------------------------------------------------------------------------

#[test]
fn lich_enters_for_all_its_controllers_life() {
    let mut g = scen().life(0, 13).hand(0, &["Lich"]).battlefield(0, &["Swamp"; 4]).start();
    cast(&mut g, 0, "Lich", &[]);
    resolve(&mut g, &[]);
    assert_eq!((life(&g), g.is_over()), ([0, 20], false), "{}", log(&g));
}

/// A gain of life is that many draws instead (CR 614.1a).
#[test]
fn lich_draws_instead_of_gaining_life() {
    let mut g = scen().life(0, 0).hand(0, &["Healing Salve"]).battlefield(0, &["Lich", "Plains"]).start();
    let n = g.player(0).hand.len();
    hit(&mut g, 0, "Healing Salve", &[Choice::Number(0), player(0)]);
    assert_eq!((life(&g)[0], g.player(0).hand.len()), (0, n - 1 + 3), "{}", log(&g));
}

#[test]
fn several_liches_draw_once_and_sacrifice_each() {
    // ruling: 6b24b09a
    let mut g = scen()
        .life(0, 0)
        .hand(0, &["Healing Salve"])
        .hand(1, &["Lightning Bolt"])
        .battlefield(0, &["Lich", "Lich", "Plains", "Swamp", "Swamp", "Swamp", "Swamp", "Swamp", "Swamp"])
        .battlefield(1, &["Mountain"])
        .start();
    hit(&mut g, 0, "Healing Salve", &[Choice::Number(0), player(0)]);
    assert_eq!(g.player(0).hand.len(), 3, "once for each life: {}", log(&g));
    g.pass();
    cast(&mut g, 1, "Lightning Bolt", &[player(0)]);
    let sac: Vec<Choice> = g.permanents_of(0).filter(|&c| g.name(c) == "Swamp").map(Choice::Card).collect();
    resolve(&mut g, &sac[..4]);
    assert_eq!((on_bf(&g, 0, "Swamp"), on_bf(&g, 0, "Lich"), life(&g)[0]), (0, 2, -3), "{}", log(&g));
    // One of them leaves: its controller loses, the other notwithstanding.
    let l = bf(&g, 0, "Lich");
    g.move_to(l, Zone::Graveyard);
    g.refresh_decision();
    pass_to(&mut g, |g| g.is_over());
    assert_eq!(g.outcome().unwrap().winner, Some(1), "{}", log(&g));
}

#[test]
fn lichs_sacrifices_are_one_event_and_life_goes_below_0() {
    // ruling: 286b5b4d
    // ruling: 5338d75f
    // (The creature and the Aura on it together: two of the three.)
    let mut g = scen()
        .life(0, 0)
        .battlefield(0, &["Lich", "Grizzly Bears", "Swamp", "Swamp"])
        .attached(0, "Holy Strength", 0, "Grizzly Bears")
        .hand(1, &["Lightning Bolt"])
        .battlefield(1, &["Mountain"])
        .start();
    g.pass();
    cast(&mut g, 1, "Lightning Bolt", &[player(0)]);
    to_choice(&mut g, DecisionKind::ChoosePermanent);
    assert_eq!((g.pending_decision().unwrap().player, life(&g)[0]), (0, -3));
    let pick = ["Grizzly Bears", "Swamp", "Holy Strength"].map(|n| bf(&g, 0, n));
    let before = g.battlefield().len();
    let mut sorted = pick.to_vec();
    sorted.sort_by_key(|&c| g.perm_slot(c));
    for c in sorted {
        assert_eq!(g.battlefield().len(), before, "nothing leaves before all are chosen");
        if g.has_option(Choice::Card(c)) {
            g.choose(Choice::Card(c));
        }
    }
    resolve(&mut g, &[]);
    assert_eq!((g.battlefield().len(), in_gy(&g, 0, "Grizzly Bears"), in_gy(&g, 0, "Holy Strength"), g.is_over()), (before - 3, 1, 1, false), "{}", log(&g));
}

/// "If you can't, you lose the game": too few nontoken permanents.
#[test]
fn lich_without_enough_permanents_loses() {
    let mut g = scen().life(0, 0).battlefield(0, &["Lich", "Swamp"]).hand(1, &["Lightning Bolt"]).battlefield(1, &["Mountain"]).start();
    g.pass();
    cast(&mut g, 1, "Lightning Bolt", &[player(0)]);
    for _ in 0..4 {
        if !g.is_over() {
            g.pass();
        }
    }
    assert_eq!(g.outcome().map(|o| o.winner), Some(Some(1)), "{}", log(&g));
}

#[test]
fn a_stolen_lich_leaves_its_old_controller_at_0_life() {
    // ruling: a8f282b6
    // ruling: d2193f13
    let mut g = scen().life(0, 0).battlefield(0, &["Lich"]).start();
    let l = bf(&g, 0, "Lich");
    g.take_control(l, 1);
    g.refresh_decision();
    g.pass();
    assert_eq!(g.outcome().unwrap().winner, Some(1), "{}", log(&g));
    assert!(!log(&g).contains("triggers"), "the last ability doesn't trigger: {}", log(&g));
    // The new controller's life total doesn't change.
    let mut g = scen().life(0, 7).battlefield(0, &["Lich"]).start();
    let l = bf(&g, 0, "Lich");
    g.take_control(l, 1);
    g.refresh_decision();
    g.pass();
    assert_eq!((life(&g), g.is_over()), ([7, 20], false));
}

#[test]
fn a_player_at_0_life_cant_pay_life() {
    // ruling: b9224679
    let mut g = scen().life(0, 0).battlefield(0, &["Lich", "Forest", "Forest"]).hand(0, &["Channel"]).start();
    hit(&mut g, 0, "Channel", &[]);
    assert!(!g.has_option(Choice::Yes), "no life to pay: {}", opts(&g));
    let mut g = scen().life(0, 3).battlefield(0, &["Lich", "Forest", "Forest"]).hand(0, &["Channel"]).start();
    hit(&mut g, 0, "Channel", &[]);
    assert!(g.has_option(Choice::Yes), "{}", opts(&g));
}

#[test]
fn lich_leaving_at_0_life_loses_before_its_ability() {
    // ruling: effef17e
    let mut g = scen().life(0, 0).battlefield(0, &["Lich"]).hand(1, &["Disenchant"]).battlefield(1, &["Plains", "Plains"]).start();
    g.pass();
    let t = g.tgt(bf(&g, 0, "Lich"));
    cast(&mut g, 1, "Disenchant", &[t]);
    g.pass();
    g.pass();
    assert!(g.is_over() && g.stack().is_empty(), "{}", log(&g));
    assert_eq!(g.outcome().unwrap().winner, Some(1));
}

#[test]
fn lichs_last_ability_loses_the_game_at_any_life_total() {
    // ruling: beb7fb6e
    // ruling: 667b6154
    // (Also with a second Lich, whose controller doesn't lose for having no
    // life: `several_liches_draw_once_and_sacrifice_each`.)
    let board = || scen().life(0, 5).battlefield(0, &["Lich"]).hand(1, &["Disenchant"]).battlefield(1, &["Plains", "Plains"]).start();
    let mut g = board();
    g.pass();
    let t = g.tgt(bf(&g, 0, "Lich"));
    cast(&mut g, 1, "Disenchant", &[t]);
    g.pass();
    g.pass();
    assert!(!g.is_over() && g.stack().len() == 1, "its ability waits: {}", log(&g));
    g.pass();
    g.pass();
    assert_eq!(g.outcome().unwrap().winner, Some(1), "{}", log(&g));
    // Exiled, it does nothing.
    let mut g = board();
    let l = bf(&g, 0, "Lich");
    g.move_to(l, Zone::Exile);
    g.refresh_decision();
    g.pass();
    assert!(!g.is_over() && g.stack().is_empty(), "{}", log(&g));
}

/// Drawing from an empty library instead of gaining life loses (CR 704.5b).
#[test]
fn cr_704_5b_lichs_draws_from_an_empty_library_lose() {
    let mut g = engine::testkit::Scenario::new(db()).spec(|s| s.auto_single = false).library(0, &["Island"; 2]).library(1, &["Island"; 5]).life(0, 0).hand(0, &["Stream of Life"]).battlefield(0, &["Lich", "Forest", "Forest", "Forest", "Forest"]).start();
    cast(&mut g, 0, "Stream of Life", &[x(3), player(0)]);
    pass_to(&mut g, |g| g.is_over() || g.stack().is_empty());
    assert_eq!(g.outcome().map(|o| o.winner), Some(Some(1)), "{}", log(&g));
}

/// With cards of other lanes: Simulacrum's gain draws, and its damage to the
/// creature doesn't change; Living Artifact counts the damage.
#[test]
fn lich_with_simulacrum_and_living_artifact() {
    let mut g = scen()
        .life(0, 0)
        .battlefield(0, &["Lich", "Swamp", "Swamp", "Sol Ring", "Force of Nature", "Plains"])
        .attached(0, "Living Artifact", 0, "Sol Ring")
        .hand(0, &["Simulacrum"])
        .hand(1, &["Lightning Bolt"])
        .battlefield(1, &["Mountain"])
        .start();
    g.pass();
    cast(&mut g, 1, "Lightning Bolt", &[player(0)]);
    g.pass();
    g.pass();
    let t = g.tgt(bf(&g, 0, "Force of Nature"));
    for _ in 0..20 {
        if g.kind() == Some(DecisionKind::Priority) && can_cast(&g, 0, "Simulacrum") {
            break;
        }
        let c = if g.has_option(Choice::Pass) { Choice::Pass } else { g.offered()[0] };
        g.choose(c);
    }
    let n = g.player(0).hand.len();
    cast(&mut g, 0, "Simulacrum", &[t]);
    g.pass();
    g.pass();
    assert_eq!((life(&g)[0], g.player(0).hand.len()), (-3, n - 1 + 3), "{}", log(&g));
}

/// Reverse Damage's gain becomes draws too (CR 615.5).
#[test]
fn lich_and_reverse_damage_draw() {
    let mut g = scen().life(0, 0).battlefield(0, &["Lich", "Plains", "Plains", "Plains"]).hand(0, &["Reverse Damage"]).hand(1, &["Lightning Bolt"]).battlefield(1, &["Mountain"]).start();
    g.pass();
    cast(&mut g, 1, "Lightning Bolt", &[player(0)]);
    g.pass();
    cast(&mut g, 0, "Reverse Damage", &[]);
    let bolt = g.tgt(g.card(1, "Lightning Bolt", Zone::Stack));
    resolve(&mut g, &[bolt]);
    assert_eq!((life(&g)[0], g.player(0).hand.len(), g.is_over()), (0, 3, false), "{}", log(&g));
}

// ---- Island Sanctuary ------------------------------------------------------------------------------------

/// To player 0's question about their draw step's draw.
fn to_skip(g: &mut Game) {
    pass_to(g, |g| g.kind() == Some(DecisionKind::ChoosePermanent) && g.turn().step == Step::Draw);
}

#[test]
fn island_sanctuary_skips_the_draw_and_stops_ground_attacks() {
    let mut g = scen()
        .battlefield(0, &["Island Sanctuary"])
        .battlefield(1, &["Grizzly Bears", "Scryb Sprites", "Lord of Atlantis", "Merfolk of the Pearl Trident"])
        .at(Step::End, 1)
        .start();
    let s = bf(&g, 0, "Island Sanctuary");
    to_skip(&mut g);
    assert_eq!(g.pending_decision().unwrap().player, 0);
    let n = g.player(0).hand.len();
    g.choose(Choice::Card(s));
    assert_eq!(g.player(0).hand.len(), n);
    pass_to(&mut g, |g| g.kind() == Some(DecisionKind::DeclareAttackers) && g.turn().active == 1);
    let can: Vec<bool> = ["Grizzly Bears", "Scryb Sprites", "Lord of Atlantis", "Merfolk of the Pearl Trident"].map(|n| g.has_option(Choice::Card(bf(&g, 1, n)))).to_vec();
    assert_eq!(can, [false, true, false, true], "flying or islandwalk: {}", opts(&g));
    // Until their next turn.
    to_skip(&mut g);
    g.choose(Choice::Pass);
    assert_eq!(g.player(0).hand.len(), n + 1, "{}", log(&g));
    pass_to(&mut g, |g| g.kind() == Some(DecisionKind::DeclareAttackers) && g.turn().active == 1);
    assert!(g.has_option(Choice::Card(bf(&g, 1, "Grizzly Bears"))), "{}", opts(&g));
}

#[test]
fn island_sanctuarys_effect_stays_without_it() {
    // ruling: 34e1333d
    let mut g = scen().battlefield(0, &["Island Sanctuary"]).battlefield(1, &["Grizzly Bears", "Plains", "Plains"]).hand(1, &["Disenchant"]).at(Step::End, 1).start();
    let s = bf(&g, 0, "Island Sanctuary");
    to_skip(&mut g);
    g.choose(Choice::Card(s));
    g.pass();
    let t = g.tgt(s);
    cast(&mut g, 1, "Disenchant", &[t]);
    resolve(&mut g, &[]);
    to_turn_of(&mut g, 1);
    pass_to(&mut g, |g| matches!(g.turn().step, Step::DeclareAttackers | Step::EndCombat | Step::Main2) || g.kind() == Some(DecisionKind::DeclareAttackers));
    assert!(g.kind() != Some(DecisionKind::DeclareAttackers) || !g.has_option(Choice::Card(bf(&g, 1, "Grizzly Bears"))), "{}", opts(&g));
}

#[test]
fn each_draw_of_the_draw_step_may_be_skipped() {
    // ruling: 4f35a027
    // ruling: f3026e1a
    // (Two draws a step with Howling Mine, three of Ancestral Recall in it: each
    // asked; one skipped draw is enough, and it isn't a draw.)
    let mut g = scen()
        .battlefield(0, &["Island Sanctuary", "Howling Mine", "Island"])
        .hand(0, &["Ancestral Recall"])
        .battlefield(1, &["Grizzly Bears"])
        .at(Step::End, 1)
        .start();
    let s = bf(&g, 0, "Island Sanctuary");
    to_skip(&mut g);
    let n = g.player(0).hand.len();
    let drawn = g.player(0).drawn;
    g.choose(Choice::Card(s));
    assert_eq!((g.player(0).hand.len(), g.player(0).drawn), (n, drawn));
    to_skip(&mut g);
    g.choose(Choice::Pass);
    assert_eq!(g.player(0).hand.len(), n + 1, "Howling Mine's: {}", log(&g));
    cast(&mut g, 0, "Ancestral Recall", &[player(0)]);
    for c in [Choice::Pass, Choice::Card(s), Choice::Pass] {
        to_skip(&mut g);
        g.choose(c);
    }
    assert_eq!(g.player(0).hand.len(), n + 2, "{}", log(&g));
    pass_to(&mut g, |g| g.turn().step == Step::Main1);
    let d = format!("{:?}", g.turn());
    assert!(!d.is_empty());
    to_turn_of(&mut g, 1);
}

/// Only "during your draw step", only your draws.
#[test]
fn draws_outside_the_draw_step_arent_asked_about() {
    let mut g = scen().battlefield(0, &["Island Sanctuary", "Island"]).hand(0, &["Ancestral Recall"]).start();
    let n = g.player(0).hand.len();
    hit(&mut g, 0, "Ancestral Recall", &[player(0)]);
    assert_eq!(g.player(0).hand.len(), n + 2);
}

/// Lich's draws in the draw step are draws: the Sanctuary asks about each.
#[test]
fn island_sanctuary_and_lich_in_the_draw_step() {
    let mut g = scen().life(0, 0).battlefield(0, &["Island Sanctuary", "Lich", "Plains"]).hand(0, &["Healing Salve"]).at(Step::End, 1).start();
    let s = bf(&g, 0, "Island Sanctuary");
    to_skip(&mut g);
    g.choose(Choice::Pass);
    until_priority(&mut g, &[]);
    let n = g.player(0).hand.len();
    cast(&mut g, 0, "Healing Salve", &[Choice::Number(0), player(0)]);
    for c in [Choice::Card(s), Choice::Pass, Choice::Pass] {
        to_skip(&mut g);
        g.choose(c);
    }
    assert_eq!((life(&g)[0], g.player(0).hand.len()), (0, n - 1 + 2), "{}", log(&g));
}


// ---- damage that can't be prevented (CR 615.12) ------------------------------------------

/// Alpha's cards and one of the cube's: "combat damage that would be dealt by
/// creatures you control can't be prevented" (no card of Alpha says so). Without its deathtouch, which a table with
/// Two-Headed Giant of Foriys refuses (`alpha_e::check_table`); it deals no damage here.
fn unpreventable_db() -> &'static engine::db::CardDb {
    static DB: std::sync::OnceLock<&'static engine::db::CardDb> = std::sync::OnceLock::new();
    DB.get_or_init(|| {
        let mut cards = engine::db::load_alpha_document().cards;
        let mut beast = engine::db::load_cube_document().cards.into_iter().find(|c| c.name == "Questing Beast").unwrap();
        let card_ir::cats::CardPrinting::CardPrinting(printing) = &mut beast.printing else { unreachable!("a card of one face") };
        printing.keywords.retain(|k| {
            let card_ir::cats::Keyword::Keyword(k) = k;
            k.kind != card_ir::enums::KeywordKind::Deathtouch
        });
        cards.push(beast);
        Box::leak(Box::new(engine::db::CardDb::from_cards(&cards)))
    })
}

#[test]
fn cr_615_12_unpreventable_damage_still_removes_rock_hydras_counters() {
    // ruling: 0cde7cc3
    // (And a shield isn't reduced by it.)
    let mut g = engine::testkit::Scenario::new(unpreventable_db())
        .spec(|s| s.auto_single = false)
        .library(0, &["Island"; 10])
        .library(1, &["Island"; 10])
        .battlefield(0, &["Questing Beast", "Hill Giant"])
        .battlefield(1, &["Rock Hydra", "Mountain"])
        .counters(1, "Rock Hydra", Counter::P1P1, 8)
        .start();
    let (a, h) = (bf(&g, 0, "Hill Giant"), bf(&g, 1, "Rock Hydra"));
    attack(&mut g, &[a]);
    block(&mut g, &[(h, a)]);
    while g.turn().priority != 1 {
        g.pass();
    }
    activate_k(&mut g, h, 0, &[]);
    resolve(&mut g, &[]);
    end_combat(&mut g);
    assert_eq!((p1p1(&g, h), g.obj(h).damage, g.damage_effects().len()), (5, 3, 1), "{}", log(&g));
}

// ---- more of them together -----------------------------------------------------------------

/// A creature that left as an unblocked attacker was one as it last existed
/// (CR 608.2h): what its ability deals is the Bodyguard's.
#[test]
fn cr_608_2h_an_unblocked_creature_that_left() {
    let mut g = scen().hand(1, &["Unsummon"]).battlefield(0, &["Prodigal Sorcerer"]).battlefield(1, &["Veteran Bodyguard", "Island"]).start();
    let (tim, v) = (bf(&g, 0, "Prodigal Sorcerer"), bf(&g, 1, "Veteran Bodyguard"));
    attack(&mut g, &[tim]);
    pass_to(&mut g, |g| g.turn().step == Step::DeclareBlockers && at_priority(g) && g.turn().priority == 0);
    g.set_tapped(tim, false);
    g.refresh_decision();
    activate(&mut g, tim, &[player(1)]);
    g.pass();
    let t = g.tgt(tim);
    cast(&mut g, 1, "Unsummon", &[t]);
    resolve(&mut g, &[]);
    assert_eq!((on_bf(&g, 0, "Prodigal Sorcerer"), life(&g)[1], g.obj(v).damage), (0, 20, 1), "{}", log(&g));
}

/// Redirected to a player, the damage meets that player's own shields (CR
/// 616.1f).
#[test]
fn cr_616_1f_redirected_damage_meets_the_players_shields() {
    let mut g = scen()
        .hand(0, &["Lightning Bolt"])
        .battlefield(0, &["Jade Monolith", "Conservator", "Plains", "Plains", "Plains", "Plains", "Mountain", "Grizzly Bears"])
        .start();
    let (m, c, b) = (bf(&g, 0, "Jade Monolith"), bf(&g, 0, "Conservator"), bf(&g, 0, "Grizzly Bears"));
    activate(&mut g, c, &[]);
    resolve(&mut g, &[]);
    let t = g.tgt(b);
    cast(&mut g, 0, "Lightning Bolt", &[t]);
    activate(&mut g, m, &[t]);
    let bolt = g.tgt(g.card(0, "Lightning Bolt", Zone::Stack));
    resolve(&mut g, &[bolt]);
    assert_eq!((on_bf(&g, 0, "Grizzly Bears"), life(&g)[0], g.damage_effects().len()), (1, 19, 0), "{}", log(&g));
}

/// Two blockers' damage to a Rock Hydra with fewer counters than damage: its
/// controller chooses which damage the counters go for (CR 615.7).
#[test]
fn rock_hydra_dealt_more_damage_than_it_has_counters() {
    let mut g = hydra(3, &[]).attached(0, "Holy Strength", 0, "Rock Hydra").battlefield(1, &["Gray Ogre", "Grizzly Bears"]).start();
    let h = bf(&g, 0, "Rock Hydra");
    let (o, b) = (bf(&g, 1, "Gray Ogre"), bf(&g, 1, "Grizzly Bears"));
    attack(&mut g, &[h]);
    block(&mut g, &[(o, h), (b, h)]);
    pass_to(&mut g, |g| g.kind() == Some(DecisionKind::AssignDamage));
    g.choose(Choice::Number(2));
    pass_to(&mut g, |g| g.kind() == Some(DecisionKind::DivideDamage));
    assert_eq!((g.pending_decision().unwrap().player, g.offered()), (0, vec![Choice::Number(1), Choice::Number(2)]), "{}", opts(&g));
    g.choose(Choice::Number(1));
    // (Dealt at once: 4 damage, 3 counters, so 1 damage on a 1/2.)
    end_combat(&mut g);
    assert_eq!((on_bf(&g, 0, "Rock Hydra"), p1p1(&g, h), g.obj(h).damage), (1, 0, 1), "{}", log(&g));
}

/// Power Leak's "Prevent X of that damage" is its own effect, applied first
/// (CR 614.15, 616.1a); what is left meets the player's shield.
#[test]
fn cr_614_15_power_leaks_own_prevention_comes_first() {
    let mut g = scen()
        .battlefield(0, &["Crusade", "Samite Healer", "Plains"])
        .attached(1, "Power Leak", 0, "Crusade")
        .at(Step::End, 1)
        .start();
    pass_to(&mut g, |g| g.turn().step == Step::Upkeep && g.turn().active == 0 && at_priority(g));
    let h = bf(&g, 0, "Samite Healer");
    activate(&mut g, h, &[player(0)]);
    resolve(&mut g, &[Choice::Number(1)]);
    // 2 damage, 1 prevented by paying {1}, 1 by the Healer.
    assert_eq!((life(&g)[0], g.damage_effects().len()), (20, 0), "{}", log(&g));
}

/// {0}: any number of times in a row, each a shield of its own.
#[test]
fn personal_incarnations_ability_again_and_again() {
    let mut g = scen().battlefield(0, &["Personal Incarnation"]).start();
    let c = bf(&g, 0, "Personal Incarnation");
    for k in 1..=40 {
        activate(&mut g, c, &[]);
        resolve(&mut g, &[]);
        assert_eq!(g.damage_effects().len(), k);
    }
}

/// Damage of two sources at once to a Lich's controller: one trigger, for
/// all of it.
#[test]
fn lich_and_two_attackers_one_sacrifice_of_the_sum() {
    let mut g = scen().battlefield(0, &["Grizzly Bears", "Gray Ogre"]).life(1, 0).battlefield(1, &["Lich", "Swamp", "Swamp", "Swamp", "Swamp"]).start();
    let (a, b) = (bf(&g, 0, "Grizzly Bears"), bf(&g, 0, "Gray Ogre"));
    attack(&mut g, &[a, b]);
    to_choice(&mut g, DecisionKind::ChoosePermanent);
    let swamps: Vec<Choice> = g.permanents_of(1).filter(|&c| g.name(c) == "Swamp").map(Choice::Card).collect();
    until_priority(&mut g, &swamps[..1]);
    assert_eq!((on_bf(&g, 1, "Swamp"), on_bf(&g, 1, "Lich"), life(&g)[1]), (0, 1, -4), "{}", log(&g));
    assert_eq!(log(&g).matches("trigger of Lich").count(), 1);
}
