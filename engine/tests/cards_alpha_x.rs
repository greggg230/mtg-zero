//! Limited Edition Alpha, cards of different lanes together (ENGINE.md
//! 290.7): where two lanes wrote to the same rule, the rule with both.

use super::cards_alpha_c::*;
use super::cards_alpha_e as band;
use super::cards_alpha_f::{change, on_stack, is_type, resolve_top, texts, RICH};
use engine::db::Counter;
use engine::{CardIdx, Choice, DecisionKind, Game, Step, Zone};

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

// ---- layer 4: the Auras' land types among lane b's (CR 305.7, 613.8) --------

/// The choice of `Phantasmal Terrain` as it enters: the `k`th basic land type
/// (W U B R G).
fn terrain(g: &mut Game, land: CardIdx, k: usize) {
    let t = g.tgt(land);
    cast(g, 0, "Phantasmal Terrain", &[t]);
    for _ in 0..20 {
        match g.kind() {
            Some(DecisionKind::Priority) if g.stack().is_empty() => return,
            Some(DecisionKind::Priority) => {
                g.pass();
            }
            _ => {
                let c = g.offered()[k];
                g.choose(c);
            }
        }
    }
    panic!("{}", log(g));
}

/// "All Mountains are Plains" applies to a land a later Aura made a Mountain:
/// Conversion depends on the Aura's effect, which applies first whatever the
/// timestamps (CR 613.8a-b).
#[test]
fn conversion_depends_on_an_auras_land_type_cr613_8() {
    let start = || scen().battlefield(0, &["Conversion", "Forest"]).hand(0, &["Phantasmal Terrain"]).pool(0, [0, 2, 0, 0, 0, 0], 0).start();
    for (k, want) in [(3, 0), (1, 1), (2, 2), (4, 4), (0, 0)] {
        let mut g = start();
        let land = bf(&g, 0, "Forest");
        terrain(&mut g, land, k);
        let mut one = [0; 6];
        one[want] = 1;
        assert_eq!(floated_pools(&g, land), [one], "type {k}\n{}", log(&g));
    }
}

/// A Mountain made a Swamp is no Mountain for Conversion, whichever came
/// first.
#[test]
fn conversion_leaves_a_mountain_an_aura_made_a_swamp() {
    let g = scen().battlefield(0, &["Conversion", "Mountain"]).attached(1, "Evil Presence", 0, "Mountain").start();
    assert_eq!(floated_pools(&g, bf(&g, 0, "Mountain")), [[0, 0, 1, 0, 0, 0]]);
    let g = scen().battlefield(0, &["Mountain"]).attached(1, "Evil Presence", 0, "Mountain").battlefield(0, &["Conversion"]).start();
    assert_eq!(floated_pools(&g, bf(&g, 0, "Mountain")), [[0, 0, 1, 0, 0, 0]]);
}

/// Kormus Bell's Swamps are 1/1 black creatures, one Evil Presence made too;
/// a Forest it made a Swamp is no creature of Living Lands.
#[test]
fn land_creatures_follow_the_type_an_aura_set() {
    for first in [true, false] {
        let s = scen().battlefield(1, &["Island"]);
        let s = if first { s.battlefield(0, &["Kormus Bell"]) } else { s };
        let s = s.attached(0, "Evil Presence", 1, "Island");
        let g = if first { s } else { s.battlefield(0, &["Kormus Bell"]) }.start();
        let c = bf(&g, 1, "Island");
        assert!(g.is_creature(c));
        assert_eq!((g.power(c), g.toughness(c), g.colors_of(c)), (1, 1, 1 << 2));
    }
    let g = scen().battlefield(0, &["Living Lands"]).battlefield(1, &["Forest"]).attached(0, "Evil Presence", 1, "Forest").start();
    assert!(!g.is_creature(bf(&g, 1, "Forest")));
}

/// Wild Growth, Mana Flare and Gauntlet of Might on one Mountain: {R}, one
/// more the land produced, one of the Gauntlet's and {G}. A Mountain that is
/// a Swamp gives the Gauntlet nothing.
#[test]
fn three_kinds_of_additional_mana() {
    let g = scen().battlefield(0, &["Mana Flare", "Gauntlet of Might", "Mountain"]).attached(0, "Wild Growth", 0, "Mountain").start();
    assert_eq!(floated_pools(&g, bf(&g, 0, "Mountain")), [[0, 0, 0, 3, 1, 0]]);
    let g = scen().battlefield(0, &["Mana Flare", "Gauntlet of Might", "Mountain"]).attached(1, "Evil Presence", 0, "Mountain").start();
    assert_eq!(floated_pools(&g, bf(&g, 0, "Mountain")), [[0, 0, 2, 0, 0, 0]]);
}

// ---- Lure and a creature that blocks several (CR 509.1b-c) ------------------

/// Every way to declare blockers: what each of `who` blocks.
fn declared(g: &Game, who: &[CardIdx]) -> Vec<Vec<Vec<CardIdx>>> {
    if g.kind() != Some(DecisionKind::DeclareBlockers) {
        return vec![who.iter().map(|&c| g.blocked_by(c)).collect()];
    }
    let mut out: Vec<_> = g
        .offered()
        .into_iter()
        .flat_map(|c| {
            let mut h = g.clone();
            h.choose(c);
            declared(&h, who)
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

fn to_blocks(g: &mut Game, cs: &[CardIdx]) {
    attack(g, cs);
    pass_to(g, |g| g.kind() == Some(DecisionKind::DeclareBlockers));
}

/// Two attackers with Lure: Two-Headed Giant of Foriys blocks both, a Grizzly
/// Bears one of them, either.
#[test]
fn two_lures_take_both_blocks_of_a_two_headed_giant() {
    let mut g = scen()
        .battlefield(0, &["Hill Giant", "Gray Ogre", "Craw Wurm"])
        .attached(0, "Lure", 0, "Hill Giant")
        .attached(0, "Lure", 0, "Craw Wurm")
        .battlefield(1, &["Two-Headed Giant of Foriys", "Grizzly Bears"])
        .start();
    let (a, o, w) = (bf(&g, 0, "Hill Giant"), bf(&g, 0, "Gray Ogre"), bf(&g, 0, "Craw Wurm"));
    let (t, b) = (bf(&g, 1, "Two-Headed Giant of Foriys"), bf(&g, 1, "Grizzly Bears"));
    to_blocks(&mut g, &[a, o, w]);
    let mut want = vec![vec![vec![a, w], vec![a]], vec![vec![a, w], vec![w]]];
    want.sort();
    assert_eq!(declared(&g, &[t, b]), want);
}

/// One Lure: the Giant blocks it, and any other attacker or none.
#[test]
fn one_lure_leaves_a_two_headed_giants_second_block_free() {
    let mut g = scen()
        .battlefield(0, &["Hill Giant", "Gray Ogre", "Craw Wurm"])
        .attached(0, "Lure", 0, "Gray Ogre")
        .battlefield(1, &["Two-Headed Giant of Foriys"])
        .start();
    let (a, o, w) = (bf(&g, 0, "Hill Giant"), bf(&g, 0, "Gray Ogre"), bf(&g, 0, "Craw Wurm"));
    let t = bf(&g, 1, "Two-Headed Giant of Foriys");
    to_blocks(&mut g, &[a, o, w]);
    let mut want = vec![vec![vec![a, o]], vec![vec![o]], vec![vec![o, w]]];
    want.sort();
    assert_eq!(declared(&g, &[t]), want);
}

// ---- regeneration, destruction ------------------------------------------------

/// Terror's "it can't be regenerated" against a shield made in response.
#[test]
fn terror_beats_uthden_trolls_regeneration() {
    let mut g = scen().hand(0, &["Terror"]).battlefield(0, &["Swamp", "Swamp"]).battlefield(1, &["Uthden Troll", "Mountain"]).start();
    let troll = bf(&g, 1, "Uthden Troll");
    let t = g.tgt(troll);
    cast(&mut g, 0, "Terror", &[t]);
    g.pass();
    activate(&mut g, troll, &[]);
    resolve(&mut g, &[]);
    assert_eq!((on_bf(&g, 1, "Uthden Troll"), in_gy(&g, 1, "Uthden Troll")), (0, 1), "{}", log(&g));
}

/// Orcish Artillery's ability and Psionic Blast are one instruction: at 3 life
/// its controller loses the game as the opponent does (CR 704.5a, 704.3).
#[test]
fn orcish_artillery_damages_both_before_anyone_loses() {
    let mut g = scen().battlefield(0, &["Orcish Artillery"]).life(0, 3).life(1, 2).start();
    let c = bf(&g, 0, "Orcish Artillery");
    activate(&mut g, c, &[player(1)]);
    resolve(&mut g, &[]);
    assert!(g.is_over());
    assert_eq!(life(&g), [0, 0], "{}", log(&g));
}

// ---- prevention and combat (lanes D and E) ------------------------------------

/// Combat damage goes on until the step after it.
fn end_combat(g: &mut Game) {
    pass_to(g, |g| matches!(g.turn().step, Step::EndCombat | Step::Main2));
}

/// The defending player gives a banding blocker all the damage (CR 702.22j)
/// and a shield prevents it: the division looks at no prevention (510.1c).
#[test]
fn a_shielded_banding_blocker_takes_it_all() {
    let mut g = scen()
        .battlefield(0, &["Hill Giant"])
        .battlefield(1, &["Benalish Hero", "Grizzly Bears", "Plains"])
        .hand(1, &["Healing Salve"])
        .start();
    let (a, h, b) = (bf(&g, 0, "Hill Giant"), bf(&g, 1, "Benalish Hero"), bf(&g, 1, "Grizzly Bears"));
    band::attack(&mut g, &[a]);
    band::block(&mut g, &[(h, a), (b, a)]);
    g.pass();
    let t = g.tgt(h);
    cast(&mut g, 1, "Healing Salve", &[Choice::Number(1), t]);
    resolve(&mut g, &[]);
    band::to_damage(&mut g);
    assert_eq!(g.pending_decision().unwrap().player, 1);
    g.choose(Choice::Number(3));
    end_combat(&mut g);
    assert_eq!((on_bf(&g, 1, "Benalish Hero"), on_bf(&g, 1, "Grizzly Bears"), on_bf(&g, 0, "Hill Giant")), (1, 1, 0), "{}", log(&g));
}

/// A band is several sources: a Circle stops one creature's damage.
#[test]
fn a_circle_stops_one_creature_of_a_band() {
    let mut g = scen()
        .battlefield(0, &["Benalish Hero", "Hill Giant"])
        .battlefield(1, &["Circle of Protection: Red", "Plains"])
        .start();
    let (h, a, c) = (bf(&g, 0, "Benalish Hero"), bf(&g, 0, "Hill Giant"), bf(&g, 1, "Circle of Protection: Red"));
    band::attack_in_bands(&mut g, &[h, a], &[(a, h)]);
    g.pass();
    let t = g.tgt(a);
    activate(&mut g, c, &[]);
    resolve(&mut g, &[t]);
    end_combat(&mut g);
    assert_eq!(life(&g), [20, 19], "{}", log(&g));
}

/// A blocked band is blocked as a whole (CR 702.22h): what its trampler deals
/// the player isn't an unblocked creature's, so not Veteran Bodyguard's.
#[test]
fn a_blocked_bands_trampler_isnt_the_bodyguards() {
    let mut g = scen()
        .battlefield(0, &["Benalish Hero", "War Mammoth"])
        .battlefield(1, &["Veteran Bodyguard", "Mons's Goblin Raiders"])
        .start();
    let (h, w) = (bf(&g, 0, "Benalish Hero"), bf(&g, 0, "War Mammoth"));
    let (v, r) = (bf(&g, 1, "Veteran Bodyguard"), bf(&g, 1, "Mons's Goblin Raiders"));
    band::attack_in_bands(&mut g, &[h, w], &[(w, h)]);
    band::block(&mut g, &[(r, h)]);
    while g.turn().step < Step::EndCombat {
        // The Mammoth: the least to the Raiders, the rest to the player.
        let c = if g.kind() == Some(DecisionKind::AssignDamage) { g.offered()[0] } else { Choice::Pass };
        g.choose(c);
    }
    assert!(life(&g)[1] < 20, "{}", log(&g));
    assert_eq!(g.obj(v).damage, 0, "{}", log(&g));
}

/// A creature Island Sanctuary keeps from attacking isn't made to by Siren's
/// Call, which destroys it all the same: it didn't attack (CR 508.1d).
#[test]
fn sirens_call_destroys_what_island_sanctuary_stopped() {
    let mut g = scen()
        .battlefield(0, &["Island Sanctuary", "Island"])
        .hand(0, &["Siren's Call"])
        .battlefield(1, &["Hill Giant", "Scryb Sprites"])
        .at(Step::End, 1)
        .start();
    let s = bf(&g, 0, "Island Sanctuary");
    pass_to(&mut g, |g| g.has_option(Choice::Card(s)));
    g.choose(Choice::Card(s));
    pass_to(&mut g, |g| g.turn().active == 1 && g.turn().step == Step::Upkeep && g.turn().priority == 0);
    cast(&mut g, 0, "Siren's Call", &[]);
    resolve(&mut g, &[]);
    pass_to(&mut g, |g| g.kind() == Some(DecisionKind::DeclareAttackers) || g.turn().step > Step::DeclareAttackers);
    let (h, f) = (bf(&g, 1, "Hill Giant"), bf(&g, 1, "Scryb Sprites"));
    assert!(!g.has_option(Choice::Card(h)), "{}", opts(&g));
    assert!(!g.has_option(Choice::Pass) || g.obj(f).attacking, "the Sprites must attack: {}", opts(&g));
    if g.kind() == Some(DecisionKind::DeclareAttackers) && g.has_option(Choice::Card(f)) {
        g.choose(Choice::Card(f));
    }
    to_turn_of(&mut g, 0);
    assert_eq!((on_bf(&g, 1, "Hill Giant"), on_bf(&g, 1, "Scryb Sprites"), life(&g)[0]), (0, 1, 19), "{}", log(&g));
}

// ---- colours and words (lane F) with the Circles, Sanctuary, Siren's Call -------

/// A Circle's source is of its colour as the damage is dealt (CR 609.7b): a
/// Lightning Bolt made white after Circle of Protection: Red chose it is dealt,
/// and Circle of Protection: White is offered the white one, not the red.
#[test]
fn a_circle_reads_the_color_a_lace_gave_a_spell() {
    for (circle, lace_first, want) in [
        ("Circle of Protection: Red", false, 17),
        ("Circle of Protection: White", true, 20),
    ] {
        let mut g = scen()
            .hand(0, &["Lightning Bolt", "Purelace"])
            .pool(0, RICH, 0)
            .battlefield(1, &[circle, "Plains"])
            .start();
        let c = bf(&g, 1, circle);
        cast(&mut g, 0, "Lightning Bolt", &[player(1)]);
        let bolt = on_stack(&g, "Lightning Bolt");
        let t = g.tgt(bolt);
        if lace_first {
            cast(&mut g, 0, "Purelace", &[t]);
            resolve_top(&mut g, &[]);
        }
        if g.turn().priority == 0 {
            g.pass();
        }
        activate(&mut g, c, &[]);
        resolve_top(&mut g, &[t]);
        if !lace_first {
            if g.turn().priority == 1 {
                g.pass();
            }
            assert!(!g.stack().is_empty(), "{}", log(&g));
            cast(&mut g, 0, "Purelace", &[t]);
        }
        resolve(&mut g, &[]);
        assert_eq!(life(&g)[1], want, "{circle}\n{}", log(&g));
    }
}

/// Sleight of Mind on a Circle: it protects from the new colour.
#[test]
fn a_changed_circle_protects_from_the_other_color() {
    let mut g = texts(&["Circle of Protection: Red", "Hill Giant", "Phantom Monster"], &[], &["Sleight of Mind"]);
    let c = bf(&g, 0, "Circle of Protection: Red");
    change(&mut g, c, 'R', 'U');
    activate(&mut g, c, &[]);
    pass_to(&mut g, |g| g.kind() == Some(DecisionKind::ChoosePermanent));
    let (red, blue) = (g.tgt(bf(&g, 0, "Hill Giant")), g.tgt(bf(&g, 0, "Phantom Monster")));
    assert!(g.has_option(blue) && !g.has_option(red), "{}", opts(&g));
}

/// Siren's Call says "creatures the active player controls": the active
/// player's Fork makes a copy that is about the same creatures.
#[test]
fn the_active_players_copy_of_sirens_call_is_about_their_creatures() {
    let mut g = scen()
        .battlefield(0, &["Hill Giant", "Wall of Wood"])
        .battlefield(1, &["Gray Ogre", "Island"])
        .hand(0, &["Fork"])
        .hand(1, &["Siren's Call"])
        .pool(0, RICH, 0)
        .battlefield(0, &["Mountain", "Mountain"])
        .at(Step::Upkeep, 0)
        .start();
    let h = bf(&g, 0, "Hill Giant");
    while g.turn().priority != 1 {
        g.pass();
    }
    cast(&mut g, 1, "Siren's Call", &[]);
    if g.turn().priority == 1 {
        g.pass();
    }
    let t = g.tgt(on_stack(&g, "Siren's Call"));
    cast(&mut g, 0, "Fork", &[t]);
    resolve_top(&mut g, &[]);
    // The copy only: the original waits.
    resolve_top(&mut g, &[]);
    assert_eq!(g.stack().len(), 1, "{}", log(&g));
    g.set_tapped(h, true);
    to_turn_of(&mut g, 1);
    assert_eq!((on_bf(&g, 0, "Hill Giant"), on_bf(&g, 0, "Wall of Wood"), on_bf(&g, 1, "Gray Ogre")), (0, 1, 1), "{}", log(&g));
}

/// Island Sanctuary's words changed: who may attack is by the walk its text
/// names (CR 612.1).
#[test]
fn a_hacked_island_sanctuary_lets_swampwalkers_attack() {
    let mut g = scen()
        .battlefield(0, &["Island Sanctuary"])
        .hand(0, &["Magical Hack"])
        .pool(0, RICH, 0)
        .battlefield(1, &["Bog Wraith", "Grizzly Bears", "Lord of Atlantis", "Merfolk of the Pearl Trident"])
        .start();
    let s = bf(&g, 0, "Island Sanctuary");
    change(&mut g, s, 'I', 'S');
    to_turn_of(&mut g, 1);
    to_turn_of(&mut g, 0);
    pass_to(&mut g, |g| g.has_option(Choice::Card(s)));
    g.choose(Choice::Card(s));
    pass_to(&mut g, |g| g.kind() == Some(DecisionKind::DeclareAttackers) && g.turn().active == 1);
    let can = ["Bog Wraith", "Grizzly Bears", "Merfolk of the Pearl Trident"].map(|n| g.has_option(Choice::Card(bf(&g, 1, n))));
    assert_eq!(can, [true, false, false], "{}", opts(&g));
}

/// A hacked Conversion ("all Islands are Plains") and an Aura's land type.
#[test]
fn a_hacked_conversion_reads_types_with_an_aura() {
    let mut g = texts(&["Conversion"], &["Forest", "Mountain"], &["Magical Hack", "Phantasmal Terrain"]);
    let (c, f, m) = (bf(&g, 0, "Conversion"), bf(&g, 1, "Forest"), bf(&g, 1, "Mountain"));
    change(&mut g, c, 'M', 'I');
    assert!(is_type(&g, m, "Mountain"), "no Mountains any more in the text");
    // The Forest becomes an Island by a later Aura, which Conversion depends on
    // (CR 613.8a): it is a Plains.
    let t = g.tgt(f);
    cast(&mut g, 0, "Phantasmal Terrain", &[t]);
    g.drive_until(|g| g.kind() != Some(DecisionKind::Priority));
    let island = g.pending_decision().unwrap().options[1].choice;
    g.choose(island);
    resolve(&mut g, &[]);
    let kinds: Vec<&str> = ["Plains", "Island", "Swamp", "Mountain", "Forest"].into_iter().filter(|t| is_type(&g, f, t)).collect();
    assert_eq!(kinds, ["Plains"], "{}", log(&g));
}

// ---- the independent rules checker (ENGINE.md 150) with Alpha's restrictions -------

/// Pass on through the turn (no attack or block of one's own choice), every
/// state checked.
fn checked_turn(g: &mut Game) {
    let mut rc = engine::rules_check::RulesCheck::new(g);
    let turn = g.turn().number;
    while !g.is_over() && g.turn().number == turn {
        let c = if g.has_option(Choice::Pass) { Choice::Pass } else { g.offered()[0] };
        g.choose(c);
        if let Err(e) = rc.step(g) {
            panic!("{e:?}\n{}", log(g));
        }
    }
}

/// A requirement never beats a restriction (CR 508.1d, 509.1c): Sea Serpent,
/// told to attack by Nettling Imp, stays home from a player with no Island...
#[test]
fn the_checker_knows_sea_serpent_cant_attack_without_an_island() {
    for (land, attacks) in [("Swamp", false), ("Island", true)] {
        let mut g = scen().battlefield(1, &["Sea Serpent", "Island"]).battlefield(0, &["Nettling Imp", land]).at(Step::Upkeep, 1).start();
        let (i, s) = (bf(&g, 0, "Nettling Imp"), bf(&g, 1, "Sea Serpent"));
        while g.turn().priority != 0 {
            g.pass();
        }
        let t = g.tgt(s);
        activate(&mut g, i, &[t]);
        resolve(&mut g, &[]);
        checked_turn(&mut g);
        assert_eq!(life(&g)[0] < 20, attacks, "{land}\n{}", log(&g));
    }
}

/// ... and Ironclaw Orcs don't block a lured creature of power 2.
#[test]
fn the_checker_knows_what_ironclaw_orcs_cant_block() {
    for (name, blocks) in [("Grizzly Bears", false), ("Mons's Goblin Raiders", true)] {
        let mut g = scen().battlefield(0, &[name]).attached(0, "Lure", 0, name).battlefield(1, &["Ironclaw Orcs"]).start();
        let a = bf(&g, 0, name);
        attack(&mut g, &[a]);
        checked_turn(&mut g);
        assert_eq!(life(&g)[1] == 20, blocks, "{name}\n{}", log(&g));
    }
}
