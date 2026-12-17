//! Limited Edition Alpha, lane A: the Auras (ENGINE.md 290.1). Test names
//! cite the CR; `// ruling:` marks the Scryfall ruling a test covers.

use engine::db::{AbilitySlot, CardDb, Counter, Kw};
use engine::game::StackKind;
use engine::mana::{B, G, R, U, W};
use engine::testkit::Scenario;
use engine::{CardIdx, Choice, DecisionKind, Game, PlayerId, Step, Zone};

fn db() -> &'static CardDb {
    CardDb::alpha()
}

fn on(db: &'static CardDb) -> Scenario {
    Scenario::new(db)
        .spec(|s| {
            s.auto_single = false;
            s.log = true;
        })
        .library(0, &["Island"; 20])
        .library(1, &["Island"; 20])
        .at(Step::Main1, 0)
}

fn scen() -> Scenario {
    on(db())
}

fn at_priority(g: &Game) -> bool {
    g.kind() == Some(DecisionKind::Priority)
}

fn act(c: CardIdx, i: u8) -> Choice {
    Choice::Ability(c, AbilitySlot::Activated(i))
}

fn bf(g: &Game, p: PlayerId, name: &str) -> CardIdx {
    g.card(p, name, Zone::Battlefield)
}

fn gone(g: &Game, p: PlayerId, name: &str) -> bool {
    g.count_in(p, name, Zone::Graveyard) > 0
}

fn log(g: &Game) -> String {
    g.log_lines().join("\n")
}

fn pt(g: &Game, c: CardIdx) -> (i64, i64) {
    (g.power(c) as i64, g.toughness(c) as i64)
}

/// The source of the top ability of the stack.
fn source(g: &Game) -> CardIdx {
    match g.stack().last().unwrap().kind {
        StackKind::Ability { source, .. } => source.idx,
        ref k => panic!("{k:?}"),
    }
}

fn decider(g: &Game) -> PlayerId {
    g.pending_decision().unwrap().player
}

/// Pay with the first source offered until the payment is over.
fn pay(g: &mut Game) {
    let paying = |g: &Game| matches!(g.kind(), Some(DecisionKind::PayMana) | Some(DecisionKind::ChooseMana) | Some(DecisionKind::PayPool));
    g.pass_cast_mana();
    g.drive_until(|g| at_priority(g) || g.kind() != Some(DecisionKind::PayMana));
    while paying(g) {
        let c = g.pending_decision().unwrap().options[0].choice;
        g.choose(c);
        g.drive_until(|g| at_priority(g) || !paying(g));
    }
}

/// Run the stack down, the first option for whatever is asked.
fn settle(g: &mut Game) {
    for _ in 0..300 {
        g.drive_until(|g| (g.stack().is_empty() && at_priority(g)) || !at_priority(g));
        if g.stack().is_empty() && at_priority(g) {
            return;
        }
        let c = g.pending_decision().unwrap().options[0].choice;
        g.choose(c);
    }
    panic!("settle: no progress\n{}", log(g));
}

/// Cast `name` from the decider's hand at `t`.
fn cast_at(g: &mut Game, name: &str, t: CardIdx) {
    let c = g.card(decider(g), name, Zone::Hand);
    g.choose(Choice::Cast(c));
    g.drive_until(|g| g.kind() == Some(DecisionKind::Target));
    g.choose(g.tgt(t));
    pay(g);
}

/// Cast `name` at player `p`.
fn cast_at_player(g: &mut Game, name: &str, p: PlayerId) {
    let c = g.card(decider(g), name, Zone::Hand);
    g.choose(Choice::Cast(c));
    g.drive_until(|g| g.kind() == Some(DecisionKind::Target));
    g.choose(Choice::Target(engine::Target::Player(p)));
    pay(g);
}

/// Cast `name`, which has no target.
fn cast(g: &mut Game, name: &str) {
    let c = g.card(decider(g), name, Zone::Hand);
    g.choose(Choice::Cast(c));
    pay(g);
}

/// Is `t` a legal target as the decider casts `name`?
fn can_target(g: &Game, name: &str, t: CardIdx) -> bool {
    let mut g = g.clone();
    let c = g.card(decider(&g), name, Zone::Hand);
    if !g.has_option(Choice::Cast(c)) {
        return false;
    }
    g.choose(Choice::Cast(c));
    g.drive_until(|g| g.kind() == Some(DecisionKind::Target));
    g.has_option(g.tgt(t))
}

/// Activate `c`'s mana ability with priority, if it may (`ActivateMana`, CR
/// 605.3a).
fn try_mana(g: &mut Game, c: CardIdx) -> bool {
    if !g.has_option(Choice::Yes) {
        return false;
    }
    let mut h = g.clone();
    h.choose(Choice::Yes);
    if !h.has_option(Choice::Card(c)) {
        return false;
    }
    h.choose(Choice::Card(c));
    while !at_priority(&h) {
        h.choose(Choice::Pass);
    }
    *g = h;
    true
}

/// Tap `c` for mana.
fn mana(g: &mut Game, c: CardIdx) {
    assert!(try_mana(g, c), "no mana ability of {}: {:?}\n{}", g.name(c), g.options_desc(), log(g));
}

fn activate(g: &mut Game, c: CardIdx, i: u8) {
    g.choose(act(c, i));
    pay(g);
}

/// Tap `t` with Icy Manipulator ("{1}, {T}: Tap target artifact, creature or
/// land").
fn icy(g: &mut Game, p: PlayerId, t: CardIdx) {
    let icy = bf(g, p, "Icy Manipulator");
    g.choose(act(icy, 0));
    g.drive_until(|g| g.kind() == Some(DecisionKind::Target));
    g.choose(g.tgt(t));
    pay(g);
}

/// Pass, decline attacks and blocks, first option otherwise, until `stop`.
fn quiet_until(g: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..10_000 {
        if stop(g) {
            return;
        }
        let d = g.pending_decision().expect("game running");
        let c = match d.kind {
            DecisionKind::Priority | DecisionKind::DeclareAttackers | DecisionKind::DeclareBlockers => Choice::Pass,
            _ => d.options[0].choice,
        };
        g.choose(c);
    }
    panic!("quiet_until: no progress\n{}", log(g));
}

/// P`p`'s next upkeep, its triggers on the stack.
fn next_upkeep(g: &mut Game, p: PlayerId) {
    let now = g.turn().number;
    quiet_until(g, |g| g.turn().number > now && g.turn().active == p && g.turn().step == Step::Upkeep && at_priority(g));
}

/// P`p`'s next main phase 1.
fn next_main(g: &mut Game, p: PlayerId) {
    let now = g.turn().number;
    quiet_until(g, |g| g.turn().number > now && g.turn().active == p && g.turn().step == Step::Main1 && at_priority(g) && g.stack().is_empty());
}

/// Attack with `with` and go on to the declaration of blockers (or past it).
fn attack(g: &mut Game, with: &[CardIdx]) {
    quiet_until(g, |g| g.kind() == Some(DecisionKind::DeclareAttackers));
    for &a in with {
        g.choose(Choice::Card(a));
    }
    g.choose(Choice::Pass);
    let done = |g: &Game| g.kind() == Some(DecisionKind::DeclareBlockers) || g.obj(with[0]).blocked || !matches!(g.turn().step, Step::DeclareAttackers | Step::DeclareBlockers);
    for _ in 0..100 {
        if done(g) {
            return;
        }
        assert!(at_priority(g), "{:?}", g.kind());
        g.pass();
    }
    panic!("attack: no progress\n{}", log(g));
}

/// Every sequence of block choices the declaration offers: whom each potential
/// blocker (in slot order) blocks.
fn declarations(g: &Game) -> Vec<Vec<Option<CardIdx>>> {
    if g.kind() != Some(DecisionKind::DeclareBlockers) {
        return vec![Vec::new()];
    }
    let mut out = Vec::new();
    for o in &g.pending_decision().unwrap().options {
        let mut h = g.clone();
        h.choose(o.choice);
        let b = if let Choice::Card(a) = o.choice { Some(a) } else { None };
        for mut rest in declarations(&h) {
            rest.insert(0, b);
            out.push(rest);
        }
    }
    out
}

/// Attacking with `a` alone: may the opponent's creatures block it, in slot
/// order?
fn may_block(g: &Game, a: CardIdx) -> Vec<bool> {
    let mut g = g.clone();
    attack(&mut g, &[a]);
    let d = declarations(&g);
    (0..d[0].len()).map(|k| d.iter().any(|x| x[k] == Some(a))).collect()
}

// ---- plain bonuses ---------------------------------------------------------

/// "Enchanted creature gets +N/+N" (CR 613.4c) and the keyword Auras
/// (613.1f), each cast at a creature and resolved (303.4a, 608.3c); off the
/// battlefield the bonus ends.
#[test]
fn the_plain_auras_give_their_bonuses_cr613() {
    for (name, p, t, kw) in [
        ("Holy Strength", 1, 2, None),
        ("Unholy Strength", 2, 1, None),
        ("Weakness", -2, -1, None),
        ("Holy Armor", 0, 2, None),
        ("Web", 0, 2, Some(Kw::Reach)),
        ("Flight", 0, 0, Some(Kw::Flying)),
        ("Lance", 0, 0, Some(Kw::FirstStrike)),
        ("Fear", 0, 0, Some(Kw::Fear)),
    ] {
        let mut g = scen().battlefield(0, &["Hill Giant", "Sol Ring"]).hand(0, &[name, "Disenchant"]).pool(0, [4, 4, 4, 4, 4, 0], 0).start();
        let giant = bf(&g, 0, "Hill Giant");
        assert!(!can_target(&g, name, bf(&g, 0, "Sol Ring")), "{name}: enchant creature");
        cast_at(&mut g, name, giant);
        settle(&mut g);
        let aura = bf(&g, 0, name);
        assert_eq!(g.obj(aura).attached.map(|r| r.idx), Some(giant), "{name}");
        assert_eq!(pt(&g, giant), (3 + p, 3 + t), "{name}");
        if let Some(k) = kw {
            assert!(g.has_kw(giant, k), "{name}");
        }
        cast_at(&mut g, "Disenchant", aura);
        settle(&mut g);
        assert_eq!(pt(&g, giant), (3, 3), "{name} gone");
        assert!(kw.is_none_or(|k| !g.has_kw(giant, k)), "{name} gone");
    }
}

/// Weakness on a 2/1: toughness 0 (CR 704.5f), and the Aura follows
/// (704.5m).
#[test]
fn weakness_kills_a_creature_of_toughness_one_cr704_5f() {
    let mut g = scen().battlefield(1, &["Savannah Lions"]).hand(0, &["Weakness"]).pool(0, [0, 0, 1, 0, 0, 0], 0).start();
    let lions = bf(&g, 1, "Savannah Lions");
    cast_at(&mut g, "Weakness", lions);
    settle(&mut g);
    assert!(gone(&g, 1, "Savannah Lions") && gone(&g, 0, "Weakness"));
}

/// "{W}: Enchanted creature gets +0/+1 until end of turn" and Blessing's
/// +1/+1 (CR 611.2c), as often as it is paid; until the cleanup step.
#[test]
fn holy_armor_and_blessing_pump_until_end_of_turn_cr611_2() {
    let mut g = scen()
        .battlefield(0, &["Grizzly Bears"])
        .attached(0, "Holy Armor", 0, "Grizzly Bears")
        .attached(0, "Blessing", 0, "Grizzly Bears")
        .pool(0, [3, 0, 0, 0, 0, 0], 0)
        .start();
    let bears = bf(&g, 0, "Grizzly Bears");
    let (armor, blessing) = (bf(&g, 0, "Holy Armor"), bf(&g, 0, "Blessing"));
    assert_eq!(pt(&g, bears), (2, 4));
    activate(&mut g, armor, 0);
    activate(&mut g, blessing, 0);
    activate(&mut g, blessing, 0);
    assert_eq!(pt(&g, bears), (2, 4), "not before they resolve");
    settle(&mut g);
    assert_eq!(pt(&g, bears), (4, 7));
    next_main(&mut g, 1);
    assert_eq!(pt(&g, bears), (2, 4));
}

/// Firebreathing's ability is its controller's, on whatever creature it
/// enchants as it resolves, and the bonus stays once the Aura is gone; with
/// the Aura gone before it resolves, the creature it last enchanted (CR
/// 608.2h, 611.2c).
#[test]
fn firebreathing_pumps_what_it_enchants_as_it_resolves_cr608_2h() {
    // ruling: 16f7585b f35b9973
    let scene = || {
        scen()
            .battlefield(0, &["Mountain", "Mountain"])
            .battlefield(1, &["Grizzly Bears", "Mountain", "Plains", "Plains"])
            .attached(0, "Firebreathing", 1, "Grizzly Bears")
            .hand(1, &["Disenchant"])
            .start()
    };
    let mut g = scene();
    let (bears, aura) = (bf(&g, 1, "Grizzly Bears"), bf(&g, 0, "Firebreathing"));
    activate(&mut g, aura, 0);
    g.pass();
    assert_eq!(decider(&g), 1);
    assert!(!g.has_option(act(aura, 0)), "not the creature's controller's ability");
    g.pass();
    assert_eq!(pt(&g, bears), (3, 2));
    g.pass();
    cast_at(&mut g, "Disenchant", aura);
    settle(&mut g);
    assert!(gone(&g, 0, "Firebreathing"));
    assert_eq!(pt(&g, bears), (3, 2), "the bonus remains");
    // Destroyed in response.
    let mut g = scene();
    activate(&mut g, aura, 0);
    g.pass();
    cast_at(&mut g, "Disenchant", aura);
    settle(&mut g);
    assert!(gone(&g, 0, "Firebreathing"));
    assert_eq!(pt(&g, bears), (3, 2), "what it last enchanted");
}

/// Regeneration: "the next time that creature would be destroyed this turn,
/// instead tap it, remove it from combat and heal all damage on it" (CR
/// 701.19), not a destruction a spell says can't be regenerated.
#[test]
fn regeneration_shields_the_enchanted_creature_cr701_19() {
    let scene = |spell: &'static str| {
        scen().battlefield(1, &["Grizzly Bears"]).attached(0, "Regeneration", 1, "Grizzly Bears").hand(0, &[spell]).pool(0, [2, 0, 0, 2, 2, 2], 0).start()
    };
    let mut g = scene("Lightning Bolt");
    let (bears, aura) = (bf(&g, 1, "Grizzly Bears"), bf(&g, 0, "Regeneration"));
    activate(&mut g, aura, 0);
    settle(&mut g);
    assert!(!g.obj(bears).tapped);
    cast_at(&mut g, "Lightning Bolt", bears);
    settle(&mut g);
    assert!(g.obj(bears).tapped && g.obj(bears).damage == 0 && g.obj(bears).zone == Zone::Battlefield, "{}", log(&g));
    assert_eq!(g.obj(aura).zone, Zone::Battlefield);
    let mut g = scene("Wrath of God");
    activate(&mut g, aura, 0);
    settle(&mut g);
    cast(&mut g, "Wrath of God");
    settle(&mut g);
    assert!(gone(&g, 1, "Grizzly Bears") && gone(&g, 0, "Regeneration"));
}

/// Burrowing's mountainwalk (CR 702.14c): unblockable exactly while the
/// defending player controls a Mountain; one made another type isn't one
/// (305.7).
#[test]
fn burrowing_gives_mountainwalk_cr702_14() {
    let scene = |land: &str, aura: bool| {
        let s = scen().battlefield(0, &["Hill Giant"]).battlefield(1, &["Grizzly Bears", land]).attached(0, "Burrowing", 0, "Hill Giant");
        let g = if aura { s.attached(0, "Evil Presence", 1, land) } else { s }.start();
        may_block(&g, bf(&g, 0, "Hill Giant"))[0]
    };
    assert!(!scene("Taiga", false), "Taiga is a Mountain");
    assert!(scene("Forest", false));
    assert!(scene("Taiga", true), "a Swamp, no longer a Mountain");
}

/// Fear (CR 702.36b): only artifact creatures and black creatures may block;
/// Invisibility: only Walls (509.1b); both: no creature here may.
#[test]
fn fear_and_invisibility_restrict_the_blockers_cr509_1b() {
    let scene = |auras: &[&str]| {
        let mut s = scen().battlefield(0, &["Hill Giant"]).battlefield(1, &["Grizzly Bears", "Scathe Zombies", "Obsianus Golem", "Wall of Stone"]);
        for a in auras {
            s = s.attached(0, a, 0, "Hill Giant");
        }
        let g = s.start();
        may_block(&g, bf(&g, 0, "Hill Giant"))
    };
    assert_eq!(scene(&["Fear"]), [false, true, true, false]);
    assert_eq!(scene(&["Invisibility"]), [false, false, false, true]);
    assert_eq!(scene(&["Invisibility", "Fear"]), [false; 4]);
}

/// Web: reach lets the creature block a flyer (CR 702.17b).
#[test]
fn web_lets_it_block_flyers_cr702_17() {
    let g = scen()
        .battlefield(0, &["Roc of Kher Ridges"])
        .battlefield(1, &["Grizzly Bears", "Hill Giant"])
        .attached(1, "Web", 1, "Grizzly Bears")
        .start();
    assert_eq!(may_block(&g, bf(&g, 0, "Roc of Kher Ridges")), [true, false]);
}

// ---- the Wards -------------------------------------------------------------

/// "Protection from <colour>. This effect doesn't remove this Aura" (CR
/// 702.16, 702.16n): the Ward stays (White Ward is white); every other Aura
/// of the colour goes to the graveyard (704.5m), a second White Ward too:
/// each Ward's effect spares only that Ward.
#[test]
fn a_ward_spares_only_itself_cr702_16n() {
    let colours =
        [("White Ward", "Holy Strength"), ("Blue Ward", "Flight"), ("Black Ward", "Unholy Strength"), ("Red Ward", "Firebreathing"), ("Green Ward", "Web")];
    for (ward, other) in colours {
        let mut g = scen()
            .battlefield(0, &["Hill Giant"])
            .attached(0, other, 0, "Hill Giant")
            .attached(0, "Instill Energy", 0, "Hill Giant")
            .hand(0, &[ward])
            .pool(0, [1, 0, 0, 0, 0, 0], 0)
            .start();
        let giant = bf(&g, 0, "Hill Giant");
        cast_at(&mut g, ward, giant);
        settle(&mut g);
        assert_eq!(g.count_in(0, ward, Zone::Battlefield), 1, "{ward} stays");
        assert!(gone(&g, 0, other), "{ward}: {other} goes");
        assert_eq!(gone(&g, 0, "Instill Energy"), ward == "Green Ward", "{ward}: another colour's stays");
    }
    let two = |a: &str, b: &str| {
        let g = scen().battlefield(0, &["Hill Giant"]).attached(0, a, 0, "Hill Giant").attached(0, b, 0, "Hill Giant").start();
        [a, b].map(|n| g.count_in(0, n, Zone::Battlefield))
    };
    // Two White Wards: each gives protection from white, which removes the
    // other.
    assert_eq!(two("White Ward", "White Ward"), [0, 0]);
    // White Ward's removes the (white) Black Ward, not the other way round.
    assert_eq!(two("White Ward", "Black Ward"), [1, 0]);
    assert_eq!(two("Black Ward", "White Ward"), [0, 1]);
    assert_eq!(two("Red Ward", "Black Ward"), [1, 1]);
}

/// A printed protection from white still removes White Ward ("this effect"
/// is its own, CR 702.16n), and White Ward can't target such a creature
/// (702.16b).
#[test]
fn another_protection_removes_a_ward_cr702_16c() {
    let g = scen().battlefield(0, &["Black Knight"]).hand(0, &["White Ward"]).pool(0, [1, 0, 0, 0, 0, 0], 0).start();
    assert!(!can_target(&g, "White Ward", bf(&g, 0, "Black Knight")));
    let g = scen().battlefield(0, &["Black Knight"]).attached(0, "White Ward", 0, "Black Knight").start();
    assert!(gone(&g, 0, "White Ward"));
}

/// The rest of protection: no targeting, no blocks by the colour (CR
/// 702.16b, f).
#[test]
fn red_ward_protects_from_red_cr702_16() {
    let g = scen()
        .battlefield(0, &["Grizzly Bears"])
        .battlefield(1, &["Hill Giant", "Scathe Zombies"])
        .attached(0, "Red Ward", 0, "Grizzly Bears")
        .hand(0, &["Lightning Bolt"])
        .pool(0, [0, 0, 0, 1, 0, 0], 0)
        .start();
    let bears = bf(&g, 0, "Grizzly Bears");
    assert!(!can_target(&g, "Lightning Bolt", bears));
    assert_eq!(may_block(&g, bears), [false, true]);
}

// ---- Consecrate Land -------------------------------------------------------

/// Indestructible (CR 702.12b): land destruction may target the land and
/// resolves without destroying it.
#[test]
fn consecrate_land_makes_the_land_indestructible_cr702_12() {
    // ruling: bd8f018e
    let mut g = scen().battlefield(1, &["Forest"]).attached(1, "Consecrate Land", 1, "Forest").hand(0, &["Stone Rain"]).pool(0, [0, 0, 0, 1, 0, 2], 0).start();
    let land = bf(&g, 1, "Forest");
    assert!(can_target(&g, "Stone Rain", land));
    cast_at(&mut g, "Stone Rain", land);
    settle(&mut g);
    assert!(gone(&g, 0, "Stone Rain"));
    assert_eq!(g.obj(land).zone, Zone::Battlefield);
}

/// Indestructible stops only destruction: the land can still be exiled,
/// sacrificed or put into a graveyard (CR 701.8, 702.12b).
#[test]
fn an_indestructible_land_can_still_leave_cr702_12b() {
    // ruling: e7f91f92
    for zone in [Zone::Exile, Zone::Graveyard, Zone::Hand] {
        let mut g = scen().battlefield(1, &["Forest"]).attached(1, "Consecrate Land", 1, "Forest").start();
        let land = bf(&g, 1, "Forest");
        g.move_to(land, zone);
        assert_eq!(g.obj(land).zone, zone);
        g.pass();
        assert!(gone(&g, 1, "Consecrate Land"), "{}", log(&g));
    }
}

/// "Can't be enchanted by other Auras" (CR 303.4c): once it is there, the
/// land's other Auras go to their owners' graveyards (704.5m).
#[test]
fn consecrate_land_removes_the_other_auras_cr303_4c() {
    // ruling: ec35d6a8
    let mut g = scen()
        .battlefield(0, &["Forest"])
        .attached(0, "Wild Growth", 0, "Forest")
        .attached(1, "Psychic Venom", 0, "Forest")
        .hand(0, &["Consecrate Land"])
        .pool(0, [1, 0, 0, 0, 0, 0], 0)
        .start();
    let land = bf(&g, 0, "Forest");
    cast_at(&mut g, "Consecrate Land", land);
    settle(&mut g);
    assert_eq!(g.count_in(0, "Consecrate Land", Zone::Battlefield), 1);
    assert!(gone(&g, 0, "Wild Growth") && gone(&g, 1, "Psychic Venom"));
}

/// Another Aura spell may target the land ("can't be enchanted" isn't
/// "can't be the target") but can't enter attached to it: it is put into its
/// owner's graveyard (CR 303.4g, 608.3c), a second Consecrate Land too.
#[test]
fn an_aura_spell_cant_enter_attached_to_a_consecrated_land_cr303_4g() {
    for aura in ["Wild Growth", "Consecrate Land", "Evil Presence"] {
        let mut g =
            scen().battlefield(0, &["Forest"]).attached(0, "Consecrate Land", 0, "Forest").hand(0, &[aura]).pool(0, [1, 0, 1, 0, 1, 0], 0).start();
        let land = bf(&g, 0, "Forest");
        assert!(can_target(&g, aura, land));
        cast_at(&mut g, aura, land);
        settle(&mut g);
        assert!(gone(&g, 0, aura), "{aura}\n{}", log(&g));
        assert_eq!(g.count_in(0, "Consecrate Land", Zone::Battlefield), 1);
    }
}

/// Kudzu can't be attached to a consecrated land either (CR 701.3a).
#[test]
fn kudzu_cant_move_to_a_consecrated_land_cr701_3a() {
    let mut g = scen()
        .battlefield(0, &["Forest", "Island", "Swamp"])
        .attached(0, "Kudzu", 0, "Forest")
        .attached(0, "Consecrate Land", 0, "Island")
        .start();
    let c = bf(&g, 0, "Forest");
    mana(&mut g, c);
    g.drive_until(|g| g.kind() == Some(DecisionKind::ChoosePermanent));
    assert!(!g.has_option(Choice::Card(bf(&g, 0, "Island"))));
    assert!(g.has_option(Choice::Card(bf(&g, 0, "Swamp"))));
}

// ---- animation and types ---------------------------------------------------

/// "As long as enchanted artifact isn't a creature, it's an artifact
/// creature with power and toughness each equal to its mana value" (CR
/// 613.1d, 613.4b).
#[test]
fn animate_artifact_makes_a_creature_of_its_mana_value_cr613() {
    let mut g = scen()
        .battlefield(0, &["Icy Manipulator", "Sol Ring"])
        .attached(0, "Animate Artifact", 0, "Icy Manipulator")
        .attached(1, "Animate Artifact", 0, "Sol Ring")
        .attached(0, "Holy Strength", 0, "Icy Manipulator")
        .hand(0, &["Disenchant"])
        .pool(0, [2, 0, 0, 0, 0, 0], 0)
        .start();
    let (icy, ring) = (bf(&g, 0, "Icy Manipulator"), bf(&g, 0, "Sol Ring"));
    assert!(g.is_creature(icy) && g.is_type(icy, engine::db::types::ARTIFACT));
    assert_eq!(pt(&g, icy), (5, 6), "4/4 (7b) and Holy Strength (7c)");
    assert_eq!(pt(&g, ring), (1, 1));
    let aura = bf(&g, 0, "Animate Artifact");
    cast_at(&mut g, "Disenchant", aura);
    settle(&mut g);
    assert!(!g.is_creature(icy) && g.is_creature(ring));
    assert!(gone(&g, 0, "Holy Strength"), "no creature to enchant (704.5m)");
}

/// A 0-mana artifact becomes a 0/0 and dies (CR 704.5f); the Aura follows.
#[test]
fn animate_artifact_on_a_mox_cr704_5f() {
    let mut g = scen().battlefield(0, &["Mox Pearl"]).hand(0, &["Animate Artifact"]).pool(0, [0, 1, 0, 0, 0, 3], 0).start();
    let mox = bf(&g, 0, "Mox Pearl");
    cast_at(&mut g, "Animate Artifact", mox);
    settle(&mut g);
    assert!(gone(&g, 0, "Mox Pearl") && gone(&g, 0, "Animate Artifact"));
}

/// It may attack and use its {T} abilities only if its controller has had it
/// since the turn began (CR 302.6), however long it has been a creature.
#[test]
fn an_animated_artifact_may_be_summoning_sick_cr302_6() {
    // ruling: e89d882c
    for new in [true, false] {
        let s = scen();
        let s = if new { s.battlefield_new(0, &["Sol Ring"]) } else { s.battlefield(0, &["Sol Ring"]) };
        let mut g = s.hand(0, &["Animate Artifact"]).pool(0, [0, 1, 0, 0, 0, 3], 0).start();
        let ring = bf(&g, 0, "Sol Ring");
        assert!(try_mana(&mut g.clone(), ring), "not a creature yet");
        cast_at(&mut g, "Animate Artifact", ring);
        settle(&mut g);
        assert_eq!(try_mana(&mut g.clone(), ring), !new);
        quiet_until(&mut g, |h| h.kind() == Some(DecisionKind::DeclareAttackers) || h.turn().step == Step::Main2);
        assert_eq!(g.kind() == Some(DecisionKind::DeclareAttackers) && g.has_option(Choice::Card(ring)), !new);
    }
}

/// On an artifact that is already a creature it does nothing; a second one
/// on an artifact the first animated neither.
#[test]
fn animate_artifact_on_an_artifact_creature_changes_nothing_cr613_4() {
    // ruling: 991e74b4
    let g = scen()
        .battlefield(0, &["Obsianus Golem", "Icy Manipulator"])
        .attached(0, "Animate Artifact", 0, "Obsianus Golem")
        .attached(0, "Animate Artifact", 0, "Icy Manipulator")
        .attached(0, "Animate Artifact", 0, "Icy Manipulator")
        .start();
    assert_eq!(pt(&g, bf(&g, 0, "Obsianus Golem")), (4, 6));
    assert_eq!(pt(&g, bf(&g, 0, "Icy Manipulator")), (4, 4));
}

/// Enchant Wall (CR 702.5a): only a Wall; it attacks as though it didn't have
/// defender (702.3b), which it still has.
#[test]
fn animate_wall_lets_a_wall_attack_cr702_3b() {
    // ruling: 7a6dc359
    let mut g = scen()
        .battlefield(0, &["Wall of Fire", "Wall of Ice", "Hill Giant"])
        .battlefield(1, &["Wall of Air"])
        .hand(0, &["Animate Wall"])
        .pool(0, [1, 0, 0, 0, 0, 0], 0)
        .start();
    let (fire, ice) = (bf(&g, 0, "Wall of Fire"), bf(&g, 0, "Wall of Ice"));
    assert!(!can_target(&g, "Animate Wall", bf(&g, 0, "Hill Giant")));
    assert!(can_target(&g, "Animate Wall", bf(&g, 1, "Wall of Air")));
    cast_at(&mut g, "Animate Wall", fire);
    settle(&mut g);
    assert!(g.has_kw(fire, Kw::Defender));
    quiet_until(&mut g, |g| g.kind() == Some(DecisionKind::DeclareAttackers));
    assert!(g.has_option(Choice::Card(fire)) && !g.has_option(Choice::Card(ice)));
}

/// Half the Forests of the Aura's controller, rounded down and up (CR
/// 107.1a), counted continuously (611.3a): dual lands are Forests, a land
/// whose type was set isn't.
#[test]
fn aspect_of_wolf_counts_forests_continuously_cr611_3a() {
    // ruling: becd628f
    let mut g = scen()
        .battlefield(0, &["Forest", "Taiga", "Island"])
        .battlefield(1, &["Hill Giant", "Forest", "Forest"])
        .attached(0, "Aspect of Wolf", 1, "Hill Giant")
        .hand(0, &["Forest", "Evil Presence"])
        .pool(0, [0, 0, 1, 0, 0, 0], 0)
        .start();
    let giant = bf(&g, 1, "Hill Giant");
    assert_eq!(pt(&g, giant), (4, 4), "two Forests");
    let f = g.card(0, "Forest", Zone::Hand);
    g.choose(Choice::Play(f));
    assert_eq!(pt(&g, giant), (4, 5), "three");
    let taiga = bf(&g, 0, "Taiga");
    cast_at(&mut g, "Evil Presence", taiga);
    settle(&mut g);
    assert_eq!(pt(&g, giant), (4, 4), "Taiga is a Swamp now");
}

/// "Enchanted land is a Swamp" (CR 305.7): no Forest, no Plains, only the
/// Swamp's "{T}: Add {B}"; its name and whether it is basic stay.
#[test]
fn evil_presence_makes_a_swamp_cr305_7() {
    // ruling: d7589f54
    for land in ["Savannah", "Forest"] {
        let mut g =
            scen().battlefield(0, &["Bog Wraith"]).battlefield(1, &[land, "Grizzly Bears"]).attached(0, "Evil Presence", 1, land).start();
        let l = bf(&g, 1, land);
        assert_eq!(g.name(l), land);
        assert_eq!(g.activated_count(l), 1);
        assert_eq!(may_block(&g, bf(&g, 0, "Bog Wraith")), [false], "swampwalk");
        next_main(&mut g, 1);
        mana(&mut g, l);
        assert_eq!(g.player(1).pool.amt, [0, 0, 1, 0, 0, 0]);
    }
}

/// "As this Aura enters, choose a basic land type. Enchanted land is the
/// chosen type": each of the five, and only the land types change (CR 305.7:
/// supertypes are the card's, which nothing in the engine changes).
#[test]
fn phantasmal_terrain_sets_the_chosen_type_cr305_7() {
    // ruling: 675a8a62
    for (k, ty) in [W, U, B, R, G].into_iter().enumerate() {
        let mut g = scen().battlefield(0, &["Tundra"]).hand(0, &["Phantasmal Terrain"]).pool(0, [0, 2, 0, 0, 0, 0], 0).start();
        let land = bf(&g, 0, "Tundra");
        cast_at(&mut g, "Phantasmal Terrain", land);
        g.drive_until(|g| !at_priority(g));
        assert_eq!(g.pending_decision().unwrap().options.len(), 5, "{:?}", g.options_desc());
        let c = g.pending_decision().unwrap().options[k].choice;
        g.choose(c);
        settle(&mut g);
        assert!(g.def_of(land).supertypes == 0);
        assert_eq!(g.activated_count(land), 1);
        mana(&mut g, land);
        let mut want = [0; 6];
        want[ty as usize] = 1;
        assert_eq!(g.player(0).pool.amt, want);
    }
}

/// Two type-setting Auras: the later timestamp wins (CR 613.7), and the
/// earlier shows again once it leaves.
#[test]
fn the_later_land_type_wins_cr613_7() {
    let mut g = scen()
        .battlefield(0, &["Plains"])
        .attached(0, "Evil Presence", 0, "Plains")
        .hand(0, &["Phantasmal Terrain", "Disenchant"])
        .pool(0, [1, 2, 0, 0, 0, 1], 0)
        .start();
    let land = bf(&g, 0, "Plains");
    cast_at(&mut g, "Phantasmal Terrain", land);
    g.drive_until(|g| !at_priority(g));
    let forest = g.pending_decision().unwrap().options[4].choice;
    g.choose(forest);
    settle(&mut g);
    let mut h = g.clone();
    mana(&mut h, land);
    assert_eq!((h.player(0).pool.amt[G as usize], h.player(0).pool.amt[B as usize]), (1, 0));
    let t = bf(&g, 0, "Phantasmal Terrain");
    cast_at(&mut g, "Disenchant", t);
    settle(&mut g);
    mana(&mut g, land);
    assert_eq!(g.player(0).pool.amt[B as usize], 1);
}

// ---- Instill Energy --------------------------------------------------------

/// "Can attack as though it had haste" (CR 702.10b): it attacks the turn it
/// came under its controller's control, but its {T} abilities stay
/// summoning sick (302.6).
#[test]
fn instill_energy_lets_it_attack_at_once_cr702_10b() {
    let mut g = scen().battlefield_new(0, &["Llanowar Elves", "Grizzly Bears"]).attached(0, "Instill Energy", 0, "Llanowar Elves").start();
    let elves = bf(&g, 0, "Llanowar Elves");
    assert!(!try_mana(&mut g, elves));
    quiet_until(&mut g, |g| g.kind() == Some(DecisionKind::DeclareAttackers));
    assert!(g.has_option(Choice::Card(elves)) && !g.has_option(Choice::Card(bf(&g, 0, "Grizzly Bears"))));
}

/// "{0}: Untap enchanted creature. Activate only during your turn and only
/// once each turn" (CR 602.5b): the untap waits for the resolution, so the
/// other player may respond; an opponent's creature may be untapped; not on
/// their turn; again on the next turn of its controller's.
#[test]
fn instill_energy_untaps_once_each_turn_cr602_5b() {
    // ruling: 513928d1 882e496d
    let mut g = scen().battlefield(1, &["Hill Giant"]).attached(0, "Instill Energy", 1, "Hill Giant").start();
    let (giant, aura) = (bf(&g, 1, "Hill Giant"), bf(&g, 0, "Instill Energy"));
    g.set_tapped(giant, true);
    g.choose(act(aura, 0));
    assert!(g.obj(giant).tapped && g.stack().len() == 1, "on the stack");
    assert!(!g.has_option(act(aura, 0)), "once, resolved or not");
    g.pass();
    assert_eq!(decider(&g), 1, "the other player may respond");
    settle(&mut g);
    assert!(!g.obj(giant).tapped);
    assert!(!g.has_option(act(aura, 0)));
    let n = g.turn().number;
    quiet_until(&mut g, |g| g.turn().number > n && at_priority(g) && decider(g) == 0);
    assert!(!g.has_option(act(aura, 0)), "not on the opponent's turn");
    next_main(&mut g, 0);
    assert!(g.has_option(act(aura, 0)));
}

/// Two of them: each once (a limit is each ability's own, CR 602.5b).
#[test]
fn two_instill_energies_each_once_cr602_5b() {
    let mut g = scen()
        .battlefield(0, &["Hill Giant"])
        .attached(0, "Instill Energy", 0, "Hill Giant")
        .attached(0, "Instill Energy", 0, "Hill Giant")
        .start();
    let auras: Vec<CardIdx> = g.battlefield().iter().copied().filter(|&c| g.name(c) == "Instill Energy").collect();
    g.choose(act(auras[0], 0));
    assert!(!g.has_option(act(auras[0], 0)) && g.has_option(act(auras[1], 0)));
}

/// A creature that doesn't untap during its controller's untap step
/// (Paralyze) is untapped by the ability all the same, at no more cost.
#[test]
fn instill_energy_untaps_a_paralyzed_creature_cr701_26b() {
    // ruling: c06fb866
    let mut g =
        scen().battlefield(0, &["Hill Giant"]).attached(0, "Instill Energy", 0, "Hill Giant").attached(1, "Paralyze", 0, "Hill Giant").start();
    let (giant, aura) = (bf(&g, 0, "Hill Giant"), bf(&g, 0, "Instill Energy"));
    g.set_tapped(giant, true);
    next_main(&mut g, 0);
    assert!(g.obj(giant).tapped, "it doesn't untap");
    g.choose(act(aura, 0));
    settle(&mut g);
    assert!(!g.obj(giant).tapped);
}

// ---- control ---------------------------------------------------------------

/// "You control enchanted creature" (CR 613.1b): its Auras stay their
/// controllers'; control returns as the Aura leaves.
#[test]
fn control_magic_takes_the_creature_only_cr613_1b() {
    // ruling: d1104cf0
    let mut g = scen()
        .battlefield(1, &["Hill Giant"])
        .attached(1, "Firebreathing", 1, "Hill Giant")
        .hand(0, &["Control Magic", "Disenchant"])
        .pool(0, [1, 2, 0, 0, 0, 3], 0)
        .start();
    let (giant, fire) = (bf(&g, 1, "Hill Giant"), bf(&g, 1, "Firebreathing"));
    cast_at(&mut g, "Control Magic", giant);
    settle(&mut g);
    assert_eq!((g.obj(giant).controller, g.obj(fire).controller), (0, 1));
    assert!(g.is_sick(giant), "302.6");
    let aura = bf(&g, 0, "Control Magic");
    cast_at(&mut g, "Disenchant", aura);
    settle(&mut g);
    assert_eq!(g.obj(giant).controller, 1);
}

/// Steal Artifact: an artifact, one that is a creature too.
#[test]
fn steal_artifact_takes_artifact_creatures_cr303_4a() {
    // ruling: a2d5b3c0
    let mut g =
        scen().battlefield(1, &["Obsianus Golem", "Hill Giant", "Sol Ring"]).hand(0, &["Steal Artifact"]).pool(0, [0, 2, 0, 0, 0, 2], 0).start();
    let golem = bf(&g, 1, "Obsianus Golem");
    assert!(!can_target(&g, "Steal Artifact", bf(&g, 1, "Hill Giant")));
    assert!(can_target(&g, "Steal Artifact", bf(&g, 1, "Sol Ring")));
    cast_at(&mut g, "Steal Artifact", golem);
    settle(&mut g);
    assert_eq!(g.obj(golem).controller, 0);
}

// ---- damage Auras ----------------------------------------------------------

/// "When enchanted creature dies, this Aura deals damage equal to that
/// creature's toughness to the creature's controller": its toughness and
/// controller as it last existed (CR 603.10a, 608.2h); another way of
/// leaving isn't dying (700.4).
#[test]
fn creature_bond_reads_the_dead_creature_cr603_10a() {
    let scene = |stolen: bool| {
        let s = scen().battlefield(1, &["Hill Giant"]).attached(0, "Creature Bond", 1, "Hill Giant").attached(0, "Holy Strength", 1, "Hill Giant");
        let s = if stolen { s.hand(0, &["Wrath of God", "Control Magic"]) } else { s.hand(0, &["Wrath of God", "Unsummon"]) };
        s.pool(0, [2, 2, 0, 0, 0, 4], 0).start()
    };
    let wrath = |g: &mut Game| {
        cast(g, "Wrath of God");
        settle(g);
    };
    let mut g = scene(false);
    wrath(&mut g);
    assert_eq!((g.life(0), g.life(1)), (20, 15), "{}", log(&g));
    let mut g = scene(true);
    let giant = bf(&g, 1, "Hill Giant");
    cast_at(&mut g, "Control Magic", giant);
    settle(&mut g);
    wrath(&mut g);
    assert_eq!((g.life(0), g.life(1)), (15, 20), "its controller as it died");
    let mut g = scene(false);
    cast_at(&mut g, "Unsummon", giant);
    settle(&mut g);
    assert_eq!((g.life(0), g.life(1)), (20, 20));
}

/// "At the beginning of the upkeep of enchanted <permanent>'s controller,
/// this Aura deals 1 damage to that player" (CR 503.1a): on that player's
/// upkeeps only, whoever controls the Aura.
#[test]
fn the_upkeep_auras_damage_the_permanents_controller_cr503_1a() {
    for (aura, host) in [("Cursed Land", "Forest"), ("Feedback", "Fastbond"), ("Wanderlust", "Grizzly Bears"), ("Warp Artifact", "Sol Ring")] {
        let mut g = scen().battlefield(1, &[host]).attached(0, aura, 1, host).start();
        next_main(&mut g, 1);
        assert_eq!((g.life(0), g.life(1)), (20, 19), "{aura}");
        next_main(&mut g, 0);
        assert_eq!((g.life(0), g.life(1)), (20, 19), "{aura}");
        let mut g = scen().battlefield(0, &[host]).attached(0, aura, 0, host).start();
        next_main(&mut g, 0);
        assert_eq!((g.life(0), g.life(1)), (19, 20), "{aura}");
    }
}

/// "That player" is the enchanted creature's controller as the upkeep began
/// (CR 603.2): Wanderlust on a creature taken with Control Magic.
#[test]
fn wanderlust_follows_the_creatures_controller_cr603_2() {
    let mut g =
        scen().battlefield(1, &["Hill Giant"]).attached(1, "Wanderlust", 1, "Hill Giant").hand(0, &["Control Magic"]).pool(0, [0, 2, 0, 0, 0, 2], 0).start();
    let giant = bf(&g, 1, "Hill Giant");
    cast_at(&mut g, "Control Magic", giant);
    settle(&mut g);
    next_main(&mut g, 1);
    assert_eq!((g.life(0), g.life(1)), (20, 20));
    next_main(&mut g, 0);
    assert_eq!((g.life(0), g.life(1)), (19, 20));
}

/// Enchant enchantment: an Aura is one (CR 702.5a, 303.4a).
#[test]
fn feedback_and_power_leak_enchant_auras_cr702_5a() {
    for aura in ["Feedback", "Power Leak"] {
        let g = scen()
            .battlefield(1, &["Hill Giant", "Fastbond"])
            .attached(1, "Holy Strength", 1, "Hill Giant")
            .hand(0, &[aura])
            .pool(0, [0, 1, 0, 0, 0, 2], 0)
            .start();
        assert!(can_target(&g, aura, bf(&g, 1, "Holy Strength")) && can_target(&g, aura, bf(&g, 1, "Fastbond")));
        assert!(!can_target(&g, aura, bf(&g, 1, "Hill Giant")));
    }
}

/// Earthbind: "When this Aura enters, if enchanted creature has flying" (CR
/// 603.4), 2 damage and "Enchanted creature loses flying" for as long as
/// the Aura is there.
#[test]
fn earthbind_grounds_a_flyer_cr603_4() {
    let mut g = scen().battlefield(1, &["Serra Angel"]).hand(0, &["Earthbind", "Disenchant"]).pool(0, [1, 0, 0, 1, 0, 1], 0).start();
    let angel = bf(&g, 1, "Serra Angel");
    cast_at(&mut g, "Earthbind", angel);
    g.pass();
    g.pass();
    assert_eq!(g.stack().len(), 1, "its ability triggered");
    assert!(g.has_kw(angel, Kw::Flying));
    settle(&mut g);
    assert_eq!(g.obj(angel).damage, 2);
    assert!(!g.has_kw(angel, Kw::Flying) && g.has_kw(angel, Kw::Vigilance));
    let aura = bf(&g, 0, "Earthbind");
    cast_at(&mut g, "Disenchant", aura);
    settle(&mut g);
    assert!(g.has_kw(angel, Kw::Flying));
    // A creature without flying: no trigger, and one given flying later keeps
    // it.
    let mut g = scen().battlefield(1, &["Hill Giant"]).hand(0, &["Earthbind", "Jump"]).pool(0, [0, 1, 0, 1, 0, 0], 0).start();
    let giant = bf(&g, 1, "Hill Giant");
    cast_at(&mut g, "Earthbind", giant);
    g.pass();
    g.pass();
    assert!(g.stack().is_empty());
    cast_at(&mut g, "Jump", giant);
    settle(&mut g);
    assert!(g.has_kw(giant, Kw::Flying) && g.obj(giant).damage == 0);
}

/// Gaining flying and losing it apply in timestamp order (CR 613.7): flying
/// gained after Earthbind stays.
#[test]
fn flying_gained_after_earthbind_stays_cr613_7() {
    // ruling: 084d7559
    let mut g = scen().battlefield(1, &["Serra Angel"]).hand(0, &["Earthbind", "Jump"]).pool(0, [0, 1, 0, 1, 0, 0], 0).start();
    let angel = bf(&g, 1, "Serra Angel");
    cast_at(&mut g, "Earthbind", angel);
    settle(&mut g);
    assert!(!g.has_kw(angel, Kw::Flying));
    cast_at(&mut g, "Jump", angel);
    settle(&mut g);
    assert!(g.has_kw(angel, Kw::Flying));
    next_main(&mut g, 1);
    assert!(!g.has_kw(angel, Kw::Flying), "Jump is over, Earthbind isn't");
}

/// The Aura gone before its ability resolves: it still deals the creature it
/// was attached to 2 (CR 113.7a, 608.2h), and gains nothing.
#[test]
fn earthbind_gone_still_deals_its_damage_cr113_7a() {
    let mut g = scen()
        .battlefield(1, &["Serra Angel", "Plains", "Plains"])
        .hand(0, &["Earthbind"])
        .hand(1, &["Disenchant"])
        .pool(0, [0, 0, 0, 1, 0, 0], 0)
        .start();
    let angel = bf(&g, 1, "Serra Angel");
    cast_at(&mut g, "Earthbind", angel);
    g.pass();
    g.pass();
    g.pass();
    let aura = bf(&g, 0, "Earthbind");
    cast_at(&mut g, "Disenchant", aura);
    settle(&mut g);
    assert!(gone(&g, 0, "Earthbind"));
    assert_eq!(g.obj(angel).damage, 2, "{}", log(&g));
    assert!(g.has_kw(angel, Kw::Flying));
}

/// "Whenever enchanted land becomes tapped, this Aura deals 2 damage to that
/// land's controller" (CR 603.2, 701.26a): for mana or by an effect.
#[test]
fn psychic_venom_triggers_on_any_tapping_cr701_26a() {
    // ruling: 0d7ffc20
    let mut g = scen().battlefield(0, &["Icy Manipulator", "Sol Ring"]).battlefield(1, &["Forest"]).attached(0, "Psychic Venom", 1, "Forest").start();
    let land = bf(&g, 1, "Forest");
    icy(&mut g, 0, land);
    settle(&mut g);
    assert!(g.obj(land).tapped);
    assert_eq!((g.life(0), g.life(1)), (20, 18));
    next_main(&mut g, 1);
    mana(&mut g, land);
    assert_eq!(g.player(1).pool.amt[G as usize], 1);
    settle(&mut g);
    assert_eq!(g.life(1), 16);
}

// ---- Farmstead -------------------------------------------------------------

/// 'Enchanted land has "At the beginning of your upkeep, you may pay
/// {W}{W}. If you do, you gain 1 life"' (CR 613.1f, 109.5): the land's
/// controller's ability, whoever controls the Aura.
#[test]
fn farmstead_gives_the_land_the_ability_cr109_5() {
    for (pay_it, life) in [(true, 21), (false, 20)] {
        let mut g = scen().battlefield(1, &["Forest", "Plains", "Plains"]).attached(0, "Farmstead", 1, "Forest").start();
        next_upkeep(&mut g, 1);
        assert_eq!(g.stack().len(), 1);
        assert_eq!((g.stack()[0].controller, source(&g)), (1, bf(&g, 1, "Forest")), "the land's");
        g.drive_until(|g| !at_priority(g));
        assert_eq!((decider(&g), g.pending_decision().unwrap().options.len()), (1, 2), "{:?}", g.options_desc());
        g.choose(if pay_it { Choice::Yes } else { Choice::Pass });
        settle(&mut g);
        assert_eq!((g.life(0), g.life(1)), (20, life), "{}", log(&g));
        assert_eq!(g.permanents_of(1).filter(|&c| g.obj(c).tapped).count(), if pay_it { 2 } else { 0 });
        next_upkeep(&mut g, 0);
        assert!(g.stack().is_empty(), "not on the Aura's controller's upkeep");
    }
}

/// A land whose type an effect set keeps an ability an Aura gives it (CR
/// 305.7: only its rules text's and its old types' go).
#[test]
fn farmstead_on_a_land_made_a_swamp_cr305_7() {
    let mut g =
        scen().battlefield(0, &["Forest"]).attached(0, "Farmstead", 0, "Forest").attached(1, "Evil Presence", 0, "Forest").start();
    next_upkeep(&mut g, 0);
    assert_eq!(g.stack().len(), 1);
}

// ---- Kudzu -----------------------------------------------------------------

fn tap_kudzu_land(s: Scenario) -> Game {
    let mut g = s.start();
    let c = bf(&g, 0, "Forest");
    mana(&mut g, c);
    g.drive_until(|g| !at_priority(g));
    g
}

/// "When enchanted land becomes tapped, destroy it. That land's controller
/// may attach this Aura to a land of their choice" (CR 701.3): any land, the
/// other player's too; and from there on. Its controller doesn't change.
#[test]
fn kudzu_moves_to_any_land_cr701_3() {
    // ruling: 54173917
    let mut g =
        tap_kudzu_land(scen().battlefield(0, &["Forest", "Island"]).battlefield(1, &["Swamp", "Hill Giant"]).attached(1, "Kudzu", 0, "Forest"));
    assert_eq!((g.kind(), decider(&g)), (Some(DecisionKind::ChoosePermanent), 0), "the land's controller");
    let (mine, theirs) = (bf(&g, 0, "Island"), bf(&g, 1, "Swamp"));
    assert!(g.has_option(Choice::Card(mine)) && g.has_option(Choice::Card(theirs)) && g.has_option(Choice::Pass));
    assert!(!g.has_option(Choice::Card(bf(&g, 1, "Hill Giant"))));
    assert!(gone(&g, 0, "Forest"));
    g.choose(Choice::Card(theirs));
    settle(&mut g);
    let kudzu = bf(&g, 1, "Kudzu");
    assert_eq!(g.obj(kudzu).attached, Some(g.obj_ref(theirs)));
    assert_eq!(g.obj(kudzu).controller, 1);
    next_main(&mut g, 1);
    mana(&mut g, theirs);
    g.drive_until(|g| !at_priority(g));
    assert_eq!(decider(&g), 1);
    assert!(g.has_option(Choice::Card(mine)));
}

/// Declined, or with no land left: Kudzu is put into its owner's graveyard
/// (CR 704.5m).
#[test]
fn kudzu_left_unattached_goes_to_the_graveyard_cr704_5m() {
    let mut g = tap_kudzu_land(scen().battlefield(0, &["Forest", "Island"]).attached(0, "Kudzu", 0, "Forest"));
    g.choose(Choice::Pass);
    settle(&mut g);
    assert!(gone(&g, 0, "Kudzu") && gone(&g, 0, "Forest"));
    let mut g = scen().battlefield(0, &["Forest"]).attached(0, "Kudzu", 0, "Forest").start();
    let c = bf(&g, 0, "Forest");
    mana(&mut g, c);
    settle(&mut g);
    assert!(gone(&g, 0, "Kudzu") && gone(&g, 0, "Forest"));
}

/// Kudzu destroyed directly, or its land by a spell: to the graveyard, with
/// no choice of a land.
#[test]
fn kudzu_destroyed_or_its_land_destroyed_cr704_5m() {
    // ruling: 96b0481b
    for spell in ["Disenchant", "Stone Rain"] {
        let mut g = scen()
            .battlefield(0, &["Forest", "Island"])
            .attached(0, "Kudzu", 0, "Forest")
            .hand(0, &[spell])
            .pool(0, [1, 0, 0, 1, 0, 2], 0)
            .start();
        let t = if spell == "Disenchant" { bf(&g, 0, "Kudzu") } else { bf(&g, 0, "Forest") };
        cast_at(&mut g, spell, t);
        g.drive_until(|g| g.stack().is_empty() || !at_priority(g));
        assert!(at_priority(&g), "nothing asked: {:?}", g.kind());
        assert!(gone(&g, 0, "Kudzu"));
        assert_eq!(gone(&g, 0, "Forest"), spell == "Stone Rain");
    }
}

/// The land isn't targeted (CR 115.10a): the ability is on the stack with no
/// target, and the land is chosen as it resolves.
#[test]
fn kudzus_ability_targets_nothing_cr115_10a() {
    // ruling: c6b09fb2
    let mut g = scen().battlefield(0, &["Forest", "Island"]).attached(0, "Kudzu", 0, "Forest").start();
    let c = bf(&g, 0, "Forest");
    mana(&mut g, c);
    assert_eq!(g.stack().len(), 1);
    assert!(g.stack()[0].targets.is_empty());
}

/// Kudzu gone before its ability resolves: the land is still destroyed (CR
/// 113.7a), nothing is attached.
#[test]
fn kudzu_gone_still_destroys_the_land_cr113_7a() {
    let mut g = scen()
        .battlefield(0, &["Forest", "Island"])
        .attached(0, "Kudzu", 0, "Forest")
        .hand(0, &["Disenchant"])
        .pool(0, [1, 0, 0, 0, 0, 1], 0)
        .start();
    let c = bf(&g, 0, "Forest");
    mana(&mut g, c);
    let kudzu = bf(&g, 0, "Kudzu");
    cast_at(&mut g, "Disenchant", kudzu);
    g.drive_until(|g| g.stack().is_empty() || !at_priority(g));
    assert!(at_priority(&g));
    assert!(gone(&g, 0, "Kudzu") && gone(&g, 0, "Forest"), "{}", log(&g));
}

// ---- Living Artifact -------------------------------------------------------

fn vitality(g: &Game) -> u64 {
    let k = Counter::Named(g.db().subtype_id("counter:vitality").unwrap());
    g.battlefield().iter().copied().filter(|&c| g.name(c) == "Living Artifact").map(|c| g.counters_on(c, k)).sum()
}

/// "Whenever you're dealt damage, put that many vitality counters on this
/// Aura" (CR 120.3, 603.2c): noncombat and combat damage, one trigger for
/// the damage dealt at once; not loss of life.
#[test]
fn living_artifact_counts_damage_not_life_loss_cr120_3() {
    // ruling: a744f9c9
    let mut g = scen()
        .battlefield(0, &["Sol Ring"])
        .battlefield(1, &["Hill Giant", "Grizzly Bears"])
        .attached(0, "Living Artifact", 0, "Sol Ring")
        .hand(0, &["Lightning Bolt"])
        .pool(0, [0, 0, 0, 1, 0, 0], 0)
        .start();
    cast_at_player(&mut g, "Lightning Bolt", 0);
    settle(&mut g);
    assert_eq!((g.life(0), vitality(&g)), (17, 3));
    let (a, b) = (bf(&g, 1, "Hill Giant"), bf(&g, 1, "Grizzly Bears"));
    next_main(&mut g, 1);
    attack(&mut g, &[a, b]);
    quiet_until(&mut g, |g| g.life(0) < 17 && at_priority(g));
    assert_eq!(g.stack().len(), 1, "one event");
    settle(&mut g);
    assert_eq!((g.life(0), vitality(&g)), (12, 8));
}

/// The Aura's controller has the abilities, whoever controls the artifact;
/// "you may remove a vitality counter from this Aura. If you do, you gain 1
/// life" (CR 118.12): optional, one an upkeep.
#[test]
fn living_artifact_on_an_opponents_artifact_cr109_5() {
    // ruling: 7e5d3b78
    let mut g = scen()
        .battlefield(1, &["Sol Ring"])
        .hand(0, &["Living Artifact", "Lightning Bolt", "Lightning Bolt"])
        .pool(0, [0, 0, 0, 2, 1, 0], 0)
        .start();
    let ring = bf(&g, 1, "Sol Ring");
    cast_at(&mut g, "Living Artifact", ring);
    settle(&mut g);
    for (p, n) in [(1, 0), (0, 3)] {
        cast_at_player(&mut g, "Lightning Bolt", p);
        settle(&mut g);
        assert_eq!(vitality(&g), n, "damage to the Aura's controller, not the artifact's");
    }
    next_upkeep(&mut g, 1);
    assert!(g.stack().is_empty());
    next_upkeep(&mut g, 0);
    assert_eq!(g.stack().len(), 1);
    g.drive_until(|g| !at_priority(g));
    assert_eq!((g.kind(), decider(&g)), (Some(DecisionKind::YesNo), 0));
    let mut no = g.clone();
    no.choose(Choice::Pass);
    settle(&mut no);
    assert_eq!((no.life(0), vitality(&no)), (17, 3));
    g.choose(Choice::Yes);
    settle(&mut g);
    assert_eq!((g.life(0), vitality(&g)), (18, 2));
}

// ---- Paralyze --------------------------------------------------------------

/// "When this Aura enters, tap enchanted creature": a creature tapped
/// already may be enchanted; it stays tapped through its untap steps.
#[test]
fn paralyze_may_enchant_a_tapped_creature_cr502_3() {
    // ruling: 2faff1b4
    for tapped in [true, false] {
        let mut g = scen().battlefield(1, &["Hill Giant"]).hand(0, &["Paralyze"]).pool(0, [0, 0, 1, 0, 0, 0], 0).start();
        let giant = bf(&g, 1, "Hill Giant");
        g.set_tapped(giant, tapped);
        g.refresh_decision();
        cast_at(&mut g, "Paralyze", giant);
        settle(&mut g);
        assert!(g.obj(giant).tapped);
        next_main(&mut g, 1);
        assert!(g.obj(giant).tapped);
    }
}

/// "At the beginning of the upkeep of enchanted creature's controller, that
/// player may pay {4}. If the player does, untap the creature": Paralyze's
/// own ability (its controller's on the stack), optional, once an upkeep.
#[test]
fn paralyzes_upkeep_payment_cr118_12() {
    // ruling: 1321155a b8eba976 f40f5acc
    let mut g =
        scen().battlefield(1, &["Hill Giant"]).battlefield(1, &["Forest"; 8]).attached(0, "Paralyze", 1, "Hill Giant").start();
    let giant = bf(&g, 1, "Hill Giant");
    g.set_tapped(giant, true);
    next_upkeep(&mut g, 1);
    assert_eq!(g.stack().len(), 1, "one trigger, one payment");
    assert_eq!((g.stack()[0].controller, g.name(source(&g))), (0, "Paralyze"));
    g.drive_until(|g| !at_priority(g));
    assert_eq!((decider(&g), g.pending_decision().unwrap().options.len()), (1, 2));
    let mut no = g.clone();
    no.choose(Choice::Pass);
    settle(&mut no);
    assert!(no.obj(giant).tapped);
    g.choose(Choice::Yes);
    settle(&mut g);
    assert!(!g.obj(giant).tapped);
    next_upkeep(&mut g, 0);
    assert!(g.stack().is_empty(), "the creature's controller's upkeeps only");
}

/// Two Paralyzes: each may be paid for, and either payment untaps the
/// creature.
#[test]
fn two_paralyzes_are_not_cumulative_cr603_3b() {
    // ruling: da3877bb
    for first in [true, false] {
        let mut g = scen()
            .battlefield(1, &["Hill Giant"])
            .battlefield(1, &["Forest"; 4])
            .attached(0, "Paralyze", 1, "Hill Giant")
            .attached(0, "Paralyze", 1, "Hill Giant")
            .start();
        let giant = bf(&g, 1, "Hill Giant");
        g.set_tapped(giant, true);
        let n = g.turn().number;
        quiet_until(&mut g, |g| g.turn().number > n && g.stack().len() == 2 && at_priority(g));
        g.drive_until(|g| !at_priority(g));
        g.choose(if first { Choice::Yes } else { Choice::Pass });
        if !first {
            g.drive_until(|g| !at_priority(g) || g.stack().is_empty());
            g.choose(Choice::Yes);
        }
        settle(&mut g);
        assert!(!g.obj(giant).tapped, "{}", log(&g));
    }
}

// ---- Power Leak ------------------------------------------------------------

/// "That player may pay any amount of mana. This Aura deals 2 damage to that
/// player. Prevent X of that damage" (CR 118.12, 615.1a): every amount up to
/// what they can pay, more than 2 included; 2 or more prevents it all.
#[test]
fn power_leak_prevents_what_is_paid_cr615_1a() {
    for paid in 0..=4u8 {
        let mut g = scen().battlefield(1, &["Fastbond", "Sol Ring", "Forest", "Forest"]).attached(0, "Power Leak", 1, "Fastbond").start();
        next_upkeep(&mut g, 1);
        g.drive_until(|g| !at_priority(g));
        assert_eq!(decider(&g), 1);
        for k in 0..=4 {
            assert!(g.has_option(Choice::Number(k)), "{k}");
        }
        assert!(!g.has_option(Choice::Number(5)));
        g.choose(Choice::Number(paid));
        settle(&mut g);
        assert_eq!((g.life(0), g.life(1)), (20, 18 + (paid as i64).min(2)), "{}", log(&g));
    }
}

// ---- Wild Growth -----------------------------------------------------------

/// "Whenever enchanted land is tapped for mana, its controller adds an
/// additional {G}": a triggered mana ability (CR 605.1b), resolved at once
/// (605.4a) without the stack, each Wild Growth's, whoever controls it.
#[test]
fn wild_growth_adds_green_at_once_cr605_4a() {
    let mut g = scen()
        .battlefield(0, &["Island", "Sol Ring"])
        .attached(0, "Wild Growth", 0, "Island")
        .attached(1, "Wild Growth", 0, "Island")
        .start();
    let c = bf(&g, 0, "Island");
    mana(&mut g, c);
    assert!(g.stack().is_empty());
    assert_eq!(g.player(0).pool.amt, [0, 1, 0, 0, 2, 0]);
    let c = bf(&g, 0, "Sol Ring");
    mana(&mut g, c);
    assert_eq!(g.player(0).pool.amt, [0, 1, 0, 0, 2, 2], "another permanent's mana isn't more");
}

/// The payment uses it: an Island with Wild Growth casts a {1}{G} creature;
/// without, it can't.
#[test]
fn wild_growths_mana_pays_for_spells_cr605_4a() {
    let mut g = scen().battlefield(0, &["Island"]).attached(0, "Wild Growth", 0, "Island").hand(0, &["Grizzly Bears"]).start();
    cast(&mut g, "Grizzly Bears");
    settle(&mut g);
    assert_eq!(g.count_in(0, "Grizzly Bears", Zone::Battlefield), 1);
    let g = scen().battlefield(0, &["Island"]).hand(0, &["Grizzly Bears"]).start();
    assert!(!g.has_option(Choice::Cast(g.card(0, "Grizzly Bears", Zone::Hand))));
}

/// Tapped otherwise it adds nothing (CR 106.12), and the mana isn't an
/// ability of the land: a land made a Swamp still has it.
#[test]
fn wild_growth_is_not_the_lands_ability_cr106_12() {
    // ruling: ebf1b08f
    let mut g = scen()
        .battlefield(0, &["Icy Manipulator", "Sol Ring", "Island"])
        .attached(0, "Wild Growth", 0, "Island")
        .attached(0, "Evil Presence", 0, "Island")
        .start();
    let land = bf(&g, 0, "Island");
    assert_eq!(g.activated_count(land), 1, "the land has its own mana ability only");
    let mut h = g.clone();
    mana(&mut h, land);
    assert_eq!(h.player(0).pool.amt, [0, 0, 1, 0, 1, 0]);
    let c = bf(&g, 0, "Sol Ring");
    mana(&mut g, c);
    icy(&mut g, 0, land);
    settle(&mut g);
    assert!(g.obj(land).tapped);
    assert_eq!(g.player(0).pool.amt[G as usize], 0);
}

// ---- Lure ------------------------------------------------------------------

/// "All creatures able to block enchanted creature do so" (CR 509.1c): every
/// creature that can blocks it, and no other attacker.
#[test]
fn lure_makes_every_able_creature_block_cr509_1c() {
    let mut g = scen()
        .battlefield(0, &["Hill Giant", "Gray Ogre"])
        .battlefield(1, &["Grizzly Bears", "Wall of Ice", "Pearled Unicorn"])
        .attached(0, "Lure", 0, "Hill Giant")
        .start();
    let (giant, ogre) = (bf(&g, 0, "Hill Giant"), bf(&g, 0, "Gray Ogre"));
    attack(&mut g, &[giant, ogre]);
    assert_eq!(declarations(&g), vec![vec![Some(giant); 3]]);
}

/// A tapped creature, or one a restriction keeps from blocking, doesn't
/// block, and may not (CR 509.1a-b).
#[test]
fn lure_leaves_creatures_that_cant_block_cr509_1b() {
    // ruling: da0bc9b1
    let mut g = scen()
        .battlefield(0, &["Hill Giant", "Gray Ogre"])
        .battlefield(1, &["Grizzly Bears", "Pearled Unicorn", "Scathe Zombies"])
        .attached(0, "Lure", 0, "Hill Giant")
        .attached(0, "Fear", 0, "Hill Giant")
        .start();
    g.set_tapped(bf(&g, 1, "Pearled Unicorn"), true);
    let (giant, ogre) = (bf(&g, 0, "Hill Giant"), bf(&g, 0, "Gray Ogre"));
    attack(&mut g, &[giant, ogre]);
    // The Bears may not block the Giant (fear) and are free; the Zombies must.
    let mut d = declarations(&g);
    d.sort();
    assert_eq!(d, vec![vec![None, Some(giant)], vec![Some(ogre), Some(giant)]]);
}

/// It gives no creature the ability to block: a ground creature may not
/// block a lured flyer.
#[test]
fn lure_gives_no_ability_to_block_cr702_9b() {
    // ruling: 7d7ced39
    let mut g = scen().battlefield(0, &["Serra Angel"]).battlefield(1, &["Grizzly Bears", "Giant Spider"]).attached(0, "Lure", 0, "Serra Angel").start();
    let angel = bf(&g, 0, "Serra Angel");
    attack(&mut g, &[angel]);
    assert_eq!(declarations(&g), vec![vec![None, Some(angel)]]);
}

/// Two lured attackers: each blocker blocks one of them, any split; one with
/// two Lures on it is two requirements (CR 509.1c: the most requirements
/// obeyed).
#[test]
fn two_lures_cr509_1c() {
    let scene = |twice: bool| {
        let s = scen()
            .battlefield(0, &["Hill Giant", "Gray Ogre", "War Mammoth"])
            .battlefield(1, &["Grizzly Bears", "Pearled Unicorn"])
            .attached(0, "Lure", 0, "Hill Giant")
            .attached(0, "Lure", 0, "Gray Ogre");
        let mut g = if twice { s.attached(1, "Lure", 0, "Gray Ogre") } else { s }.start();
        let all = ["Hill Giant", "Gray Ogre", "War Mammoth"].map(|n| bf(&g, 0, n));
        attack(&mut g, &all);
        (declarations(&g), all)
    };
    let (d, [giant, ogre, _]) = scene(false);
    assert_eq!(d.len(), 4);
    assert!(d.iter().flatten().all(|&x| x == Some(giant) || x == Some(ogre)));
    let (d, [_, ogre, _]) = scene(true);
    assert_eq!(d, vec![vec![Some(ogre); 2]]);
}

/// Lure with menace (CR 702.111b): two able creatures both block it; one
/// can't, and isn't made to block anything; with a lured attacker beside it
/// the maximum counts both restrictions. (Menace is on a test creature.)
#[test]
fn lure_and_menace_cr509_1c() {
    static DB: std::sync::OnceLock<&'static CardDb> = std::sync::OnceLock::new();
    let menacing = DB.get_or_init(|| {
        let mut cards = engine::db::load_alpha_document().cards;
        cards.push(
            serde_json::from_value(serde_json::json!({"name": "Lane A Brute", "custom": true, "printing": {
                "$t": "CardPrinting", "name": "Lane A Brute", "mana_cost_str": "{R}",
                "mana_cost": {"$t": "ManaCost", "colored": [["R", 1]]}, "type_line": "Creature", "supertypes": [],
                "card_types": ["Creature"], "subtypes": [], "power": 3, "toughness": 3,
                "keywords": [{"$t": "Keyword", "kind": "menace"}]}}))
            .unwrap(),
        );
        let db = CardDb::from_cards(&cards);
        db.expect_id("Lane A Brute").unwrap_or_else(|e| panic!("{e}"));
        db.leak()
    });
    let scene = |blockers: &[&str], other: bool| {
        let mut s = on(menacing).battlefield(0, &["Lane A Brute", "Gray Ogre"]).battlefield(1, blockers).attached(0, "Lure", 0, "Lane A Brute");
        if other {
            s = s.attached(0, "Lure", 0, "Gray Ogre");
        }
        let mut g = s.start();
        let all = ["Lane A Brute", "Gray Ogre"].map(|n| bf(&g, 0, n));
        attack(&mut g, &all);
        let mut d = declarations(&g);
        d.sort();
        (d, all)
    };
    let (d, [brute, _]) = scene(&["Grizzly Bears", "Pearled Unicorn"], false);
    assert_eq!(d, vec![vec![Some(brute); 2]]);
    let (d, [_, ogre]) = scene(&["Grizzly Bears"], false);
    assert_eq!(d, vec![vec![None], vec![Some(ogre)]], "alone it can't block the Brute");
    let (d, [brute, ogre]) = scene(&["Grizzly Bears", "Pearled Unicorn", "Wall of Ice"], true);
    // Every creature obeys one requirement; the Brute's blockers are none, two
    // or three.
    assert!(d.iter().all(|b| b.iter().all(|x| x.is_some()) && b.iter().filter(|&&x| x == Some(brute)).count() != 1));
    assert_eq!(d.len(), 1 + 3 + 1);
    assert!(d.contains(&vec![Some(ogre); 3]));
}
