//! Lane F of Limited Edition Alpha (ENGINE.md 290.6): the Laces, Fork, the
//! copiers, text changes, Cyclopean Tomb and Word of Command
//! against their Oracle text, the Comprehensive Rules and their official
//! rulings (`// ruling: <hash8>`, `data/rulings/alpha.rulings.json`), in Alpha's
//! own card table (`CardDb::alpha`).

use super::cards_alpha_c::{activate, announce, bf, cast, db, in_gy, life, log, on_bf, opts, pass_to, player, resolve, scen, tapped, to_turn_of, until_priority};
use engine::db::{types, Counter, Kw, Mod};
use engine::{CardIdx, Choice, DecisionKind, Game, Step, Zone};

const W: u8 = 1;
const U: u8 = 2;
const B: u8 = 4;
const R: u8 = 8;
const G: u8 = 16;

/// Ten of each colour of mana in the pool.
pub(super) const RICH: [u8; 6] = [10, 10, 10, 10, 10, 10];

fn at_priority(g: &Game) -> bool {
    g.kind() == Some(DecisionKind::Priority)
}

/// The spell of `name` on the stack, from the top.
pub(super) fn on_stack(g: &Game, name: &str) -> CardIdx {
    g.stack()
        .iter()
        .rev()
        .find_map(|s| match s.kind {
            engine::game::StackKind::Spell { card } if g.name(card) == name => Some(card),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no {name} on the stack\n{}", log(g)))
}

/// P0 has priority with the active player's pass after `name` was cast by P0.
fn other_passes(g: &mut Game) {
    g.pass();
}

/// Resolve only the top item of the stack.
pub(super) fn resolve_top(g: &mut Game, answers: &[Choice]) {
    let top = g.stack().last().expect("an empty stack").id;
    let mut left = answers;
    for _ in 0..200 {
        if at_priority(g) && g.stack().iter().all(|s| s.id != top) || g.is_over() {
            assert!(left.is_empty(), "unused answers {left:?}: {}\n{}", opts(g), log(g));
            return;
        }
        let c = match left.first() {
            Some(&c) if g.has_option(c) => {
                left = &left[1..];
                c
            }
            _ if at_priority(g) => Choice::Pass,
            _ => g.pending_decision().unwrap().options[0].choice,
        };
        g.choose(c);
    }
    panic!("the top of the stack doesn't resolve\n{}\n{}", opts(g), log(g));
}

// ---- the Laces (CR 105.3, 613.1e, 400.7a) ----------------------------------

#[test]
fn cr_105_3_each_lace_sets_a_permanents_color_for_good() {
    for (name, mask) in [("Chaoslace", R), ("Deathlace", B), ("Lifelace", G), ("Purelace", W), ("Thoughtlace", U)] {
        let mut g = scen().battlefield(1, &["Savannah Lions", "Forest", "Mox Pearl"]).hand(0, &[name; 3]).pool(0, RICH, 0).start();
        for (victim, before) in [("Savannah Lions", W), ("Forest", 0), ("Mox Pearl", 0)] {
            let c = bf(&g, 1, victim);
            assert_eq!(g.colors_of(c), before);
            let t = g.tgt(c);
            cast(&mut g, 0, name, &[t]);
            resolve(&mut g, &[]);
            assert_eq!(g.colors_of(c), mask, "{name}: exactly that colour (CR 105.3)\n{}", log(&g));
        }
        let lions = bf(&g, 1, "Savannah Lions");
        assert_eq!(g.mana_value_now(lions), 1, "its mana cost is unchanged");
        // No duration.
        to_turn_of(&mut g, 1);
        assert_eq!(g.colors_of(lions), mask);
        // A new object is white again (CR 400.7).
        g.move_to(lions, Zone::Hand);
        assert_eq!(g.colors_of(lions), W);
    }
}

#[test]
fn a_lace_names_spells_and_permanents_and_nothing_else() {
    let mut g = scen().battlefield(0, &["Island"]).battlefield(1, &["Forest"]).graveyard(1, &["Grizzly Bears"]).hand(0, &["Chaoslace", "Dark Ritual"]).pool(0, RICH, 0).start();
    cast(&mut g, 0, "Dark Ritual", &[]);
    let rit = on_stack(&g, "Dark Ritual");
    announce(&mut g, 0, "Chaoslace");
    g.drive_until(|g| g.kind() == Some(DecisionKind::Target));
    let want = [g.tgt(bf(&g, 0, "Island")), g.tgt(bf(&g, 1, "Forest")), g.tgt(rit)];
    let got = g.offered();
    assert!(want.iter().all(|c| got.contains(c)) && got.iter().filter(|c| matches!(c, Choice::Target(_))).count() == 3, "{}", opts(&g));
}

#[test]
fn cr_400_7a_a_laced_permanent_spell_stays_that_color_on_the_battlefield() {
    let mut g = scen().hand(0, &["Savannah Lions", "Deathlace"]).pool(0, RICH, 0).start();
    cast(&mut g, 0, "Savannah Lions", &[]);
    let lions = on_stack(&g, "Savannah Lions");
    let t = g.tgt(lions);
    cast(&mut g, 0, "Deathlace", &[t]);
    resolve_top(&mut g, &[]);
    assert_eq!(g.colors_of(lions), B, "a black spell");
    resolve(&mut g, &[]);
    assert_eq!(g.obj(lions).zone, Zone::Battlefield);
    assert_eq!(g.colors_of(lions), B, "and a black creature\n{}", log(&g));
}

#[test]
fn a_laced_spell_is_that_color_to_targeting_and_to_protection() {
    // Lightning Bolt made black: White Knight's protection from black makes it
    // an illegal target (CR 702.16b, 608.2b); Blue Elemental Blast no longer
    // counters a red spell.
    let mut g = scen().battlefield(1, &["White Knight"]).hand(0, &["Lightning Bolt", "Deathlace"]).hand(1, &["Blue Elemental Blast"]).pool(0, RICH, 0).pool(1, RICH, 0).start();
    let knight = bf(&g, 1, "White Knight");
    let t = g.tgt(knight);
    cast(&mut g, 0, "Lightning Bolt", &[t]);
    let bolt = on_stack(&g, "Lightning Bolt");
    let t = g.tgt(bolt);
    let mut h = g.clone();
    cast(&mut g, 0, "Deathlace", &[t]);
    resolve_top(&mut g, &[]);
    g.pass();
    assert!(!super::cards_alpha_c::can_cast(&g, 1, "Blue Elemental Blast"), "no red spell or permanent\n{}", opts(&g));
    resolve(&mut g, &[]);
    assert_eq!(g.obj(knight).zone, Zone::Battlefield, "{}", log(&g));
    // Red, it is a target of the Blast, and kills the Knight.
    h.pass();
    assert!(super::cards_alpha_c::can_cast(&h, 1, "Blue Elemental Blast"));
    resolve(&mut h, &[]);
    assert_eq!(h.obj(knight).zone, Zone::Graveyard);
}

#[test]
fn the_damage_of_a_laced_spell_has_the_new_color() {
    // Psionic Blast (blue) at a player; made white, then its source is white
    // (CR 105.3, 609.7a): read as the damage is dealt.
    let mut g = scen().battlefield(1, &["Grizzly Bears"]).hand(0, &["Earthquake", "Purelace"]).pool(0, RICH, 0).start();
    let bears = bf(&g, 1, "Grizzly Bears");
    g.add_effect_until_eot(bears, Mod::Protection(engine::db::Prot { colors: W, ..Default::default() }), 1);
    cast(&mut g, 0, "Earthquake", &[super::cards_alpha_c::x(3)]);
    let eq = on_stack(&g, "Earthquake");
    let t = g.tgt(eq);
    cast(&mut g, 0, "Purelace", &[t]);
    resolve(&mut g, &[]);
    assert_eq!(g.obj(bears).zone, Zone::Battlefield, "damage from a white source is prevented (CR 702.16e)\n{}", log(&g));
    assert_eq!(life(&g), [17, 17]);
}

#[test]
fn the_last_of_two_laces_wins() {
    let mut g = scen().battlefield(0, &["Grizzly Bears"]).hand(0, &["Chaoslace", "Thoughtlace"]).pool(0, RICH, 0).start();
    let c = bf(&g, 0, "Grizzly Bears");
    let t = g.tgt(c);
    cast(&mut g, 0, "Chaoslace", &[t]);
    resolve(&mut g, &[]);
    cast(&mut g, 0, "Thoughtlace", &[t]);
    resolve(&mut g, &[]);
    assert_eq!(g.colors_of(c), U, "CR 613.7");
}

// ---- Fork (CR 707.10, 707.9b) ----------------------------------------------

/// P0 casts `name` with `answers`, then Forks it; Fork resolves with
/// `fork_answers` (the copy's new targets).
fn forked(g: &mut Game, name: &str, answers: &[Choice], fork_answers: &[Choice]) {
    cast(g, 0, name, answers);
    let s = on_stack(g, name);
    let t = g.tgt(s);
    cast(g, 0, "Fork", &[t]);
    resolve_top(g, fork_answers);
}

#[test]
fn fork_copies_the_spell_in_red_with_its_mana_cost_and_goes_to_the_graveyard() {
    // ruling: f8fb0e52
    // ruling: 39e1af59
    // ruling: 51e91549
    let mut g = scen().hand(0, &["Ancestral Recall", "Fork"]).pool(0, RICH, 0).start();
    forked(&mut g, "Ancestral Recall", &[player(0)], &[Choice::Pass]);
    assert_eq!(in_gy(&g, 0, "Fork"), 1);
    assert_eq!(g.stack().len(), 2);
    let copy = on_stack(&g, "Ancestral Recall");
    assert!(g.is_copy_obj(copy), "no card represents it");
    assert_eq!(g.colors_of(copy), R);
    assert_eq!(g.def_of(copy).cost, db().def(db().id("Ancestral Recall").unwrap()).cost);
    assert_eq!(g.mana_value_now(copy), 1);
    resolve(&mut g, &[]);
    assert_eq!(g.player(0).hand.len(), 6, "{}", log(&g));
    assert_eq!(in_gy(&g, 0, "Ancestral Recall"), 1, "the copy ceased to exist");
}

#[test]
fn a_forked_copy_may_be_given_new_targets() {
    let mut g = scen().battlefield(1, &["Grizzly Bears"]).hand(0, &["Lightning Bolt", "Fork"]).pool(0, RICH, 0).start();
    let bears = bf(&g, 1, "Grizzly Bears");
    let t = g.tgt(bears);
    forked(&mut g, "Lightning Bolt", &[player(1)], &[t]);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [20, 17]);
    assert_eq!(g.obj(bears).zone, Zone::Graveyard);
}

#[test]
fn fork_copies_x_and_pays_no_cost_again() {
    // ruling: 03d01362
    // ruling: b19aee99
    // ruling: f315fdc2
    let mut g = scen().hand(0, &["Stream of Life", "Fork"]).pool(0, RICH, 0).start();
    forked(&mut g, "Stream of Life", &[super::cards_alpha_c::x(4), player(0)], &[Choice::Pass]);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [28, 20]);
    // Sacrifice's additional cost is paid once; the copy reads the creature
    // that paid it (CR 707.10).
    let mut g = scen().battlefield(0, &["Hill Giant", "Grizzly Bears"]).hand(0, &["Sacrifice", "Fork"]).pool(0, [0, 0, 1, 2, 0, 0], 0).start();
    let giant = bf(&g, 0, "Hill Giant");
    forked(&mut g, "Sacrifice", &[Choice::Card(giant)], &[]);
    resolve_top(&mut g, &[]);
    assert_eq!(on_bf(&g, 0, "Grizzly Bears"), 1);
    assert_eq!(super::cards_alpha_c::pool(&g, 0), [0, 0, 4, 0, 0, 0], "{}", log(&g));
}

#[test]
fn a_forked_copy_keeps_the_number_of_targets() {
    // ruling: 24ac3e85
    let mut g = scen().battlefield(1, &["Grizzly Bears", "Savannah Lions", "Hill Giant"]).hand(0, &["Fireball", "Fork"]).pool(0, RICH, 0).start();
    let [bears, lions, giant] = ["Grizzly Bears", "Savannah Lions", "Hill Giant"].map(|n| bf(&g, 1, n));
    let (a, b, c) = (g.tgt(bears), g.tgt(lions), g.tgt(giant));
    announce(&mut g, 0, "Fireball");
    until_priority(&mut g, &[super::cards_alpha_c::x(6), a, b, Choice::Pass]);
    let fb = on_stack(&g, "Fireball");
    let t = g.tgt(fb);
    cast(&mut g, 0, "Fork", &[t]);
    // Each of its two targets: kept or changed; no third.
    resolve_top(&mut g, &[c, Choice::Pass]);
    let copy = on_stack(&g, "Fireball");
    let n = g.stack().iter().find(|s| s.kind == engine::game::StackKind::Spell { card: copy }).unwrap().targets.len();
    assert_eq!(n, 2);
    resolve_top(&mut g, &[]);
    assert_eq!(g.obj(giant).zone, Zone::Graveyard, "{}", log(&g));
    assert_eq!(g.obj(lions).zone, Zone::Graveyard);
    assert_eq!(g.obj(bears).zone, Zone::Battlefield);
}

#[test]
fn a_forked_counterspell_may_target_fork_itself_which_is_then_gone() {
    // ruling: 07e20650
    let mut g = scen().hand(0, &["Counterspell", "Fork"]).hand(1, &["Dark Ritual"]).pool(0, RICH, 0).pool(1, RICH, 0).at(Step::Main1, 1).start();
    cast(&mut g, 1, "Dark Ritual", &[]);
    let rit = on_stack(&g, "Dark Ritual");
    other_passes(&mut g);
    let t = g.tgt(rit);
    cast(&mut g, 0, "Counterspell", &[t]);
    let cs = on_stack(&g, "Counterspell");
    let t = g.tgt(cs);
    cast(&mut g, 0, "Fork", &[t]);
    let fork = on_stack(&g, "Fork");
    let t = g.tgt(fork);
    resolve_top(&mut g, &[t]);
    // The copy's target is illegal as it resolves: nothing.
    resolve_top(&mut g, &[]);
    assert_eq!(g.stack().len(), 2, "{}", log(&g));
    resolve(&mut g, &[]);
    assert_eq!(in_gy(&g, 1, "Dark Ritual"), 1);
    assert_eq!(super::cards_alpha_c::pool(&g, 1)[2], 9, "the Ritual was countered");
}

#[test]
fn a_forked_copy_is_not_cast() {
    // ruling: a8665810
    // Iron Star: "Whenever a player casts a red spell": Fork (red) and the
    // original Lightning Bolt, not the copy.
    let mut g = scen().battlefield(0, &["Iron Star"]).hand(0, &["Lightning Bolt", "Fork"]).pool(0, RICH, 0).start();
    cast(&mut g, 0, "Lightning Bolt", &[player(1)]);
    assert_eq!(g.stack().len(), 2);
    resolve_top(&mut g, &[]);
    let bolt = on_stack(&g, "Lightning Bolt");
    let t = g.tgt(bolt);
    cast(&mut g, 0, "Fork", &[t]);
    assert_eq!(g.stack().len(), 3, "Fork was cast");
    resolve_top(&mut g, &[]);
    resolve_top(&mut g, &[Choice::Pass]);
    assert_eq!(g.stack().len(), 2, "the copy: no trigger\n{}", log(&g));
}

#[test]
fn fork_copies_choices_and_offers_no_new_one_but_targets() {
    // ruling: 3678988b
    // (The mode of Blue Elemental Blast is the original's, CR 707.10.)
    let mut g = scen().battlefield(1, &["Mountain", "Goblin King"]).hand(0, &["Blue Elemental Blast", "Fork"]).pool(0, RICH, 0).start();
    let king = bf(&g, 1, "Goblin King");
    let t = g.tgt(king);
    announce(&mut g, 0, "Blue Elemental Blast");
    until_priority(&mut g, &[t]);
    let beb = on_stack(&g, "Blue Elemental Blast");
    let t = g.tgt(beb);
    cast(&mut g, 0, "Fork", &[t]);
    let n = g.stack().len();
    let mut kinds = Vec::new();
    while !(at_priority(&g) && g.stack().len() == n) || kinds.is_empty() {
        if !at_priority(&g) {
            kinds.push(g.kind().unwrap());
        }
        let c = if g.has_option(Choice::Pass) { Choice::Pass } else { g.pending_decision().unwrap().options[0].choice };
        g.choose(c);
        if kinds.is_empty() && at_priority(&g) && g.stack().len() == n && g.stack().last().is_some_and(|s| matches!(s.kind, engine::game::StackKind::Spell { card } if g.is_copy_obj(card))) {
            break;
        }
    }
    assert!(kinds.iter().all(|k| *k == DecisionKind::NewTarget), "{kinds:?}");
}

#[test]
fn a_copy_of_a_forked_copy_is_red_too() {
    // CR 707.3: Fork on the red copy of a blue spell.
    let mut g = scen().hand(0, &["Ancestral Recall", "Fork", "Fork"]).pool(0, RICH, 0).start();
    forked(&mut g, "Ancestral Recall", &[player(0)], &[Choice::Pass]);
    let copy = on_stack(&g, "Ancestral Recall");
    let t = g.tgt(copy);
    cast(&mut g, 0, "Fork", &[t]);
    resolve_top(&mut g, &[Choice::Pass]);
    assert_eq!(g.stack().len(), 3);
    let second = on_stack(&g, "Ancestral Recall");
    assert_ne!(second, copy);
    assert_eq!(g.colors_of(second), R);
}

// ---- Copy Artifact (CR 707.5, 707.9b) --------------------------------------

#[test]
fn copy_artifact_is_a_colorless_artifact_enchantment() {
    // ruling: 1982c919
    // ruling: 0fa46a7b
    let mut g = scen().battlefield(1, &["Rod of Ruin", "Grizzly Bears"]).hand(0, &["Copy Artifact"]).hand(1, &["Disenchant", "Shatter"]).pool(0, RICH, 0).pool(1, RICH, 0).start();
    let rod = bf(&g, 1, "Rod of Ruin");
    cast(&mut g, 0, "Copy Artifact", &[]);
    assert_eq!(g.colors_of(on_stack(&g, "Copy Artifact")), U);
    resolve(&mut g, &[Choice::Card(rod)]);
    let c = bf(&g, 0, "Rod of Ruin");
    assert_eq!(g.types_of(c), types::ARTIFACT | types::ENCHANTMENT);
    assert_eq!(g.colors_of(c), 0, "not still blue");
    activate(&mut g, c, &[player(1)]);
    assert!(tapped(&g, c));
    g.pass();
    let t = g.tgt(c);
    announce(&mut g, 1, "Shatter");
    g.drive_until(|g| g.kind() == Some(DecisionKind::Target));
    assert!(g.has_option(t), "an artifact");
}

#[test]
fn copy_artifact_chooses_as_it_enters_or_is_a_plain_enchantment() {
    // ruling: bf88fc04
    let mut g = scen().battlefield(1, &["Grizzly Bears"]).hand(0, &["Copy Artifact"]).hand(1, &["Mox Ruby"]).pool(0, RICH, 0).start();
    cast(&mut g, 0, "Copy Artifact", &[]);
    resolve(&mut g, &[]);
    let c = bf(&g, 0, "Copy Artifact");
    assert_eq!((g.types_of(c), g.colors_of(c)), (types::ENCHANTMENT, U));
    // With one, it may also copy nothing.
    let mut g = scen().battlefield(1, &["Mox Ruby"]).hand(0, &["Copy Artifact"]).pool(0, RICH, 0).start();
    let mox = bf(&g, 1, "Mox Ruby");
    cast(&mut g, 0, "Copy Artifact", &[]);
    g.drive_until(|g| g.kind() == Some(DecisionKind::ChoosePermanent));
    assert_eq!(g.offered(), [Choice::Pass, Choice::Card(mox)], "chosen on entering, not targeted");
    resolve(&mut g, &[Choice::Pass]);
    assert_eq!(on_bf(&g, 0, "Copy Artifact"), 1);
}

#[test]
fn cr_707_3_a_copy_of_copy_artifact_is_an_enchantment_too() {
    let mut g = scen().battlefield(1, &["Mox Ruby"]).hand(0, &["Copy Artifact", "Copy Artifact"]).pool(0, RICH, 0).start();
    let mox = bf(&g, 1, "Mox Ruby");
    cast(&mut g, 0, "Copy Artifact", &[]);
    resolve(&mut g, &[Choice::Card(mox)]);
    let first = bf(&g, 0, "Mox Ruby");
    cast(&mut g, 0, "Copy Artifact", &[]);
    resolve(&mut g, &[Choice::Card(first)]);
    for c in g.permanents_of(0).collect::<Vec<_>>() {
        assert_eq!(g.types_of(c), types::ARTIFACT | types::ENCHANTMENT);
    }
    assert_eq!(on_bf(&g, 0, "Mox Ruby"), 2);
}

#[test]
fn an_animated_artifact_copied_is_not_animated_and_the_copy_can_be() {
    // Animate Artifact's effect isn't copiable (CR 707.2); on the copy it
    // reads the copy's mana value (2) and adds creature to both types.
    let mut g = scen().battlefield(1, &["Winter Orb"]).attached(1, "Animate Artifact", 1, "Winter Orb").hand(0, &["Copy Artifact", "Animate Artifact"]).pool(0, RICH, 0).start();
    let orb = bf(&g, 1, "Winter Orb");
    assert!(g.is_creature(orb));
    cast(&mut g, 0, "Copy Artifact", &[]);
    resolve(&mut g, &[Choice::Card(orb)]);
    let c = bf(&g, 0, "Winter Orb");
    assert_eq!(g.types_of(c), types::ARTIFACT | types::ENCHANTMENT);
    let t = g.tgt(c);
    cast(&mut g, 0, "Animate Artifact", &[t]);
    resolve(&mut g, &[]);
    assert_eq!(g.types_of(c), types::ARTIFACT | types::ENCHANTMENT | types::CREATURE, "{}", log(&g));
    assert_eq!(g.pt(c), (2, 2));
}

// ---- Vesuvan Doppelganger (CR 707.9a, 707.9c) ------------------------------

/// P0's Vesuvan Doppelganger, entered as a copy of P1's `name` at P0's main
/// phase.
fn doppel(names: &[&str], of: &str) -> (Game, CardIdx) {
    let mut g = scen().battlefield(1, names).hand(0, &["Vesuvan Doppelganger", "Deathlace"]).pool(0, RICH, 0).turn_number(3).start();
    let x = bf(&g, 1, of);
    cast(&mut g, 0, "Vesuvan Doppelganger", &[]);
    let d = on_stack(&g, "Vesuvan Doppelganger");
    g.drive_until(|g| g.kind() == Some(DecisionKind::ChoosePermanent));
    g.choose(Choice::Card(x));
    resolve(&mut g, &[]);
    (g, d)
}

/// To P0's next upkeep with `n` of its triggers being put on the stack.
fn to_my_upkeep(g: &mut Game) {
    let n = g.turn().number;
    pass_to(g, |g| g.turn().number > n && g.turn().active == 0 && g.turn().step == Step::Upkeep);
}

#[test]
fn doppelganger_copies_all_but_the_color() {
    // ruling: a58a1261
    // ruling: d45d5db8
    // ruling: 0402ec0d
    let (g, d) = doppel(&["Hill Giant", "Grizzly Bears"], "Hill Giant");
    assert_eq!(g.name(d), "Hill Giant");
    assert_eq!(g.pt(d), (3, 3));
    assert_eq!(g.colors_of(d), U, "it doesn't copy the colour");
    assert_eq!(g.mana_value_now(d), 4);
    assert_eq!(g.def_of(d).cost.pips[3], 1, "the copied mana cost");
    let shape = db().subtype_id("Shapeshifter").unwrap();
    let giant = db().subtype_id("Giant").unwrap();
    assert!(!g.has_subtype(d, shape) && g.has_subtype(d, giant));
    // Entering is no target: a shrouded or protected creature can be copied.
    let mut g = scen().battlefield(1, &["Black Knight"]).hand(0, &["Vesuvan Doppelganger"]).pool(0, RICH, 0).start();
    let bk = bf(&g, 1, "Black Knight");
    g.add_effect_until_eot(bk, Mod::Keywords(engine::db::KwSet(1 << Kw::Shroud as u32)), 1);
    cast(&mut g, 0, "Vesuvan Doppelganger", &[]);
    resolve(&mut g, &[Choice::Card(bk)]);
    assert_eq!(on_bf(&g, 0, "Black Knight"), 1);
}

#[test]
fn doppelganger_copying_nothing_dies_and_has_no_ability() {
    let mut g = scen().battlefield(1, &["Hill Giant"]).hand(0, &["Vesuvan Doppelganger"]).pool(0, RICH, 0).start();
    cast(&mut g, 0, "Vesuvan Doppelganger", &[]);
    resolve(&mut g, &[Choice::Pass]);
    assert_eq!(in_gy(&g, 0, "Vesuvan Doppelganger"), 1, "a 0/0 (CR 704.5f)\n{}", log(&g));
}

#[test]
fn doppelganger_switches_in_its_controllers_upkeep() {
    // ruling: 2be73e3d
    // ruling: 9b63225b
    // ruling: d8fdfc6a
    let (mut g, d) = doppel(&["Hill Giant", "Grizzly Bears"], "Hill Giant");
    // Not in the other player's upkeep.
    to_turn_of(&mut g, 1);
    assert!(g.stack().is_empty());
    to_my_upkeep(&mut g);
    assert_eq!(g.kind(), Some(DecisionKind::Target), "a target is chosen as it's put on the stack\n{}", log(&g));
    let before = g.obj_ref(d);
    let bears = bf(&g, 1, "Grizzly Bears");
    let t = g.tgt(bears);
    g.choose(t);
    g.set_damage(d, 1);
    // Whether it becomes a copy: as it resolves.
    let mut h = g.clone();
    g.drive_until(|g| g.kind() == Some(DecisionKind::YesNo) || at_priority(g));
    resolve(&mut g, &[Choice::Yes]);
    assert_eq!((g.name(d), g.pt(d), g.colors_of(d)), ("Grizzly Bears", (2, 2), U), "{}", log(&g));
    assert_eq!(g.obj(d).damage, 1, "damage stays");
    assert_eq!(g.obj_ref(d), before, "it never left the battlefield");
    resolve(&mut h, &[Choice::Pass]);
    assert_eq!(h.name(d), "Hill Giant");
    // It still has the ability.
    to_my_upkeep(&mut g);
    assert_eq!(g.kind(), Some(DecisionKind::Target));
}

#[test]
fn doppelganger_copying_a_doppelganger_gains_another_instance() {
    // ruling: c27fd976
    // ruling: fcbfbb18
    let (mut g, d) = doppel(&["Hill Giant", "Grizzly Bears"], "Hill Giant");
    let (giant, bears) = (bf(&g, 1, "Hill Giant"), bf(&g, 1, "Grizzly Bears"));
    to_my_upkeep(&mut g);
    // Its own trigger targets itself: two instances now.
    let me = g.tgt(d);
    g.choose(me);
    resolve(&mut g, &[Choice::Yes]);
    assert_eq!((g.name(d), g.colors_of(d)), ("Hill Giant", U));
    to_my_upkeep(&mut g);
    let (a, b) = (g.tgt(giant), g.tgt(bears));
    let mut chosen = 0;
    while !(at_priority(&g) && g.stack().len() == 2) {
        if g.kind() == Some(DecisionKind::Target) {
            g.choose(if chosen == 0 { a } else { b });
            chosen += 1;
        } else {
            let c = g.pending_decision().unwrap().options[0].choice;
            g.choose(c);
        }
    }
    assert_eq!(chosen, 2, "each instance triggers");
    // One at a time: the last to resolve decides.
    resolve_top(&mut g, &[Choice::Yes]);
    assert_eq!(g.name(d), "Grizzly Bears");
    assert_eq!(g.stack().len(), 1);
    resolve_top(&mut g, &[Choice::Yes]);
    assert_eq!(g.name(d), "Hill Giant", "{}", log(&g));
    // The copy of the Giant is except "it has this ability": one instance.
    to_my_upkeep(&mut g);
    g.choose(a);
    g.drive_until(|g| at_priority(g));
    assert_eq!(g.stack().len(), 1);
}

#[test]
fn a_copy_of_the_doppelganger_copies_its_color_and_its_ability() {
    // ruling: 7fb3abb5
    // Copy effects apply in layer 1 (CR 613.2a, 707.3): the second
    // Doppelganger made black by Deathlace before it enters still copies only
    // what is copiable; one that copies a Doppelganger-as-Giant has two
    // instances, its own exception's and the copied one.
    let (mut g, d) = doppel(&["Hill Giant"], "Hill Giant");
    let t = g.tgt(d);
    cast(&mut g, 0, "Deathlace", &[t]);
    resolve(&mut g, &[]);
    assert_eq!(g.colors_of(d), B);
    let v = g.copiable(d);
    assert_eq!((v.exc.colors, v.exc.trigs), (Some(U), 1), "the Lace isn't copied (CR 707.2)");
}

#[test]
fn a_doppelganger_loses_the_ability_with_all_abilities() {
    // CR 613.1f: after layer 1.
    let (mut g, d) = doppel(&["Hill Giant"], "Hill Giant");
    g.add_effect_until_eot(d, Mod::LoseAllAbilities, 0);
    for e in g.effects_mut() {
        e.until = engine::layers::Until::Forever;
    }
    g.refresh_decision();
    to_my_upkeep(&mut g);
    assert!(at_priority(&g) && g.stack().is_empty(), "{}", opts(&g));
}

// ---- Cyclopean Tomb (CR 305.7, 603.7, 611.2b) ------------------------------

fn mire() -> Counter {
    Counter::Named(db().subtype_id("counter:mire").unwrap())
}

fn is_swamp(g: &Game, c: CardIdx) -> bool {
    g.has_subtype(c, db().subtype_id("Swamp").unwrap())
}

/// P0's Tomb(s) and P1's `lands` in P0's upkeep.
fn tomb(tombs: &[&str], lands: &[&str], mine: &[&str], gy_spell: &[&str]) -> Game {
    scen()
        .battlefield(0, tombs)
        .battlefield(0, mine)
        .battlefield(1, lands)
        .hand(1, gy_spell)
        .pool(0, [0, 0, 0, 0, 0, 8], 0)
        .pool(1, RICH, 0)
        .at(Step::Upkeep, 0)
        .start()
}

fn mark_land(g: &mut Game, tomb: CardIdx, land: CardIdx) {
    let t = g.tgt(land);
    activate(g, tomb, &[t]);
    resolve(g, &[]);
    assert!(is_swamp(g, land) && g.counters_on(land, mire()) == 1, "{}", log(g));
}

#[test]
fn cyclopean_tomb_makes_a_land_a_swamp_while_it_has_the_counter() {
    // ruling: 853f6a05
    // ruling: 675a8a62
    let mut g = tomb(&["Cyclopean Tomb"], &["Tundra", "Swamp", "Grizzly Bears", "Plains"], &["Forest"], &["Disenchant", "Armageddon"]);
    let t = bf(&g, 0, "Cyclopean Tomb");
    let [tundra, plains, swamp] = ["Tundra", "Plains", "Swamp"].map(|n| bf(&g, 1, n));
    let forest = bf(&g, 0, "Forest");
    g.choose(Choice::Ability(t, engine::db::AbilitySlot::Activated(0)));
    g.drive_until(|g| g.kind() == Some(DecisionKind::Target));
    let mut want = vec![g.tgt(forest), g.tgt(tundra), g.tgt(plains)];
    let mut got = g.offered();
    want.sort_by_key(|c| format!("{c:?}"));
    got.sort_by_key(|c| format!("{c:?}"));
    assert_eq!(got, want, "non-Swamp lands only, not {swamp:?}");
    let x = g.tgt(tundra);
    g.choose(x);
    until_priority(&mut g, &[]);
    resolve(&mut g, &[]);
    assert!(is_swamp(&g, tundra) && tapped(&g, t));
    for n in ["Plains", "Island"] {
        assert!(!g.has_subtype(tundra, db().subtype_id(n).unwrap()), "CR 305.7: only a Swamp");
    }
    assert_eq!(g.types_of(tundra), types::LAND);
    assert_eq!(g.supertypes_of(tundra), 0, "no supertype is added");
    // It doesn't end with the Tomb.
    g.pass();
    let x = g.tgt(t);
    cast(&mut g, 1, "Disenchant", &[x]);
    resolve(&mut g, &[]);
    assert_eq!(in_gy(&g, 0, "Cyclopean Tomb"), 1);
    assert!(is_swamp(&g, tundra));
    // At its controller's next upkeep the counter goes and the land is itself.
    to_turn_of(&mut g, 1);
    assert!(is_swamp(&g, tundra));
    to_my_upkeep(&mut g);
    assert_eq!(g.stack().len(), 1, "{}", log(&g));
    resolve(&mut g, &[]);
    assert_eq!(g.counters_on(tundra, mire()), 0);
    assert!(!is_swamp(&g, tundra) && g.has_subtype(tundra, db().subtype_id("Island").unwrap()));
}

#[test]
fn cyclopean_tomb_works_only_in_its_controllers_upkeep() {
    let mut g = tomb(&["Cyclopean Tomb"], &["Plains"], &[], &[]);
    let t = bf(&g, 0, "Cyclopean Tomb");
    let ab = Choice::Ability(t, engine::db::AbilitySlot::Activated(0));
    assert!(g.has_option(ab));
    pass_to(&mut g, |g| g.turn().step == Step::Main1 && at_priority(g));
    assert!(!g.has_option(ab));
    let g = scen().battlefield(0, &["Cyclopean Tomb"]).battlefield(1, &["Plains"]).pool(0, RICH, 0).at(Step::Upkeep, 1).start();
    assert!(!g.has_option(Choice::Ability(bf(&g, 0, "Cyclopean Tomb"), engine::db::AbilitySlot::Activated(0))));
}

#[test]
fn cyclopean_tomb_unmarks_one_land_each_upkeep_for_the_rest_of_the_game() {
    // ruling: 9014a932
    let mut g = tomb(&["Cyclopean Tomb", "Cyclopean Tomb"], &["Plains", "Island", "Mountain", "Mox Ruby", "Mox Sapphire"], &["Sol Ring"], &["Shatter"]);
    let tombs: Vec<CardIdx> = g.permanents_of(0).filter(|&c| g.name(c) == "Cyclopean Tomb").collect();
    let [plains, island, mountain] = ["Plains", "Island", "Mountain"].map(|n| bf(&g, 1, n));
    mark_land(&mut g, tombs[0], plains);
    mark_land(&mut g, tombs[1], mountain);
    to_turn_of(&mut g, 1);
    to_my_upkeep(&mut g);
    mark_land(&mut g, tombs[0], island);
    g.pass();
    let x = g.tgt(tombs[0]);
    cast(&mut g, 1, "Shatter", &[x]);
    resolve(&mut g, &[]);
    to_turn_of(&mut g, 1);
    for (n, left) in [(2, island), (1, plains)] {
        to_my_upkeep(&mut g);
        assert_eq!(g.stack().len(), 1, "triggers each upkeep");
        g.drive_until(|g| g.kind() == Some(DecisionKind::ChoosePermanent) || g.stack().is_empty());
        if n == 2 {
            // Its own two lands, not the other Tomb's: a real choice.
            let mut o = g.offered();
            o.sort_by_key(|c| format!("{c:?}"));
            let mut w = vec![Choice::Card(plains), Choice::Card(island)];
            w.sort_by_key(|c| format!("{c:?}"));
            assert_eq!(o, w);
            g.choose(Choice::Card(left));
        }
        until_priority(&mut g, &[]);
        assert!(!is_swamp(&g, left), "{}", log(&g));
        assert!(is_swamp(&g, mountain), "another Tomb's");
        to_turn_of(&mut g, 1);
    }
    // For the rest of the game: it triggers with nothing left to do.
    to_my_upkeep(&mut g);
    assert_eq!(g.stack().len(), 1);
    resolve(&mut g, &[]);
    assert!(is_swamp(&g, mountain) && g.counters_on(mountain, mire()) == 1);
}

#[test]
fn a_land_that_left_is_a_new_object_the_tomb_never_marked() {
    // CR 400.7: the counter, the effect and the record go with the land.
    let mut g = tomb(&["Cyclopean Tomb"], &["Plains"], &["Forest"], &[]);
    let t = bf(&g, 0, "Cyclopean Tomb");
    let plains = bf(&g, 1, "Plains");
    mark_land(&mut g, t, plains);
    assert_eq!(g.marks_of(plains).len(), 1);
    g.move_to(plains, Zone::Hand);
    g.move_to(plains, Zone::Battlefield);
    assert!(g.marks_of(plains).is_empty() && g.effects().is_empty() && !is_swamp(&g, plains));
}

#[test]
fn cyclopean_tomb_and_kormus_bell() {
    // CR 613.8: the land is a Swamp before "all Swamps are 1/1 black
    // creatures" looks; the Tomb can be older or newer.
    let mut g = tomb(&["Cyclopean Tomb", "Kormus Bell"], &["Tundra"], &[], &[]);
    let t = bf(&g, 0, "Cyclopean Tomb");
    let tundra = bf(&g, 1, "Tundra");
    assert!(!g.is_creature(tundra));
    mark_land(&mut g, t, tundra);
    assert!(g.is_creature(tundra) && g.pt(tundra) == (1, 1) && g.colors_of(tundra) == B);
}

// ---- text changes (CR 612, 613.1c): Magical Hack and Sleight of Mind -------

/// The words of a text change, by their first letters as W U B R G and P I S M
/// F: `from` becomes `to`.
fn words(from: char, to: char) -> Choice {
    let k = |c: char| "WUBRG".find(c).or_else(|| "PISMF".find(c)).unwrap() as u8;
    Choice::Number(5 * k(from) + k(to))
}

/// P0 has the spells in hand, all the mana they need and priority.
pub(super) fn texts(mine: &[&str], theirs: &[&str], hand: &[&str]) -> Game {
    scen().battlefield(0, mine).battlefield(1, theirs).hand(0, hand).pool(0, RICH, 0).start()
}

/// P0 casts Magical Hack (land types) or Sleight of Mind at `on`, and only it resolves.
pub(super) fn change(g: &mut Game, on: CardIdx, from: char, to: char) {
    let name = if "PISMF".contains(from) { "Magical Hack" } else { "Sleight of Mind" };
    let t = g.tgt(on);
    cast(g, 0, name, &[t]);
    resolve_top(g, &[words(from, to)]);
}

pub(super) fn is_type(g: &Game, c: CardIdx, t: &str) -> bool {
    g.has_subtype(c, db().subtype_id(t).unwrap())
}

#[test]
// ruling: 04b180a6
fn hack_and_sleight_choose_two_different_words_as_they_resolve() {
    // ruling: 93586141
    // ruling: 6ca8d88b
    for name in ["Magical Hack", "Sleight of Mind"] {
        let mut g = texts(&["Forest"], &[], &[name]);
        let t = g.tgt(bf(&g, 0, "Forest"));
        cast(&mut g, 0, name, &[t]);
        assert!(at_priority(&g), "no word was asked for as it was cast");
        g.drive_until(|g| g.kind() == Some(DecisionKind::ChooseColor));
        let got = g.offered();
        assert_eq!(got.len(), 20, "each word with each other one: {}", opts(&g));
        assert!((0..5).all(|k| !got.contains(&Choice::Number(6 * k))), "never by itself");
    }
}

#[test]
fn a_hacked_land_taps_for_the_new_types_mana_and_keeps_its_name() {
    // ruling: 66e58493
    // ruling: 6bb1a554
    let mut g = texts(&["Forest"], &[], &["Magical Hack"]);
    let f = bf(&g, 0, "Forest");
    change(&mut g, f, 'F', 'I');
    assert!(is_type(&g, f, "Island") && !is_type(&g, f, "Forest"));
    assert_eq!(g.name(f), "Forest");
    assert_eq!(super::cards_alpha_c::floated_pools(&g, f), vec![[10, 10, 10, 10, 10, 10]], "{}", log(&g));
}

#[test]
fn each_word_of_a_dual_land_is_replaced() {
    let mut g = texts(&["Tundra"], &[], &["Magical Hack"; 3]);
    let t = bf(&g, 0, "Tundra");
    change(&mut g, t, 'P', 'I');
    // "Land - Island Island": one type.
    assert!(is_type(&g, t, "Island") && !is_type(&g, t, "Plains"));
    // All instances of Island: the changed word and the printed one.
    change(&mut g, t, 'I', 'S');
    assert!(is_type(&g, t, "Swamp") && !is_type(&g, t, "Island") && !is_type(&g, t, "Plains"));
    // A word the text no longer has.
    change(&mut g, t, 'P', 'M');
    assert!(is_type(&g, t, "Swamp") && !is_type(&g, t, "Mountain"));
}

#[test]
fn hack_and_sleight_can_name_anything_with_or_without_the_words() {
    // ruling: d8caf582
    let mut g = texts(&["Grizzly Bears"], &["Sol Ring"], &["Magical Hack", "Sleight of Mind"]);
    let (b, s) = (bf(&g, 0, "Grizzly Bears"), bf(&g, 1, "Sol Ring"));
    change(&mut g, b, 'F', 'I');
    change(&mut g, s, 'G', 'W');
    assert_eq!((g.power(b), g.colors_of(b)), (2, G), "its colour is no word");
}

#[test]
fn landwalk_changes() {
    let mut g = texts(&["Bog Wraith"], &["Forest"], &["Magical Hack"]);
    let w = bf(&g, 0, "Bog Wraith");
    assert!(g.has_kw(w, Kw::Swampwalk));
    change(&mut g, w, 'S', 'F');
    assert!(!g.has_kw(w, Kw::Swampwalk) && g.has_kw(w, Kw::Forestwalk));
}

#[test]
fn protection_changes_and_a_name_does_not() {
    // ruling: e771836b
    // ruling: 3bcc80f3
    // ruling: 74d851f1
    let mut g = texts(&["Black Knight"], &[], &["Sleight of Mind", "Sleight of Mind", "Terror", "Swords to Plowshares", "Lightning Bolt"]);
    let k = bf(&g, 0, "Black Knight");
    change(&mut g, k, 'B', 'R');
    assert_eq!(g.name(k), "Black Knight");
    assert_eq!(g.colors_of(k), B);
    change(&mut g, k, 'W', 'R');
    assert_eq!(g.name(k), "Black Knight");
    let t = g.tgt(k);
    announce(&mut g, 0, "Swords to Plowshares");
    g.drive_until(|g| g.kind() == Some(DecisionKind::Target));
    assert!(g.has_option(t), "protection from red, not from white: {}", opts(&g));
    g.choose(t);
    until_priority(&mut g, &[]);
    announce(&mut g, 0, "Lightning Bolt");
    g.drive_until(|g| g.kind() == Some(DecisionKind::Target));
    assert!(!g.has_option(t), "{}", opts(&g));
}

#[test]
fn a_nonblack_filter_changes() {
    // Terror on the stack made "nonwhite": it has no such target any more, or
    // the one it has is legal still.
    // ruling: 67b62ef1
    let mut g = texts(&[], &["Savannah Lions", "Grizzly Bears"], &["Terror", "Terror", "Sleight of Mind", "Sleight of Mind"]);
    let (l, b) = (bf(&g, 1, "Savannah Lions"), bf(&g, 1, "Grizzly Bears"));
    for c in [l, b] {
        let t = g.tgt(c);
        cast(&mut g, 0, "Terror", &[t]);
        let terror = on_stack(&g, "Terror");
        change(&mut g, terror, 'B', 'W');
        resolve(&mut g, &[]);
    }
    assert_eq!(g.obj(l).zone, Zone::Battlefield, "an illegal target: white (CR 608.2b)\n{}", log(&g));
    assert_eq!(g.obj(b).zone, Zone::Graveyard);
}

#[test]
fn a_changed_permanent_spell_keeps_the_change_on_the_battlefield() {
    // ruling: 374f6dc8
    let mut g = texts(&["Swamp"], &["Grizzly Bears"], &["Bad Moon", "Sleight of Mind"]);
    cast(&mut g, 0, "Bad Moon", &[]);
    let m = on_stack(&g, "Bad Moon");
    change(&mut g, m, 'B', 'G');
    resolve(&mut g, &[]);
    let b = bf(&g, 1, "Grizzly Bears");
    assert_eq!((g.power(b), g.toughness(b)), (3, 3), "green creatures get +1/+1\n{}", log(&g));
}

#[test]
fn the_text_of_a_static_ability_changes_what_it_affects_at_once() {
    let mut g = texts(&["Crusade", "Savannah Lions"], &["Grizzly Bears"], &["Sleight of Mind", "Sleight of Mind"]);
    let (c, l, b) = (bf(&g, 0, "Crusade"), bf(&g, 0, "Savannah Lions"), bf(&g, 1, "Grizzly Bears"));
    assert_eq!((g.power(l), g.power(b)), (3, 2));
    change(&mut g, c, 'W', 'G');
    assert_eq!((g.power(l), g.power(b)), (2, 3));
    // Each in timestamp order (CR 613.7): green is what it says now.
    change(&mut g, c, 'G', 'W');
    assert_eq!((g.power(l), g.power(b)), (3, 2));
}

#[test]
fn only_printed_and_copied_text_changes() {
    // ruling: 873bc15c
    // Evil Presence makes the land a Swamp: that isn't its text. And Goblin
    // King gives mountainwalk: the Goblin's text has none.
    let mut g = texts(&["Mons's Goblin Raiders", "Goblin King"], &["Forest"], &["Evil Presence", "Magical Hack", "Magical Hack", "Magical Hack", "Magical Hack"]);
    let f = bf(&g, 1, "Forest");
    let t = g.tgt(f);
    cast(&mut g, 0, "Evil Presence", &[t]);
    resolve(&mut g, &[]);
    change(&mut g, f, 'S', 'I');
    assert!(is_type(&g, f, "Swamp") && !is_type(&g, f, "Island"), "{}", log(&g));
    // Its printed Forest changed, unseen while it's a Swamp.
    change(&mut g, f, 'F', 'P');
    assert!(is_type(&g, f, "Swamp") && !is_type(&g, f, "Plains"));
    g.move_to(bf(&g, 0, "Evil Presence"), Zone::Graveyard);
    assert!(is_type(&g, f, "Plains") && !is_type(&g, f, "Swamp") && !is_type(&g, f, "Forest"));
    let (r, k) = (bf(&g, 0, "Mons's Goblin Raiders"), bf(&g, 0, "Goblin King"));
    change(&mut g, r, 'M', 'F');
    assert!(g.has_kw(r, Kw::Mountainwalk) && !g.has_kw(r, Kw::Forestwalk));
    change(&mut g, k, 'M', 'F');
    assert!(!g.has_kw(r, Kw::Mountainwalk) && g.has_kw(r, Kw::Forestwalk));
}

#[test]
fn evil_presence_hacked_changes_the_land_it_enchants() {
    let mut g = texts(&[], &["Forest"], &["Evil Presence", "Magical Hack"]);
    let f = bf(&g, 1, "Forest");
    let t = g.tgt(f);
    cast(&mut g, 0, "Evil Presence", &[t]);
    resolve(&mut g, &[]);
    let e = bf(&g, 0, "Evil Presence");
    change(&mut g, e, 'S', 'P');
    assert!(is_type(&g, f, "Plains") && !is_type(&g, f, "Swamp") && !is_type(&g, f, "Forest"));
}

#[test]
fn a_changed_object_that_moves_has_its_printed_text_again() {
    let mut g = texts(&["Bog Wraith"], &[], &["Magical Hack"]);
    let w = bf(&g, 0, "Bog Wraith");
    change(&mut g, w, 'S', 'F');
    g.move_to(w, Zone::Hand);
    g.move_to(w, Zone::Battlefield);
    assert!(g.has_kw(w, Kw::Swampwalk) && !g.has_kw(w, Kw::Forestwalk), "a new object (CR 400.7)");
}

#[test]
fn cr_707_2_a_copy_has_the_printed_text_and_a_changed_copy_changes_with_it() {
    // ruling: 58f54843
    let mut g = texts(&["Bog Wraith", "Shanodin Dryads"], &[], &["Magical Hack", "Magical Hack", "Vesuvan Doppelganger"]);
    let (w, dry) = (bf(&g, 0, "Bog Wraith"), bf(&g, 0, "Shanodin Dryads"));
    change(&mut g, w, 'S', 'F');
    cast(&mut g, 0, "Vesuvan Doppelganger", &[]);
    let d = on_stack(&g, "Vesuvan Doppelganger");
    resolve(&mut g, &[Choice::Card(w)]);
    assert!(g.has_kw(d, Kw::Swampwalk) && !g.has_kw(d, Kw::Forestwalk), "the copiable values are the printed ones\n{}", log(&g));
    // The Doppelganger's own change reaches the text it has after it copies
    // another creature.
    change(&mut g, d, 'F', 'M');
    assert!(g.has_kw(d, Kw::Swampwalk));
    to_my_upkeep(&mut g);
    let t = g.tgt(dry);
    until_priority(&mut g, &[t]);
    resolve(&mut g, &[Choice::Yes]);
    assert_eq!(g.name(d), "Shanodin Dryads", "{}", log(&g));
    assert!(g.has_kw(d, Kw::Mountainwalk) && !g.has_kw(d, Kw::Forestwalk), "{}", log(&g));
    assert!(g.has_kw(dry, Kw::Forestwalk));
}

#[test]
fn fork_does_not_copy_a_text_change() {
    // ruling: 47de86df
    let mut g = texts(&[], &["Black Knight", "Savannah Lions"], &["Terror", "Sleight of Mind", "Fork"]);
    let (k, l) = (bf(&g, 1, "Black Knight"), bf(&g, 1, "Savannah Lions"));
    let t = g.tgt(l);
    cast(&mut g, 0, "Terror", &[t]);
    let terror = on_stack(&g, "Terror");
    change(&mut g, terror, 'B', 'W');
    let t = g.tgt(terror);
    cast(&mut g, 0, "Fork", &[t]);
    // The copy destroys nonblack creatures: the Lions and never the Knight.
    let offers_knight = std::cell::Cell::new(false);
    for _ in 0..100 {
        if at_priority(&g) && g.stack().iter().all(|s| !matches!(s.kind, engine::game::StackKind::Spell { card } if g.name(card) == "Fork")) {
            break;
        }
        if g.kind() == Some(DecisionKind::Target) && g.has_option(g.tgt(k)) {
            offers_knight.set(true);
        }
        let c = if at_priority(&g) { Choice::Pass } else { g.pending_decision().unwrap().options[0].choice };
        g.choose(c);
    }
    assert!(!offers_knight.get(), "{}", log(&g));
    resolve_top(&mut g, &[]);
    assert_eq!(g.obj(l).zone, Zone::Graveyard, "the copy says nonblack\n{}", log(&g));
}

#[test]
fn an_ability_on_the_stack_keeps_the_text_it_had() {
    // Northern Paladin: "{W}{W}, {T}: Destroy target black permanent." (CR 113.7a)
    let mut g = texts(&["Northern Paladin"], &["Scathe Zombies", "Grizzly Bears"], &["Sleight of Mind"]);
    let (p, z, b) = (bf(&g, 0, "Northern Paladin"), bf(&g, 1, "Scathe Zombies"), bf(&g, 1, "Grizzly Bears"));
    let mut h = g.clone();
    let t = g.tgt(z);
    activate(&mut g, p, &[t]);
    change(&mut g, p, 'B', 'G');
    resolve(&mut g, &[]);
    assert_eq!(g.obj(z).zone, Zone::Graveyard, "{}", log(&g));
    // Changed before, it names green permanents.
    change(&mut h, p, 'B', 'G');
    let t = h.tgt(b);
    activate(&mut h, p, &[t]);
    resolve(&mut h, &[]);
    assert_eq!(h.obj(b).zone, Zone::Graveyard, "{}", log(&h));
}

#[test]
fn conversion_and_kormus_bell_read_their_changed_text() {
    let mut g = texts(&["Conversion"], &["Forest", "Mountain"], &["Magical Hack", "Magical Hack"]);
    let (c, f, m) = (bf(&g, 0, "Conversion"), bf(&g, 1, "Forest"), bf(&g, 1, "Mountain"));
    assert!(is_type(&g, m, "Plains"));
    change(&mut g, c, 'M', 'F');
    assert!(is_type(&g, m, "Mountain") && is_type(&g, f, "Plains"), "All Forests are Plains\n{}", log(&g));
    change(&mut g, c, 'P', 'S');
    assert!(is_type(&g, f, "Swamp") && !is_type(&g, f, "Plains"));

    let mut g = texts(&["Kormus Bell"], &["Forest", "Swamp"], &["Magical Hack", "Sleight of Mind"]);
    let (k, f, s) = (bf(&g, 0, "Kormus Bell"), bf(&g, 1, "Forest"), bf(&g, 1, "Swamp"));
    assert!(g.is_type(s, types::CREATURE) && g.colors_of(s) == B);
    change(&mut g, k, 'S', 'F');
    change(&mut g, k, 'B', 'U');
    assert!(g.is_type(f, types::CREATURE) && g.colors_of(f) == U && !g.is_type(s, types::CREATURE), "{}", log(&g));
}

#[test]
fn cr_613_1c_a_hacked_land_is_what_a_layer_four_effect_reads() {
    // A Forest hacked into a Mountain: Conversion makes it a Plains.
    let mut g = texts(&["Conversion"], &["Forest"], &["Magical Hack"]);
    let f = bf(&g, 1, "Forest");
    change(&mut g, f, 'F', 'M');
    assert!(is_type(&g, f, "Plains") && !is_type(&g, f, "Mountain"), "{}", log(&g));
}

#[test]
fn gaeas_liege_counts_and_makes_the_changed_type() {
    let mut g = texts(&["Gaea's Liege", "Island", "Island", "Forest"], &["Mountain"], &["Magical Hack"]);
    let (l, m) = (bf(&g, 0, "Gaea's Liege"), bf(&g, 1, "Mountain"));
    assert_eq!(g.power(l), 1);
    change(&mut g, l, 'F', 'I');
    assert_eq!(g.power(l), 2);
    let t = g.tgt(m);
    activate(&mut g, l, &[t]);
    resolve(&mut g, &[]);
    assert!(is_type(&g, m, "Island") && !is_type(&g, m, "Forest"), "{}", log(&g));
}

#[test]
fn a_ward_changed_protects_from_the_other_color_and_stays() {
    let mut g = texts(&["Grizzly Bears"], &[], &["White Ward", "Sleight of Mind", "Purelace", "Lightning Bolt"]);
    let b = bf(&g, 0, "Grizzly Bears");
    let t = g.tgt(b);
    cast(&mut g, 0, "White Ward", &[t]);
    resolve(&mut g, &[]);
    let w = bf(&g, 0, "White Ward");
    change(&mut g, w, 'W', 'R');
    resolve(&mut g, &[]);
    assert_eq!(g.obj(w).zone, Zone::Battlefield);
    announce(&mut g, 0, "Lightning Bolt");
    g.drive_until(|g| g.kind() == Some(DecisionKind::Target));
    assert!(!g.has_option(g.tgt(b)), "{}", opts(&g));
}

#[test]
fn a_lace_changed_makes_the_other_color() {
    let mut g = texts(&["Grizzly Bears"], &[], &["Chaoslace", "Sleight of Mind"]);
    let b = bf(&g, 0, "Grizzly Bears");
    let t = g.tgt(b);
    cast(&mut g, 0, "Chaoslace", &[t]);
    let c = on_stack(&g, "Chaoslace");
    change(&mut g, c, 'R', 'W');
    resolve(&mut g, &[]);
    assert_eq!(g.colors_of(b), W, "{}", log(&g));
}

#[test]
fn gloom_changed_taxes_the_other_color() {
    // "White spells cost {3} more to cast."
    let mut g = scen().battlefield(0, &["Gloom"]).hand(0, &["Sleight of Mind", "Savannah Lions", "Grizzly Bears"]).pool(0, [1, 1, 0, 0, 1, 0], 0).start();
    let gl = bf(&g, 0, "Gloom");
    assert!(!super::cards_alpha_c::can_cast(&g, 0, "Savannah Lions") && super::cards_alpha_c::can_cast(&g, 0, "Grizzly Bears"));
    change(&mut g, gl, 'W', 'G');
    assert!(super::cards_alpha_c::can_cast(&g, 0, "Savannah Lions") && !super::cards_alpha_c::can_cast(&g, 0, "Grizzly Bears"), "{}", opts(&g));
}

#[test]
fn a_mana_costs_symbols_are_no_words() {
    let mut g = texts(&["Frozen Shade"], &[], &["Sleight of Mind"]);
    let s = bf(&g, 0, "Frozen Shade");
    change(&mut g, s, 'B', 'R');
    activate(&mut g, s, &[]);
    assert_eq!(super::cards_alpha_c::pool(&g, 0)[2], 9, "{{B}}, not {{R}}");
}

#[test]
fn cyclopean_tomb_hacked_marks_another_type() {
    // "put a mire counter on target non-Swamp land. That land is a Swamp ..."
    let mut g = scen()
        .battlefield(0, &["Cyclopean Tomb"])
        .battlefield(1, &["Forest", "Swamp"])
        .hand(0, &["Magical Hack"])
        .pool(0, RICH, 0)
        .at(Step::Upkeep, 0)
        .start();
    let t = bf(&g, 0, "Cyclopean Tomb");
    change(&mut g, t, 'S', 'F');
    let s = bf(&g, 1, "Swamp");
    let f = g.tgt(bf(&g, 1, "Forest"));
    assert!(g.has_option(Choice::Ability(t, engine::db::AbilitySlot::Activated(0))), "{}", opts(&g));
    g.choose(Choice::Ability(t, engine::db::AbilitySlot::Activated(0)));
    g.drive_until(|g| g.kind() == Some(DecisionKind::Target) || at_priority(g));
    if !at_priority(&g) {
        assert!(!g.has_option(f), "{}", opts(&g));
        g.choose(g.tgt(s));
        until_priority(&mut g, &[]);
    }
    resolve(&mut g, &[]);
    assert!(is_type(&g, s, "Forest") && !is_type(&g, s, "Swamp"), "{}", log(&g));
}

#[test]
fn cr_609_4a_sunglasses_with_other_colors_each_apply() {
    // "You may spend white mana as though it were red mana."
    let start = || scen().battlefield(0, &["Sunglasses of Urza", "Sunglasses of Urza"]).hand(0, &["Sleight of Mind", "Sleight of Mind", "Lightning Bolt", "Savannah Lions"]).pool(0, [0, 2, 1, 0, 0, 0], 0).start();
    let bolt = |g: &Game| super::cards_alpha_c::can_cast(g, 0, "Lightning Bolt");
    let mut g = start();
    let pair: Vec<CardIdx> = g.permanents_of(0).collect();
    assert!(!bolt(&g));
    // One says black as though red: the other still white as though red.
    let mut h = g.clone();
    change(&mut h, pair[0], 'W', 'B');
    assert!(bolt(&h), "{}", opts(&h));
    assert!(!super::cards_alpha_c::can_cast(&h, 0, "Savannah Lions"));
    cast(&mut h, 0, "Lightning Bolt", &[player(1)]);
    assert_eq!(super::cards_alpha_c::pool(&h, 0), [0, 1, 0, 0, 0, 0], "either pays; the pool is empty but for the blue\n{}", log(&h));
    // One says white as though red; the other, by two changes, black as though
    // white: the black mana is white for the first (609.4a).
    change(&mut g, pair[1], 'R', 'W');
    assert!(!bolt(&g));
    change(&mut g, pair[1], 'W', 'B');
    // ("black as though black": both its words were white by then.)
    assert!(!bolt(&g) && !super::cards_alpha_c::can_cast(&g, 0, "Savannah Lions"), "{}", opts(&g));
    let mut g = scen().battlefield(0, &["Sunglasses of Urza", "Sunglasses of Urza"]).hand(0, &["Sleight of Mind", "Sleight of Mind", "Lightning Bolt", "Savannah Lions"]).pool(0, [0, 2, 1, 0, 0, 0], 0).start();
    let pair: Vec<CardIdx> = g.permanents_of(0).collect();
    change(&mut g, pair[1], 'W', 'B');
    change(&mut g, pair[1], 'R', 'W');
    assert!(super::cards_alpha_c::can_cast(&g, 0, "Savannah Lions") && bolt(&g), "{}", opts(&g));
}

#[test]
fn every_kind_of_word_a_spell_or_permanent_reads_changes() {
    // Sea Serpent: "can't attack unless defending player controls an Island.
    // When you control no Islands, sacrifice this creature."
    let mut g = texts(&["Sea Serpent", "Island", "Forest"], &["Forest"], &["Magical Hack"]);
    let s = bf(&g, 0, "Sea Serpent");
    change(&mut g, s, 'I', 'F');
    g.move_to(bf(&g, 0, "Island"), Zone::Graveyard);
    resolve(&mut g, &[]);
    assert_eq!(on_bf(&g, 0, "Sea Serpent"), 1, "a Forest is there\n{}", log(&g));
    pass_to(&mut g, |g| g.kind() == Some(DecisionKind::DeclareAttackers) || g.turn().active == 1);
    assert_eq!(g.turn().active, 0, "it may attack: the defending player controls a Forest\n{}", log(&g));
    // Tsunami: "Destroy all Islands."
    let mut g = texts(&["Island"], &["Plains"], &["Tsunami", "Magical Hack"]);
    cast(&mut g, 0, "Tsunami", &[]);
    let t = on_stack(&g, "Tsunami");
    change(&mut g, t, 'I', 'P');
    resolve(&mut g, &[]);
    assert_eq!((on_bf(&g, 0, "Island"), on_bf(&g, 1, "Plains")), (1, 0));
    // Iron Star: "Whenever a player casts a red spell, you may pay {1}. If you
    // do, you gain 1 life."
    let mut g = texts(&["Iron Star"], &[], &["Sleight of Mind", "Savannah Lions", "Lightning Bolt"]);
    let i = bf(&g, 0, "Iron Star");
    change(&mut g, i, 'R', 'W');
    cast(&mut g, 0, "Savannah Lions", &[]);
    assert_eq!(g.stack().len(), 2, "{}", log(&g));
    resolve(&mut g, &[Choice::Yes]);
    assert_eq!(life(&g)[0], 21);
    cast(&mut g, 0, "Lightning Bolt", &[player(1)]);
    assert_eq!(g.stack().len(), 1);
    // Nightmare: "Nightmare's power and toughness are each equal to the number
    // of Swamps you control."
    let mut g = texts(&["Nightmare", "Swamp", "Forest", "Forest"], &[], &["Magical Hack"]);
    let n = bf(&g, 0, "Nightmare");
    assert_eq!(g.pt(n), (1, 1));
    change(&mut g, n, 'S', 'F');
    assert_eq!(g.pt(n), (2, 2));
}

// ---- Word of Command (CR 724.2, 724.4-724.7) --------------------------------

/// P0 casts Word of Command on P1 in P0's main phase (or P1's, `turn` 1); it
/// resolves up to the choice of the card.
fn command(mine: &[&str], theirs: &[&str], hand0: &[&str], hand1: &[&str], turn: u8, pool1: [u8; 6]) -> Game {
    let mut h = vec!["Word of Command"];
    h.extend(hand0);
    let mut g = scen().at(Step::Main1, turn).battlefield(0, mine).battlefield(1, theirs).hand(0, &h).hand(1, hand1).pool(0, RICH, 0).pool(1, pool1, 0).start();
    if turn == 1 {
        g.pass();
    }
    cast(&mut g, 0, "Word of Command", &[player(1)]);
    while at_priority(&g) {
        g.pass();
    }
    g
}

fn hand_card(g: &Game, p: u8, name: &str) -> CardIdx {
    *g.player(p).hand.iter().find(|&&c| g.name(c) == name).unwrap_or_else(|| panic!("no {name} in P{p}'s hand\n{}", log(g)))
}

/// Is P1's permanent `name` tapped?
fn tap1(g: &Game, name: &str) -> bool {
    tapped(g, bf(g, 1, name))
}

/// Choose `name` for the player to play.
fn order(g: &mut Game, name: &str) {
    assert_eq!(g.kind(), Some(DecisionKind::ChooseDiscard), "{}", opts(g));
    assert_eq!(g.to_move(), Some(0));
    let c = hand_card(g, 1, name);
    g.choose(Choice::Card(c));
}

/// P0 decides for P1 now.
fn decides_for_them(g: &Game) -> bool {
    g.pending_decision().is_some_and(|d| d.player == 1) && g.to_move() == Some(0)
}

/// Every decision of the cast answered by `pick`, else its first option.
fn run_order(g: &mut Game, pick: &[Choice]) {
    let mut left = pick;
    for _ in 0..60 {
        if at_priority(g) || g.is_over() {
            assert!(left.is_empty(), "unused {left:?}: {}\n{}", opts(g), log(g));
            return;
        }
        assert!(decides_for_them(g), "P0 controls P1 while P1 plays the card: {}\n{}", opts(g), log(g));
        let c = match left.first() {
            Some(&c) if g.has_option(c) => {
                left = &left[1..];
                c
            }
            _ => g.pending_decision().unwrap().options[0].choice,
        };
        g.choose(c);
    }
    panic!("the order doesn't end\n{}\n{}", opts(g), log(g));
}

#[test]
// ruling: 7d121d4d
// ruling: ab53cd70
// ruling: bfca2021
// ruling: e00907e6
fn word_of_command_makes_the_opponent_cast_a_chosen_card_with_chosen_lands() {
    let mut g = command(&["Grizzly Bears"], &["Mountain", "Badlands", "Mox Ruby"], &[], &["Lightning Bolt", "Forest", "Air Elemental"], 0, [0; 6]);
    // The whole hand is seen, and any card may be named.
    assert_eq!(g.pending_decision().unwrap().options.len(), 3);
    order(&mut g, "Lightning Bolt");
    // The controller chooses the target and which land is tapped; the Mox is
    // no land.
    assert!(decides_for_them(&g));
    assert_eq!(g.kind(), Some(DecisionKind::Target));
    g.choose(player(1));
    assert_eq!(g.kind(), Some(DecisionKind::CastMana), "{}", log(&g));
    let (m, b, x) = (bf(&g, 1, "Mountain"), bf(&g, 1, "Badlands"), bf(&g, 1, "Mox Ruby"));
    assert!(g.has_option(Choice::Card(m)) && g.has_option(Choice::Card(b)) && !g.has_option(Choice::Card(x)), "{}", opts(&g));
    assert!(!g.has_option(Choice::Pass), "the Bolt is cast if able: it must be paid\n{}", opts(&g));
    g.choose(Choice::Card(b));
    // (Only its red pays; black would be left unspent.)
    while !at_priority(&g) {
        assert!(decides_for_them(&g));
        assert_ne!(g.kind(), Some(DecisionKind::CastMana), "nothing more may be tapped: {}", opts(&g));
        let c = g.pending_decision().unwrap().options[0].choice;
        g.choose(c);
    }
    assert!(tap1(&g, "Badlands") && !tap1(&g, "Mountain"), "{}", log(&g));
    assert_eq!(g.player(1).pool.total(), 0);
    let bolt = on_stack(&g, "Lightning Bolt");
    assert_eq!(g.obj(bolt).controller, 1, "its caster controls the spell (CR 724.3)");
    assert!(in_gy(&g, 0, "Word of Command") == 1);
    // Word of Command is gone: the opponent decides for themselves again.
    assert_eq!(g.decider_of(1), 1);
    resolve(&mut g, &[]);
    assert_eq!(life(&g)[1], 17);
}

#[test]
// ruling: e473ede9
// ruling: 5f754b97
fn word_of_command_names_only_cards_of_the_hand_and_the_command_can_be_answered() {
    let mut g = scen().battlefield(1, &["Mountain"]).hand(0, &["Word of Command"]).hand(1, &["Lightning Bolt"]).pool(0, RICH, 0).start();
    cast(&mut g, 0, "Word of Command", &[player(1)]);
    g.pass();
    // They may respond with the card itself.
    cast(&mut g, 1, "Lightning Bolt", &[player(0)]);
    resolve(&mut g, &[]);
    assert_eq!(life(&g)[0], 17, "{}", log(&g));
    assert!(in_gy(&g, 0, "Word of Command") == 1, "an empty hand: nothing to choose");
    assert!(g.controlled_by(1).is_none());
}

#[test]
// ruling: d53d7a2b
fn the_commanded_spell_can_be_countered_by_its_own_controller() {
    let mut g = command(&[], &["Mountain", "Island", "Island"], &[], &["Lightning Bolt", "Counterspell"], 0, [0; 6]);
    order(&mut g, "Lightning Bolt");
    run_order(&mut g, &[player(1)]);
    g.pass();
    let bolt = on_stack(&g, "Lightning Bolt");
    let t = g.tgt(bolt);
    cast(&mut g, 1, "Counterspell", &[t]);
    resolve(&mut g, &[]);
    assert_eq!(life(&g)[1], 20);
}

#[test]
// ruling: dd5739bd
fn word_of_command_plays_a_land_on_their_turn_once() {
    // Not on the caster's turn (CR 305.3).
    let mut g = command(&[], &[], &[], &["Forest"], 0, [0; 6]);
    order(&mut g, "Forest");
    assert!(at_priority(&g) && on_bf(&g, 1, "Forest") == 0, "{}", log(&g));
    // On theirs: their land of the turn, and then no other.
    let mut g = command(&[], &[], &["Word of Command"], &["Forest", "Island"], 1, [0; 6]);
    order(&mut g, "Forest");
    assert!(on_bf(&g, 1, "Forest") == 1, "{}", log(&g));
    assert_eq!(g.player(1).lands_played, 1);
    g.pass();
    cast(&mut g, 0, "Word of Command", &[player(1)]);
    while at_priority(&g) {
        g.pass();
    }
    order(&mut g, "Island");
    assert!(on_bf(&g, 1, "Island") == 0, "{}", log(&g));
}

#[test]
fn a_card_that_cant_be_played_stays_in_hand() {
    for (lands, name) in [(&["Forest"][..], "Lightning Bolt"), (&["Mountain"][..], "Terror"), (&["Swamp", "Swamp"][..], "Terror")] {
        // (No mana; the last: no target.)
        let mut g = command(&[], lands, &[], &[name], 0, [0; 6]);
        order(&mut g, name);
        assert!(at_priority(&g), "{}", opts(&g));
        assert_eq!(g.player(1).hand.len(), 1);
        assert!(!tap1(&g, lands[0]));
    }
}

#[test]
fn a_creature_or_sorcery_is_cast_during_the_resolution() {
    // CR 608.2g: its card type's timing is ignored.
    let mut g = command(&[], &["Forest", "Forest"], &[], &["Grizzly Bears"], 0, [0; 6]);
    order(&mut g, "Grizzly Bears");
    run_order(&mut g, &[]);
    resolve(&mut g, &[]);
    assert!(on_bf(&g, 1, "Grizzly Bears") == 1, "{}", log(&g));
}

#[test]
// ruling: c2020692
fn the_controller_sees_the_library_the_commanded_spell_searches() {
    let mut g = scen()
        .battlefield(1, &["Swamp", "Swamp"])
        .hand(0, &["Word of Command"])
        .hand(1, &["Demonic Tutor", "Plains"])
        .library(1, &["Serra Angel", "Wrath of God", "Plains"])
        .pool(0, RICH, 0)
        .start();
    cast(&mut g, 0, "Word of Command", &[player(1)]);
    while at_priority(&g) {
        g.pass();
    }
    order(&mut g, "Demonic Tutor");
    run_order(&mut g, &[]);
    // Between the two resolutions each decides for themselves.
    assert_eq!(g.decider_of(1), 1);
    g.pass();
    assert!(at_priority(&g) && g.to_move() == Some(1));
    g.pass();
    // While it resolves P0 searches for them, and sees the library.
    assert_eq!(g.kind(), Some(DecisionKind::SearchLibrary), "{}", opts(&g));
    assert!(decides_for_them(&g));
    let lib: Vec<CardIdx> = g.player(1).library.clone();
    for &c in &lib {
        assert!(g.knows(0, c), "CR 724.4: {}", g.name(c));
    }
    let plains = g.pending_decision().unwrap().options.iter().find(|o| matches!(o.choice, Choice::Def(d) if g.db().def(d).name == "Plains")).expect("the Plains").choice;
    g.choose(plains);
    assert!(at_priority(&g));
    assert_eq!(g.decider_of(1), 1);
    assert_eq!(g.player(1).hand.iter().filter(|&&c| g.name(c) == "Plains").count(), 2);
    for &c in &g.player(1).hand {
        assert!(g.knows(0, c));
    }
}

#[test]
// ruling: 2a2c7d76
fn the_controller_sees_what_they_draw_while_the_spell_resolves_and_nothing_after() {
    let mut g = command(&[], &["Island"], &[], &["Ancestral Recall"], 0, [0; 6]);
    order(&mut g, "Ancestral Recall");
    run_order(&mut g, &[player(1)]);
    resolve(&mut g, &[]);
    assert_eq!(g.player(1).hand.len(), 3);
    assert!(g.player(1).hand.iter().all(|&c| g.knows(0, c)), "{}", log(&g));
    to_turn_of(&mut g, 1);
    pass_to(&mut g, |g| g.turn().step == Step::Main1);
    assert_eq!(g.player(1).hand.iter().filter(|&&c| g.knows(0, c)).count(), 3, "the card drawn later is theirs alone");
}

#[test]
fn mana_in_the_pool_pays_and_no_land_is_tapped_for_nothing() {
    // Their own Dark Ritual's mana may be spent; nothing forces it to be.
    let mut g = command(&[], &["Mountain", "Forest"], &[], &["Lightning Bolt"], 0, [0, 0, 0, 1, 0, 0]);
    order(&mut g, "Lightning Bolt");
    g.choose(player(0));
    // The pool's red pays, or the Mountain's does and theirs goes on floating
    // (no land's mana is left unspent: not the Forest's).
    assert_eq!(g.kind(), Some(DecisionKind::CastMana));
    let (m, f) = (bf(&g, 1, "Mountain"), bf(&g, 1, "Forest"));
    assert!(g.has_option(Choice::Pass) && g.has_option(Choice::Card(m)) && !g.has_option(Choice::Card(f)), "{}", opts(&g));
    let mut h = g.clone();
    h.choose(Choice::Card(m));
    run_order(&mut h, &[]);
    assert_eq!((h.player(1).pool.amt, tap1(&h, "Mountain")), ([0, 0, 0, 1, 0, 0], true));
    g.choose(Choice::Pass);
    assert_eq!((g.player(1).pool.total(), tap1(&g, "Mountain")), (0, false));
}

#[test]
fn each_lands_own_mana_is_spent_and_a_triggered_abilitys_may_float() {
    // Wild Growth on the Island: {U}, and {G} from the Aura.
    let build = |hand1: &[&str], lands: &[&str]| {
        let mut g = scen().battlefield(0, &["Grizzly Bears"]).battlefield(1, lands).attached(1, "Wild Growth", 1, "Island").hand(0, &["Word of Command"]).hand(1, hand1).pool(0, RICH, 0).start();
        cast(&mut g, 0, "Word of Command", &[player(1)]);
        while at_priority(&g) {
            g.pass();
        }
        g
    };
    // {G}: the Island's blue would not be spent, so the card can't be played.
    let mut g = build(&["Giant Growth"], &["Island"]);
    order(&mut g, "Giant Growth");
    assert!(at_priority(&g) && g.player(1).hand.len() == 1, "{}\n{}", opts(&g), log(&g));
    // {U}: it can, and the green floats.
    let mut g = build(&["Ancestral Recall"], &["Island"]);
    order(&mut g, "Ancestral Recall");
    run_order(&mut g, &[player(1)]);
    assert_eq!(g.player(1).pool.amt, [0, 0, 0, 0, 1, 0], "{}", log(&g));
    // {1}{G}: both are spent.
    let mut g = build(&["Grizzly Bears"], &["Island"]);
    order(&mut g, "Grizzly Bears");
    run_order(&mut g, &[]);
    assert_eq!(g.player(1).pool.total(), 0);
    // {X}{G}... X is at least 1 (the blue), at most 1.
    let mut g = build(&["Hurricane"], &["Island"]);
    order(&mut g, "Hurricane");
    run_order(&mut g, &[]);
    assert_eq!(g.stack().last().unwrap_or_else(|| panic!("not cast\n{}", log(&g))).x, 1, "{}", log(&g));
}

#[test]
fn under_mana_flare_one_land_pays_two_and_its_second_mana_may_float() {
    let mut g = command(&["Mana Flare"], &["Forest", "Mountain"], &[], &["Grizzly Bears", "Lightning Bolt"], 0, [0; 6]);
    let mut h = g.clone();
    order(&mut h, "Lightning Bolt");
    run_order(&mut h, &[player(0)]);
    assert_eq!(h.player(1).pool.amt, [0, 0, 0, 1, 0, 0], "{}", log(&h));
    order(&mut g, "Grizzly Bears");
    assert_eq!(g.kind(), Some(DecisionKind::CastMana));
    let (f, m) = (bf(&g, 1, "Forest"), bf(&g, 1, "Mountain"));
    g.choose(Choice::Card(f));
    // {G}{G} covers it; the Mountain too may be tapped, a red of it spent.
    let mut h = g.clone();
    assert!(g.has_option(Choice::Pass) && g.has_option(Choice::Card(m)), "{}", opts(&g));
    g.choose(Choice::Pass);
    run_order(&mut g, &[]);
    assert_eq!(g.player(1).pool.total(), 0);
    h.choose(Choice::Card(m));
    run_order(&mut h, &[]);
    assert_eq!(h.player(1).pool.amt, [0, 0, 0, 1, 1, 0], "{}", log(&h));
}

#[test]
fn x_is_the_controllers_choice_and_no_more_than_the_lands_pay() {
    let mut g = command(&[], &["Mountain", "Mountain", "Forest", "Sol Ring"], &[], &["Fireball"], 0, [0; 6]);
    order(&mut g, "Fireball");
    assert!(decides_for_them(&g));
    let n = |k: u8| Choice::Number(k);
    assert!(g.has_option(n(0)) && g.has_option(n(2)) && !g.has_option(n(3)), "Sol Ring is no land: {}", opts(&g));
    g.choose(n(1));
    run_order(&mut g, &[player(1)]);
    resolve(&mut g, &[]);
    assert_eq!(life(&g)[1], 19);
}

#[test]
fn an_additional_cost_is_paid_with_the_players_permanents() {
    // CR 724.5a. Sacrifice: "As an additional cost ..., sacrifice a creature."
    let mut g = command(&["Serra Angel"], &["Swamp", "Grizzly Bears", "Air Elemental"], &[], &["Sacrifice"], 0, [0; 6]);
    order(&mut g, "Sacrifice");
    let angel = bf(&g, 1, "Air Elemental");
    run_order(&mut g, &[Choice::Card(angel)]);
    assert!(on_bf(&g, 1, "Air Elemental") == 0 && on_bf(&g, 1, "Grizzly Bears") == 1 && on_bf(&g, 0, "Serra Angel") == 1, "{}", log(&g));
}

#[test]
fn a_commanded_copy_creature_chooses_as_the_controller_likes() {
    // "You control the player while that spell is resolving": Clone's choice as
    // it enters.
    let mut g = command(&["Serra Angel"], &["Island", "Island", "Island", "Island", "Grizzly Bears"], &[], &["Clone"], 0, [0; 6]);
    order(&mut g, "Clone");
    run_order(&mut g, &[]);
    g.pass();
    g.pass();
    assert!(decides_for_them(&g), "{}\n{}", opts(&g), log(&g));
    let bears = bf(&g, 1, "Grizzly Bears");
    g.choose(Choice::Card(bears));
    assert!(at_priority(&g) && g.decider_of(1) == 1, "{}", opts(&g));
    assert_eq!(g.battlefield().iter().filter(|&&c| g.name(c) == "Grizzly Bears" && g.obj(c).controller == 1).count(), 2);
}

#[test]
fn a_copy_of_the_commanded_spell_is_not_controlled() {
    let mut g = command(&[], &["Mountain", "Mountain", "Mountain"], &[], &["Lightning Bolt", "Fork"], 0, [0; 6]);
    order(&mut g, "Lightning Bolt");
    run_order(&mut g, &[player(1)]);
    g.pass();
    let bolt = on_stack(&g, "Lightning Bolt");
    let t = g.tgt(bolt);
    cast(&mut g, 1, "Fork", &[t]);
    g.pass();
    g.pass();
    // Fork's own resolution: its controller decides.
    assert_eq!(g.decider_of(1), 1);
}

#[test]
fn a_commanded_word_of_command_makes_each_control_the_other() {
    let mut g = command(&[], &["Swamp", "Swamp"], &["Lightning Bolt"], &["Word of Command"], 0, [0; 6]);
    order(&mut g, "Word of Command");
    run_order(&mut g, &[player(0)]);
    g.pass();
    g.pass();
    // Their Word of Command resolves: P0 chooses from P0's own hand for them.
    assert!(decides_for_them(&g), "{}\n{}", opts(&g), log(&g));
    let bolt = hand_card(&g, 0, "Lightning Bolt");
    g.choose(Choice::Card(bolt));
    // Each controls the other now: each makes their own decisions (the
    // reading of ENGINE.md 290.6).
    assert_eq!((g.controlled_by(0), g.controlled_by(1)), (Some(1), Some(0)));
    assert_eq!((g.decider_of(0), g.decider_of(1)), (0, 1));
}

#[test]
fn channel_pays_life_for_mana_meanwhile() {
    // "Any time you could activate a mana ability, you may pay 1 life": no
    // mana ability, so the restriction doesn't reach it (a reading).
    let mut g = scen().at(Step::Main1, 1).battlefield(1, &["Forest", "Forest", "Island"]).hand(0, &["Word of Command"]).hand(1, &["Channel", "Juggernaut"]).pool(0, RICH, 0).start();
    cast(&mut g, 1, "Channel", &[]);
    resolve(&mut g, &[]);
    g.pass();
    cast(&mut g, 0, "Word of Command", &[player(1)]);
    while at_priority(&g) {
        g.pass();
    }
    order(&mut g, "Juggernaut");
    run_order(&mut g, &[]);
    assert!(g.stack().len() == 1, "{}", log(&g));
    assert!((16..=17).contains(&life(&g)[1]), "{}", log(&g));
}
