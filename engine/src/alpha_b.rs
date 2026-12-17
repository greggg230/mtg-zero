//! Limited Edition Alpha, lane B (ENGINE.md 290.2): the rules its creatures,
//! lords and regeneration cards need. Named after the rules actions, each
//! citing its rule; never after a card.
//!
//! * [`Fact`]: public facts about objects that last for this turn or this
//!   combat and that no characteristic, counter or zone shows (what dealt
//!   damage to what, how many times an ability was activated, what fought,
//!   what a creature blocks besides its first attacker, how many creatures
//!   died): one list ([`Game::facts`]) with one encoding.
//! * "This creature can't block <creatures>" (CR 509.1b): [`AbDef::cant_block`].
//! * "This creature can't attack unless defending player controls
//!   <permanent>" (CR 508.1c): [`AbDef::attack_needs`].
//! * "Can block an additional creature each combat" (CR 509.1b, 509.1g,
//!   510.1d): [`AbDef::extra_blocks`].
//! * Instructions: [`AB`].

use crate::db::{Counter, EventKind, Filter};
use crate::decision::{Choice, DecisionKind, Opt, Page};
use crate::flow::Task;
use crate::game::Game;
use crate::ids::{opp, CardIdx, ObjRef, PlayerId, Zone};
use crate::num::Wide;
use crate::resolve::{Flow, Frame};
use crate::triggers::{Event, Subj};

/// The printing facts lane B adds (`CardDef::ab`).
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct AbDef {
    /// "This creature can't block <creatures matching it>" (CR 509.1b).
    pub cant_block: Option<Filter>,
    /// "This creature can't attack unless defending player controls a
    /// <permanent matching it>" (CR 508.1c): each one's filter.
    pub attack_needs: Vec<Filter>,
    /// "This creature can block an additional creature each combat" (CR
    /// 509.1b): how many besides one (abilities saying so add up).
    pub extra_blocks: u8,
    /// Bit i: an effect of activated ability i reads how many times it was
    /// activated this turn ([`FactKind::Activated`]).
    pub counts_activations: u64,
    /// A static ability changes the types of permanents it doesn't name
    /// itself (layer 4; `layer4.rs`).
    pub type_statics: bool,
    /// An effect of it sets a land's basic land type (`Mod::LandType`).
    pub sets_land_type: bool,
    /// "Whenever a <land type> is tapped for mana, its controller adds an
    /// additional <mana>" (a triggered mana ability, CR 605.1b), whoever
    /// controls the land: the type, the mana.
    pub land_tap_mana: Vec<(u16, u8)>,
}

/// What of lane B some definition of the table reads (`CardDb::ab`): a fact
/// is recorded for every object of a game on such a table, whatever the
/// decks hold (so that no hidden card shows in what is recorded).
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct AbDb {
    /// "A creature dealt damage by this creature this turn"
    /// (`TrigPred::DealtDamageBySource`).
    pub damage_by: bool,
    /// "If this creature attacked or blocked this combat"
    /// (`Cond::SourceFoughtThisCombat`).
    pub fought: bool,
    /// "For each creature that died this turn" ([`AB::CountersPerCreatureDied`]).
    pub died: bool,
    /// "Whenever this creature deals damage to <a player>"
    /// (`EventKind::DealsDamageToPlayer`).
    pub to_player: bool,
    /// "At end of combat, ..." (`EventKind::EndOfCombat`).
    pub end_of_combat: bool,
    /// "If this ability has been activated n or more times this turn"
    /// (`AbDef::counts_activations`).
    pub activated: bool,
    /// "Can block an additional creature" (`AbDef::extra_blocks`), or lane E's
    /// ways to block several (`AeDb::several_blocked`).
    pub also_blocks: bool,
    /// Some card's ability counts the cards above it in its graveyard
    /// (`Cond::CardsAboveSourceInGraveyard`): the owner orders the cards put
    /// into it at once (CR 404.3; [`AbState::group`]).
    pub graveyard_order: bool,
    /// What an object was as it left the battlefield can depend on another
    /// that leaves at the same time, and something asks (CR 603.10a;
    /// [`AbState::before`]).
    pub look_back: bool,
    /// Static abilities or effects change land types (`layer4.rs`).
    pub layer4: bool,
    /// A permanent can stop being a creature during combat (CR 506.4).
    pub animates: bool,
    /// An effect lasts until end of combat (CR 511.3).
    pub this_combat: bool,
    /// An effect controls a player while they play a card (`command.rs`).
    pub commands: bool,
    /// An effect makes a spell another colour (`AF::BecomesColor`).
    pub colors_spells: bool,
    /// `Mark::CounterPutWith` is written (`AF::PutCounterFromThis`).
    pub counter_put_with: bool,
}

impl AbDb {
    /// Can a game of the table hold a fact of kind `k`?
    pub fn records(&self, k: FactKind) -> bool {
        match k {
            FactKind::DealtDamage => self.damage_by,
            FactKind::Activated => self.activated,
            FactKind::Fought => self.fought,
            FactKind::AlsoBlocks => self.also_blocks,
            FactKind::CreaturesDied => self.died,
            // (Lane E's: `CardDb::records`.)
            FactKind::Banded
            | FactKind::BlocksAll
            | FactKind::PilesForBlocks
            | FactKind::BlockPile
            | FactKind::SidePile
            | FactKind::SideLabel
            | FactKind::BlockedBy
            | FactKind::AttackStep => false,
            FactKind::Commanded => self.commands,
        }
    }

    pub(crate) fn of(defs: &[crate::db::CardDef], ae: &crate::alpha_e::AeDb) -> AbDb {
        let layer4 = defs.iter().any(|d| d.ab.type_statics || d.ab.sets_land_type);
        let this_combat = defs.iter().any(|d| {
            crate::lower::graveyard_order::programs(d).iter().any(|ab| {
                ab.program.iter().any(|o| {
                    matches!(o, crate::program::Op::Ext(crate::program::Ext::Apply { until: crate::layers::Until::EndOfCombat, .. }))
                })
            })
        });
        // (A creature blocking several: "whenever this creature blocks" once,
        // "... blocks a creature" for each, 509.3a, 509.3d. The engine's
        // `Blocks` event is one per pair.)
        let also_blocks = ae.several_blocked() || defs.iter().any(|d| d.ab.extra_blocks != 0);
        if also_blocks {
            for d in defs {
                for t in d.triggers.iter().filter(|t| t.event == EventKind::Blocks) {
                    assert!(
                        pred_has(&t.pred, &|p| matches!(p, crate::db::TrigPred::InCombatWith(_))),
                        "{}: \"whenever this blocks\" on a table where a creature can block several (alpha_b.rs)",
                        d.name
                    );
                }
            }
        }
        let op = |p: &dyn Fn(&AB) -> bool| {
            defs.iter().any(|d| {
                crate::lower::graveyard_order::programs(d)
                    .iter()
                    .any(|ab| ab.program.iter().any(|o| matches!(o, crate::program::Op::Ext(crate::program::Ext::AlphaB(x)) if p(x))))
            })
        };
        let lane_f = |p: &dyn Fn(&crate::alpha_f::AF) -> bool| {
            defs.iter().any(|d| {
                crate::lower::graveyard_order::programs(d)
                    .iter()
                    .any(|ab| ab.program.iter().any(|o| matches!(o, crate::program::Op::Ext(crate::program::Ext::AlphaF(x)) if p(x))))
            })
        };
        let pred = |p: &dyn Fn(&crate::db::TrigPred) -> bool| defs.iter().any(|d| d.triggers.iter().any(|t| pred_has(&t.pred, p)));
        AbDb {
            damage_by: pred(&|p| matches!(p, crate::db::TrigPred::DealtDamageBySource)),
            fought: pred(&|p| matches!(p, crate::db::TrigPred::If(c) if cond_has(c, &|c| matches!(c, crate::db::Cond::SourceFoughtThisCombat)))),
            died: op(&|x| matches!(x, AB::CountersPerCreatureDied { .. })),
            activated: defs.iter().any(|d| d.ab.counts_activations != 0),
            also_blocks,
            end_of_combat: defs.iter().any(|d| d.triggers.iter().any(|t| t.event == EventKind::EndOfCombat)),
            to_player: defs.iter().any(|d| d.triggers.iter().any(|t| t.event == EventKind::DealsDamageToPlayer)),
            graveyard_order: defs.iter().any(|d| !above_filters(d).is_empty()),
            layer4,
            animates: layer4 || this_combat,
            this_combat,
            commands: crate::command::commander(defs).is_some(),
            colors_spells: lane_f(&|x| matches!(x, crate::alpha_f::AF::BecomesColor { .. })),
            counter_put_with: lane_f(&|x| matches!(x, crate::alpha_f::AF::PutCounterFromThis { .. })),
            look_back: layer4 || pred(&|p| matches!(p, crate::db::TrigPred::DealtDamageBySource)) || op(&|x| matches!(x, AB::CountersPerCreatureDied { .. })),
        }
    }
}

/// What the abilities of `d` count above it in its graveyard (CR 404.2).
pub(crate) fn above_filters(d: &crate::db::CardDef) -> Vec<&Filter> {
    fn of(c: &crate::db::Cond) -> Vec<&Filter> {
        match c {
            crate::db::Cond::CardsAboveSourceInGraveyard { filter, .. } => vec![filter],
            crate::db::Cond::All(v) => v.iter().flat_map(of).collect(),
            _ => Vec::new(),
        }
    }
    d.triggers.iter().flat_map(|t| t.pred.intervening()).flat_map(of).collect()
}

/// What lane B keeps while one event happens; empty whenever a decision is
/// pending (CR 404.3, 603.10a).
#[derive(Clone, Default)]
pub(crate) struct AbState {
    /// The cards the event in progress put into graveyards, on a table whose
    /// rules read their order ([`AbDb::graveyard_order`]).
    pub group: Vec<CardIdx>,
    /// The groups whose owner has an order to choose (CR 404.3): asked before
    /// anything else goes on ([`Task::OrderGraveyard`]).
    pub orders: Vec<(PlayerId, Vec<CardIdx>)>,
    /// The game immediately before the simultaneous move in progress, on a
    /// table with [`AbDb::look_back`]: what its objects were (CR 603.10a).
    pub before: Option<Box<Game>>,
}

fn pred_has(p: &crate::db::TrigPred, f: &dyn Fn(&crate::db::TrigPred) -> bool) -> bool {
    use crate::db::TrigPred as P;
    f(p) || match p {
        P::And(a, b) | P::Or(a, b) => pred_has(a, f) || pred_has(b, f),
        P::Not(a) => pred_has(a, f),
        _ => false,
    }
}

fn cond_has(c: &crate::db::Cond, f: &dyn Fn(&crate::db::Cond) -> bool) -> bool {
    f(c) || matches!(c, crate::db::Cond::All(v) if v.iter().any(|x| cond_has(x, f)))
}

/// The power and toughness a counter of interned name `s` ("counter:+1/+0")
/// gives (CR 122.1a, 613.4c); None for any other counter.
pub(crate) fn pt_counter(s: &str) -> Option<(i32, i32)> {
    let (p, t) = s.strip_prefix("counter:")?.split_once('/')?;
    let n = |x: &str| if x.starts_with(['+', '-']) { x.parse::<i32>().ok() } else { None };
    Some((n(p)?, n(t)?))
}

/// What a [`Fact`] says.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u8)]
pub enum FactKind {
    /// Object `a` dealt damage to object `b` this turn (CR 120).
    DealtDamage,
    /// Activated ability `slot` of object `a` was activated `n` times this
    /// turn (CR 602.2).
    Activated,
    /// Creature `a` attacked or blocked this combat (declared as an attacker
    /// or a blocker, CR 508.1, 509.1).
    Fought,
    /// Creature `a` blocks attacking creature `b` besides the one
    /// `Obj::blocking` names (CR 509.1a with "can block an additional
    /// creature"), in the order declared.
    AlsoBlocks,
    /// `n` creatures died this turn (CR 700.4).
    CreaturesDied,
    // (Lane E's, ENGINE.md 290.5.)
    /// Attacking creature `a` is in band `n` (CR 702.22c).
    Banded,
    /// `n` effects say creature `a` can block any number of creatures this
    /// turn and blocks each attacking creature if able (CR 509.1b-c).
    BlocksAll,
    /// This turn the defending player divides creatures into piles instead of
    /// declaring blockers (CR 509.1).
    PilesForBlocks,
    /// Creature `a` was put into pile `n` (while the piles are made).
    BlockPile,
    /// Creature `a` is in the left (`slot` 0) or right (1) pile of division
    /// `n` this combat.
    SidePile,
    /// Attacking creature `a` can't be blocked this combat except by creatures
    /// with flying and the creatures in the left (`slot` 0) or right (1) pile
    /// of division `n`.
    SideLabel,
    /// Attacking creature `a` became blocked this combat by creature `b` only
    /// (`n` 1), or by several or one that is gone (no `b`, `n` 2).
    BlockedBy,
    /// A declare attackers step has begun this turn (CR 506.8a, d).
    AttackStep,
    /// Spell `a` was cast by a player an opponent controlled, who controls that
    /// player while it resolves too (CR 724.2; `command.rs`, ENGINE.md 290.6).
    Commanded,
}

impl FactKind {
    pub const ALL: [FactKind; 14] = [
        FactKind::DealtDamage,
        FactKind::Activated,
        FactKind::Fought,
        FactKind::AlsoBlocks,
        FactKind::CreaturesDied,
        FactKind::Banded,
        FactKind::BlocksAll,
        FactKind::PilesForBlocks,
        FactKind::BlockPile,
        FactKind::SidePile,
        FactKind::SideLabel,
        FactKind::BlockedBy,
        FactKind::AttackStep,
        FactKind::Commanded,
    ];

    /// Its name in a described position (`az/build.rs`).
    pub fn name(self) -> &'static str {
        match self {
            FactKind::DealtDamage => "dealt_damage",
            FactKind::Activated => "activated",
            FactKind::Fought => "fought",
            FactKind::AlsoBlocks => "also_blocks",
            FactKind::CreaturesDied => "creatures_died",
            FactKind::Banded => "banded",
            FactKind::BlocksAll => "blocks_each_attacker",
            FactKind::PilesForBlocks => "piles_for_blocks",
            FactKind::BlockPile => "block_pile",
            FactKind::SidePile => "side_pile",
            FactKind::SideLabel => "side_label",
            FactKind::BlockedBy => "blocked_by",
            FactKind::AttackStep => "attack_step",
            FactKind::Commanded => "commanded",
        }
    }

    /// It lasts for the combat phase (else for the turn).
    pub fn this_combat(self) -> bool {
        matches!(
            self,
            FactKind::Fought
                | FactKind::AlsoBlocks
                | FactKind::Banded
                | FactKind::BlockPile
                | FactKind::SidePile
                | FactKind::SideLabel
                | FactKind::BlockedBy
        )
    }
}

/// A public fact that lasts for this turn or this combat ([`Game::facts`]).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Fact {
    pub kind: FactKind,
    pub a: Option<ObjRef>,
    pub b: Option<ObjRef>,
    pub slot: u8,
    pub n: u32,
}

/// Lane B's instructions (`Ext::AlphaB`).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum AB {
    /// "Sacrifice a <permanent>. If you can't, <the ops up to `to`>" (CR
    /// 701.21a, 608.2c): the controller sacrifices a permanent they control
    /// matching `filter` of their choice, then continues at `to`; with none,
    /// the next op.
    SacrificeElse { filter: Filter, to: u16 },
    /// "Sacrifice a <permanent> of an opponent's choice" (CR 608.2d, 701.21a):
    /// the controller's opponent chooses a permanent the controller controls
    /// matching `filter`; its controller sacrifices it.
    SacrificeOpponentsChoice { filter: Filter },
    /// "Put a <kind> counter on this creature for each creature that died this
    /// turn" (CR 122.6, 700.4).
    CountersPerCreatureDied { counter: Counter },
    /// "Put up to X <kind> counters on this creature. This ability can't cause
    /// the total number of <kind> counters on it to be greater than `cap`" (CR
    /// 107.3, 122.6): the controller chooses how many. Choice: an amount.
    UpToXCounters { counter: Counter, cap: u8 },
    /// "If this ability has been activated `n` or more times this turn, ..."
    /// (as it resolves): fewer, continue at `to`.
    JumpUnlessActivated { n: u8, to: u16 },
    /// Delayed triggered ability `k` (CR 603.7) about the creature the source
    /// blocked or became blocked by, the triggering event's other creature,
    /// as end of combat's step begins ("destroy that creature at end of
    /// combat").
    DelayOtherAtEndOfCombat { k: u8 },
}

impl AB {
    /// Does the op read its triggered ability's event?
    pub fn uses_event(&self) -> bool {
        matches!(self, AB::DelayOtherAtEndOfCombat { .. })
    }

    pub(crate) fn jump_target(&mut self) -> Option<&mut u16> {
        match self {
            AB::SacrificeElse { to, .. } | AB::JumpUnlessActivated { to, .. } => Some(to),
            AB::SacrificeOpponentsChoice { .. } | AB::CountersPerCreatureDied { .. } | AB::UpToXCounters { .. } | AB::DelayOtherAtEndOfCombat { .. } => None,
        }
    }
}

impl Game {
    // ---- facts --------------------------------------------------------------

    /// The count of fact (`kind`, `a`, `slot`), 0 without one.
    pub(crate) fn fact_count(&self, kind: FactKind, a: Option<ObjRef>, slot: u8) -> u32 {
        self.facts.iter().find(|x| x.kind == kind && x.a == a && x.slot == slot).map_or(0, |x| x.n)
    }

    /// Is fact (`kind`, `a`, `b`) recorded?
    pub(crate) fn fact_holds(&self, kind: FactKind, a: ObjRef, b: Option<ObjRef>) -> bool {
        self.facts.iter().any(|x| x.kind == kind && x.a == Some(a) && x.b == b)
    }

    /// Record fact (`kind`, `a`, `b`) once.
    pub(crate) fn note_fact(&mut self, kind: FactKind, a: ObjRef, b: Option<ObjRef>) {
        if !self.fact_holds(kind, a, b) {
            self.facts.push(Fact { kind, a: Some(a), b, slot: 0, n: 1 });
        }
    }

    /// One more of counted fact (`kind`, `a`, `slot`).
    pub(crate) fn count_fact(&mut self, kind: FactKind, a: Option<ObjRef>, slot: u8) {
        match self.facts.iter().position(|x| x.kind == kind && x.a == a && x.slot == slot) {
            Some(i) => self.facts[i].n = self.exact_inc(self.facts[i].n, "a fact's count"),
            None => self.facts.push(Fact { kind, a, b: None, slot, n: 1 }),
        }
    }

    /// Damage and combat facts about an object that no longer exists can't
    /// matter again (CR 400.7: whatever it becomes is a new object): gone.
    /// Called once the events of the move it left in were matched (603.10a
    /// looks back). How often an ability was activated stays: a resolving
    /// ability reads it whatever became of its source (113.7a).
    pub(crate) fn drop_dead_facts(&mut self) {
        if self.facts.is_empty() {
            return;
        }
        self.blocked_by_gone();
        let mut facts = std::mem::take(&mut self.facts);
        facts.retain(|x| x.kind == FactKind::Activated || [x.a, x.b].into_iter().flatten().all(|r| self.live(r)));
        self.facts = facts;
    }

    /// Source `s` dealt damage to permanent `r` (CR 120.3).
    pub(crate) fn note_damage_by(&mut self, s: Option<ObjRef>, r: ObjRef) {
        if let (true, Some(s)) = (self.db.ab.damage_by, s) {
            self.note_fact(FactKind::DealtDamage, s, Some(r));
        }
    }

    /// Creature `c` was declared as an attacker or a blocker.
    pub(crate) fn note_fought(&mut self, c: CardIdx) {
        if self.db.ab.fought {
            let r = self.obj_ref(c);
            self.note_fact(FactKind::Fought, r, None);
        }
    }

    /// "Whenever this deals damage to a player" (CR 120.3a; combat damage and
    /// any other): one event per source and damaged player of one deal.
    pub(crate) fn dealt_to_player(&mut self, s: ObjRef, p: PlayerId, n: i64) {
        if self.db.ab.to_player {
            self.event(Event { kind: EventKind::DealsDamageToPlayer, a: Subj::Obj(s), b: Subj::Player(p), amount: n as u64 });
        }
    }

    // ---- combat ---------------------------------------------------------------

    /// The attackers blocker `c` deals its combat damage to (CR 510.1d), or
    /// the blockers attacker `c` does (510.1c), in canonical order.
    pub(crate) fn damage_recipients(&self, c: CardIdx) -> Vec<CardIdx> {
        if self.objs[c.i()].blocking.is_some() {
            self.blocked_by(c).into_iter().filter(|&a| self.objs[a.i()].attacking).collect()
        } else {
            self.blockers_of(c)
        }
    }

    /// How many attackers creature `c` can block (CR 509.1b).
    pub(crate) fn block_capacity(&self, c: CardIdx) -> usize {
        if self.blocks_each_attacker(c) > 0 {
            return usize::MAX; // (any number)
        }
        1 + self.abilities(c).ab.extra_blocks as usize
    }

    /// The additional mana the permanents on the battlefield make a tapped
    /// land give its controller ("whenever a Mountain is tapped for mana, its
    /// controller adds an additional {R}"): the land type, the mana, one entry
    /// per ability.
    pub(crate) fn land_tap_mana(&self) -> Vec<(u16, u8)> {
        self.battlefield.iter().flat_map(|&x| self.abilities(x).ab.land_tap_mana.iter().copied()).collect()
    }

    /// "Can't attack unless defending player controls a <permanent>" (CR
    /// 508.1c): no such restriction keeps creature `c` from attacking.
    pub(crate) fn attack_needs_met(&self, c: CardIdx) -> bool {
        let needs = &self.abilities(c).ab.attack_needs;
        needs.is_empty() || {
            let dp = opp(self.objs[c.i()].controller);
            needs.iter().all(|f| self.count_controlled(dp, f) > 0)
        }
    }

    /// The attacking creatures `c` blocks (CR 509.1g), in the order declared.
    pub fn blocked_by(&self, c: CardIdx) -> Vec<CardIdx> {
        let Some(first) = self.objs[c.i()].blocking else { return Vec::new() };
        let mut v = vec![first];
        if !self.facts.is_empty() {
            let r = self.obj_ref(c);
            v.extend(self.facts.iter().filter(|x| x.kind == FactKind::AlsoBlocks && x.a == Some(r)).filter_map(|x| x.b).filter(|&b| self.live(b)).map(|b| b.idx));
        }
        v
    }

    // ---- graveyards -----------------------------------------------------------

    /// The cards above card `r` in its graveyard that match `f` (CR 404.2: a
    /// graveyard is a single pile, the latest card on top; tokens aren't
    /// cards, 108.2); none if it isn't that object in a graveyard.
    pub(crate) fn cards_above_in_graveyard(&self, r: ObjRef, f: &Filter) -> usize {
        if !self.live(r) || self.objs[r.idx.i()].zone != Zone::Graveyard {
            return 0;
        }
        let owner = self.objs[r.idx.i()].owner;
        let ctx = crate::cast::Ctx { controller: owner, source: Some(r) };
        let g = &self.players[owner as usize].graveyard;
        let at = g.iter().position(|&c| c == r.idx).expect("a card in its graveyard");
        g[at + 1..].iter().filter(|&&c| !self.is_token(c) && self.card_matches(f, c, &ctx)).count()
    }

    // ---- the order of cards put into a graveyard at once (CR 404.3) --------------

    /// Of `cards` (in one graveyard, put there at once, from the bottom up),
    /// those whose order matters: a card that counts what is above it and the
    /// cards of other identities it counts. Empty if every order is the same
    /// to every rule.
    fn orderable(&self, cards: &[CardIdx]) -> Vec<CardIdx> {
        let Some(&first) = cards.first() else { return Vec::new() };
        let owner = self.objs[first.i()].owner;
        let ctx = crate::cast::Ctx { controller: owner, source: None };
        let readers: Vec<CardIdx> = cards.iter().copied().filter(|&c| !above_filters(self.db.def(self.objs[c.i()].def)).is_empty()).collect();
        let keep: Vec<CardIdx> = cards
            .iter()
            .copied()
            .filter(|&c| {
                readers.iter().any(|&r| {
                    r == c || above_filters(self.db.def(self.objs[r.i()].def)).into_iter().any(|f| self.card_matches(f, c, &ctx))
                })
            })
            .collect();
        if keep.iter().all(|&c| self.objs[c.i()].def == self.objs[keep[0].i()].def) {
            return Vec::new();
        }
        keep
    }

    /// The event in progress is over: each owner of cards it put into a
    /// graveyard at once has their order to choose if it matters (CR 404.3).
    /// A card whose mover chose it alone is in the order chosen already.
    pub(crate) fn close_graveyard_group(&mut self) {
        if self.ab.group.is_empty() {
            return;
        }
        let group = std::mem::take(&mut self.ab.group);
        // (In the order the players choose, CR 101.4.)
        for p in [self.turn.active, opp(self.turn.active)] {
            let cards: Vec<CardIdx> =
                self.players[p as usize].graveyard.iter().copied().filter(|c| group.contains(c)).collect();
            let v = self.orderable(&cards);
            if !v.is_empty() {
                self.ab.orders.push((p, v));
            }
        }
    }

    /// `Task::OrderGraveyard`: `p` chooses which of `left` (in their
    /// graveyard, from the bottom up) is the lowest, then the next, until
    /// the rest's order is the same to every rule. Choice:
    /// `ChooseGraveyardCard`, one option per identity (cards of one identity
    /// put there at once are alike).
    pub(crate) fn order_graveyard(&mut self, p: PlayerId, mut left: Vec<CardIdx>, mut page: Page) {
        let answer = self.answer.take();
        if let Some(Choice::Page(to)) = answer {
            page = to;
        } else if let Some(ch) = answer {
            let Choice::Card(c) = ch else { unreachable!("graveyard order answer {ch:?}") };
            page = Page::FIRST;
            let gy = &mut self.players[p as usize].graveyard;
            let at: Vec<usize> = (0..gy.len()).filter(|&i| left.contains(&gy[i])).collect();
            let order: Vec<CardIdx> = std::iter::once(c).chain(left.iter().copied().filter(|&x| x != c)).collect();
            for (&i, &x) in at.iter().zip(&order) {
                gy[i] = x;
            }
            left = order[1..].to_vec();
            self.note(|g| format!("P{p} puts {} below the rest", g.name(c)));
        }
        left = self.orderable(&left);
        if left.is_empty() {
            return;
        }
        let mut seen: Vec<crate::ids::DefId> = Vec::new();
        let mut items: Vec<Choice> = Vec::new();
        for &c in &left {
            let d = self.objs[c.i()].def;
            if !seen.contains(&d) {
                seen.push(d);
                items.push(Choice::Card(c));
            }
        }
        self.ask_objects(Task::OrderGraveyard { p, left, page }, page, p, DecisionKind::ChooseGraveyardCard, &items, Vec::new());
    }

    // ---- looking back (CR 603.10a) -----------------------------------------------

    /// Run `f` on the game as it was immediately before the simultaneous move
    /// in progress, or as it is outside one (what an object was as it last
    /// existed on the battlefield, CR 603.10a, 608.2h).
    pub(crate) fn as_it_was<T>(&self, f: impl FnOnce(&Game) -> T) -> T {
        match &self.ab.before {
            Some(b) => f(b),
            None => f(self),
        }
    }

    /// Match leave-the-battlefield event `ev` in the game as it was before
    /// the simultaneous move in progress: every object of it was there (CR
    /// 603.10a). What triggered waits here.
    pub(crate) fn event_looking_back(&mut self, ev: Event) {
        let Some(mut b) = self.ab.before.take() else { return self.event(ev) };
        let swap = |g: &mut Game, b: &mut Game| {
            std::mem::swap(&mut g.waiting, &mut b.waiting);
            std::mem::swap(&mut g.held, &mut b.held);
            std::mem::swap(&mut g.done_once, &mut b.done_once);
            std::mem::swap(&mut g.batch_fired, &mut b.batch_fired);
        };
        swap(self, &mut b);
        (b.ev_seq, b.leaving_to, b.leaving_choice, b.leaving_card) = (self.ev_seq, self.leaving_to, self.leaving_choice, self.leaving_card);
        b.event(ev);
        swap(self, &mut b);
        self.ab.before = Some(b);
    }

    // ---- instructions ---------------------------------------------------------

    pub(crate) fn exec_alpha_b(&mut self, f: &mut Frame, op: &AB) -> Flow {
        match op {
            AB::SacrificeElse { filter, to } => {
                let p = f.controller;
                match self.answer.take() {
                    Some(Choice::Card(c)) => {
                        self.note(|g| format!("P{p} sacrifices {}", g.name(c)));
                        self.sacrifice(c);
                        Flow::Jump(*to)
                    }
                    Some(other) => unreachable!("sacrifice answer {other:?}"),
                    None => {
                        let ctx = crate::cast::Ctx { controller: p, source: Some(f.source) };
                        let opts: Vec<Opt> = self
                            .permanents_of(p)
                            .filter(|&c| self.card_matches(filter, c, &ctx))
                            .map(|c| Opt { action: self.perm_action(p, c), choice: Choice::Card(c) })
                            .collect();
                        if opts.is_empty() {
                            return Flow::Next;
                        }
                        self.ask(Task::Run(f.clone()), p, DecisionKind::Sacrifice, opts);
                        Flow::Suspend
                    }
                }
            }
            AB::SacrificeOpponentsChoice { filter } => {
                let p = f.controller;
                let q = opp(p);
                match self.answer.take() {
                    Some(Choice::Card(c)) => {
                        self.note(|g| format!("P{q} chooses {}; P{p} sacrifices it", g.name(c)));
                        self.sacrifice(c);
                        Flow::Next
                    }
                    Some(other) => unreachable!("sacrifice answer {other:?}"),
                    None => {
                        let ctx = crate::cast::Ctx { controller: p, source: Some(f.source) };
                        let opts: Vec<Opt> = self
                            .permanents_of(p)
                            .filter(|&c| self.card_matches(filter, c, &ctx))
                            .map(|c| Opt { action: self.perm_action(q, c), choice: Choice::Card(c) })
                            .collect();
                        if opts.is_empty() {
                            return Flow::Next;
                        }
                        self.ask(Task::Run(f.clone()), q, DecisionKind::ChoosePermanent, opts);
                        Flow::Suspend
                    }
                }
            }
            AB::CountersPerCreatureDied { counter } => {
                let n = self.fact_count(FactKind::CreaturesDied, None, 0);
                if let Some(&c) = self.objs_on(f, &crate::program::On::Source).first() {
                    self.add_counters(c, *counter, n as crate::num::Count);
                }
                Flow::Next
            }
            AB::UpToXCounters { counter, cap } => {
                let Some(&c) = self.objs_on(f, &crate::program::On::Source).first() else { return Flow::Next };
                let room = (*cap as Wide - self.counters_on(c, *counter) as Wide).max(0);
                let hi = room.min(f.spell_x as Wide) as u64;
                match self.answer.take() {
                    Some(Choice::Number(k)) => match f.step.answer_amount(0, hi, k) {
                        crate::decision::NumberAnswer::Next(s) => {
                            f.step = s;
                            self.agenda.push(Task::Run(f.clone()));
                            Flow::Suspend
                        }
                        crate::decision::NumberAnswer::Value(n) => {
                            self.add_counters(c, *counter, n as crate::num::Count);
                            Flow::Next
                        }
                    },
                    Some(other) => unreachable!("counter amount answer {other:?}"),
                    None => {
                        if hi == 0 {
                            return Flow::Next;
                        }
                        self.ask_amount(Task::Run(f.clone()), f.step, f.controller, DecisionKind::ChooseMode, 0, hi);
                        Flow::Suspend
                    }
                }
            }
            AB::JumpUnlessActivated { n, to } => {
                let crate::db::AbilitySlot::Activated(k) = f.ability.slot else { return Flow::Jump(*to) };
                if self.fact_count(FactKind::Activated, Some(f.source), k) >= *n as u32 {
                    Flow::Next
                } else {
                    Flow::Jump(*to)
                }
            }
            AB::DelayOtherAtEndOfCombat { k } => {
                let other = if f.ev.obj == Some(f.source) { f.ev.obj2 } else { f.ev.obj };
                if let Some(o) = other {
                    let ev = crate::triggers::EvCtx { obj: Some(o), ..Default::default() };
                    self.add_delayed(f, *k, crate::db::DelayedWhen::EndOfCombat, ev);
                }
                Flow::Next
            }
        }
    }
}
