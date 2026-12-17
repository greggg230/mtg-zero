//! Lane E of Limited Edition Alpha's cards (ENGINE.md 290.5: banding and the
//! cards that rewrite combat) against their Oracle text (`ir/data/alpha.json`),
//! the Comprehensive Rules and their official rulings (`// ruling: <hash8>`,
//! `data/rulings/alpha.rulings.json`). They are in the card table
//! `CardDb::alpha` only.

use engine::db::{AbilitySlot, CardDb, Kw, Mod};
use engine::testkit::Scenario;
use engine::{CardIdx, Choice, DecisionKind, Game, PlayerId, Step, Zone};

fn db() -> &'static CardDb {
    CardDb::alpha()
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

fn opts(g: &Game) -> String {
    g.options_desc().join(" | ")
}

fn log(g: &Game) -> String {
    g.log_lines().join("\n")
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
pub(super) fn attack(g: &mut Game, who: &[CardIdx]) {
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
pub(super) fn block(g: &mut Game, pairs: &[(CardIdx, CardIdx)]) {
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

/// The active player attacks with `who`, the first of each pair of `bands` in a
/// band with the second (an earlier attacker in slot order, the band's first).
pub(super) fn attack_in_bands(g: &mut Game, who: &[CardIdx], bands: &[(CardIdx, CardIdx)]) {
    attack(g, who);
    while g.kind() == Some(DecisionKind::ChoosePermanent) {
        let c = asked_blocker(g);
        match bands.iter().find(|x| x.0 == c) {
            Some(&(_, with)) => {
                assert!(g.has_option(Choice::Card(with)), "{} with {}: {}", g.name(c), g.name(with), opts(g));
                g.choose(Choice::Card(with));
            }
            None => {
                g.pass();
            }
        };
    }
}

fn attacker(g: &Game, c: CardIdx) -> bool {
    g.obj(c).attacking
}

fn blocked(g: &Game, c: CardIdx) -> bool {
    g.obj(c).blocked
}

fn decider(g: &Game) -> PlayerId {
    g.pending_decision().expect("a decision").player
}

pub(super) fn to_damage(g: &mut Game) {
    go_until(g, &|_| None, &|g| g.kind() == Some(DecisionKind::AssignDamage) || g.turn().step > Step::CombatDamage);
    assert_eq!(g.kind(), Some(DecisionKind::AssignDamage), "{}", log(g));
}

fn numbers(g: &Game) -> Vec<u8> {
    g.offered().into_iter().map(|c| if let Choice::Number(n) = c { n } else { panic!("{c:?}") }).collect()
}

fn can_cast(g: &Game, p: PlayerId, name: &str) -> bool {
    g.has_option(Choice::Cast(g.card(p, name, Zone::Hand)))
}

/// `p` gets priority in step `s` of `active`'s turn.
fn priority_of(g: &mut Game, s: Step, active: PlayerId, p: PlayerId) {
    go_until(g, &|_| None, &move |g| at_priority(g) && g.turn().step == s && g.turn().active == active && decider(g) == p);
    assert!(!g.is_over(), "{}", log(g));
}

// ---- banding (CR 702.22) -----------------------------------------------------

/// Every way to band the attackers is reached, each once: no band has two
/// creatures without banding.
#[test]
fn cr_702_22c_any_number_with_banding_and_one_without() {
    // ruling: 90d07049
    let mut g = scen().battlefield(0, &["Benalish Hero", "Grizzly Bears", "Mesa Pegasus", "Gray Ogre"]).start();
    let who: Vec<CardIdx> = ["Benalish Hero", "Grizzly Bears", "Mesa Pegasus", "Gray Ogre"].iter().map(|n| bf(&g, 0, n)).collect();
    attack(&mut g, &who);
    let mut seen: Vec<Vec<Option<u32>>> = Vec::new();
    let mut todo = vec![g];
    while let Some(g) = todo.pop() {
        if g.kind() != Some(DecisionKind::ChoosePermanent) {
            assert!(who.iter().all(|&c| g.obj(c).tapped), "declared: {}", log(&g));
            // (The bands by their first member, not by number.)
            let of: Vec<Option<u32>> = who.iter().map(|&c| g.band_number(c)).collect();
            let canon = of.iter().map(|n| n.and_then(|_| of.iter().position(|x| x == n)).map(|k| k as u32)).collect();
            assert!(!seen.contains(&canon), "twice: {canon:?}");
            let without = |c: CardIdx| !g.has_kw(c, Kw::Banding);
            for n in of.iter().flatten() {
                let band: Vec<CardIdx> = who.iter().copied().filter(|&c| g.band_number(c) == Some(*n)).collect();
                assert!(band.len() >= 2 && band.iter().filter(|&&c| without(c)).count() <= 1);
            }
            seen.push(canon);
            continue;
        }
        assert_eq!(decider(&g), 0);
        for c in g.offered() {
            let mut h = g.clone();
            h.choose(c);
            todo.push(h);
        }
    }
    // The partitions of four less those with the Bears and the Ogre together.
    assert_eq!(seen.len(), 15 - 5);
}

/// Without a creature with banding nothing is asked.
#[test]
fn cr_702_22c_no_band_without_banding() {
    let mut g = scen().battlefield(0, &["Grizzly Bears", "Gray Ogre"]).battlefield(1, &["Benalish Hero"]).start();
    let who = [bf(&g, 0, "Grizzly Bears"), bf(&g, 0, "Gray Ogre")];
    attack(&mut g, &who);
    assert!(at_priority(&g), "{}", opts(&g));
}

/// The band is blocked by what could block one creature of it, as a whole; the
/// attacking player divides the blocker's damage among it.
#[test]
fn cr_702_22h_a_band_is_blocked_as_a_unit() {
    // ruling: ec3f4704
    // ruling: 78cff04a
    let board = || {
        let mut g = scen().battlefield(0, &["Mesa Pegasus", "Grizzly Bears"]).battlefield(1, &["Hill Giant"]).start();
        let (p, b) = (bf(&g, 0, "Mesa Pegasus"), bf(&g, 0, "Grizzly Bears"));
        attack_in_bands(&mut g, &[p, b], &[(b, p)]);
        (g, p, b)
    };
    let (mut g, p, b) = board();
    let giant = bf(&g, 1, "Hill Giant");
    assert!(!offers_block(&mut g.clone(), giant, p), "a flier");
    block(&mut g, &[(giant, b)]);
    assert!(blocked(&g, p) && blocked(&g, b), "{}", log(&g));
    assert_eq!(g.blocked_by(giant).len(), 2);
    to_damage(&mut g);
    assert_eq!((decider(&g), numbers(&g)), (0, vec![0, 1, 2, 3]), "the attacking player: {}", opts(&g));
    // All three to the Pegasus: the Bears live.
    let first = if opts(&g).contains("Mesa Pegasus") { 3 } else { 0 };
    g.choose(Choice::Number(first));
    if g.kind() == Some(DecisionKind::AssignDamage) {
        g.choose(Choice::Number(3 - first));
    }
    to_step(&mut g, Step::EndCombat, 0);
    assert!(!on_bf(&g, 0, "Mesa Pegasus") && on_bf(&g, 0, "Grizzly Bears"), "{}", log(&g));
    // 1 + 2 damage to the Giant; none to the player.
    assert!(!on_bf(&g, 1, "Hill Giant"));
    assert_eq!(g.life(1), 20);
    // Unbanded, the Pegasus gets through.
    let mut g = scen().battlefield(0, &["Mesa Pegasus", "Grizzly Bears"]).battlefield(1, &["Hill Giant"]).start();
    let (p, b, giant) = (bf(&g, 0, "Mesa Pegasus"), bf(&g, 0, "Grizzly Bears"), bf(&g, 1, "Hill Giant"));
    attack_in_bands(&mut g, &[p, b], &[]);
    block(&mut g, &[(giant, b)]);
    assert!(!blocked(&g, p) && blocked(&g, b));
}

/// CR 702.22j: a creature with banding blocks; the defending player divides the
/// attacker's damage, all of it to one blocker if they like.
#[test]
fn cr_702_22j_the_defending_player_divides_what_a_banding_blocker_faces() {
    // ruling: 78cff04a
    let mut g = scen().battlefield(0, &["Hill Giant"]).battlefield(1, &["Benalish Hero", "Grizzly Bears"]).start();
    let (a, h, b) = (bf(&g, 0, "Hill Giant"), bf(&g, 1, "Benalish Hero"), bf(&g, 1, "Grizzly Bears"));
    attack(&mut g, &[a]);
    block(&mut g, &[(h, a), (b, a)]);
    to_damage(&mut g);
    assert_eq!((decider(&g), numbers(&g)), (1, vec![0, 1, 2, 3]));
    g.choose(Choice::Number(3));
    to_step(&mut g, Step::EndCombat, 0);
    assert!(!on_bf(&g, 1, "Benalish Hero") && on_bf(&g, 1, "Grizzly Bears") && !on_bf(&g, 0, "Hill Giant"), "{}", log(&g));
    // Without it the attacking player does.
    let mut g = scen().battlefield(0, &["Hill Giant"]).battlefield(1, &["Gray Ogre", "Grizzly Bears"]).start();
    let (a, h, b) = (bf(&g, 0, "Hill Giant"), bf(&g, 1, "Gray Ogre"), bf(&g, 1, "Grizzly Bears"));
    attack(&mut g, &[a]);
    block(&mut g, &[(h, a), (b, a)]);
    to_damage(&mut g);
    assert_eq!(decider(&g), 0);
}

/// CR 702.22j with trample: the defending player need not assign lethal damage
/// to anything, nor any to the player attacked; they may give all to the Hero.
#[test]
fn cr_702_22j_a_trampler_blocked_by_banding() {
    let mut g = scen().battlefield(0, &["War Mammoth"]).battlefield(1, &["Benalish Hero", "Wall of Wood"]).start();
    let (a, h, w) = (bf(&g, 0, "War Mammoth"), bf(&g, 1, "Benalish Hero"), bf(&g, 1, "Wall of Wood"));
    attack(&mut g, &[a]);
    block(&mut g, &[(h, a), (w, a)]);
    to_damage(&mut g);
    assert_eq!((decider(&g), numbers(&g)), (1, vec![0, 1, 2, 3]));
    g.choose(Choice::Number(0));
    until_priority(&mut g, &|_| None);
    to_step(&mut g, Step::EndCombat, 0);
    assert_eq!(g.life(1), 20, "{}", log(&g));
    assert!(on_bf(&g, 1, "Benalish Hero"));
}

/// CR 702.22k without a band: a creature blocking a creature with banding and
/// another has its damage divided by the attacking player.
#[test]
fn cr_702_22k_a_creature_blocking_one_with_banding() {
    for (name, who) in [("Timber Wolves", 0), ("Scryb Sprites", 1)] {
        let mut g = scen().battlefield(0, &[name, "Gray Ogre"]).battlefield(1, &["Two-Headed Giant of Foriys"]).start();
        let (x, o, t) = (bf(&g, 0, name), bf(&g, 0, "Gray Ogre"), bf(&g, 1, "Two-Headed Giant of Foriys"));
        if name == "Scryb Sprites" {
            // (A flier: it can't be blocked by the Giant.)
            let w = g.clone();
            assert!(!offers_block(&mut { let mut h = w; attack(&mut h, &[x, o]); h }, t, x));
            continue;
        }
        attack_in_bands(&mut g, &[x, o], &[]);
        block(&mut g, &[(t, x), (t, o)]);
        to_damage(&mut g);
        assert_eq!(decider(&g), who);
    }
}

/// CR 702.22e-f: a creature that loses banding stays in its band, one removed
/// from combat doesn't.
#[test]
fn cr_702_22f_a_band_outlasts_its_banding() {
    let mut g = scen().battlefield(0, &["Benalish Hero", "Gray Ogre"]).battlefield(1, &["Hill Giant"]).start();
    let (h, o, t) = (bf(&g, 0, "Benalish Hero"), bf(&g, 0, "Gray Ogre"), bf(&g, 1, "Hill Giant"));
    attack_in_bands(&mut g, &[h, o], &[(o, h)]);
    g.add_effect_until_eot(h, Mod::LoseAllAbilities, 1);
    assert!(!g.has_kw(h, Kw::Banding));
    block(&mut g, &[(t, o)]);
    assert!(blocked(&g, h) && blocked(&g, o), "{}", log(&g));
    to_damage(&mut g);
    assert_eq!(decider(&g), 1, "nothing with banding any more: its controller divides it");
    // Regenerated in response: out of combat and out of the band.
    let mut g = scen()
        .battlefield(0, &["Benalish Hero", "Drudge Skeletons", "Swamp"])
        .battlefield(1, &["Hill Giant", "Mountain"])
        .hand(1, &["Lightning Bolt"])
        .start();
    let (h, s, t) = (bf(&g, 0, "Benalish Hero"), bf(&g, 0, "Drudge Skeletons"), bf(&g, 1, "Hill Giant"));
    attack_in_bands(&mut g, &[h, s], &[(s, h)]);
    assert_eq!(g.band_number(s), g.band_number(h));
    activate(&mut g, s, 0);
    resolve(&mut g);
    priority_of(&mut g, Step::DeclareAttackers, 0, 1);
    cast_at(&mut g, 1, "Lightning Bolt", s);
    resolve(&mut g);
    assert!(!attacker(&g, s) && on_bf(&g, 0, "Drudge Skeletons") && g.band_number(s).is_none(), "{}", log(&g));
    block(&mut g, &[(t, h)]);
    assert_eq!(g.blocked_by(t), vec![h]);
}

/// CR 702.22h counts for "becomes blocked by a creature" of each creature of
/// the band: Thicket Basilisk's ability.
#[test]
fn cr_702_22h_each_creature_of_the_band_became_blocked() {
    let mut g = scen().battlefield(0, &["Benalish Hero", "Thicket Basilisk"]).battlefield(1, &["Hill Giant"]).start();
    let (h, k, t) = (bf(&g, 0, "Benalish Hero"), bf(&g, 0, "Thicket Basilisk"), bf(&g, 1, "Hill Giant"));
    attack_in_bands(&mut g, &[h, k], &[(k, h)]);
    block(&mut g, &[(t, h)]);
    resolve(&mut g);
    to_damage(&mut g);
    until_priority(&mut g, &|_| None);
    to_step(&mut g, Step::Main2, 0);
    assert!(!on_bf(&g, 1, "Hill Giant"), "{}", log(&g));
    assert!(log(&g).contains("Thicket Basilisk"), "{}", log(&g));
}

/// Helm of Chatzuk: banding until end of turn, so a creature in its own band.
#[test]
fn helm_of_chatzuk_gives_banding_until_end_of_turn() {
    // ruling: 90d07049
    // ruling: ec3f4704
    let mut g = scen().battlefield(0, &["Helm of Chatzuk", "Plains", "Gray Ogre", "Grizzly Bears", "Hill Giant"]).start();
    let (helm, o, b, t) = (bf(&g, 0, "Helm of Chatzuk"), bf(&g, 0, "Gray Ogre"), bf(&g, 0, "Grizzly Bears"), bf(&g, 0, "Hill Giant"));
    let at = g.tgt(o);
    activate_with(&mut g, helm, 0, &move |_| Some(at));
    resolve(&mut g);
    assert!(g.has_kw(o, Kw::Banding) && g.obj(helm).tapped);
    attack(&mut g, &[o, b, t]);
    assert_eq!((asked_blocker(&g), g.offered()), (b, vec![Choice::Pass, Choice::Card(o)]));
    g.choose(Choice::Card(o));
    // (The Giant can't join them: two without banding.)
    assert!(at_priority(&g), "{}", opts(&g));
    to_step(&mut g, Step::Upkeep, 1);
    assert!(!g.has_kw(o, Kw::Banding));
}

/// CR 702.19b, 510.1e: two tramplers blocked by one creature: each one's lethal
/// damage counts the other's, whichever is asked first.
#[test]
fn cr_510_1e_two_tramplers_share_a_blocker() {
    let mut g = scen().battlefield(0, &["War Mammoth", "War Mammoth"]).battlefield(1, &["Two-Headed Giant of Foriys"]).start();
    let (m, t) = (all_bf(&g, "War Mammoth"), bf(&g, 1, "Two-Headed Giant of Foriys"));
    attack(&mut g, &m);
    block(&mut g, &[(t, m[0]), (t, m[1])]);
    to_damage(&mut g);
    // Toughness 4: 3 from one leaves 1 for the other.
    assert_eq!(numbers(&g), vec![1, 2, 3], "{}", opts(&g));
    for (first, then) in [(1, vec![3]), (2, vec![2, 3]), (3, vec![1, 2, 3])] {
        let mut h = g.clone();
        h.choose(Choice::Number(first));
        if then.len() > 1 {
            assert_eq!((h.kind(), numbers(&h)), (Some(DecisionKind::AssignDamage), then), "after {first}");
            let least = numbers(&h)[0];
            h.choose(Choice::Number(least));
        }
        go_until(&mut h, &|g| (g.kind() == Some(DecisionKind::AssignDamage)).then(|| Choice::Number(4)), &|g| g.turn().step >= Step::EndCombat);
        assert_eq!(h.life(1), 20 - 2, "{}", log(&h));
        assert!(!on_bf(&h, 1, "Two-Headed Giant of Foriys"));
    }
}

// ---- Blaze of Glory -----------------------------------------------------------

/// CR 506.8b-c: in the beginning of combat and declare attackers steps, of
/// either player's turn.
#[test]
fn cr_506_8_blaze_of_glory_before_blockers_are_declared() {
    for active in 0..2 {
        let mut g = scen().hand(0, &["Blaze of Glory"]).battlefield(0, &["Plains", "Gray Ogre"]).battlefield(1, &["Hill Giant"]).at(Step::Upkeep, active).start();
        let a = if active == 0 { bf(&g, 0, "Gray Ogre") } else { bf(&g, 1, "Hill Giant") };
        for s in [Step::Upkeep, Step::Draw, Step::Main1] {
            priority_of(&mut g, s, active, 0);
            assert!(!can_cast(&g, 0, "Blaze of Glory"), "{s:?}");
        }
        priority_of(&mut g, Step::BeginCombat, active, 0);
        assert!(can_cast(&g, 0, "Blaze of Glory"));
        attack(&mut g, &[a]);
        priority_of(&mut g, Step::DeclareAttackers, active, 0);
        // Its targets: the defending player's creatures.
        let c = g.card(0, "Blaze of Glory", Zone::Hand);
        let mut h = g.clone();
        h.choose(Choice::Cast(c));
        go_until(&mut h, &|_| None, &|g| g.kind() == Some(DecisionKind::Target));
        let d = if active == 0 { bf(&g, 1, "Hill Giant") } else { bf(&g, 0, "Gray Ogre") };
        assert_eq!(h.offered(), vec![h.tgt(d)]);
        for s in [Step::DeclareBlockers, Step::CombatDamage, Step::EndCombat, Step::Main2] {
            priority_of(&mut g, s, active, 0);
            assert!(!can_cast(&g, 0, "Blaze of Glory"), "{s:?}");
        }
    }
}

/// It blocks each attacking creature it can, whether the player likes it or not.
#[test]
fn cr_509_1c_blaze_of_glory_blocks_each_attacker_if_able() {
    // ruling: 22ef267a
    let board = || {
        let g = scen()
            .hand(0, &["Blaze of Glory"])
            .battlefield(0, &["Plains", "Gray Ogre", "Grizzly Bears", "Scryb Sprites", "Hill Giant"])
            .battlefield(1, &["Wall of Wood", "Scathe Zombies"])
            .start();
        let who: Vec<CardIdx> = ["Gray Ogre", "Grizzly Bears", "Scryb Sprites", "Hill Giant"].iter().map(|n| bf(&g, 0, n)).collect();
        let (w, z) = (bf(&g, 1, "Wall of Wood"), bf(&g, 1, "Scathe Zombies"));
        (g, who, w, z)
    };
    let (mut g, who, w, z) = board();
    attack(&mut g, &who);
    cast_at(&mut g, 0, "Blaze of Glory", w);
    resolve(&mut g);
    go_until(&mut g, &|_| None, &|g| g.kind() == Some(DecisionKind::DeclareBlockers));
    while g.kind() == Some(DecisionKind::DeclareBlockers) && asked_blocker(&g) == w {
        // (Nothing else once it blocks each it can.)
        assert!(!g.has_option(Choice::Pass) || g.offered().len() == 1 && g.blocked_by(w).len() == 3, "{}", opts(&g));
        let c = g.offered()[0];
        g.choose(c);
    }
    assert!(g.kind() != Some(DecisionKind::DeclareBlockers) || asked_blocker(&g) == z && g.has_option(Choice::Pass));
    block(&mut g, &[]);
    let mut by = g.blocked_by(w);
    by.sort();
    let mut want = vec![who[0], who[1], who[3]];
    want.sort();
    assert_eq!(by, want, "each but the flier: {}", log(&g));
    // CR 510.1d: it divides its damage (0), and takes 2 + 2 + 3.
    to_step(&mut g, Step::Main2, 0);
    assert!(!on_bf(&g, 1, "Wall of Wood"));
    assert_eq!(g.life(1), 19);
    // A tapped creature blocks nothing.
    let (mut g, who, w, _) = board();
    g.set_tapped(w, true);
    attack(&mut g, &who);
    cast_at(&mut g, 0, "Blaze of Glory", w);
    resolve(&mut g);
    go_until(&mut g, &|_| None, &|g| g.kind() == Some(DecisionKind::DeclareBlockers) && asked_blocker(g) == w || g.turn().step > Step::DeclareBlockers);
    assert!(g.turn().step > Step::DeclareBlockers && g.blocked_by(w).is_empty());
}

/// In a later combat phase too, before its blockers; what it says holds for
/// the turn.
#[test]
fn cr_506_8c_blaze_of_glory_in_any_combat_phase() {
    // ruling: 21a16ed2
    let mut g = scen().hand(0, &["Blaze of Glory"]).battlefield(0, &["Plains", "Serra Angel"]).battlefield(1, &["Gray Ogre", "Hurloon Minotaur"]).start();
    priority_of(&mut g, Step::EndCombat, 0, 0);
    g.additional_combat_phase();
    assert!(!can_cast(&g, 0, "Blaze of Glory"));
    priority_of(&mut g, Step::BeginCombat, 0, 0);
    assert!(can_cast(&g, 0, "Blaze of Glory"), "{}", log(&g));
    let m = bf(&g, 1, "Hurloon Minotaur");
    cast_at(&mut g, 0, "Blaze of Glory", m);
    resolve(&mut g);
    assert_eq!(g.facts_named("blocks_each_attacker"), 1);
    to_step(&mut g, Step::Upkeep, 1);
    assert_eq!(g.facts_named("blocks_each_attacker"), 0);
}

// ---- False Orders --------------------------------------------------------------

/// Cast False Orders at `c` and have it block `a`, or nothing.
fn false_orders(g: &mut Game, p: PlayerId, c: CardIdx, a: Option<CardIdx>) {
    priority_of(g, Step::DeclareBlockers, 0, p);
    cast_at(g, p, "False Orders", c);
    let want = a.map_or(Choice::Pass, Choice::Card);
    let asked = std::cell::Cell::new(0);
    resolve_with(g, &|g| {
        if g.kind() != Some(DecisionKind::ChoosePermanent) {
            return None;
        }
        asked.set(asked.get() + 1);
        assert_eq!((decider(g), asked_blocker(g)), (p, c));
        assert!(g.has_option(want), "{}", opts(g));
        Some(want)
    });
    assert_eq!(asked.get(), 1, "{}", log(g));
}

fn orders_board(mine: &[&str], theirs: &[&str]) -> Game {
    let mut a = vec!["Mountain"];
    a.extend(mine);
    scen().hand(0, &["False Orders"]).battlefield(0, &a).battlefield(1, theirs).start()
}

/// CR 506.8: only in the declare blockers step, and only a creature of the
/// defending player is its target.
#[test]
fn cr_506_8_false_orders_in_the_declare_blockers_step() {
    let mut g = orders_board(&["Gray Ogre"], &["Hill Giant", "Wall of Wood"]);
    let (o, w) = (bf(&g, 0, "Gray Ogre"), bf(&g, 1, "Wall of Wood"));
    for s in [Step::Main1, Step::BeginCombat] {
        priority_of(&mut g, s, 0, 0);
        assert!(!can_cast(&g, 0, "False Orders"), "{s:?}");
    }
    attack(&mut g, &[o]);
    assert!(!can_cast(&g, 0, "False Orders"));
    block(&mut g, &[(w, o)]);
    assert!(can_cast(&g, 0, "False Orders"));
    let mut h = g.clone();
    h.choose(Choice::Cast(h.card(0, "False Orders", Zone::Hand)));
    go_until(&mut h, &|_| None, &|g| g.kind() == Some(DecisionKind::Target));
    assert_eq!(h.offered().len(), 2, "both of P1's, blocking or not: {}", opts(&h));
    assert!(!h.has_option(h.tgt(o)));
    priority_of(&mut g, Step::CombatDamage, 0, 0);
    assert!(!can_cast(&g, 0, "False Orders"));
}

/// The attacker it alone blocked becomes unblocked (the exception to CR
/// 506.4c, 509.1h), one blocked by another too doesn't.
#[test]
fn cr_509_1h_false_orders_unblocks_what_only_it_blocked() {
    let mut g = orders_board(&["Gray Ogre"], &["Wall of Wood"]);
    let (o, w) = (bf(&g, 0, "Gray Ogre"), bf(&g, 1, "Wall of Wood"));
    attack(&mut g, &[o]);
    block(&mut g, &[(w, o)]);
    false_orders(&mut g, 0, w, None);
    assert!(!blocked(&g, o) && g.blocked_by(w).is_empty());
    to_step(&mut g, Step::EndCombat, 0);
    assert_eq!(g.life(1), 18, "{}", log(&g));
    // Two blockers: it stays blocked, also when the other one is gone.
    for dead in [false, true] {
        let mut g = scen()
            .hand(0, &["False Orders", "Lightning Bolt"])
            .battlefield(0, &["Mountain", "Mountain", "Gray Ogre"])
            .battlefield(1, &["Wall of Wood", "Scathe Zombies"])
            .start();
        let (o, w, z) = (bf(&g, 0, "Gray Ogre"), bf(&g, 1, "Wall of Wood"), bf(&g, 1, "Scathe Zombies"));
        attack(&mut g, &[o]);
        block(&mut g, &[(w, o), (z, o)]);
        if dead {
            cast_at(&mut g, 0, "Lightning Bolt", z);
            resolve(&mut g);
            assert!(!on_bf(&g, 1, "Scathe Zombies"));
        }
        false_orders(&mut g, 0, w, None);
        assert!(blocked(&g, o), "{}", log(&g));
        to_step(&mut g, Step::EndCombat, 0);
        assert_eq!(g.life(1), 20);
    }
}

/// Its caster may have it block another attacker, which becomes blocked; or the
/// same one again; or one it had no part in blocking; a tapped creature and
/// one that couldn't be declared as its blocker too (509.1b restricts the
/// declaration only).
#[test]
fn cr_509_3_false_orders_has_it_block_an_attacker() {
    let board = || {
        let mut g = orders_board(&["Gray Ogre", "Scryb Sprites"], &["Wall of Wood", "Hill Giant"]);
        let v = [bf(&g, 0, "Gray Ogre"), bf(&g, 0, "Scryb Sprites"), bf(&g, 1, "Wall of Wood"), bf(&g, 1, "Hill Giant")];
        attack(&mut g, &v[..2]);
        block(&mut g, &[(v[2], v[0])]);
        (g, v)
    };
    let (mut g, [o, s, w, _]) = board();
    false_orders(&mut g, 0, w, Some(s));
    assert_eq!((blocked(&g, o), blocked(&g, s), g.blocked_by(w)), (false, true, vec![s]), "{}", log(&g));
    to_step(&mut g, Step::EndCombat, 0);
    assert_eq!(g.life(1), 18);
    let (mut g, [o, s, w, _]) = board();
    false_orders(&mut g, 0, w, Some(o));
    assert_eq!((blocked(&g, o), blocked(&g, s), g.blocked_by(w)), (true, false, vec![o]));
    let (mut g, [o, s, w, t]) = board();
    g.set_tapped(t, true);
    false_orders(&mut g, 0, t, Some(s));
    assert_eq!((blocked(&g, o), blocked(&g, s), g.blocked_by(w), g.blocked_by(t)), (true, true, vec![o], vec![s]));
    to_step(&mut g, Step::EndCombat, 0);
    assert_eq!(g.life(1), 20);
    assert!(!on_bf(&g, 0, "Scryb Sprites"), "the Giant deals its damage: {}", log(&g));
}

/// What triggered as it was declared as a blocker still happens, and its new
/// block triggers what a block does (CR 509.3c).
#[test]
fn cr_509_3c_false_orders_and_thicket_basilisk() {
    // ruling: e22105de
    let mut g = orders_board(&["Thicket Basilisk", "Gray Ogre"], &["Hill Giant"]);
    let (k, o, t) = (bf(&g, 0, "Thicket Basilisk"), bf(&g, 0, "Gray Ogre"), bf(&g, 1, "Hill Giant"));
    attack(&mut g, &[k, o]);
    block(&mut g, &[(t, k)]);
    assert_eq!(g.stack().len(), 1, "{}", log(&g));
    false_orders(&mut g, 0, t, Some(o));
    to_step(&mut g, Step::Main2, 0);
    assert!(!on_bf(&g, 1, "Hill Giant"), "{}", log(&g));
    // The new block is one too.
    let mut g = orders_board(&["Thicket Basilisk", "Gray Ogre"], &["Hill Giant"]);
    let (k, o, t) = (bf(&g, 0, "Thicket Basilisk"), bf(&g, 0, "Gray Ogre"), bf(&g, 1, "Hill Giant"));
    attack(&mut g, &[k, o]);
    block(&mut g, &[(t, o)]);
    assert!(g.stack().is_empty());
    priority_of(&mut g, Step::DeclareBlockers, 0, 0);
    cast_at(&mut g, 0, "False Orders", t);
    go_until(&mut g, &|_| None, &|g| g.kind() == Some(DecisionKind::ChoosePermanent));
    g.choose(Choice::Card(k));
    assert_eq!(g.stack().len(), 1, "it triggers: {}", log(&g));
    to_step(&mut g, Step::Main2, 0);
    assert!(!on_bf(&g, 1, "Hill Giant"), "{}", log(&g));
}

/// The defending player may cast it too, on their own creature; a band it's
/// made to block becomes blocked as a whole, and one it left is unblocked.
#[test]
fn cr_702_22h_false_orders_and_a_band() {
    let board = || {
        let mut g = scen()
            .hand(1, &["False Orders"])
            .battlefield(0, &["Benalish Hero", "Gray Ogre", "Grizzly Bears"])
            .battlefield(1, &["Mountain", "Hill Giant"])
            .start();
        let v = [bf(&g, 0, "Benalish Hero"), bf(&g, 0, "Gray Ogre"), bf(&g, 0, "Grizzly Bears"), bf(&g, 1, "Hill Giant")];
        attack_in_bands(&mut g, &v[..3], &[(v[1], v[0])]);
        (g, v)
    };
    let (mut g, [h, o, b, t]) = board();
    block(&mut g, &[(t, b)]);
    false_orders(&mut g, 1, t, Some(o));
    assert_eq!((blocked(&g, h), blocked(&g, o), blocked(&g, b), g.blocked_by(t).len()), (true, true, false, 2), "{}", log(&g));
    let (mut g, [h, o, b, t]) = board();
    block(&mut g, &[(t, o)]);
    false_orders(&mut g, 1, t, Some(b));
    assert_eq!((blocked(&g, h), blocked(&g, o), g.blocked_by(t)), (false, false, vec![b]), "{}", log(&g));
}

// ---- Camouflage -------------------------------------------------------------------

/// CR 506.8: only in the caster's own declare attackers step.
#[test]
fn cr_506_8_camouflage_in_your_declare_attackers_step() {
    for active in 0..2 {
        let mut g = scen().hand(0, &["Camouflage"]).battlefield(0, &["Forest", "Gray Ogre"]).battlefield(1, &["Hill Giant"]).at(Step::Upkeep, active).start();
        let a = if active == 0 { bf(&g, 0, "Gray Ogre") } else { bf(&g, 1, "Hill Giant") };
        priority_of(&mut g, Step::BeginCombat, active, 0);
        assert!(!can_cast(&g, 0, "Camouflage"));
        attack(&mut g, &[a]);
        priority_of(&mut g, Step::DeclareAttackers, active, 0);
        assert_eq!(can_cast(&g, 0, "Camouflage"), active == 0);
        priority_of(&mut g, Step::DeclareBlockers, active, 0);
        assert!(!can_cast(&g, 0, "Camouflage"));
    }
}

fn camouflaged(mine: &[&str], theirs: &[&str], seed: u64) -> (Game, Vec<CardIdx>) {
    let mut a = vec!["Forest"];
    a.extend(mine);
    let mut g = scen().seed(seed).hand(0, &["Camouflage"]).battlefield(0, &a).battlefield(1, theirs).start();
    let who: Vec<CardIdx> = mine.iter().map(|n| bf(&g, 0, n)).collect();
    attack(&mut g, &who);
    cast_with(&mut g, 0, "Camouflage", &|_| None);
    resolve(&mut g);
    go_until(&mut g, &|_| None, &|g| g.kind() == Some(DecisionKind::ChooseMode) || g.turn().step > Step::DeclareBlockers);
    (g, who)
}

/// Answer the piles: `of(creature)`, the piles it goes to in order.
fn pile_up(g: &mut Game, of: &dyn Fn(&Game, CardIdx) -> Vec<u8>) {
    let mut last = None;
    let mut given = 0;
    while g.kind() == Some(DecisionKind::ChooseMode) {
        assert_eq!(decider(g), 1);
        let c = asked_blocker(g);
        if last != Some(c) {
            (last, given) = (Some(c), 0);
        }
        let want = of(g, c).get(given).copied().unwrap_or(0);
        given += 1;
        assert!(g.has_option(Choice::Number(want)), "{} into {want}: {}", g.name(c), opts(g));
        g.choose(Choice::Number(want));
    }
}

/// The creatures of one pile block the same attacker, those of two piles two
/// different ones; each assignment happens.
#[test]
fn cr_509_1_camouflage_assigns_the_piles_at_random() {
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..40 {
        for together in [true, false] {
            let (mut g, who) = camouflaged(&["Gray Ogre", "Hill Giant"], &["Wall of Wood", "Scathe Zombies"], seed);
            let (w, z) = (bf(&g, 1, "Wall of Wood"), bf(&g, 1, "Scathe Zombies"));
            pile_up(&mut g, &|_, c| vec![if c == w || together { 1 } else { 2 }]);
            assert_eq!(g.turn().step, Step::DeclareBlockers);
            let (bw, bz) = (g.blocked_by(w), g.blocked_by(z));
            assert_eq!((bw.len(), bz.len(), bw == bz), (1, 1, together), "{}", log(&g));
            assert_eq!(who.iter().filter(|&&a| blocked(&g, a)).count(), if together { 1 } else { 2 });
            seen.insert((together, bw[0] == who[0]));
        }
    }
    assert_eq!(seen.len(), 4, "each way: {seen:?}");
}

/// A creature blocks only what it can block; a creature kept out of every pile
/// blocks nothing, whatever asks it to (there is no declaration of blockers,
/// so CR 509.1c's requirements ask nothing).
#[test]
fn cr_509_1_camouflage_and_what_cant_block() {
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..30 {
        let (mut g, who) = camouflaged(&["Scryb Sprites", "Hill Giant"], &["Wall of Wood"], seed);
        let w = bf(&g, 1, "Wall of Wood");
        pile_up(&mut g, &|_, _| vec![1]);
        let by = g.blocked_by(w);
        assert!(by.is_empty() || by == vec![who[1]], "{}", log(&g));
        assert!(!blocked(&g, who[0]));
        seen.insert(by.is_empty());
    }
    assert_eq!(seen.len(), 2);
    // No pile for it.
    let (mut g, who) = camouflaged(&["Gray Ogre", "Hill Giant"], &["Wall of Wood"], 1);
    pile_up(&mut g, &|_, _| vec![]);
    assert!(who.iter().all(|&a| !blocked(&g, a)));
    // Creatures that can block nothing aren't asked about.
    let (g, _) = camouflaged(&["Scryb Sprites"], &["Wall of Wood"], 1);
    assert!(g.turn().step > Step::DeclareBlockers, "{}", opts(&g));
}

/// "Creatures those players control that can block additional creatures may
/// likewise be put into additional piles."
#[test]
fn cr_509_1b_camouflage_and_a_creature_that_can_block_two() {
    let (mut g, who) = camouflaged(&["Gray Ogre", "Hill Giant", "Grizzly Bears"], &["Two-Headed Giant of Foriys", "Wall of Wood"], 3);
    let (t, w) = (bf(&g, 1, "Two-Headed Giant of Foriys"), bf(&g, 1, "Wall of Wood"));
    pile_up(&mut g, &|_, c| if c == t { vec![1, 2] } else { vec![2] });
    assert_eq!((g.blocked_by(t).len(), g.blocked_by(w).len()), (2, 1), "{}", log(&g));
    assert!(g.blocked_by(t).contains(&g.blocked_by(w)[0]));
    assert_eq!(who.iter().filter(|&&a| blocked(&g, a)).count(), 2);
}

/// A band blocked through a pile is blocked as a whole, and Camouflage lasts
/// for the turn's later combats.
#[test]
fn cr_702_22h_camouflage_and_a_band_in_two_combats() {
    let mut g = scen()
        .hand(0, &["Camouflage"])
        .battlefield(0, &["Forest", "Benalish Hero", "Serra Angel"])
        .battlefield(1, &["Wall of Wood", "Hill Giant"])
        .start();
    let (h, s, w, t) = (bf(&g, 0, "Benalish Hero"), bf(&g, 0, "Serra Angel"), bf(&g, 1, "Wall of Wood"), bf(&g, 1, "Hill Giant"));
    attack_in_bands(&mut g, &[h, s], &[(s, h)]);
    cast_with(&mut g, 0, "Camouflage", &|_| None);
    resolve(&mut g);
    g.additional_combat_phase();
    go_until(&mut g, &|_| None, &|g| g.kind() == Some(DecisionKind::ChooseMode));
    let mut met = 0;
    for seed in 0..20 {
        let mut x = g.clone();
        x.reseed_rng(seed);
        pile_up(&mut x, &|_, c| vec![if c == w { 1 } else { 2 }]);
        // (The pile assigned to the Hero blocks; the one assigned to the flier
        // can't.)
        assert_eq!(g.battlefield().iter().filter(|&&c| !x.blocked_by(c).is_empty()).count(), 1, "{}", log(&x));
        assert!(blocked(&x, h) && blocked(&x, s));
        met |= 1 << !x.blocked_by(t).is_empty() as u8;
    }
    assert_eq!(met, 3);
    pile_up(&mut g, &|_, _| vec![]);
    attack(&mut g, &[s]);
    go_until(&mut g, &|_| None, &|g| g.turn().step >= Step::DeclareBlockers);
    assert_ne!(g.kind(), Some(DecisionKind::DeclareBlockers));
    assert_eq!(g.facts_named("piles_for_blocks"), 1);
    to_step(&mut g, Step::Upkeep, 1);
    assert_eq!(g.facts_named("piles_for_blocks"), 0);
}

/// CR 509.1c: Lure and Blaze of Glory are requirements of a declaration of
/// blockers. Both are obeyed as much as can be; with Camouflage there is none.
#[test]
fn cr_509_1c_lure_with_blaze_of_glory_or_camouflage() {
    let board = |hand: &str, land: &str| {
        let g = scen()
            .hand(0, &[hand])
            .battlefield(0, &[land, "Gray Ogre", "Grizzly Bears"])
            .battlefield(1, &["Wall of Wood", "Hill Giant"])
            .attached(0, "Lure", 0, "Gray Ogre")
            .start();
        let v = [bf(&g, 0, "Gray Ogre"), bf(&g, 0, "Grizzly Bears"), bf(&g, 1, "Wall of Wood"), bf(&g, 1, "Hill Giant")];
        (g, v)
    };
    let (mut g, [o, b, w, t]) = board("Blaze of Glory", "Plains");
    attack(&mut g, &[o, b]);
    cast_at(&mut g, 0, "Blaze of Glory", w);
    resolve(&mut g);
    go_until(&mut g, &|_| None, &|g| g.turn().step == Step::DeclareBlockers && at_priority(g));
    let mut by = g.blocked_by(w);
    by.sort();
    let mut both = vec![o, b];
    both.sort();
    assert_eq!((by, g.blocked_by(t)), (both, vec![o]), "{}", log(&g));
    let (mut g, [o, b, _, _]) = board("Camouflage", "Forest");
    attack(&mut g, &[o, b]);
    cast_with(&mut g, 0, "Camouflage", &|_| None);
    resolve(&mut g);
    go_until(&mut g, &|_| None, &|g| g.kind() == Some(DecisionKind::ChooseMode));
    pile_up(&mut g, &|_, _| vec![]);
    assert!(!blocked(&g, o) && !blocked(&g, b), "{}", log(&g));
}

// ---- Raging River -----------------------------------------------------------------

/// Answer the division and the labels: 0 left, 1 right.
fn river(g: &mut Game, side: &dyn Fn(CardIdx) -> u8) -> Vec<(PlayerId, CardIdx)> {
    let mut asked = Vec::new();
    go_until(g, &|_| None, &|g| g.kind() == Some(DecisionKind::ChooseMode));
    while g.kind() == Some(DecisionKind::ChooseMode) {
        let c = asked_blocker(g);
        asked.push((decider(g), c));
        assert_eq!(g.offered(), vec![Choice::Number(0), Choice::Number(1)]);
        g.choose(Choice::Number(side(c)));
    }
    asked
}

/// The defending player divides their creatures without flying, then the
/// attacking player labels each attacker; blocks follow the labels.
#[test]
fn cr_509_1b_raging_river_left_and_right() {
    let mut g = scen()
        .battlefield(0, &["Raging River", "Gray Ogre", "Hill Giant"])
        .battlefield(1, &["Wall of Wood", "Scathe Zombies", "Serra Angel"])
        .start();
    let (o, h) = (bf(&g, 0, "Gray Ogre"), bf(&g, 0, "Hill Giant"));
    let (w, z, s) = (bf(&g, 1, "Wall of Wood"), bf(&g, 1, "Scathe Zombies"), bf(&g, 1, "Serra Angel"));
    attack(&mut g, &[o, h]);
    assert_eq!(g.stack().len(), 1);
    let asked = river(&mut g, &|c| (c == z || c == h) as u8);
    assert_eq!(asked, vec![(1, w), (1, z), (0, o), (0, h)], "the flier is in no pile");
    for (b, a, can) in [(w, o, true), (w, h, false), (z, o, false), (z, h, true), (s, o, true), (s, h, true)] {
        assert_eq!(offers_block(&mut g.clone(), b, a), can, "{} {}", g.name(b), g.name(a));
    }
    // The next combat's blocks are free.
    to_step(&mut g, Step::Main2, 0);
    assert_eq!((g.facts_named("side_pile"), g.facts_named("side_label")), (0, 0));
}

/// A creature that enters after the ability resolved is in no pile: it can't
/// block those that attacked as it resolved. One put onto the battlefield
/// attacking has no label: anything can block it.
#[test]
fn raging_river_and_creatures_that_come_later() {
    // ruling: 4c693dbf
    // ruling: c38a799f
    let mut g = scen()
        .battlefield(0, &["Raging River", "Gray Ogre"])
        .battlefield(1, &["Wall of Wood"])
        .hand(0, &["Grizzly Bears"])
        .hand(1, &["Hill Giant", "Scryb Sprites"])
        .start();
    let (o, w) = (bf(&g, 0, "Gray Ogre"), bf(&g, 1, "Wall of Wood"));
    attack(&mut g, &[o]);
    river(&mut g, &|_| 0);
    let (b, t, s) = (g.card(0, "Grizzly Bears", Zone::Hand), g.card(1, "Hill Giant", Zone::Hand), g.card(1, "Scryb Sprites", Zone::Hand));
    g.move_to(t, Zone::Battlefield);
    g.move_to(s, Zone::Battlefield);
    g.move_to(b, Zone::Battlefield);
    g.now_attacking(b);
    for (x, a, can) in [(w, o, true), (t, o, false), (s, o, true), (w, b, true), (t, b, true), (s, b, true)] {
        assert_eq!(offers_block(&mut g.clone(), x, a), can, "{} {}", g.name(x), g.name(a));
    }
}

/// Something that becomes a creature later is in no pile either.
#[test]
fn raging_river_and_jade_statue() {
    // ruling: 4c693dbf
    let mut g = scen()
        .battlefield(0, &["Raging River", "Gray Ogre"])
        .battlefield(1, &["Jade Statue", "Wall of Wood", "Forest", "Forest"])
        .start();
    let (o, j) = (bf(&g, 0, "Gray Ogre"), bf(&g, 1, "Jade Statue"));
    attack(&mut g, &[o]);
    assert_eq!(river(&mut g, &|_| 0).len(), 2, "the Wall and the Ogre");
    priority_of(&mut g, Step::DeclareAttackers, 0, 1);
    activate(&mut g, j, 0);
    resolve(&mut g);
    assert!(g.is_creature(j));
    assert!(!offers_block(&mut g, j, o), "{}", log(&g));
}

/// Two Rivers: a blocker must be in the pile of each one's label.
#[test]
fn raging_river_twice() {
    let mut g = scen().battlefield(0, &["Raging River", "Raging River", "Gray Ogre"]).battlefield(1, &["Wall of Wood", "Scathe Zombies"]).start();
    let (o, w, z) = (bf(&g, 0, "Gray Ogre"), bf(&g, 1, "Wall of Wood"), bf(&g, 1, "Scathe Zombies"));
    attack(&mut g, &[o]);
    river(&mut g, &|_| 0); // everything left
    river(&mut g, &|c| (c == z) as u8); // the Zombies right
    assert!(offers_block(&mut g.clone(), w, o) && !offers_block(&mut g.clone(), z, o), "{}", log(&g));
}

// ---- Nettling Imp and Siren's Call ------------------------------------------------------

/// CR 506.8a, d: in an opponent's turn, before the first combat phase's declare
/// attackers step.
#[test]
fn cr_506_8_before_attackers_are_declared() {
    // ruling: 908fbc84
    // ruling: 7848fa2e
    let mut g = scen()
        .hand(0, &["Siren's Call"])
        .battlefield(0, &["Nettling Imp", "Island"])
        .battlefield(1, &["Serra Angel", "Wall of Wood", "Hill Giant"])
        .at(Step::Upkeep, 0)
        .start();
    let imp = bf(&g, 0, "Nettling Imp");
    let can = |g: &Game| (can_activate(g, imp, 0), can_cast(g, 0, "Siren's Call"));
    for s in [Step::Upkeep, Step::Main1, Step::BeginCombat, Step::Main2, Step::End] {
        priority_of(&mut g, s, 0, 0);
        assert_eq!(can(&g), (false, false), "its own turn, {s:?}");
    }
    for s in [Step::Upkeep, Step::Draw, Step::Main1, Step::BeginCombat] {
        priority_of(&mut g, s, 1, 0);
        assert_eq!(can(&g), (true, true), "{s:?}");
    }
    let angel = bf(&g, 1, "Serra Angel");
    attack(&mut g, &[angel]);
    priority_of(&mut g, Step::DeclareAttackers, 1, 0);
    assert_eq!(can(&g), (false, false));
    // Another combat phase: its beginning is after the first one's attack.
    g.additional_combat_phase();
    priority_of(&mut g, Step::BeginCombat, 1, 0);
    assert_eq!(can(&g), (false, false), "{}", log(&g));
    priority_of(&mut g, Step::Main2, 1, 0);
    assert_eq!(can(&g), (false, false));
}

/// Its targets: non-Wall creatures the active player has controlled since the
/// turn began.
#[test]
fn nettling_imp_s_targets() {
    let mut g = scen()
        .battlefield(0, &["Nettling Imp"])
        .battlefield(1, &["Hill Giant", "Wall of Wood", "Gray Ogre"])
        .battlefield_new(1, &["Grizzly Bears"])
        .at(Step::Upkeep, 1)
        .start();
    let (imp, h, o) = (bf(&g, 0, "Nettling Imp"), bf(&g, 1, "Hill Giant"), bf(&g, 1, "Gray Ogre"));
    g.set_tapped(h, true);
    priority_of(&mut g, Step::Main1, 1, 0);
    g.choose(Choice::Ability(imp, AbilitySlot::Activated(0)));
    go_until(&mut g, &|_| None, &|g| g.kind() == Some(DecisionKind::Target));
    let mut want = vec![g.tgt(h), g.tgt(o)];
    let mut have = g.offered();
    want.sort_by_key(|c| format!("{c:?}"));
    have.sort_by_key(|c| format!("{c:?}"));
    assert_eq!(have, want, "tapped or not, not the Wall, not the new Bears nor the Imp: {}", opts(&g));
}

fn nettled(target: &str, tapped: bool) -> (Game, CardIdx, CardIdx) {
    let mut g = scen().battlefield(0, &["Nettling Imp"]).battlefield(1, &["Hill Giant", "Gray Ogre"]).hand(1, &["Lightning Bolt"]).at(Step::Upkeep, 1).start();
    let (imp, c) = (bf(&g, 0, "Nettling Imp"), bf(&g, 1, target));
    g.set_tapped(c, tapped);
    priority_of(&mut g, Step::Main1, 1, 0);
    let at = g.tgt(c);
    activate_with(&mut g, imp, 0, &move |_| Some(at));
    resolve(&mut g);
    (g, imp, c)
}

/// CR 508.1d: it attacks if able; having attacked it isn't destroyed.
#[test]
fn cr_508_1d_nettling_imp_s_creature_attacks() {
    let (mut g, _, c) = nettled("Hill Giant", false);
    go_until(&mut g, &|_| None, &|g| g.kind() == Some(DecisionKind::DeclareAttackers));
    assert!(attacker(&g, c) || !g.has_option(Choice::Pass), "{}", opts(&g));
    while g.kind() == Some(DecisionKind::DeclareAttackers) {
        let ch = if g.has_option(Choice::Pass) { Choice::Pass } else { Choice::Card(c) };
        g.choose(ch);
    }
    assert!(attacker(&g, c), "{}", log(&g));
    assert!(!attacker(&g, bf(&g, 1, "Gray Ogre")));
    to_step(&mut g, Step::Upkeep, 0);
    assert!(on_bf(&g, 1, "Hill Giant"), "{}", log(&g));
}

/// A creature that can't attack is destroyed at the next end step, whatever
/// became of the Imp.
#[test]
fn cr_603_7_nettling_imp_destroys_what_didnt_attack() {
    // ruling: 72fc50b1
    // ruling: 37df3482
    let (mut g, _, _) = nettled("Hill Giant", true);
    go_until(&mut g, &|_| None, &|g| g.turn().step == Step::End);
    assert!(on_bf(&g, 1, "Hill Giant"));
    resolve(&mut g);
    assert!(!on_bf(&g, 1, "Hill Giant") && on_bf(&g, 1, "Gray Ogre"), "{}", log(&g));
}

#[test]
fn nettling_imp_may_leave_first() {
    // ruling: 4d376013
    let (mut g, imp, _) = nettled("Hill Giant", true);
    priority_of(&mut g, Step::Main1, 1, 1);
    g.move_to(imp, Zone::Graveyard);
    to_step(&mut g, Step::Upkeep, 0);
    assert!(!on_bf(&g, 1, "Hill Giant") && !on_bf(&g, 0, "Nettling Imp"), "{}", log(&g));
}

/// Siren's Call: every creature of the active player attacks if able; those
/// that didn't are destroyed but Walls and those not controlled since the turn
/// began (one with "as though it had haste" must attack all the same).
#[test]
fn sirens_call() {
    // ruling: 3101425d
    // ruling: 72fc50b1
    // ruling: 5b63610a
    let board = || {
        let mut g = scen()
            .hand(0, &["Siren's Call"])
            .battlefield(0, &["Island", "Gray Ogre", "Icy Manipulator", "Plains"])
            .battlefield(1, &["Hill Giant", "Wall of Wood", "Scathe Zombies"])
            .battlefield_new(1, &["Grizzly Bears", "Scryb Sprites"])
            .attached(1, "Instill Energy", 1, "Grizzly Bears")
            .at(Step::Upkeep, 1)
            .start();
        let z = bf(&g, 1, "Scathe Zombies");
        g.set_tapped(z, true);
        priority_of(&mut g, Step::Main1, 1, 0);
        cast_with(&mut g, 0, "Siren's Call", &|_| None);
        resolve(&mut g);
        g
    };
    let mut g = board();
    let (h, b) = (bf(&g, 1, "Hill Giant"), bf(&g, 1, "Grizzly Bears"));
    go_until(&mut g, &|_| None, &|g| g.turn().step == Step::DeclareAttackers && at_priority(g));
    assert!(attacker(&g, h) && attacker(&g, b), "{}", log(&g));
    to_step(&mut g, Step::Upkeep, 0);
    let there = |g: &Game| ["Hill Giant", "Wall of Wood", "Scathe Zombies", "Grizzly Bears", "Scryb Sprites"].map(|n| on_bf(g, 1, n));
    assert_eq!(there(&g), [true, true, false, true, true], "{}", log(&g));
    assert!(on_bf(&g, 0, "Gray Ogre"), "the other player's don't matter");
    // The hasty Bears, tapped before the attack, aren't destroyed.
    let mut g = board();
    g.set_tapped(b, true);
    to_step(&mut g, Step::Upkeep, 0);
    assert!(on_bf(&g, 1, "Grizzly Bears"), "{}", log(&g));
}

/// CR 611.2c: "creatures the active player controls attack" is about every
/// creature they control meanwhile; the destruction about those at the end
/// step ("that player controls").
#[test]
fn sirens_call_counts_creatures_at_the_end_step() {
    let mut g = scen().hand(0, &["Siren's Call"]).battlefield(0, &["Island", "Gray Ogre"]).battlefield(1, &["Hill Giant"]).at(Step::Upkeep, 1).start();
    let h = bf(&g, 1, "Hill Giant");
    g.set_tapped(h, true);
    priority_of(&mut g, Step::Upkeep, 1, 0);
    cast_with(&mut g, 0, "Siren's Call", &|_| None);
    resolve(&mut g);
    // Taken by the caster: not that player's any more.
    g.take_control(h, 0);
    to_step(&mut g, Step::Upkeep, 0);
    assert!(on_bf(&g, 1, "Hill Giant"), "{}", log(&g));
}
