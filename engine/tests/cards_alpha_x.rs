//! Limited Edition Alpha, cards of different lanes together (ENGINE.md
//! 290.7): where two lanes wrote to the same rule, the rule with both.

use super::cards_alpha_c::*;
use engine::db::Counter;
use engine::{Choice, Step, Zone};

// ---- mana of a tapped land: Wild Growth, Mana Flare, Evil Presence ---------

/// Wild Growth's {G} is the Aura's mana, not a type the land produced: Mana
/// Flare adds a second {U} to an Island's, never a {G} (CR 605.1b, 605.4a).
#[test]
fn mana_flare_doesnt_see_wild_growths_mana() {
    let g = scen().battlefield(0, &["Mana Flare", "Island"]).attached(0, "Wild Growth", 0, "Island").start();
    assert_eq!(floated_pools(&g, bf(&g, 0, "Island")), [[0, 2, 0, 0, 1, 0]]);
    // Two of each.
    let g = scen()
        .battlefield(0, &["Mana Flare", "Mana Flare", "Bayou"])
        .attached(0, "Wild Growth", 0, "Bayou")
        .attached(0, "Wild Growth", 0, "Bayou")
        .start();
    let mut pools = floated_pools(&g, bf(&g, 0, "Bayou"));
    pools.sort();
    assert_eq!(pools, [[0, 0, 0, 0, 5, 0], [0, 0, 3, 0, 2, 0]]);
}

/// The payment search counts both: an Island with them casts {1}{G} with one
/// mana over, not {4}{G}.
#[test]
fn wild_growth_and_mana_flare_pay_together() {
    let board = |hand: &str| scen().hand(0, &[hand]).battlefield(0, &["Mana Flare", "Island"]).attached(0, "Wild Growth", 0, "Island").start();
    assert!(can_cast(&board("Scryb Sprites"), 0, "Scryb Sprites"));
    assert!(!can_cast(&board("Ironroot Treefolk"), 0, "Ironroot Treefolk"), "five mana");
    let mut g = board("Grizzly Bears");
    cast(&mut g, 0, "Grizzly Bears", &[]);
    assert_eq!(pool(&g, 0), [0, 1, 0, 0, 0, 0], "{}", log(&g));
}

/// A land made a Swamp makes {B}; Mana Flare's is one more.
#[test]
fn mana_flare_reads_the_type_an_aura_gave_the_land() {
    let g = scen().battlefield(0, &["Mana Flare", "Island"]).attached(1, "Evil Presence", 0, "Island").start();
    assert_eq!(floated_pools(&g, bf(&g, 0, "Island")), [[0, 0, 2, 0, 0, 0]]);
}

/// Drain Power taps the land for its mana, the Aura's and Mana Flare's too;
/// all of it is the drainer's (CR 106.12, 605.4a).
#[test]
fn drain_power_takes_wild_growths_mana_too() {
    let mut g = scen()
        .hand(0, &["Drain Power"])
        .battlefield(0, &["Island", "Mana Flare"])
        .battlefield(1, &["Mountain"])
        .attached(1, "Wild Growth", 1, "Mountain")
        .start();
    cast(&mut g, 0, "Drain Power", &[player(1)]);
    let before = pool(&g, 0);
    assert_eq!(before, [0; 6]);
    resolve(&mut g, &[]);
    assert_eq!((pool(&g, 0), pool(&g, 1)), ([0, 0, 0, 2, 1, 0], [0; 6]), "{}", log(&g));
}

/// Karma counts the land an Aura made a Swamp (CR 305.7).
#[test]
fn karma_counts_a_land_made_a_swamp() {
    let mut g = scen().battlefield(0, &["Karma"]).battlefield(1, &["Island", "Forest"]).attached(0, "Evil Presence", 1, "Island").start();
    to_turn_of(&mut g, 1);
    resolve(&mut g, &[]);
    assert_eq!(life(&g), [20, 19], "{}", log(&g));
}

// ---- Auras' creatures under lane c's rules -----------------------------------

/// Meekstone reads the power Unholy Strength gave.
#[test]
fn meekstone_holds_a_creature_an_aura_made_big() {
    let mut g = scen().battlefield(0, &["Meekstone"]).battlefield(1, &["Grizzly Bears", "Scryb Sprites"]).attached(1, "Unholy Strength", 1, "Grizzly Bears").start();
    let (bears, sprites) = (bf(&g, 1, "Grizzly Bears"), bf(&g, 1, "Scryb Sprites"));
    g.set_tapped(bears, true);
    g.set_tapped(sprites, true);
    to_turn_of(&mut g, 1);
    assert!(tapped(&g, bears) && !tapped(&g, sprites));
}

/// Regeneration's shield doesn't save a creature Disintegrate hit, nor is a
/// shield made after it any use (CR 614.8, 701.15c).
#[test]
fn disintegrate_beats_the_regeneration_aura() {
    let mut g = scen()
        .hand(0, &["Disintegrate"])
        .battlefield(0, &["Mountain"; 4])
        .battlefield(1, &["Grizzly Bears", "Forest"])
        .attached(1, "Regeneration", 1, "Grizzly Bears")
        .start();
    let bears = bf(&g, 1, "Grizzly Bears");
    let t = g.tgt(bears);
    cast(&mut g, 0, "Disintegrate", &[x(3), t]);
    g.pass();
    let aura = bf(&g, 1, "Regeneration");
    activate(&mut g, aura, &[]);
    resolve(&mut g, &[]);
    assert_eq!((on_bf(&g, 1, "Grizzly Bears"), g.count_in(1, "Grizzly Bears", Zone::Exile), in_gy(&g, 1, "Regeneration")), (0, 1, 1), "{}", log(&g));
}

/// Consecrate Land's land stays when a Volcanic Eruption destroys Mountains,
/// and isn't one put into a graveyard this way (CR 702.12b).
#[test]
fn volcanic_eruption_and_a_consecrated_mountain() {
    let mut g = scen()
        .hand(0, &["Volcanic Eruption"])
        .battlefield(0, &["Island"; 5])
        .battlefield(1, &["Mountain"])
        .battlefield(1, &["Mountain"])
        .attached(1, "Consecrate Land", 1, "Mountain")
        .start();
    let m: Vec<Choice> = g.permanents_of(1).filter(|&c| g.name(c) == "Mountain").map(|c| g.tgt(c)).collect();
    cast(&mut g, 0, "Volcanic Eruption", &[x(2), m[0], m[1]]);
    resolve(&mut g, &[]);
    assert_eq!((on_bf(&g, 1, "Mountain"), in_gy(&g, 1, "Mountain"), life(&g)), (1, 1, [19, 19]), "{}", log(&g));
}

/// Living Artifact counts the damage Earthquake deals its controller.
#[test]
fn living_artifact_counts_earthquakes_damage() {
    let mut g = scen()
        .hand(0, &["Earthquake"])
        .battlefield(0, &["Mountain"; 4])
        .battlefield(1, &["Sol Ring"])
        .attached(1, "Living Artifact", 1, "Sol Ring")
        .start();
    cast(&mut g, 0, "Earthquake", &[x(3)]);
    resolve(&mut g, &[]);
    let k = Counter::Named(g.db().subtype_id("counter:vitality").unwrap());
    assert_eq!((life(&g), g.counters_on(bf(&g, 1, "Living Artifact"), k) as u64), ([17, 17], 3), "{}", log(&g));
}

/// Berserk counts the Aura's power as it resolves; the Aura goes to its
/// owner's graveyard with the destroyed attacker.
#[test]
fn berserk_doubles_an_enchanted_attackers_power() {
    let mut g = scen().hand(0, &["Berserk"]).battlefield(0, &["Hill Giant", "Forest"]).attached(0, "Unholy Strength", 0, "Hill Giant").start();
    let giant = bf(&g, 0, "Hill Giant");
    attack(&mut g, &[giant]);
    let t = g.tgt(giant);
    cast(&mut g, 0, "Berserk", &[t]);
    resolve(&mut g, &[]);
    pass_to(&mut g, |g| g.turn().step == Step::End && g.stack().is_empty() && g.count_in(0, "Hill Giant", Zone::Battlefield) == 0);
    assert_eq!((life(&g)[1], in_gy(&g, 0, "Unholy Strength")), (10, 1), "{}", log(&g));
}
