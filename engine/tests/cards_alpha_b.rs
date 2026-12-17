//! Lane B of Limited Edition Alpha's cards (ENGINE.md 290.2: creatures, lords,
//! regeneration, type-changing enchantments) against their Oracle text
//! (`ir/data/alpha.json`), the Comprehensive Rules and their official rulings
//! (`// ruling: <hash8>`, `data/rulings/alpha.rulings.json`). They are in the
//! card table `CardDb::alpha` only.

use engine::db::{types, AbilitySlot, CardDb, Counter, Kw, Mod};
use engine::testkit::Scenario;
use engine::{CardIdx, Choice, DecisionKind, Game, PlayerId, Step, Target, Zone};

fn db() -> &'static CardDb {
    CardDb::alpha()
}

fn sub(name: &str) -> u16 {
    db().subtype_id(name).unwrap_or_else(|| panic!("no subtype {name}"))
}

/// No auto-answers; ten Wastes of time (Plains) in each library.
fn scen() -> Scenario {
    Scenario::new(db()).spec(|s| s.auto_single = false).library(0, &["Plains"; 10]).library(1, &["Plains"; 10])
}

fn at_priority(g: &Game) -> bool {
    g.kind() == Some(DecisionKind::Priority)
}

fn bf(g: &Game, p: PlayerId, name: &str) -> CardIdx {
    g.card(p, name, Zone::Battlefield)
}

fn all_bf(g: &Game, name: &str) -> Vec<CardIdx> {
    g.battlefield().iter().copied().filter(|&c| g.name(c) == name).collect()
}

fn on_bf(g: &Game, p: PlayerId, name: &str) -> bool {
    g.find_card(p, name, Zone::Battlefield).is_some()
}

fn in_gy(g: &Game, p: PlayerId, name: &str) -> bool {
    g.find_card(p, name, Zone::Graveyard).is_some()
}

fn opts(g: &Game) -> String {
    g.options_desc().join(" | ")
}

fn log(g: &Game) -> String {
    g.log_lines().join("\n")
}

fn pt(g: &Game, c: CardIdx) -> (i64, i64) {
    (g.power(c) as i64, g.toughness(c) as i64)
}

/// Answer the decisions until priority: `answer` first, else the first option.
fn until_priority(g: &mut Game, answer: &dyn Fn(&Game) -> Option<Choice>) {
    for _ in 0..400 {
        if at_priority(g) || g.is_over() {
            return;
        }
        let c = answer(g).filter(|&c| g.has_option(c)).unwrap_or_else(|| g.pending_decision().unwrap().options[0].choice);
        g.choose(c);
    }
    panic!("no priority\n{}\n{}", opts(g), log(g));
}

fn cast_with(g: &mut Game, p: PlayerId, name: &str, answer: &dyn Fn(&Game) -> Option<Choice>) {
    let c = g.card(p, name, Zone::Hand);
    assert!(g.has_option(Choice::Cast(c)), "{name} castable: {}\n{}", opts(g), log(g));
    g.choose(Choice::Cast(c));
    until_priority(g, answer);
}

/// Cast `name` at `target`.
fn cast_at(g: &mut Game, p: PlayerId, name: &str, target: CardIdx) {
    let t = g.tgt(target);
    cast_with(g, p, name, &move |_| Some(t));
}

/// Activate ability `k` of `c`.
fn activate_with(g: &mut Game, c: CardIdx, k: u8, answer: &dyn Fn(&Game) -> Option<Choice>) {
    let ch = Choice::Ability(c, AbilitySlot::Activated(k));
    assert!(g.has_option(ch), "ability {k} of {}: {}\n{}", g.name(c), opts(g), log(g));
    g.choose(ch);
    until_priority(g, answer);
}

fn activate(g: &mut Game, c: CardIdx, k: u8) {
    activate_with(g, c, k, &|_| None);
}

fn can_activate(g: &Game, c: CardIdx, k: u8) -> bool {
    g.has_option(Choice::Ability(c, AbilitySlot::Activated(k)))
}

/// Resolve the whole stack, answering with `answer` (else the first option).
fn resolve_with(g: &mut Game, answer: &dyn Fn(&Game) -> Option<Choice>) {
    for _ in 0..1000 {
        if g.is_over() || (g.stack().is_empty() && at_priority(g)) {
            return;
        }
        if at_priority(g) {
            g.pass();
            continue;
        }
        let c = answer(g).filter(|&c| g.has_option(c)).unwrap_or_else(|| g.pending_decision().unwrap().options[0].choice);
        g.choose(c);
    }
    panic!("resolve_with: no progress\n{}", log(g));
}

fn resolve(g: &mut Game) {
    resolve_with(g, &|_| None);
}

/// Go on until `stop`, passing priority, answering `answer`, else the first
/// option (no attack, no block).
fn go_until(g: &mut Game, answer: &dyn Fn(&Game) -> Option<Choice>, stop: &dyn Fn(&Game) -> bool) {
    for _ in 0..4000 {
        if stop(g) || g.is_over() {
            return;
        }
        if at_priority(g) {
            g.pass();
            continue;
        }
        let c = answer(g).filter(|&c| g.has_option(c)).unwrap_or_else(|| g.pending_decision().unwrap().options[0].choice);
        g.choose(c);
    }
    panic!("go_until: no progress\n{}", log(g));
}

/// Priority in step `s` of `p`'s turn (the step's triggers on the stack).
fn to_step(g: &mut Game, s: Step, p: PlayerId) {
    go_until(g, &|_| None, &move |g| at_priority(g) && g.turn().step == s && g.turn().active == p);
    assert!(!g.is_over(), "{}", log(g));
}

/// The active player attacks with `who` (from a step before the attack); then
/// priority in the declare attackers step, or the next decision after it.
fn attack(g: &mut Game, who: &[CardIdx]) {
    go_until(g, &|_| None, &|g| g.kind() == Some(DecisionKind::DeclareAttackers));
    for &c in who {
        g.choose(Choice::Card(c));
    }
    while g.kind() == Some(DecisionKind::DeclareAttackers) {
        g.pass();
    }
}

/// The blocks (blocker, attacker), every other creature doesn't block; ends
/// with priority in the declare blockers step.
fn block(g: &mut Game, pairs: &[(CardIdx, CardIdx)]) {
    go_until(g, &|_| None, &|g| g.kind() == Some(DecisionKind::DeclareBlockers) || g.turn().step > Step::DeclareBlockers);
    for &(b, a) in pairs {
        for _ in 0..50 {
            if g.kind() != Some(DecisionKind::DeclareBlockers) {
                panic!("{} not asked\n{}", g.name(b), log(g));
            }
            if asked_blocker(g) == b {
                assert!(g.has_option(Choice::Card(a)), "{} can't block {}: {}", g.name(b), g.name(a), opts(g));
                g.choose(Choice::Card(a));
                break;
            }
            g.pass();
        }
    }
    while g.kind() == Some(DecisionKind::DeclareBlockers) {
        g.pass();
    }
}

/// The creature a pending block decision is about.
fn asked_blocker(g: &Game) -> CardIdx {
    g.asked_blocker().expect("a block decision")
}

/// Can `b` block `a` at the pending declaration (asked in order)?
fn offers_block(g: &mut Game, b: CardIdx, a: CardIdx) -> bool {
    go_until(g, &|_| None, &|g| g.kind() == Some(DecisionKind::DeclareBlockers) || g.turn().step > Step::DeclareBlockers);
    while g.kind() == Some(DecisionKind::DeclareBlockers) {
        if asked_blocker(g) == b {
            return g.has_option(Choice::Card(a));
        }
        g.pass();
    }
    false
}

// ---- regeneration (CR 701.19, 614.8) -----------------------------------------

const REGENERATORS: [(&str, &str); 6] = [
    ("Drudge Skeletons", "Swamp"),
    ("Living Wall", "Plains"),
    ("Uthden Troll", "Mountain"),
    ("Wall of Bone", "Swamp"),
    ("Wall of Brambles", "Forest"),
    ("Will-o'-the-Wisp", "Swamp"),
];

/// Each regenerating creature: its ability's cost is one land, the shield
/// replaces a destruction by lethal damage (the creature is tapped, its
/// damage removed), once (CR 701.19a).
#[test]
fn a_regeneration_shield_replaces_one_destruction() {
    for (name, land) in REGENERATORS {
        let mut g = scen().battlefield(0, &[name, land]).start();
        let c = bf(&g, 0, name);
        activate(&mut g, c, 0);
        assert!(g.objs()[bf(&g, 0, land).i()].tapped, "{name} paid");
        resolve(&mut g);
        assert!(!g.objs()[c.i()].tapped);
        g.set_damage(c, 20);
        g.pass();
        go_until(&mut g, &|_| None, &|g| at_priority(g));
        assert_eq!(g.objs()[c.i()].zone, Zone::Battlefield, "{name}\n{}", log(&g));
        assert_eq!((g.objs()[c.i()].damage, g.objs()[c.i()].tapped), (0, true), "{name}");
        g.set_damage(c, 20);
        g.pass();
        go_until(&mut g, &|_| None, &|g| at_priority(g));
        assert!(in_gy(&g, 0, name), "one shield, one destruction: {name}");
    }
}

/// Two shields replace two destructions; they end with the turn (CR 514.2).
#[test]
fn shields_add_up_and_end_with_the_turn() {
    let mut g = scen().battlefield(0, &["Drudge Skeletons", "Swamp", "Swamp"]).start();
    let c = bf(&g, 0, "Drudge Skeletons");
    activate(&mut g, c, 0);
    activate(&mut g, c, 0);
    resolve(&mut g);
    assert_eq!(g.marks_of(c).len(), 2);
    for left in [1, 0] {
        g.set_damage(c, 1);
        g.pass();
        go_until(&mut g, &|_| None, &|g| at_priority(g));
        assert_eq!(g.marks_of(c).len(), left);
        assert!(on_bf(&g, 0, "Drudge Skeletons"));
    }
    let mut g = scen().battlefield(0, &["Drudge Skeletons", "Swamp"]).start();
    let c = bf(&g, 0, "Drudge Skeletons");
    activate(&mut g, c, 0);
    resolve(&mut g);
    to_step(&mut g, Step::Upkeep, 1);
    assert_eq!(g.marks_of(c).len(), 0);
}

/// "They can't be regenerated" (Wrath of God; CR 701.19c), and a creature
/// with toughness 0 or less isn't destroyed (704.5f): no shield helps.
#[test]
fn cant_be_regenerated_and_zero_toughness() {
    let mut g = scen().battlefield(0, &["Drudge Skeletons", "Swamp", "Plains", "Plains", "Plains", "Plains"]).hand(0, &["Wrath of God"]).start();
    let c = bf(&g, 0, "Drudge Skeletons");
    activate(&mut g, c, 0);
    resolve(&mut g);
    cast_with(&mut g, 0, "Wrath of God", &|_| None);
    resolve(&mut g);
    assert!(in_gy(&g, 0, "Drudge Skeletons"), "{}", log(&g));

    let mut g = scen().battlefield(0, &["Drudge Skeletons", "Swamp"]).start();
    let c = bf(&g, 0, "Drudge Skeletons");
    activate(&mut g, c, 0);
    resolve(&mut g);
    g.add_effect_until_eot(c, Mod::Pt(0, -1), 1);
    g.pass();
    go_until(&mut g, &|_| None, &|g| at_priority(g));
    assert!(in_gy(&g, 0, "Drudge Skeletons"));
}

/// A regenerated creature is removed from combat (CR 701.19a): it deals and
/// is dealt no more combat damage; what it blocked stays blocked (509.1h).
#[test]
fn a_regenerated_blocker_leaves_combat() {
    let mut g = scen().battlefield(0, &["Grizzly Bears"]).battlefield(1, &["Drudge Skeletons", "Swamp", "Mountain"]).hand(1, &["Lightning Bolt"]).start();
    let (a, b) = (bf(&g, 0, "Grizzly Bears"), bf(&g, 1, "Drudge Skeletons"));
    attack(&mut g, &[a]);
    block(&mut g, &[(b, a)]);
    g.pass();
    activate(&mut g, b, 0);
    go_until(&mut g, &|_| None, &|g| at_priority(g) && g.stack().is_empty() && g.turn().priority == 1 && g.turn().step == Step::DeclareBlockers);
    cast_at(&mut g, 1, "Lightning Bolt", b);
    resolve(&mut g);
    let o = &g.objs()[b.i()];
    assert_eq!((o.zone, o.tapped, o.blocking), (Zone::Battlefield, true, None), "{}", log(&g));
    to_step(&mut g, Step::EndCombat, 0);
    assert_eq!(g.life(1), 20, "still blocked");
    assert_eq!(g.objs()[a.i()].damage, 0);
}

/// Death Ward: regenerate target creature (any player's; CR 115.1).
#[test]
fn death_ward_regenerates_target_creature() {
    let mut g = scen().battlefield(0, &["Plains", "Mountain"]).hand(0, &["Death Ward", "Lightning Bolt"]).battlefield(1, &["Grizzly Bears"]).start();
    let c = bf(&g, 1, "Grizzly Bears");
    cast_at(&mut g, 0, "Death Ward", c);
    resolve(&mut g);
    cast_at(&mut g, 0, "Lightning Bolt", c);
    resolve(&mut g);
    assert!(on_bf(&g, 1, "Grizzly Bears"), "{}", log(&g));
    assert!(g.objs()[c.i()].tapped);
}

/// Sedge Troll: +1/+1 as long as you control a Swamp (any land with the type,
/// not the opponent's), and "{B}: Regenerate this creature".
#[test]
fn sedge_troll_needs_your_swamp() {
    let g = scen().battlefield(0, &["Sedge Troll"]).battlefield(1, &["Swamp"]).start();
    assert_eq!(pt(&g, bf(&g, 0, "Sedge Troll")), (2, 2));
    let mut g = scen().battlefield(0, &["Sedge Troll", "Badlands"]).start();
    let c = bf(&g, 0, "Sedge Troll");
    assert_eq!(pt(&g, c), (3, 3));
    activate(&mut g, c, 0);
    resolve(&mut g);
    g.set_damage(c, 3);
    g.pass();
    go_until(&mut g, &|_| None, &|g| at_priority(g));
    assert!(on_bf(&g, 0, "Sedge Troll"));
}

// ---- static power and toughness (CR 613.4c) --------------------------------------

#[test]
fn bad_moon_and_crusade_read_the_colour() {
    let g = scen()
        .battlefield(0, &["Bad Moon", "Crusade", "Scathe Zombies", "Savannah Lions", "Grizzly Bears"])
        .battlefield(1, &["Black Knight", "White Knight", "Bad Moon"])
        .start();
    assert_eq!(pt(&g, bf(&g, 0, "Scathe Zombies")), (4, 4), "two Bad Moons, whoever controls them");
    assert_eq!(pt(&g, bf(&g, 0, "Savannah Lions")), (3, 2));
    assert_eq!(pt(&g, bf(&g, 0, "Grizzly Bears")), (2, 2));
    assert_eq!(pt(&g, bf(&g, 1, "Black Knight")), (4, 4));
    assert_eq!(pt(&g, bf(&g, 1, "White Knight")), (3, 3));
}

/// Castle: untapped creatures you control; a creature tapped loses the bonus
/// at once.
#[test]
fn castle_reads_untapped_creatures_you_control() {
    let mut g = scen().battlefield(0, &["Castle", "Grizzly Bears"]).battlefield(1, &["Gray Ogre"]).start();
    let c = bf(&g, 0, "Grizzly Bears");
    assert_eq!(pt(&g, c), (2, 4));
    assert_eq!(pt(&g, bf(&g, 1, "Gray Ogre")), (2, 2));
    g.set_tapped(c, true);
    assert_eq!(pt(&g, c), (2, 2));
}

/// Orcish Oriflamme: attacking creatures you control, from the declaration to
/// the end of combat (CR 506.4).
#[test]
fn oriflamme_pumps_your_attackers() {
    let mut g = scen().battlefield(0, &["Orcish Oriflamme", "Orcish Oriflamme", "Grizzly Bears", "Gray Ogre"]).battlefield(1, &["Orcish Oriflamme"]).start();
    let c = bf(&g, 0, "Grizzly Bears");
    assert_eq!(pt(&g, c), (2, 2));
    attack(&mut g, &[c]);
    assert_eq!(pt(&g, c), (4, 2));
    assert_eq!(pt(&g, bf(&g, 0, "Gray Ogre")), (2, 2), "not attacking");
    to_step(&mut g, Step::Main2, 0);
    assert_eq!(g.life(1), 16);
    assert_eq!(pt(&g, c), (2, 2));
}

// ---- lords --------------------------------------------------------------------------

/// Goblin King: other Goblins, both players'; two Kings pump each other.
#[test]
fn goblin_king_pumps_other_goblins() {
    // ruling: 00087b06
    let g = scen().battlefield(0, &["Goblin King", "Mons's Goblin Raiders", "Grizzly Bears"]).battlefield(1, &["Goblin Balloon Brigade"]).start();
    let k = bf(&g, 0, "Goblin King");
    assert_eq!((pt(&g, k), g.has_kw(k, Kw::Mountainwalk)), ((2, 2), false));
    for (p, n) in [(0, "Mons's Goblin Raiders"), (1, "Goblin Balloon Brigade")] {
        let c = bf(&g, p, n);
        assert_eq!((pt(&g, c), g.has_kw(c, Kw::Mountainwalk)), ((2, 2), true), "{n}");
    }
    assert_eq!(pt(&g, bf(&g, 0, "Grizzly Bears")), (2, 2));
    let g = scen().battlefield(0, &["Goblin King", "Goblin King"]).start();
    for k in all_bf(&g, "Goblin King") {
        assert_eq!((pt(&g, k), g.has_kw(k, Kw::Mountainwalk)), ((3, 3), true));
    }
}

/// Lord of Atlantis: Merfolk with islandwalk (CR 702.14) can't be blocked
/// while the defending player controls an Island.
#[test]
fn lord_of_atlantis_gives_islandwalk() {
    for (land, can) in [("Island", false), ("Forest", true)] {
        let mut g = scen().battlefield(0, &["Lord of Atlantis", "Merfolk of the Pearl Trident"]).battlefield(1, &["Grizzly Bears", land]).start();
        let (m, l, b) = (bf(&g, 0, "Merfolk of the Pearl Trident"), bf(&g, 0, "Lord of Atlantis"), bf(&g, 1, "Grizzly Bears"));
        assert_eq!(pt(&g, m), (2, 2));
        attack(&mut g, &[l, m]);
        go_until(&mut g, &|_| None, &|g| g.kind() == Some(DecisionKind::DeclareBlockers));
        assert_eq!((g.has_option(Choice::Card(m)), g.has_option(Choice::Card(l)), b), (can, true, asked_blocker(&g)));
    }
}

/// Zombie Master: other Zombie creatures have swampwalk, other Zombies have
/// "{B}: Regenerate this permanent": the Zombie's own ability, activated by
/// its controller (CR 602.2, 113.8), whoever controls the Master.
#[test]
fn zombie_master_grants_swampwalk_and_regeneration() {
    let mut g = scen().battlefield(0, &["Zombie Master", "Swamp", "Mountain"]).hand(0, &["Lightning Bolt"]).battlefield(1, &["Scathe Zombies", "Swamp"]).start();
    let (m, z) = (bf(&g, 0, "Zombie Master"), bf(&g, 1, "Scathe Zombies"));
    assert!(g.has_kw(z, Kw::Swampwalk) && !g.has_kw(m, Kw::Swampwalk));
    assert!(!can_activate(&g, m, 0) && !can_activate(&g, z, 0), "not the Master's, not player 0's");
    g.pass();
    activate(&mut g, z, 0);
    resolve(&mut g);
    assert!(g.objs()[bf(&g, 1, "Swamp").i()].tapped);
    cast_at(&mut g, 0, "Lightning Bolt", z);
    resolve(&mut g);
    assert!(on_bf(&g, 1, "Scathe Zombies") && g.objs()[z.i()].tapped, "{}", log(&g));
}

/// The granted ability is gone with the Master, or while the Master has lost
/// its abilities (CR 613.8a: the grant no longer exists); an activation on the
/// stack resolves all the same (113.7a).
#[test]
fn zombie_masters_grant_ends_with_it() {
    let mut g = scen().battlefield(0, &["Zombie Master", "Scathe Zombies", "Swamp", "Swamp"]).start();
    let (m, z) = (bf(&g, 0, "Zombie Master"), bf(&g, 0, "Scathe Zombies"));
    activate(&mut g, z, 0);
    g.move_to(m, Zone::Graveyard);
    g.refresh_decision();
    assert!(!can_activate(&g, z, 0));
    resolve(&mut g);
    assert_eq!(g.marks_of(z).len(), 1, "the shield");
    let mut g = scen().battlefield(0, &["Zombie Master", "Scathe Zombies", "Swamp", "Swamp"]).start();
    let (m, z) = (bf(&g, 0, "Zombie Master"), bf(&g, 0, "Scathe Zombies"));
    g.add_effect_until_eot(m, Mod::LoseAllAbilities, 0);
    g.refresh_decision();
    assert!(!can_activate(&g, z, 0) && !g.has_kw(z, Kw::Swampwalk));
}

// ---- characteristic-defining power and toughness (CR 604.3) ----------------------------

/// Keldon Warlord counts your non-Wall creatures, itself included, all the
/// time and in every zone.
#[test]
fn keldon_warlord_counts_non_wall_creatures() {
    // ruling: dd38472d
    let mut g = scen()
        .battlefield(0, &["Keldon Warlord", "Wall of Stone", "Grizzly Bears", "Gray Ogre"])
        .battlefield(1, &["Hill Giant"])
        .hand(0, &["Keldon Warlord"])
        .graveyard(1, &["Keldon Warlord"])
        .start();
    let w = bf(&g, 0, "Keldon Warlord");
    assert_eq!(pt(&g, w), (3, 3));
    assert_eq!(pt(&g, g.card(0, "Keldon Warlord", Zone::Hand)), (3, 3), "in a hand: the creatures its owner controls");
    assert_eq!(pt(&g, g.card(1, "Keldon Warlord", Zone::Graveyard)), (1, 1));
    let b = bf(&g, 0, "Grizzly Bears");
    g.move_to(b, Zone::Graveyard);
    assert_eq!(pt(&g, w), (2, 2));
}

#[test]
fn nightmare_counts_your_swamps() {
    // ruling: c302d888
    // ruling: 588f0018
    // ruling: 5a13116f
    let mut g = scen().battlefield(0, &["Nightmare", "Swamp", "Badlands", "Forest"]).battlefield(1, &["Swamp"]).hand(0, &["Nightmare"]).start();
    let n = bf(&g, 0, "Nightmare");
    assert_eq!(pt(&g, n), (2, 2));
    assert!(g.has_kw(n, Kw::Flying));
    assert_eq!(pt(&g, g.card(0, "Nightmare", Zone::Hand)), (2, 2), "everywhere");
    let s = bf(&g, 0, "Badlands");
    g.move_to(s, Zone::Graveyard);
    assert_eq!(pt(&g, n), (1, 1));
    // ruling: 857a5771
    let s = bf(&g, 0, "Swamp");
    g.move_to(s, Zone::Graveyard);
    g.pass();
    go_until(&mut g, &|_| None, &|g| at_priority(g));
    assert!(in_gy(&g, 0, "Nightmare"), "toughness 0 (704.5f)");
}

/// Plague Rats: creatures named Plague Rats on the battlefield, both players'.
#[test]
fn plague_rats_count_each_other() {
    let g = scen().battlefield(0, &["Plague Rats", "Plague Rats"]).battlefield(1, &["Plague Rats", "Grizzly Bears"]).graveyard(1, &["Plague Rats"]).start();
    for r in all_bf(&g, "Plague Rats") {
        assert_eq!(pt(&g, r), (3, 3));
    }
}

// ---- combat restrictions (CR 508.1c-d, 509.1b) ---------------------------------------------

#[test]
fn juggernaut_attacks_if_able_and_walls_cant_block_it() {
    // ruling: 6f8d8e5d
    let mut g = scen().battlefield(0, &["Juggernaut"]).battlefield(1, &["Wall of Stone", "Grizzly Bears"]).start();
    let j = bf(&g, 0, "Juggernaut");
    go_until(&mut g, &|_| None, &|g| g.turn().step == Step::DeclareAttackers && at_priority(g));
    assert!(g.objs()[j.i()].attacking, "{}", log(&g));
    let (w, b) = (bf(&g, 1, "Wall of Stone"), bf(&g, 1, "Grizzly Bears"));
    assert!(!offers_block(&mut g, w, j));
    assert!(offers_block(&mut g, b, j));
    // Tapped, or summoning sick: it doesn't attack.
    let mut g = scen().battlefield_new(0, &["Juggernaut"]).start();
    let j = bf(&g, 0, "Juggernaut");
    to_step(&mut g, Step::Main2, 0);
    assert!(!g.objs()[j.i()].tapped && g.life(1) == 20);
}

/// Ironclaw Orcs can't block creatures with power 2 or greater.
#[test]
fn ironclaw_orcs_block_only_small_creatures() {
    let mut g = scen().battlefield(0, &["Grizzly Bears", "Scryb Sprites", "Mons's Goblin Raiders"]).battlefield(1, &["Ironclaw Orcs"]).start();
    let (big, small, o) = (bf(&g, 0, "Grizzly Bears"), bf(&g, 0, "Mons's Goblin Raiders"), bf(&g, 1, "Ironclaw Orcs"));
    attack(&mut g, &[big, small]);
    go_until(&mut g, &|_| None, &|g| g.kind() == Some(DecisionKind::DeclareBlockers));
    assert_eq!(asked_blocker(&g), o);
    assert!(!g.has_option(Choice::Card(big)) && g.has_option(Choice::Card(small)));
}

/// Pirate Ship and Sea Serpent: no attack unless the defending player controls
/// an Island (a Tundra is one), and sacrificed as soon as you control none: a
/// state trigger that doesn't trigger again while it waits (CR 603.8).
#[test]
fn pirate_ship_and_sea_serpent_need_islands() {
    for name in ["Pirate Ship", "Sea Serpent"] {
        for (land, ok) in [("Tundra", true), ("Forest", false)] {
            let mut g = scen().battlefield(0, &[name, "Island"]).battlefield(1, &[land]).start();
            let c = bf(&g, 0, name);
            go_until(&mut g, &|_| None, &|g| g.kind() == Some(DecisionKind::DeclareAttackers));
            assert_eq!(g.has_option(Choice::Card(c)), ok, "{name} against {land}");
        }
        let mut g = scen().battlefield(0, &[name, "Island"]).battlefield(1, &["Island"]).start();
        let i = bf(&g, 0, "Island");
        g.move_to(i, Zone::Graveyard);
        g.pass();
        go_until(&mut g, &|_| None, &|g| at_priority(g));
        assert_eq!(g.stack().len(), 1, "one trigger: {}", log(&g));
        resolve(&mut g);
        assert!(in_gy(&g, 0, name));
    }
    let mut g = scen().battlefield(0, &["Pirate Ship", "Island"]).start();
    let c = bf(&g, 0, "Pirate Ship");
    activate_with(&mut g, c, 0, &|_| Some(Choice::Target(Target::Player(1))));
    resolve(&mut g);
    assert_eq!(g.life(1), 19);
}

// ---- triggered abilities -----------------------------------------------------------------------

/// Sengir Vampire: a creature it dealt damage to this turn dies, however and
/// whenever this turn, whoever controls it.
#[test]
fn sengir_vampire_remembers_its_damage() {
    // ruling: 4214ac44
    // ruling: 4754e7f4
    let mut g = scen().battlefield(0, &["Sengir Vampire", "Mountain", "Mountain"]).hand(0, &["Lightning Bolt", "Lightning Bolt"]).battlefield(1, &["Phantom Monster", "Air Elemental", "Grizzly Bears"]).start();
    let (v, e, m) = (bf(&g, 0, "Sengir Vampire"), bf(&g, 1, "Air Elemental"), bf(&g, 1, "Grizzly Bears"));
    attack(&mut g, &[v]);
    // The blocker (4/4) is dealt 4 and dies; the Vampire too: put damage off
    // it first.
    g.add_effect_until_eot(e, Mod::Pt(-4, 3), 1);
    block(&mut g, &[(e, v)]);
    to_step(&mut g, Step::Main2, 0);
    assert_eq!((g.objs()[e.i()].damage, pt(&g, v)), (4, (4, 4)));
    cast_at(&mut g, 0, "Lightning Bolt", m);
    resolve(&mut g);
    assert_eq!(pt(&g, v), (4, 4), "a creature it dealt no damage");
    cast_at(&mut g, 0, "Lightning Bolt", e);
    resolve(&mut g);
    assert!(in_gy(&g, 1, "Air Elemental"));
    assert_eq!(pt(&g, v), (5, 5), "{}", log(&g));
}

/// Its memory is this turn's only.
#[test]
fn sengir_vampire_forgets_next_turn() {
    let mut g = scen().battlefield(0, &["Sengir Vampire"]).battlefield(1, &["Air Elemental"]).start();
    let (v, e) = (bf(&g, 0, "Sengir Vampire"), bf(&g, 1, "Air Elemental"));
    attack(&mut g, &[v]);
    g.add_effect_until_eot(e, Mod::Pt(-4, 3), 1);
    block(&mut g, &[(e, v)]);
    to_step(&mut g, Step::Upkeep, 1);
    g.set_damage(e, 4);
    g.pass();
    go_until(&mut g, &|_| None, &|g| at_priority(g) && g.stack().is_empty());
    assert!(in_gy(&g, 1, "Air Elemental"));
    assert_eq!(pt(&g, v), (4, 4));
}

/// Both die at once: the ability triggers (CR 603.10a) and does nothing.
#[test]
fn sengir_vampire_dies_with_its_victim() {
    // ruling: b94645da
    let mut g = scen().battlefield(0, &["Sengir Vampire"]).battlefield(1, &["Air Elemental"]).start();
    let (v, e) = (bf(&g, 0, "Sengir Vampire"), bf(&g, 1, "Air Elemental"));
    attack(&mut g, &[v]);
    block(&mut g, &[(e, v)]);
    go_until(&mut g, &|_| None, &|g| at_priority(g) && g.turn().step == Step::CombatDamage);
    assert!(in_gy(&g, 0, "Sengir Vampire") && in_gy(&g, 1, "Air Elemental"));
    assert_eq!(g.stack().len(), 1, "{}", log(&g));
    resolve(&mut g);
    assert!(in_gy(&g, 0, "Sengir Vampire"));
}

/// Cockatrice and Thicket Basilisk: whatever non-Wall creature they block or
/// are blocked by is destroyed at end of combat; a Wall isn't; protection from
/// green doesn't help (the ability doesn't target).
#[test]
fn cockatrice_and_basilisk_destroy_at_end_of_combat() {
    // ruling: 6ebfa06e
    for name in ["Cockatrice", "Thicket Basilisk"] {
        // Becomes blocked by two creatures and a Wall.
        let mut g = scen().battlefield(0, &[name]).battlefield(1, &["Water Elemental", "Roc of Kher Ridges", "Wall of Air", "Wall of Swords"]).start();
        let c = bf(&g, 0, name);
        let (a, b, w) = (bf(&g, 1, "Roc of Kher Ridges"), bf(&g, 1, "Wall of Swords"), bf(&g, 1, "Wall of Air"));
        attack(&mut g, &[c]);
        block(&mut g, &[(a, c), (w, c), (b, c)]);
        assert_eq!(g.stack().len(), 1, "{name}: the Walls trigger nothing\n{}", log(&g));
        resolve(&mut g);
        g.add_effect_until_eot(c, Mod::Pt(0, 20), 0);
        g.add_effect_until_eot(a, Mod::Pt(0, 20), 0);
        to_step(&mut g, Step::EndCombat, 0);
        assert!(on_bf(&g, 1, "Roc of Kher Ridges") && g.stack().len() == 1);
        resolve(&mut g);
        assert!(in_gy(&g, 1, "Roc of Kher Ridges"), "{}", log(&g));
        assert!(on_bf(&g, 1, "Wall of Air") && on_bf(&g, 1, "Wall of Swords"));
        // Blocks.
        let mut g = scen().battlefield(0, &["Craw Wurm"]).battlefield(1, &[name]).start();
        let (a, c) = (bf(&g, 0, "Craw Wurm"), bf(&g, 1, name));
        attack(&mut g, &[a]);
        block(&mut g, &[(c, a)]);
        assert_eq!(g.stack().len(), 1);
        to_step(&mut g, Step::EndCombat, 0);
        assert!(in_gy(&g, 1, name), "it died of the Wurm's damage; the delayed ability is independent of it (603.7d)");
        resolve(&mut g);
        assert!(in_gy(&g, 0, "Craw Wurm"), "{}", log(&g));
    }
    let mut g = scen().battlefield(0, &["Thicket Basilisk"]).battlefield(1, &["Grizzly Bears"]).start();
    let (c, b) = (bf(&g, 0, "Thicket Basilisk"), bf(&g, 1, "Grizzly Bears"));
    attack(&mut g, &[c]);
    block(&mut g, &[(b, c)]);
    g.add_effect_until_eot(b, Mod::Protection(engine::db::Prot { colors: 1 << 4, ..Default::default() }), 1);
    to_step(&mut g, Step::EndCombat, 0);
    assert_eq!(g.objs()[b.i()].damage, 0, "protection from green prevents the damage");
    resolve(&mut g);
    assert!(in_gy(&g, 1, "Grizzly Bears"), "{}", log(&g));
}

/// A creature may have to regenerate twice: from the damage, and at end of
/// combat.
#[test]
fn a_creature_may_regenerate_twice_against_cockatrice() {
    // ruling: 82922ef6
    for shields in [1usize, 2] {
        let mut g = scen().battlefield(0, &["Thicket Basilisk"]).battlefield(1, &["Drudge Skeletons", "Swamp", "Swamp"]).start();
        let (c, b) = (bf(&g, 0, "Thicket Basilisk"), bf(&g, 1, "Drudge Skeletons"));
        attack(&mut g, &[c]);
        block(&mut g, &[(b, c)]);
        resolve(&mut g);
        g.pass();
        for _ in 0..shields {
            activate(&mut g, b, 0);
        }
        resolve(&mut g);
        to_step(&mut g, Step::EndCombat, 0);
        assert!(on_bf(&g, 1, "Drudge Skeletons"), "survived the damage");
        resolve(&mut g);
        assert_eq!(on_bf(&g, 1, "Drudge Skeletons"), shields == 2, "{}", log(&g));
    }
}

/// Clockwork Beast: seven +1/+0 counters as it enters (CR 614.1c, 122.1a).
fn plus() -> Counter {
    Counter::Named(sub("counter:+1/+0"))
}

#[test]
fn clockwork_beast_enters_with_seven_counters_and_winds_down() {
    let mut g = scen().battlefield(0, &["Mountain"; 6]).hand(0, &["Clockwork Beast"]).start();
    cast_with(&mut g, 0, "Clockwork Beast", &|_| None);
    resolve(&mut g);
    let c = bf(&g, 0, "Clockwork Beast");
    assert_eq!((g.counters_on(c, plus()), pt(&g, c)), (7, (7, 4)));
    // It attacks and loses one at end of combat (Fog or not).
    // ruling: 13dd52b0
    let mut g = scen().battlefield(0, &["Clockwork Beast", "Forest"]).counters(0, "Clockwork Beast", plus(), 7).hand(0, &["Fog"]).start();
    let c = bf(&g, 0, "Clockwork Beast");
    cast_with(&mut g, 0, "Fog", &|_| None);
    resolve(&mut g);
    attack(&mut g, &[c]);
    to_step(&mut g, Step::EndCombat, 0);
    assert_eq!((g.life(1), g.counters_on(c, plus())), (20, 7));
    resolve(&mut g);
    assert_eq!((g.counters_on(c, plus()), pt(&g, c)), (6, (6, 4)), "{}", log(&g));
    // Not attacking or blocking: no trigger (an intervening "if").
    to_step(&mut g, Step::EndCombat, 1);
    assert!(g.stack().is_empty());
    assert_eq!(g.counters_on(c, plus()), 6);
}

#[test]
fn clockwork_beast_fights_without_counters() {
    // ruling: 752a3617
    let mut g = scen().battlefield(0, &["Clockwork Beast"]).start();
    let c = bf(&g, 0, "Clockwork Beast");
    assert_eq!(pt(&g, c), (0, 4));
    attack(&mut g, &[c]);
    assert!(g.objs()[c.i()].attacking);
    let mut g = scen().battlefield(0, &["Grizzly Bears"]).battlefield(1, &["Clockwork Beast"]).start();
    let (a, c) = (bf(&g, 0, "Grizzly Bears"), bf(&g, 1, "Clockwork Beast"));
    attack(&mut g, &[a]);
    block(&mut g, &[(c, a)]);
    assert_eq!(g.objs()[c.i()].blocking, Some(a));
}

/// "{X}, {T}: Put up to X +1/+0 counters", never above seven by it, only
/// during your upkeep.
#[test]
fn clockwork_beast_winds_up() {
    // ruling: a24ef9dc
    let wind = |have: u64, want: u8| {
        let mut g = scen().battlefield(0, &["Clockwork Beast", "Mountain", "Mountain", "Mountain"]).counters(0, "Clockwork Beast", plus(), have).at(Step::Upkeep, 0).start();
        let c = bf(&g, 0, "Clockwork Beast");
        // X = 3.
        let ans = move |g: &Game| (g.kind() == Some(DecisionKind::ChooseMode)).then_some(Choice::Number(want));
        activate_with(&mut g, c, 0, &|g| (g.kind() == Some(DecisionKind::ChooseMode)).then_some(Choice::Number(3)));
        assert!(g.objs()[c.i()].tapped, "{}", log(&g));
        let before = g.counters_on(c, plus());
        resolve_with(&mut g, &ans);
        (before, g.counters_on(c, plus()) as u64)
    };
    assert_eq!(wind(2, 3), (2, 5));
    assert_eq!(wind(2, 1), (2, 3), "up to X");
    assert_eq!(wind(2, 0), (2, 2));
    // ruling: ddd22ce6
    assert_eq!(wind(6, 1), (6, 7), "at most seven");
    assert_eq!(wind(7, 3), (7, 7));
    // ruling: f139c532
    assert_eq!(wind(9, 3), (9, 9), "another effect's counters go past seven; this one does nothing then");
    // Only during your upkeep.
    let g = scen().battlefield(0, &["Clockwork Beast", "Mountain"]).start();
    assert!(!can_activate(&g, bf(&g, 0, "Clockwork Beast"), 0));
    let mut g = scen().battlefield(0, &["Clockwork Beast", "Mountain"]).at(Step::Upkeep, 1).start();
    if g.turn().priority != 0 {
        g.pass();
    }
    assert!(!can_activate(&g, bf(&g, 0, "Clockwork Beast"), 0));
}

/// Hypnotic Specter: any damage to an opponent, combat or not; a random
/// discard; none if the damage is prevented.
#[test]
fn hypnotic_specter_discards_at_random() {
    // ruling: f846830d
    let mut g = scen().battlefield(0, &["Hypnotic Specter"]).hand(1, &["Grizzly Bears", "Hill Giant"]).start();
    let c = bf(&g, 0, "Hypnotic Specter");
    attack(&mut g, &[c]);
    to_step(&mut g, Step::CombatDamage, 0);
    assert_eq!((g.life(1), g.stack().len()), (18, 1));
    resolve(&mut g);
    assert_eq!((g.player(1).hand.len(), g.player(1).graveyard.len()), (1, 1));
    let mut g = scen().battlefield(0, &["Hypnotic Specter", "Forest"]).hand(0, &["Fog"]).hand(1, &["Grizzly Bears"]).start();
    let c = bf(&g, 0, "Hypnotic Specter");
    cast_with(&mut g, 0, "Fog", &|_| None);
    resolve(&mut g);
    attack(&mut g, &[c]);
    to_step(&mut g, Step::Main2, 0);
    assert_eq!((g.life(1), g.player(1).hand.len()), (20, 1));
}

/// Dragon Whelp: {R}: +1/+0; the fourth activation in a turn, and each one
/// after it, sets a delayed sacrifice at the next end step.
#[test]
fn dragon_whelp_burns_out_after_four_activations() {
    // ruling: 86c8e8f2
    // ruling: a56dd0ba
    for n in [3usize, 4, 5] {
        let mut g = scen().battlefield(0, &["Dragon Whelp"]).battlefield(0, &["Mountain"; 5]).start();
        let c = bf(&g, 0, "Dragon Whelp");
        for _ in 0..n {
            activate(&mut g, c, 0);
            resolve(&mut g);
        }
        assert_eq!(pt(&g, c), (2 + n as i64, 3));
        to_step(&mut g, Step::End, 0);
        assert_eq!(g.stack().len(), n - 3, "{}", log(&g));
        resolve(&mut g);
        assert_eq!(on_bf(&g, 0, "Dragon Whelp"), n == 3);
    }
    // Three this turn and three the next: no sacrifice.
    let mut g = scen().battlefield(0, &["Dragon Whelp", "Mountain", "Mountain", "Mountain"]).start();
    let c = bf(&g, 0, "Dragon Whelp");
    for _ in 0..3 {
        activate(&mut g, c, 0);
    }
    to_step(&mut g, Step::Main1, 1);
    assert_eq!(pt(&g, c), (2, 3));
    to_step(&mut g, Step::Main1, 0);
    activate(&mut g, c, 0);
    to_step(&mut g, Step::End, 0);
    assert!(g.stack().is_empty());
}

#[test]
fn dragon_whelp_activated_in_the_end_step_waits_a_turn() {
    // ruling: 1e6ec7de
    // ruling: 379754a7
    let mut g = scen().battlefield(0, &["Dragon Whelp"]).battlefield(0, &["Mountain"; 4]).at(Step::End, 0).start();
    let c = bf(&g, 0, "Dragon Whelp");
    for _ in 0..4 {
        activate(&mut g, c, 0);
        resolve(&mut g);
    }
    to_step(&mut g, Step::Main1, 1);
    assert!(on_bf(&g, 0, "Dragon Whelp"));
    to_step(&mut g, Step::End, 1);
    resolve(&mut g);
    assert!(in_gy(&g, 0, "Dragon Whelp"), "{}", log(&g));
}

/// Stone Giant: a creature you control with toughness less than the Giant's
/// power (checked again on resolution) gains flying, and is destroyed at the
/// next end step.
#[test]
fn stone_giant_throws_a_creature() {
    let mut g = scen().battlefield(0, &["Stone Giant", "Grizzly Bears", "Hill Giant"]).battlefield(1, &["Gray Ogre"]).start();
    let (s, b) = (bf(&g, 0, "Stone Giant"), bf(&g, 0, "Grizzly Bears"));
    g.choose(Choice::Ability(s, AbilitySlot::Activated(0)));
    assert!(g.has_option(g.tgt(b)), "{}", opts(&g));
    for c in [bf(&g, 0, "Hill Giant"), bf(&g, 1, "Gray Ogre"), s] {
        assert!(!g.has_option(g.tgt(c)), "toughness 3 or more, or not yours: {}", g.name(c));
    }
    let t = g.tgt(b);
    g.choose(t);
    until_priority(&mut g, &|_| None);
    resolve(&mut g);
    assert!(g.has_kw(b, Kw::Flying));
    // ruling: d6ab898c
    g.take_control(b, 1);
    g.add_effect_until_eot(b, Mod::Pt(0, 7), 1);
    to_step(&mut g, Step::End, 0);
    resolve(&mut g);
    assert!(in_gy(&g, 0, "Grizzly Bears"), "no longer yours, too tough: destroyed\n{}", log(&g));
}

#[test]
fn stone_giant_targets_itself_and_waits_for_the_next_end_step() {
    // ruling: fc0fabd2
    // ruling: 14e94904
    let mut g = scen().battlefield(0, &["Stone Giant"]).at(Step::End, 0).start();
    let s = bf(&g, 0, "Stone Giant");
    assert!(!can_activate(&g, s, 0), "no legal target");
    g.add_effect_until_eot(s, Mod::Pt(2, 0), 0);
    g.refresh_decision();
    let t = g.tgt(s);
    activate_with(&mut g, s, 0, &move |_| Some(t));
    resolve(&mut g);
    assert!(g.has_kw(s, Kw::Flying));
    to_step(&mut g, Step::Main1, 1);
    assert!(on_bf(&g, 0, "Stone Giant"));
    to_step(&mut g, Step::End, 1);
    resolve(&mut g);
    assert!(in_gy(&g, 0, "Stone Giant"), "{}", log(&g));
}

/// Flying gained once blocked doesn't unblock it (CR 509.1h).
#[test]
fn stone_giant_after_blocks_is_too_late() {
    // ruling: 6a1e3731
    let mut g = scen().battlefield(0, &["Stone Giant", "Grizzly Bears"]).battlefield(1, &["Wall of Stone"]).start();
    let (s, b, w) = (bf(&g, 0, "Stone Giant"), bf(&g, 0, "Grizzly Bears"), bf(&g, 1, "Wall of Stone"));
    attack(&mut g, &[b]);
    block(&mut g, &[(w, b)]);
    let t = g.tgt(b);
    activate_with(&mut g, s, 0, &move |_| Some(t));
    resolve(&mut g);
    assert!(g.has_kw(b, Kw::Flying) && g.objs()[b.i()].blocked);
    to_step(&mut g, Step::Main2, 0);
    assert_eq!(g.life(1), 20);
}

/// The source's power as it last existed, if it left (CR 608.2b, 608.2h).
#[test]
fn stone_giants_power_is_last_known() {
    for (d, gains) in [(0, true), (-2, false)] {
        let mut g = scen().battlefield(0, &["Stone Giant", "Grizzly Bears"]).start();
        let (s, b) = (bf(&g, 0, "Stone Giant"), bf(&g, 0, "Grizzly Bears"));
        let t = g.tgt(b);
        activate_with(&mut g, s, 0, &move |_| Some(t));
        g.add_effect_until_eot(s, Mod::Pt(d, 0), 1);
        g.move_to(s, Zone::Graveyard);
        resolve(&mut g);
        assert_eq!(g.has_kw(b, Kw::Flying), gains, "power {} as it left", 3 + d);
    }
}

// ---- upkeep costs ----------------------------------------------------------------------------------

/// Lord of the Pit: another creature, of your choice, or 7 damage if there is
/// none.
#[test]
fn lord_of_the_pit_eats_a_creature_or_you() {
    // ruling: 5781a2c4
    let mut g = scen().battlefield(0, &["Lord of the Pit", "Grizzly Bears", "Hill Giant"]).battlefield(1, &["Gray Ogre"]).at(Step::Upkeep, 0).start();
    g.pass();
    g.pass();
    assert_eq!(g.kind(), Some(DecisionKind::Sacrifice));
    let (l, b, h) = (bf(&g, 0, "Lord of the Pit"), bf(&g, 0, "Grizzly Bears"), bf(&g, 0, "Hill Giant"));
    assert_eq!(g.offered(), vec![Choice::Card(b), Choice::Card(h)], "no refusal");
    g.choose(Choice::Card(h));
    assert!(in_gy(&g, 0, "Hill Giant") && on_bf(&g, 0, "Grizzly Bears") && g.life(0) == 20);
    assert_eq!(g.objs()[l.i()].zone, Zone::Battlefield);
    let mut g = scen().battlefield(0, &["Lord of the Pit"]).battlefield(1, &["Gray Ogre"]).at(Step::Upkeep, 0).start();
    resolve(&mut g);
    assert_eq!(g.life(0), 13);
}

#[test]
fn two_lords_of_the_pit_may_be_sacrificed_to_each_other() {
    // ruling: bebf8799
    let mut g = scen().battlefield(0, &["Lord of the Pit", "Lord of the Pit"]).at(Step::Upkeep, 0).start();
    until_priority(&mut g, &|_| None);
    assert_eq!(g.stack().len(), 2);
    let top = |g: &Game| match g.stack().last().unwrap().kind {
        engine::game::StackKind::Ability { source, .. } => source.idx,
        _ => unreachable!(),
    };
    let first = top(&g);
    g.pass();
    g.pass();
    let other = all_bf(&g, "Lord of the Pit").into_iter().find(|&c| c != first).unwrap();
    assert_eq!(g.offered(), vec![Choice::Card(other)]);
    g.choose(Choice::Card(other));
    // The other's ability still resolves: the first one is a creature other
    // than its source.
    g.pass();
    g.pass();
    assert_eq!(g.offered(), vec![Choice::Card(first)]);
    g.choose(Choice::Card(first));
    assert_eq!((g.life(0), all_bf(&g, "Lord of the Pit").len()), (20, 0));
}

#[test]
fn lord_of_the_pit_with_lifelink() {
    // ruling: 0b6d6e7b
    let mut g = scen().battlefield(0, &["Lord of the Pit"]).life(0, 5).at(Step::Upkeep, 0).start();
    let l = bf(&g, 0, "Lord of the Pit");
    let mut k = engine::db::KwSet::default();
    k.insert(Kw::Lifelink);
    g.add_effect_until_eot(l, Mod::Keywords(k), 0);
    resolve(&mut g);
    assert!(!g.is_over());
    assert_eq!(g.life(0), 5, "{}", log(&g));
}

/// Force of Nature: {G}{G}{G}{G} or 8 damage; Phantasmal Forces: {U} or it's
/// sacrificed.
#[test]
fn force_of_nature_and_phantasmal_forces_upkeep() {
    for pay in [true, false] {
        let ans = move |g: &Game| (g.kind() == Some(DecisionKind::YesNo)).then_some(if pay { Choice::Yes } else { Choice::Pass });
        let mut g = scen().battlefield(0, &["Force of Nature", "Forest", "Forest", "Forest", "Forest"]).at(Step::Upkeep, 0).start();
        resolve_with(&mut g, &ans);
        assert_eq!(g.life(0), if pay { 20 } else { 12 }, "{}", log(&g));
        let mut g = scen().battlefield(0, &["Phantasmal Forces", "Island"]).at(Step::Upkeep, 0).start();
        resolve_with(&mut g, &ans);
        assert_eq!(on_bf(&g, 0, "Phantasmal Forces"), pay, "{}", log(&g));
    }
    let mut g = scen().battlefield(0, &["Force of Nature", "Forest", "Forest", "Forest"]).at(Step::Upkeep, 0).start();
    resolve(&mut g);
    assert_eq!(g.life(0), 12, "three Forests can't pay");
}

/// Demonic Hordes: unpaid, it's tapped and an opponent chooses which of your
/// lands you sacrifice.
#[test]
fn demonic_hordes_opponent_chooses_the_land() {
    let mut g = scen().battlefield(0, &["Demonic Hordes", "Plains", "Forest", "Swamp"]).battlefield(1, &["Island"]).at(Step::Upkeep, 0).start();
    go_until(&mut g, &|_| None, &|g| g.kind() == Some(DecisionKind::ChoosePermanent));
    let d = g.pending_decision().unwrap();
    assert_eq!((d.player, d.options.len()), (1, 3), "{}", opts(&g));
    assert!(g.objs()[bf(&g, 0, "Demonic Hordes").i()].tapped);
    let f = bf(&g, 0, "Forest");
    g.choose(Choice::Card(f));
    assert!(in_gy(&g, 0, "Forest") && on_bf(&g, 0, "Plains"));
    // Paid: nothing happens. "{T}: Destroy target land."
    let mut g = scen().battlefield(0, &["Demonic Hordes", "Swamp", "Swamp", "Swamp"]).battlefield(1, &["Island"]).at(Step::Upkeep, 0).start();
    resolve_with(&mut g, &|g| (g.kind() == Some(DecisionKind::YesNo)).then_some(Choice::Yes));
    let (h, i) = (bf(&g, 0, "Demonic Hordes"), bf(&g, 1, "Island"));
    assert!(!g.objs()[h.i()].tapped);
    let t = g.tgt(i);
    activate_with(&mut g, h, 0, &move |_| Some(t));
    resolve(&mut g);
    assert!(in_gy(&g, 1, "Island"));
}

/// Scavenging Ghoul: at each end step, a corpse counter per creature that
/// died this turn, even before it entered; each one regenerates it.
#[test]
fn scavenging_ghoul_counts_the_dead() {
    // ruling: a922b8f7
    let mut g = scen()
        .battlefield(0, &["Swamp", "Swamp", "Swamp", "Swamp", "Mountain", "Mountain"])
        .hand(0, &["Scavenging Ghoul", "Lightning Bolt", "Lightning Bolt"])
        .battlefield(1, &["Grizzly Bears", "Gray Ogre"])
        .start();
    for n in ["Grizzly Bears", "Gray Ogre"] {
        let t = bf(&g, 1, n);
        cast_at(&mut g, 0, "Lightning Bolt", t);
        resolve(&mut g);
    }
    cast_with(&mut g, 0, "Scavenging Ghoul", &|_| None);
    resolve(&mut g);
    to_step(&mut g, Step::End, 0);
    resolve(&mut g);
    let c = bf(&g, 0, "Scavenging Ghoul");
    let corpse = Counter::Named(sub("counter:corpse"));
    assert_eq!(g.counters_on(c, corpse), 2, "{}", log(&g));
    to_step(&mut g, Step::End, 1);
    resolve(&mut g);
    assert_eq!(g.counters_on(c, corpse), 2, "each end step, that turn's dead: none");
    if g.turn().priority != 0 {
        g.pass();
    }
    activate(&mut g, c, 0);
    assert_eq!(g.counters_on(c, corpse), 1);
    resolve(&mut g);
    assert_eq!(g.marks_of(c).len(), 1);
}

/// Righteousness: a blocking creature; it stays one when what it blocked is
/// gone (CR 509.1g, 506.4).
#[test]
fn righteousness_targets_a_blocking_creature() {
    // ruling: b5b63adf
    let mut g = scen()
        .battlefield(0, &["Hill Giant", "Mountain"])
        .hand(0, &["Lightning Bolt"])
        .battlefield(1, &["Grizzly Bears", "Gray Ogre", "Plains"])
        .hand(1, &["Righteousness"])
        .start();
    let (a, b, o) = (bf(&g, 0, "Hill Giant"), bf(&g, 1, "Grizzly Bears"), bf(&g, 1, "Gray Ogre"));
    assert!(!g.has_option(Choice::Cast(g.card(1, "Righteousness", Zone::Hand))));
    attack(&mut g, &[a]);
    block(&mut g, &[(b, a)]);
    cast_at(&mut g, 0, "Lightning Bolt", a);
    resolve(&mut g);
    assert!(in_gy(&g, 0, "Hill Giant"));
    g.pass();
    let r = g.card(1, "Righteousness", Zone::Hand);
    g.choose(Choice::Cast(r));
    assert!(!g.has_option(g.tgt(o)));
    let t = g.tgt(b);
    until_priority(&mut g, &move |_| Some(t));
    resolve(&mut g);
    assert_eq!(pt(&g, b), (9, 9), "{}", log(&g));
}

/// Orcish Artillery: 2 to any target and 3 to you; nothing if the target is
/// gone.
#[test]
fn orcish_artillery_hurts_its_controller() {
    let mut g = scen().battlefield(0, &["Orcish Artillery"]).start();
    let c = bf(&g, 0, "Orcish Artillery");
    activate_with(&mut g, c, 0, &|_| Some(Choice::Target(Target::Player(1))));
    resolve(&mut g);
    assert_eq!((g.life(0), g.life(1)), (17, 18));
    // ruling: 01320dbe
    let mut g = scen().battlefield(0, &["Orcish Artillery"]).battlefield(1, &["Hill Giant"]).start();
    let (c, h) = (bf(&g, 0, "Orcish Artillery"), bf(&g, 1, "Hill Giant"));
    let t = g.tgt(h);
    activate_with(&mut g, c, 0, &move |_| Some(t));
    g.move_to(h, Zone::Graveyard);
    resolve(&mut g);
    assert_eq!(g.life(0), 20);
}

#[test]
fn the_hive_makes_wasps() {
    let mut g = scen().battlefield(0, &["The Hive"]).battlefield(0, &["Plains"; 5]).start();
    let h = bf(&g, 0, "The Hive");
    activate(&mut g, h, 0);
    resolve(&mut g);
    let w = all_bf(&g, "Wasp")[0];
    assert_eq!((pt(&g, w), g.types_of(w), g.colors_of(w)), ((1, 1), types::ARTIFACT | types::CREATURE, 0));
    assert!(g.has_kw(w, Kw::Flying) && g.has_subtype(w, sub("Insect")) && g.is_token(w));
}

// ---- Nether Shadow ------------------------------------------------------------------------

/// P`p`'s graveyard, from the bottom up.
fn gy(g: &Game, p: PlayerId) -> Vec<&'static str> {
    g.player(p).graveyard.iter().map(|&c| g.name(c)).collect()
}

/// From P1's turn to P0's draw step, answering yes or no to "you may".
fn shadow_returns(g: &mut Game, yes: bool) -> bool {
    let ans = move |g: &Game| (g.kind() == Some(DecisionKind::YesNo)).then_some(if yes { Choice::Yes } else { Choice::Pass });
    go_until(g, &ans, &|g| g.turn().active == 0 && g.turn().step == Step::Draw);
    on_bf(g, 0, "Nether Shadow")
}

/// "At the beginning of your upkeep, if this card is in your graveyard with
/// three or more creature cards above it, you may put this card onto the
/// battlefield" (CR 404.2, 603.4).
#[test]
fn nether_shadow_needs_three_creature_cards_above_it() {
    // ruling: fa233ef9
    let run = |cards: &[&str], yes: bool| {
        let mut g = scen().graveyard(0, cards).at(Step::End, 1).start();
        shadow_returns(&mut g, yes)
    };
    assert!(run(&["Nether Shadow", "Gray Ogre", "Grizzly Bears", "Hill Giant"], true));
    assert!(run(&["Nether Shadow", "Gray Ogre", "Plains", "Grizzly Bears", "Crusade", "Hill Giant"], true));
    assert!(!run(&["Nether Shadow", "Gray Ogre", "Grizzly Bears", "Hill Giant"], false), "you may");
    assert!(!run(&["Nether Shadow", "Gray Ogre", "Plains", "Grizzly Bears"], true), "a land isn't a creature card");
    assert!(!run(&["Gray Ogre", "Nether Shadow", "Grizzly Bears", "Hill Giant"], true), "two above, one below");
    // (Your upkeep only.)
    let mut g = scen().graveyard(0, &["Nether Shadow", "Gray Ogre", "Grizzly Bears", "Hill Giant"]).at(Step::End, 0).start();
    go_until(&mut g, &|_| None, &|g| g.turn().active == 1 && g.turn().step == Step::Draw);
    assert!(in_gy(&g, 0, "Nether Shadow"));
}

/// It comes back with haste; it is an ability, which no counterspell stops,
/// and the condition is checked again as it resolves.
#[test]
fn nether_shadow_is_an_ability_with_an_intervening_if() {
    // ruling: 64af2d5f
    let set = |hand: &[&str]| {
        let mut g = scen()
            .graveyard(0, &["Nether Shadow", "Gray Ogre", "Grizzly Bears", "Hill Giant"])
            .hand(1, hand)
            .battlefield(1, &["Island", "Island", "Swamp"])
            .at(Step::End, 1)
            .start();
        go_until(&mut g, &|_| None, &|g| !g.stack().is_empty());
        g.pass();
        g
    };
    let mut g = set(&["Counterspell"]);
    let c = g.card(1, "Counterspell", Zone::Hand);
    assert!(!g.has_option(Choice::Cast(c)), "{}", opts(&g));
    resolve_with(&mut g, &|g| (g.kind() == Some(DecisionKind::YesNo)).then_some(Choice::Yes));
    assert!(g.has_kw(bf(&g, 0, "Nether Shadow"), Kw::Haste));
    // (A creature card above it gone before it resolves: it stays.)
    let mut g = scen()
        .graveyard(0, &["Nether Shadow", "Gray Ogre", "Grizzly Bears", "Hill Giant"])
        .graveyard(1, &["Plains"])
        .hand(0, &["Ancestral Recall"])
        .battlefield(0, &["Island"])
        .at(Step::End, 1)
        .start();
    go_until(&mut g, &|_| None, &|g| !g.stack().is_empty());
    let ogre = g.card(0, "Gray Ogre", Zone::Graveyard);
    g.move_to(ogre, Zone::Hand);
    resolve_with(&mut g, &|g| (g.kind() == Some(DecisionKind::YesNo)).then_some(Choice::Yes));
    assert!(in_gy(&g, 0, "Nether Shadow"));
}

/// Four Nether Shadows: only the one with three above it triggers, and once
/// it returns no other has three.
#[test]
fn four_nether_shadows_make_no_loop() {
    // ruling: 86837074
    let mut g = scen().graveyard(0, &["Nether Shadow"; 4]).at(Step::End, 1).start();
    let bottom = g.player(0).graveyard[0];
    assert!(shadow_returns(&mut g, true));
    assert_eq!(all_bf(&g, "Nether Shadow"), vec![bottom]);
    assert_eq!(gy(&g, 0), vec!["Nether Shadow"; 3]);
}

/// Cards put into a graveyard at once go there in the order their owner
/// chooses (CR 404.3): every place of Nether Shadow is reachable.
#[test]
fn the_owner_orders_cards_that_go_to_the_graveyard_at_once() {
    // ruling: bfaa5f12
    // ruling: 0bbc6fa1
    let wrath = |place: usize| {
        let mut g = scen()
            .battlefield(0, &["Plains", "Plains", "Plains", "Plains", "Gray Ogre", "Nether Shadow", "Grizzly Bears", "Hill Giant"])
            .battlefield(1, &["Nether Shadow"])
            .hand(0, &["Wrath of God"])
            .at(Step::Main1, 0)
            .start();
        let shadow = bf(&g, 0, "Nether Shadow");
        cast_with(&mut g, 0, "Wrath of God", &|_| None);
        g.pass();
        g.pass();
        let mut asked = 0;
        while g.kind() == Some(DecisionKind::ChooseGraveyardCard) {
            assert_eq!(g.pending_decision().unwrap().player, 0);
            // (One option per card left; the spell isn't there yet.)
            assert_eq!(g.pending_decision().unwrap().options.len(), 4 - asked, "{}", opts(&g));
            assert!(in_gy(&g, 0, "Hill Giant") && !in_gy(&g, 0, "Wrath of God"));
            let next = if asked == place { Choice::Card(shadow) } else { g.pending_decision().unwrap().options.iter().map(|o| o.choice).find(|&c| c != Choice::Card(shadow)).unwrap() };
            g.choose(next);
            asked += 1;
        }
        let v = gy(&g, 0);
        assert_eq!((v.len(), v[4]), (5, "Wrath of God"), "the spell goes last");
        assert_eq!(v.iter().position(|&x| x == "Nether Shadow"), Some(place));
        // (Placed last but one, the last needs no question; once Nether
        // Shadow is placed, the rest's order is the same to every rule.)
        assert_eq!(asked, (place + 1).min(3));
        // ruling: f8ad0287
        go_until(&mut g, &|_| None, &|g| g.turn().active == 1);
        assert_eq!(gy(&g, 0), v);
        shadow_returns(&mut g, true)
    };
    assert_eq!([wrath(0), wrath(1), wrath(2), wrath(3)], [true, false, false, false]);
}

/// State-based actions (704.3), a discarded hand and cards discarded one
/// choice at a time: each its owner's order.
#[test]
fn other_simultaneous_moves_are_ordered_too() {
    let count = |g: &mut Game, name: &str| {
        let mut asked = 0;
        while !at_priority(g) {
            if g.kind() == Some(DecisionKind::ChooseGraveyardCard) {
                asked += 1;
                let c = g.card(g.pending_decision().unwrap().player, name, Zone::Graveyard);
                g.choose(if g.has_option(Choice::Card(c)) { Choice::Card(c) } else { g.pending_decision().unwrap().options[0].choice });
            } else {
                let c = g.pending_decision().unwrap().options[0].choice;
                g.choose(c);
            }
        }
        asked
    };
    // Lethal damage to both at once.
    let mut g = scen().battlefield(0, &["Nether Shadow", "Gray Ogre"]).at(Step::Main1, 0).start();
    for c in [bf(&g, 0, "Nether Shadow"), bf(&g, 0, "Gray Ogre")] {
        g.set_damage(c, 2);
    }
    g.pass();
    assert_eq!(count(&mut g, "Gray Ogre"), 1);
    assert_eq!(gy(&g, 0), ["Gray Ogre", "Nether Shadow"]);
    // Wheel of Fortune: each player's own hand.
    let mut g = scen()
        .battlefield(0, &["Mountain", "Mountain", "Mountain"])
        .hand(0, &["Wheel of Fortune", "Nether Shadow", "Plains"])
        .hand(1, &["Gray Ogre", "Nether Shadow", "Plains"])
        .at(Step::Main1, 0)
        .start();
    cast_with(&mut g, 0, "Wheel of Fortune", &|_| None);
    g.pass();
    g.pass();
    assert_eq!(count(&mut g, "Nether Shadow"), 1, "P0's one creature card needs no order: {}", log(&g));
    let creatures: Vec<&str> = gy(&g, 1).into_iter().filter(|&n| n != "Plains").collect();
    assert_eq!(creatures, ["Nether Shadow", "Gray Ogre"]);
    // Two cards discarded to hand size: the order they are chosen in.
    let mut g = scen()
        .hand(0, &["Nether Shadow", "Gray Ogre", "Plains", "Plains", "Plains", "Plains", "Plains", "Plains", "Plains"])
        .at(Step::Main2, 0)
        .start();
    let pick = |g: &Game| {
        (g.kind() == Some(DecisionKind::Discard)).then(|| Choice::Card(g.find_card(0, "Gray Ogre", Zone::Hand).unwrap_or_else(|| g.card(0, "Nether Shadow", Zone::Hand))))
    };
    go_until(&mut g, &pick, &|g| g.turn().active == 1);
    assert_eq!(gy(&g, 0), ["Gray Ogre", "Nether Shadow"], "{}", log(&g));
}

/// An Aura goes to the graveyard with its creature when both are put there
/// at once, and after it (on top) when its creature died alone (704.5m).
#[test]
fn an_aura_follows_its_creature() {
    // ruling: c3a9b16e
    let mut g = scen()
        .battlefield(0, &["Swamp", "Swamp"])
        .graveyard(0, &["Nether Shadow"])
        .hand(0, &["Animate Dead"])
        .at(Step::Main1, 0)
        .start();
    let shadow = g.card(0, "Nether Shadow", Zone::Graveyard);
    cast_at(&mut g, 0, "Animate Dead", shadow);
    resolve(&mut g);
    assert!(on_bf(&g, 0, "Nether Shadow") && on_bf(&g, 0, "Animate Dead"), "{}", log(&g));
    g.set_damage(shadow, 1);
    g.pass();
    until_priority(&mut g, &|_| None);
    assert_eq!(gy(&g, 0), ["Nether Shadow", "Animate Dead"]);
}

// ---- type-changing effects (layer 4, dependency: CR 613.8, 305.7) ---------------------------

/// The mana in `p`'s pool, WUBRGC.
fn pool(g: &Game, p: PlayerId) -> [u32; 6] {
    let a = &g.player(p).pool.amt;
    std::array::from_fn(|i| a[i] as u32)
}

/// What tapping land `c` for mana now can add (CR 605.3a), every choice.
fn taps_for(g: &Game, c: CardIdx) -> Vec<[u32; 6]> {
    fn walk(g: &Game, c: CardIdx, before: [u32; 6], out: &mut Vec<[u32; 6]>) {
        if g.objs()[c.i()].tapped && matches!(g.kind(), Some(DecisionKind::ActivateMana) | Some(DecisionKind::Priority)) {
            let after = pool(g, g.objs()[c.i()].controller);
            out.push(std::array::from_fn(|i| after[i] - before[i]));
            return;
        }
        for x in g.offered() {
            let mut h = g.clone();
            h.choose(x);
            walk(&h, c, before, out);
        }
    }
    assert!(at_priority(g));
    let mut h = g.clone();
    let mut out = Vec::new();
    if h.has_option(Choice::Yes) {
        h.choose(Choice::Yes);
        if h.has_option(Choice::Card(c)) {
            h.choose(Choice::Card(c));
            walk(&h, c, pool(g, g.objs()[c.i()].controller), &mut out);
        }
    }
    out.sort();
    out.dedup();
    out
}

const W1: [u32; 6] = [1, 0, 0, 0, 0, 0];
const B1: [u32; 6] = [0, 0, 1, 0, 0, 0];
const R1: [u32; 6] = [0, 0, 0, 1, 0, 0];
const G1: [u32; 6] = [0, 0, 0, 0, 1, 0];

/// The basic land types `c` has.
fn land_types(g: &Game, c: CardIdx) -> Vec<&'static str> {
    ["Plains", "Island", "Swamp", "Mountain", "Forest"].into_iter().filter(|t| g.has_subtype(c, sub(t))).collect()
}

fn animated(g: &Game, c: CardIdx) -> bool {
    g.is_type(c, types::CREATURE)
}

/// "All Forests are 1/1 creatures that are still lands" (CR 613.1d, 613.4b).
#[test]
fn living_lands_animate_every_forest() {
    // ruling: e89d882c
    let mut g = scen()
        .battlefield(0, &["Living Lands", "Forest", "Tropical Island", "Mountain"])
        .battlefield(1, &["Forest"])
        .hand(0, &["Forest"])
        .start();
    let (f, t, m, o) = (bf(&g, 0, "Forest"), bf(&g, 0, "Tropical Island"), bf(&g, 0, "Mountain"), bf(&g, 1, "Forest"));
    for c in [f, t, o] {
        assert!(animated(&g, c) && g.is_type(c, types::LAND));
        assert_eq!(pt(&g, c), (1, 1));
        assert_eq!(g.colors_of(c), 0, "no colour is named");
    }
    assert!(!animated(&g, m));
    assert_eq!(taps_for(&g, f), vec![G1]);
    assert_eq!(taps_for(&g, t).len(), 2);
    // One played this turn: no attack, no {T} ability (CR 302.6).
    let h = g.card(0, "Forest", Zone::Hand);
    g.choose(Choice::Play(h));
    until_priority(&mut g, &|_| None);
    assert!(animated(&g, h));
    assert!(taps_for(&g, h).is_empty());
    go_until(&mut g, &|_| None, &|g| g.kind() == Some(DecisionKind::DeclareAttackers));
    let mut asked = Vec::new();
    while g.kind() == Some(DecisionKind::DeclareAttackers) {
        asked.extend(g.offered().into_iter().filter_map(|c| if let Choice::Card(c) = c { Some(c) } else { None }));
        g.pass();
    }
    assert!(asked.contains(&f) && asked.contains(&t) && !asked.contains(&h), "{asked:?}");
}

/// "All Swamps are 1/1 black creatures that are still lands."
#[test]
fn kormus_bell_animates_every_swamp_black() {
    // ruling: 33c80f49
    // ruling: a2ecfa8b
    // ruling: e89d882c
    let mut g = scen()
        .battlefield(0, &["Kormus Bell", "Swamp", "Bad Moon", "Forest", "Mountain", "Mountain", "Mountain"])
        .battlefield(1, &["Bayou", "Swamp"])
        .hand(0, &["Stone Rain", "Lightning Bolt"])
        .start();
    let (s, b, o) = (bf(&g, 0, "Swamp"), bf(&g, 1, "Bayou"), bf(&g, 1, "Swamp"));
    for c in [s, b, o] {
        assert!(animated(&g, c) && g.is_type(c, types::LAND));
        assert_eq!(g.colors_of(c), 1 << engine::mana::B);
        assert_eq!(pt(&g, c), (2, 2), "a black creature: Bad Moon");
    }
    assert!(!animated(&g, bf(&g, 0, "Forest")));
    assert_eq!(taps_for(&g, s), vec![B1]);
    // What affects lands and what affects creatures both affect them.
    cast_at(&mut g, 0, "Stone Rain", b);
    resolve(&mut g);
    assert!(in_gy(&g, 1, "Bayou"));
    cast_at(&mut g, 0, "Lightning Bolt", o);
    resolve(&mut g);
    assert!(in_gy(&g, 1, "Swamp"));
    // In the graveyard it's a land card.
    assert!(!g.is_type(o, types::CREATURE));
}

/// Both at once, and losing the Bell: lands again, at once.
#[test]
fn an_animated_land_reverts_with_its_source() {
    let mut g = scen()
        .battlefield(0, &["Kormus Bell", "Living Lands", "Bayou", "Mountain", "Mountain"])
        .hand(0, &["Shatter"])
        .start();
    let b = bf(&g, 0, "Bayou");
    assert_eq!((pt(&g, b), g.colors_of(b)), ((1, 1), 1 << engine::mana::B));
    let bell = bf(&g, 0, "Kormus Bell");
    cast_at(&mut g, 0, "Shatter", bell);
    resolve(&mut g);
    assert!(animated(&g, b), "a Forest still");
    assert_eq!(g.colors_of(b), 0);
}

/// "All Mountains are Plains": the old land types and the rules text's
/// abilities are gone, {T}: Add {W} is there (CR 305.7); supertypes stay.
#[test]
fn conversion_makes_mountains_plains() {
    // ruling: 0d69f78d
    // ruling: 675a8a62
    let mut g = scen()
        .battlefield(0, &["Conversion", "Mountain", "Badlands", "Swamp"])
        .battlefield(1, &["Taiga"])
        .hand(0, &["Mountain"])
        .start();
    let (m, b, t) = (bf(&g, 0, "Mountain"), bf(&g, 0, "Badlands"), bf(&g, 1, "Taiga"));
    for c in [m, b, t] {
        assert_eq!(land_types(&g, c), ["Plains"], "{}", g.name(c));
    }
    assert_eq!((taps_for(&g, m), taps_for(&g, b)), (vec![W1], vec![W1]));
    assert_ne!(g.supertypes_of(m) & engine::db::supertypes::BASIC, 0);
    assert_eq!(g.supertypes_of(b) & engine::db::supertypes::BASIC, 0);
    assert_eq!(land_types(&g, bf(&g, 0, "Swamp")), ["Swamp"]);
    // A Mountain played now is a Plains at once: never {R}.
    let h = g.card(0, "Mountain", Zone::Hand);
    g.choose(Choice::Play(h));
    until_priority(&mut g, &|_| None);
    assert_eq!((land_types(&g, h), taps_for(&g, h)), (vec!["Plains"], vec![W1]));
}

/// "At the beginning of your upkeep, sacrifice this enchantment unless you
/// pay {W}{W}" (the Mountains pay for it as Plains).
#[test]
fn conversions_upkeep() {
    let run = |pay: bool| {
        let mut g = scen().battlefield(0, &["Conversion", "Mountain", "Mountain"]).at(Step::End, 1).start();
        let ans = move |g: &Game| (g.kind() != Some(DecisionKind::Priority)).then_some(if pay { Choice::Yes } else { Choice::Pass });
        go_until(&mut g, &ans, &|g| g.turn().active == 0 && g.turn().step == Step::Draw);
        (on_bf(&g, 0, "Conversion"), land_types(&g, all_bf(&g, "Mountain")[0])[0], all_bf(&g, "Mountain").iter().all(|&c| g.objs()[c.i()].tapped))
    };
    assert_eq!(run(true), (true, "Plains", true));
    assert_eq!(run(false), (false, "Mountain", false));
}

/// CR 613.8: Living Lands and Kormus Bell depend on Conversion, which
/// changes what is a Forest or a Swamp: whatever the order they came in, a
/// Taiga is a Plains and no creature.
#[test]
fn the_animating_effects_depend_on_conversion() {
    for names in [["Living Lands", "Kormus Bell", "Conversion"], ["Conversion", "Living Lands", "Kormus Bell"], ["Living Lands", "Conversion", "Kormus Bell"]] {
        let g = scen().battlefield(0, &names).battlefield(1, &["Taiga", "Badlands", "Bayou", "Forest"]).start();
        for c in [bf(&g, 1, "Taiga"), bf(&g, 1, "Badlands")] {
            assert_eq!(land_types(&g, c), ["Plains"]);
            assert!(!animated(&g, c), "{names:?}: {}", g.name(c));
        }
        assert!(animated(&g, bf(&g, 1, "Bayou")) && animated(&g, bf(&g, 1, "Forest")));
    }
}

/// The lords and the counts read the types layer 4 leaves (Nightmare's
/// Swamps, islandwalk); a lord that isn't a land is no part of it.
#[test]
fn counts_read_the_changed_types() {
    let g = scen().battlefield(0, &["Nightmare", "Conversion", "Badlands", "Swamp", "Goblin King"]).battlefield(1, &["Mountain"]).start();
    assert_eq!(pt(&g, bf(&g, 0, "Nightmare")), (1, 1), "the Badlands is no Swamp");
    let g = scen().battlefield(0, &["Keldon Warlord", "Living Lands", "Forest", "Forest"]).start();
    assert_eq!(pt(&g, bf(&g, 0, "Keldon Warlord")), (3, 3), "the Forests are creatures");
}

// ---- Gaea's Liege -----------------------------------------------------------------------------

fn liege_on(g: &mut Game, l: CardIdx, land: CardIdx) {
    let t = g.tgt(land);
    activate_with(g, l, 0, &move |_| Some(t));
    resolve(g);
}

/// Its power and toughness (CR 604.3: everywhere; 208.2a), and as it attacks.
#[test]
fn gaeas_liege_counts_forests() {
    // ruling: 8e212775
    let mut g = scen()
        .battlefield(0, &["Gaea's Liege", "Forest", "Bayou", "Swamp"])
        .battlefield(1, &["Forest", "Taiga", "Tropical Island"])
        .hand(0, &["Gaea's Liege"])
        .start();
    let l = bf(&g, 0, "Gaea's Liege");
    assert_eq!(pt(&g, l), (2, 2));
    let h = g.card(0, "Gaea's Liege", Zone::Hand);
    assert_eq!(pt(&g, h), (2, 2));
    go_until(&mut g, &|_| None, &|g| g.kind() == Some(DecisionKind::DeclareAttackers));
    assert_eq!(pt(&g, l), (2, 2));
    g.choose(Choice::Card(l));
    if g.kind() == Some(DecisionKind::DeclareAttackers) {
        assert_eq!(pt(&g, l), (2, 2), "while attackers are declared");
        g.pass();
    }
    assert_eq!(pt(&g, l), (3, 3));
    to_step(&mut g, Step::Main2, 0);
    assert_eq!((g.life(1), pt(&g, l)), (17, (2, 2)));
}

/// "{T}: Target land becomes a Forest until this creature leaves the
/// battlefield" (CR 305.7, 611.2b).
#[test]
fn gaeas_liege_makes_forests_while_it_stays() {
    // ruling: 73d265c0
    // ruling: 675a8a62
    let mut g = scen()
        .battlefield(0, &["Gaea's Liege", "Forest", "Swamp", "Swamp", "Mountain"])
        .battlefield(1, &["Badlands", "Mountain"])
        .hand(0, &["Lightning Bolt"])
        .start();
    let (l, b) = (bf(&g, 0, "Gaea's Liege"), bf(&g, 1, "Badlands"));
    liege_on(&mut g, l, b);
    assert_eq!(land_types(&g, b), ["Forest"]);
    assert_eq!(g.supertypes_of(b) & engine::db::supertypes::BASIC, 0, "still nonbasic");
    g.pass();
    assert_eq!(taps_for(&g, b), vec![G1]);
    // It lasts past the turn, untapped Liege or not.
    to_step(&mut g, Step::Main1, 1);
    assert_eq!(land_types(&g, b), ["Forest"]);
    to_step(&mut g, Step::Main1, 0);
    let m = bf(&g, 1, "Mountain");
    liege_on(&mut g, l, m);
    assert_eq!((land_types(&g, b), land_types(&g, m)), (vec!["Forest"], vec!["Forest"]));
    assert_ne!(g.supertypes_of(m) & engine::db::supertypes::BASIC, 0, "still basic");
    cast_at(&mut g, 0, "Lightning Bolt", l);
    resolve(&mut g);
    assert!(in_gy(&g, 0, "Gaea's Liege"), "{}", log(&g));
    assert_eq!((land_types(&g, b), land_types(&g, m)), (vec!["Swamp", "Mountain"], vec!["Mountain"]));
    to_step(&mut g, Step::Upkeep, 1);
    assert_eq!(taps_for(&g, m), vec![R1]);
}

/// The Liege gone before its ability resolves: no effect (CR 611.2b).
#[test]
fn gaeas_liege_gone_makes_no_forest() {
    let mut g = scen().battlefield(0, &["Gaea's Liege", "Forest", "Swamp", "Mountain"]).hand(0, &["Lightning Bolt"]).start();
    let (l, s) = (bf(&g, 0, "Gaea's Liege"), bf(&g, 0, "Swamp"));
    let t = g.tgt(s);
    activate_with(&mut g, l, 0, &move |_| Some(t));
    cast_at(&mut g, 0, "Lightning Bolt", l);
    resolve(&mut g);
    resolve(&mut g);
    assert!(g.stack().is_empty());
    assert_eq!(land_types(&g, s), ["Swamp"]);
}

/// Conversion depends on the Liege's effect (it changes what is a
/// Mountain), whichever came first: the land is a Forest (CR 613.8a), and
/// Living Lands animates it, Kormus Bell no more.
#[test]
fn the_lieges_forest_with_conversion_and_living_lands() {
    for (a, b) in [("Conversion", "Plains"), ("Plains", "Conversion")] {
        let mut g = scen()
            .battlefield(0, &["Gaea's Liege", "Forest", "Living Lands", "Kormus Bell", a, b])
            .battlefield(1, &["Mountain", "Swamp", "Mountain"])
            .start();
        let (l, s) = (bf(&g, 0, "Gaea's Liege"), bf(&g, 1, "Swamp"));
        let m = all_bf(&g, "Mountain");
        liege_on(&mut g, l, m[0]);
        assert_eq!(land_types(&g, m[0]), ["Forest"]);
        assert!(animated(&g, m[0]));
        assert_eq!((land_types(&g, m[1]), animated(&g, m[1])), (vec!["Plains"], false));
        assert_eq!(g.colors_of(s), 1 << engine::mana::B);
        to_step(&mut g, Step::Main1, 1);
        to_step(&mut g, Step::Main1, 0);
        liege_on(&mut g, l, s);
        assert_eq!((land_types(&g, s), animated(&g, s), g.colors_of(s)), (vec!["Forest"], true, 0));
    }
}

// ---- Gauntlet of Might ------------------------------------------------------------------------

/// "Red creatures get +1/+1. Whenever a Mountain is tapped for mana, its
/// controller adds an additional {R}" (CR 605.1b, 605.4a), whoever controls
/// the Mountain.
#[test]
fn gauntlet_of_might_pumps_and_adds_red() {
    // ruling: fea8e44f
    let mut g = scen()
        .battlefield(0, &["Gauntlet of Might", "Mountain", "Badlands", "Swamp", "Gray Ogre", "Grizzly Bears"])
        .battlefield(1, &["Mountain", "Hill Giant"])
        .start();
    assert_eq!(pt(&g, bf(&g, 0, "Gray Ogre")), (3, 3));
    assert_eq!(pt(&g, bf(&g, 1, "Hill Giant")), (4, 4));
    assert_eq!(pt(&g, bf(&g, 0, "Grizzly Bears")), (2, 2));
    assert_eq!(taps_for(&g, bf(&g, 0, "Mountain")), vec![[0, 0, 0, 2, 0, 0]]);
    let mut b = taps_for(&g, bf(&g, 0, "Badlands"));
    b.sort();
    assert_eq!(b, vec![[0, 0, 0, 2, 0, 0], [0, 0, 1, 1, 0, 0]], "red too, tapped for black");
    assert_eq!(taps_for(&g, bf(&g, 0, "Swamp")), vec![B1]);
    g.pass();
    assert_eq!(taps_for(&g, bf(&g, 1, "Mountain")), vec![[0, 0, 0, 2, 0, 0]], "its controller adds it");
}

/// Payments count it (Hill Giant {3}{R} from two Mountains, for either
/// player), each Gauntlet once; tapped for a Plains' mana under Conversion,
/// nothing.
#[test]
fn gauntlets_mana_pays_for_spells() {
    for p in [0u8, 1] {
        let mut g = scen()
            .battlefield(0, &["Gauntlet of Might"])
            .battlefield(p, &["Mountain", "Mountain"])
            .hand(p, &["Hill Giant"])
            .at(Step::Main1, p)
            .start();
        cast_with(&mut g, p, "Hill Giant", &|_| None);
        resolve(&mut g);
        assert_eq!(pt(&g, bf(&g, p, "Hill Giant")), (4, 4));
        assert_eq!(pool(&g, p), [0; 6]);
    }
    let g = scen().battlefield(0, &["Gauntlet of Might", "Mountain"]).battlefield(1, &["Gauntlet of Might"]).hand(0, &["Hill Giant", "Gray Ogre"]).start();
    assert!(g.has_option(Choice::Cast(g.card(0, "Gray Ogre", Zone::Hand))), "three red from one Mountain");
    assert!(!g.has_option(Choice::Cast(g.card(0, "Hill Giant", Zone::Hand))));
    let g = scen().battlefield(0, &["Gauntlet of Might", "Conversion", "Mountain"]).start();
    assert_eq!(taps_for(&g, bf(&g, 0, "Mountain")), vec![W1]);
}

// ---- leaving combat (CR 506.4) ----------------------------------------------------------------

/// An attacking Forest stops being a creature with Living Lands gone: it
/// leaves combat and deals no damage; a Forest that blocked leaves the
/// attacker blocked (CR 509.1h).
#[test]
fn an_animated_land_leaves_combat_with_its_creature_type() {
    let mut g = scen()
        .battlefield(0, &["Forest", "Grizzly Bears"])
        .battlefield(1, &["Living Lands", "Forest", "Plains", "Plains"])
        .hand(1, &["Disenchant"])
        .start();
    let (f, b, o, ll) = (bf(&g, 0, "Forest"), bf(&g, 0, "Grizzly Bears"), bf(&g, 1, "Forest"), bf(&g, 1, "Living Lands"));
    attack(&mut g, &[f, b]);
    block(&mut g, &[(o, b)]);
    g.pass();
    cast_at(&mut g, 1, "Disenchant", ll);
    resolve(&mut g);
    assert!(!g.objs()[f.i()].attacking && g.objs()[o.i()].blocking.is_none(), "{}", log(&g));
    assert!(g.objs()[b.i()].blocked);
    to_step(&mut g, Step::Main2, 0);
    assert_eq!(g.life(1), 20);
    assert!(on_bf(&g, 1, "Forest"));
}

// ---- Jade Statue ------------------------------------------------------------------------------

/// "{2}: This artifact becomes a 3/6 Golem artifact creature until end of
/// combat. Activate only during combat" (CR 511.3: until the combat phase
/// ends).
#[test]
fn jade_statue_fights_until_end_of_combat() {
    // ruling: 197e289f
    // ruling: e89d882c
    let mut g = scen().battlefield(0, &["Jade Statue", "Mountain", "Mountain"]).start();
    let j = bf(&g, 0, "Jade Statue");
    assert!(!can_activate(&g, j, 0), "a main phase");
    to_step(&mut g, Step::BeginCombat, 0);
    activate(&mut g, j, 0);
    resolve(&mut g);
    assert!(animated(&g, j) && g.is_type(j, types::ARTIFACT) && g.has_subtype(j, sub("Golem")));
    assert_eq!(pt(&g, j), (3, 6));
    attack(&mut g, &[j]);
    to_step(&mut g, Step::EndCombat, 0);
    assert!(animated(&g, j), "still during the end of combat step");
    to_step(&mut g, Step::Main2, 0);
    assert!(!animated(&g, j) && !g.has_subtype(j, sub("Golem")) && !can_activate(&g, j, 0));
    assert_eq!(g.life(1), 17);
    // One under your control only since this turn began can't attack, but
    // blocks.
    let mut g = scen().battlefield_new(0, &["Jade Statue"]).battlefield(0, &["Mountain", "Mountain", "Grizzly Bears"]).start();
    let j = bf(&g, 0, "Jade Statue");
    to_step(&mut g, Step::BeginCombat, 0);
    activate(&mut g, j, 0);
    resolve(&mut g);
    go_until(&mut g, &|_| None, &|g| g.kind() == Some(DecisionKind::DeclareAttackers));
    while g.kind() == Some(DecisionKind::DeclareAttackers) {
        assert!(!g.has_option(Choice::Card(j)));
        g.pass();
    }
}

/// It blocks, and what triggers at end of combat sees a creature: Cockatrice
/// destroys it.
#[test]
fn jade_statue_at_end_of_combat() {
    // ruling: 1f2f3635
    let mut g = scen().battlefield(0, &["Cockatrice", "Clockwork Beast"]).battlefield(1, &["Jade Statue", "Mountain", "Mountain"]).start();
    let (c, j) = (bf(&g, 0, "Cockatrice"), bf(&g, 1, "Jade Statue"));
    g.effects_mut().clear();
    let cb = bf(&g, 0, "Clockwork Beast");
    attack(&mut g, &[cb]);
    g.pass();
    activate(&mut g, j, 0);
    resolve(&mut g);
    block(&mut g, &[(j, cb)]);
    to_step(&mut g, Step::EndCombat, 0);
    assert!(animated(&g, j) && g.is_type(j, types::ARTIFACT) && g.objs()[j.i()].blocking == Some(cb));
    let _ = c;
    // Attacking, blocked by Cockatrice: destroyed at end of combat.
    let mut g = scen().battlefield(0, &["Jade Statue", "Mountain", "Mountain"]).battlefield(1, &["Cockatrice"]).start();
    let (j, c) = (bf(&g, 0, "Jade Statue"), bf(&g, 1, "Cockatrice"));
    to_step(&mut g, Step::BeginCombat, 0);
    activate(&mut g, j, 0);
    resolve(&mut g);
    attack(&mut g, &[j]);
    block(&mut g, &[(c, j)]);
    resolve(&mut g);
    to_step(&mut g, Step::EndCombat, 0);
    resolve(&mut g);
    assert!(in_gy(&g, 0, "Jade Statue"), "{}", log(&g));
}

/// A delayed triggered ability that refers to it still affects it when it's
/// no creature any more: Stone Giant destroys it at the next end step.
#[test]
fn jade_statue_is_destroyed_by_a_delayed_ability_as_a_noncreature() {
    // ruling: a535f7bf
    let mut g = scen().battlefield(0, &["Jade Statue", "Stone Giant", "Mountain", "Mountain"]).start();
    let (j, s) = (bf(&g, 0, "Jade Statue"), bf(&g, 0, "Stone Giant"));
    g.add_effect_until_eot(s, Mod::Pt(5, 0), 0);
    to_step(&mut g, Step::BeginCombat, 0);
    activate(&mut g, j, 0);
    resolve(&mut g);
    let t = g.tgt(j);
    activate_with(&mut g, s, 0, &move |_| Some(t));
    resolve(&mut g);
    assert!(g.has_kw(j, Kw::Flying));
    to_step(&mut g, Step::Main2, 0);
    assert!(!animated(&g, j) && on_bf(&g, 0, "Jade Statue"));
    to_step(&mut g, Step::End, 0);
    resolve(&mut g);
    assert!(in_gy(&g, 0, "Jade Statue"), "{}", log(&g));
}

/// Animated by another effect, its own ability makes it 3/6 and a Golem in
/// addition to that effect's creature types; that effect is back after
/// combat.
#[test]
fn jade_statue_animated_by_another_effect() {
    // ruling: f321918f
    let mut g = scen().battlefield(0, &["Jade Statue", "Mountain", "Mountain"]).start();
    let j = bf(&g, 0, "Jade Statue");
    g.add_effect_until_eot(j, Mod::Types { add: types::CREATURE, subtypes: vec![sub("Wall")], replace: false }, 0);
    g.add_effect_until_eot(j, Mod::SetPt(4, 4), 0);
    to_step(&mut g, Step::BeginCombat, 0);
    assert_eq!(pt(&g, j), (4, 4));
    activate(&mut g, j, 0);
    resolve(&mut g);
    assert_eq!(pt(&g, j), (3, 6));
    assert!(g.has_subtype(j, sub("Wall")) && g.has_subtype(j, sub("Golem")));
    to_step(&mut g, Step::Main2, 0);
    assert_eq!(pt(&g, j), (4, 4));
    assert!(animated(&g, j) && g.has_subtype(j, sub("Wall")) && !g.has_subtype(j, sub("Golem")));
}

// ---- Two-Headed Giant of Foriys (CR 509.1b, 510.1d) -------------------------------------------

const THG: &str = "Two-Headed Giant of Foriys";

/// "Can block an additional creature each combat": none, either or both of
/// two attackers, two of three.
#[test]
fn two_headed_giant_blocks_up_to_two() {
    let mut g = scen().battlefield(0, &["Grizzly Bears", "Gray Ogre", "Hill Giant"]).battlefield(1, &[THG]).start();
    let t = bf(&g, 1, THG);
    let a = [bf(&g, 0, "Grizzly Bears"), bf(&g, 0, "Gray Ogre"), bf(&g, 0, "Hill Giant")];
    attack(&mut g, &a);
    go_until(&mut g, &|_| None, &|g| g.kind() == Some(DecisionKind::DeclareBlockers));
    // Every set of at most two attackers is reached by exactly one line.
    fn walk(g: &Game, t: CardIdx, a: &[CardIdx], out: &mut Vec<Vec<usize>>) {
        if g.kind() != Some(DecisionKind::DeclareBlockers) {
            let mut v: Vec<usize> = g.blocked_by(t).iter().map(|c| a.iter().position(|x| x == c).unwrap()).collect();
            v.sort();
            out.push(v);
            return;
        }
        for c in g.offered() {
            let mut h = g.clone();
            h.choose(c);
            walk(&h, t, a, out);
        }
    }
    let mut out = Vec::new();
    walk(&g, t, &a, &mut out);
    out.sort();
    assert_eq!(out, vec![vec![], vec![0], vec![0, 1], vec![0, 2], vec![1], vec![1, 2], vec![2]]);
}

/// The Giant's 4 damage is divided among the two as its controller chooses
/// (CR 510.1d), theirs all goes to it; both are blocked.
#[test]
fn two_headed_giant_divides_its_damage() {
    for n in 0..=4u8 {
        let mut g = scen().battlefield(0, &["Grizzly Bears", "Gray Ogre"]).battlefield(1, &[THG]).start();
        let (a, b) = (bf(&g, 0, "Grizzly Bears"), bf(&g, 0, "Gray Ogre"));
        attack(&mut g, &[a, b]);
        go_until(&mut g, &|_| None, &|g| g.kind() == Some(DecisionKind::DeclareBlockers));
        g.choose(Choice::Card(a));
        g.choose(Choice::Card(b));
        assert!(g.objs()[a.i()].blocked && g.objs()[b.i()].blocked);
        go_until(&mut g, &|_| None, &|g| g.kind() == Some(DecisionKind::AssignDamage));
        assert_eq!(g.pending_decision().unwrap().player, 1, "its controller divides");
        g.choose(Choice::Number(n));
        to_step(&mut g, Step::Main2, 0);
        assert_eq!(in_gy(&g, 0, "Grizzly Bears"), n >= 2, "{n}\n{}", log(&g));
        assert_eq!(in_gy(&g, 0, "Gray Ogre"), n <= 2, "{n}");
        assert!(in_gy(&g, 1, THG), "2 + 2 damage");
        assert_eq!(g.life(1), 20);
    }
}

/// One of the two gone before damage: all of it to the other; and the Giant
/// destroyed leaves both blocked.
#[test]
fn two_headed_giant_when_an_attacker_leaves() {
    for first in [true, false] {
        let mut g = scen()
            .battlefield(0, &["Grizzly Bears", "Gray Ogre", "Mountain"])
            .battlefield(1, &[THG])
            .hand(0, &["Lightning Bolt"])
            .start();
        let (a, b) = (bf(&g, 0, "Grizzly Bears"), bf(&g, 0, "Gray Ogre"));
        attack(&mut g, &[a, b]);
        go_until(&mut g, &|_| None, &|g| g.kind() == Some(DecisionKind::DeclareBlockers));
        g.choose(Choice::Card(a));
        g.choose(Choice::Card(b));
        cast_at(&mut g, 0, "Lightning Bolt", if first { a } else { b });
        resolve(&mut g);
        to_step(&mut g, Step::Main2, 0);
        assert!(in_gy(&g, 0, "Grizzly Bears") && in_gy(&g, 0, "Gray Ogre"), "{}", log(&g));
        assert!(on_bf(&g, 1, THG));
        assert_eq!(g.life(1), 20);
    }
    let mut g = scen()
        .battlefield(0, &["Grizzly Bears", "Gray Ogre", "Plains"])
        .battlefield(1, &[THG])
        .hand(0, &["Swords to Plowshares"])
        .start();
    let (t, a, b) = (bf(&g, 1, THG), bf(&g, 0, "Grizzly Bears"), bf(&g, 0, "Gray Ogre"));
    attack(&mut g, &[a, b]);
    go_until(&mut g, &|_| None, &|g| g.kind() == Some(DecisionKind::DeclareBlockers));
    g.choose(Choice::Card(a));
    g.choose(Choice::Card(b));
    cast_at(&mut g, 0, "Swords to Plowshares", t);
    resolve(&mut g);
    to_step(&mut g, Step::Main2, 0);
    assert_eq!(g.life(1), 24, "blocked: no damage");
}

/// Two Giants, each attacker blocked by both; and "becomes blocked by" and
/// "blocks" triggers for each pair (CR 509.3d-e): a Cockatrice blocked by a
/// Giant that blocks another too.
#[test]
fn two_headed_giants_with_other_abilities() {
    let mut g = scen().battlefield(0, &["Cockatrice", "Gray Ogre"]).battlefield(1, &["Giant Spider", THG]).start();
    let (t, c, b) = (bf(&g, 1, THG), bf(&g, 0, "Gray Ogre"), bf(&g, 0, "Cockatrice"));
    let _ = b;
    attack(&mut g, &[c]);
    assert!(!offers_block(&mut g, t, b));
    // Flying: the Giant can't block the Cockatrice; on the ground it does.
    let mut g = scen().battlefield(0, &["Thicket Basilisk", "Gray Ogre"]).battlefield(1, &[THG]).start();
    let (t, c, b) = (bf(&g, 1, THG), bf(&g, 0, "Gray Ogre"), bf(&g, 0, "Thicket Basilisk"));
    attack(&mut g, &[b, c]);
    block(&mut g, &[(t, c)]);
    assert!(g.stack().is_empty());
    let mut g = scen().battlefield(0, &["Thicket Basilisk", "Gray Ogre"]).battlefield(1, &[THG]).start();
    let (c, b) = (bf(&g, 0, "Gray Ogre"), bf(&g, 0, "Thicket Basilisk"));
    attack(&mut g, &[b, c]);
    go_until(&mut g, &|_| None, &|g| g.kind() == Some(DecisionKind::DeclareBlockers));
    g.choose(Choice::Card(b));
    g.choose(Choice::Card(c));
    assert_eq!(g.stack().len(), 1);
    // Regenerated (removed from combat): it deals no damage, they stay
    // blocked.
    let mut g = scen().battlefield(0, &["Grizzly Bears", "Gray Ogre", "Hill Giant"]).battlefield(1, &[THG, THG]).start();
    let a = [bf(&g, 0, "Grizzly Bears"), bf(&g, 0, "Gray Ogre"), bf(&g, 0, "Hill Giant")];
    attack(&mut g, &a);
    go_until(&mut g, &|_| None, &|g| g.kind() == Some(DecisionKind::DeclareBlockers));
    for x in [a[0], a[1], a[1], a[2]] {
        g.choose(Choice::Card(x));
    }
    assert!(a.iter().all(|x| g.objs()[x.i()].blocked));
    assert_eq!(g.blockers_of(a[1]).len(), 2);
    go_until(&mut g, &|g| (g.kind() == Some(DecisionKind::AssignDamage)).then(|| g.offered()[0]), &|g| g.turn().step == Step::Main2);
    assert_eq!(g.life(1), 20);
    g.check_invariants().unwrap();
}

/// "Sacrifice this creature / this enchantment": only its controller can
/// (CR 701.21a): under another player's control by then, it stays.
#[test]
fn a_permanent_is_sacrificed_only_by_its_controller() {
    let mut g = scen().battlefield(0, &["Dragon Whelp", "Mountain", "Mountain", "Mountain", "Mountain"]).start();
    let w = bf(&g, 0, "Dragon Whelp");
    for _ in 0..4 {
        activate(&mut g, w, 0);
        resolve(&mut g);
    }
    g.take_control(w, 1);
    to_step(&mut g, Step::End, 0);
    resolve(&mut g);
    assert!(on_bf(&g, 0, "Dragon Whelp"), "{}", log(&g));
    let mut g = scen().battlefield(0, &["Conversion", "Forest"]).at(Step::End, 1).start();
    go_until(&mut g, &|_| None, &|g| !g.stack().is_empty());
    let c = bf(&g, 0, "Conversion");
    g.take_control(c, 1);
    resolve(&mut g);
    assert!(on_bf(&g, 0, "Conversion"), "{}", log(&g));
}

/// An animated land is a creature a Clone may copy: the copiable values are
/// the land's own (CR 707.2), and the copy, a Forest, is animated too.
#[test]
fn a_clone_of_an_animated_forest_is_an_animated_forest() {
    let mut g = scen().battlefield(0, &["Living Lands", "Island", "Island", "Island", "Island"]).battlefield(1, &["Forest"]).hand(0, &["Clone"]).start();
    let f = bf(&g, 1, "Forest");
    let c = g.card(0, "Clone", Zone::Hand);
    cast_with(&mut g, 0, "Clone", &|_| None);
    resolve_with(&mut g, &move |g| if g.kind() == Some(DecisionKind::YesNo) { Some(Choice::Yes) } else { Some(Choice::Card(f)) });
    assert!(g.battlefield().contains(&c) && g.name(c) == "Forest", "{}", log(&g));
    assert_eq!((g.types_of(c), pt(&g, c), land_types(&g, c)), (types::LAND | types::CREATURE, (1, 1), vec!["Forest"]));
    let ll = bf(&g, 0, "Living Lands");
    g.move_to(ll, Zone::Graveyard);
    assert!(g.battlefield().contains(&c) && !animated(&g, c));
}
