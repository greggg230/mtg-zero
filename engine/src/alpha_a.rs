//! Limited Edition Alpha, lane A: the Auras (ENGINE.md 290.1). The printing
//! facts, the table's flags, the instructions and the rules they need,
//! named after rules actions, each citing its rule; never after a card.
//!
//! * "Enchanted land is a <basic land type>", "... is the chosen type" (CR
//!   305.7, layer 4): [`AaDef::land_type`], with "nonbasic lands are
//!   Mountains" one mechanism (`eoe_w2.rs`, `Game::land_type_set`).
//! * "As long as enchanted artifact isn't a creature, it's an artifact
//!   creature with power and toughness each equal to its mana value" (613.1d,
//!   613.4b): [`AaDef::animates`], `Game::animator_of`.
//! * "Enchanted land can't be enchanted by other Auras" (303.4c, 704.5m):
//!   [`AaDef::no_other_auras`], read by `Game::aura_enchants`.
//! * "This effect doesn't remove this Aura" (702.16n): [`AaDef::keeps_itself`].
//! * "Enchanted creature can't be blocked except by <creatures>" (509.1b):
//!   [`AaDef::blocked_only_by`].
//! * "All creatures able to block enchanted creature do so" (509.1c):
//!   [`AaDef::lure`], `lure.rs`.
//! * "Enchanted land has '<triggered ability>'" (613.1f, 113.7):
//!   [`AaDef::granted_to_host`].
//! * "Whenever enchanted land is tapped for mana, its controller adds an
//!   additional {G}" (605.1b, 605.4a): [`AaDef::host_tap_mana`], a triggered
//!   mana ability resolved with the mana ability (`pay.rs`).
//! * "This Aura gains 'Enchanted creature loses <keyword>'" (613.1f, 613.7a):
//!   [`AaDef::gained_loses`].

use crate::db::{CardDef, Filter, KwSet};
use crate::game::Game;
use crate::ids::{CardIdx, ObjRef, PlayerId, Zone};
use crate::program::On;
use crate::resolve::{Flow, Frame};

/// The latent-ability number (`Mod::GainLatent`) of the static ability an
/// Aura's effect gives the Aura itself (`AaDef::gained_loses`): past every
/// activated ability's (a card has at most four).
pub const GAINED_STATIC: u8 = 4;

/// `Game::done_once`'s key for "activate only once each turn": this bit and
/// the ability's place (a triggered ability's key is its slot, below it:
/// `lower::alpha_a::check_def`).
pub(crate) const ACTIVATED_ONCE: u8 = 0x80;

/// The basic land type an Aura makes its land (CR 305.7).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LandType {
    /// Basic land type i (W U B R G order: Plains .. Forest).
    Fixed(u8),
    /// The type chosen as the Aura entered (`Mark::ChosenColor`).
    Chosen,
}

/// The printing facts of lane A's cards (`CardDef::aa`).
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct AaDef {
    pub land_type: Option<LandType>,
    pub animates: bool,
    pub no_other_auras: bool,
    pub keeps_itself: bool,
    pub blocked_only_by: Option<Filter>,
    pub lure: bool,
    /// The slots of the definition's triggered abilities that are not its
    /// own but the enchanted permanent's.
    pub granted_to_host: Vec<u8>,
    /// The mana added as the enchanted land is tapped for mana.
    pub host_tap_mana: [u8; 6],
    /// The keywords the static ability it may gain makes the enchanted
    /// creature lose.
    pub gained_loses: KwSet,
}

/// Which of lane A's rules some definition of the table has (`CardDb::aa`).
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct AaDb {
    /// "Enchanted land is a <basic land type>" (`CardDb::land_type_defs`).
    pub land_type: bool,
    /// The keywords a gained static ability may remove.
    pub loses: KwSet,
    /// An ability triggers on a player being dealt damage.
    pub player_damage: bool,
}

/// `Game::aa_seen`'s bits (`AaDef::seen_bits`): what some card of the game
/// has.
pub(crate) const SEEN_ANIMATES: u8 = 1;
pub(crate) const SEEN_LOSES: u8 = 2;
pub(crate) const SEEN_LURE: u8 = 4;
pub(crate) const SEEN_TAP_MANA: u8 = 8;
pub(crate) const SEEN_BLOCKED_ONLY: u8 = 16;
pub(crate) const SEEN_NO_OTHER_AURAS: u8 = 32;

impl AaDef {
    /// The rules of lane A the definition has, for `Game::aa_seen`.
    pub(crate) fn seen_bits(&self) -> u8 {
        let on = |b: bool, bit: u8| if b { bit } else { 0 };
        on(self.animates, SEEN_ANIMATES)
            | on(!self.gained_loses.is_empty(), SEEN_LOSES)
            | on(self.lure, SEEN_LURE)
            | on(self.host_tap_mana != [0; 6], SEEN_TAP_MANA)
            | on(self.blocked_only_by.is_some(), SEEN_BLOCKED_ONLY)
            | on(self.no_other_auras, SEEN_NO_OTHER_AURAS)
    }
}

impl AaDb {
    pub(crate) fn of(defs: &[CardDef]) -> AaDb {
        AaDb {
            land_type: defs.iter().any(|d| d.aa.land_type.is_some()),
            loses: KwSet(defs.iter().fold(0, |m, d| m | d.aa.gained_loses.0)),
            player_damage: defs.iter().any(|d| d.trig_mask & (1u64 << crate::db::EventKind::PlayerDealtDamage as u32) != 0),
        }
    }
}

/// Cards this lane refuses for what else the table holds: an Aura whose
/// triggered mana ability adds mana as its land is tapped (CR 605.1b) with a
/// land whose mana has a spending restriction or a rider (106.6), which the
/// payment would put on the added mana too, or costs life or damage, beside
/// which the payment doesn't make additional mana (`Game::yield_with`).
pub(crate) fn table_refusals(defs: &[CardDef]) -> Vec<(String, String)> {
    let rider = |d: &&CardDef| {
        d.is(crate::db::types::LAND) && d.activated.iter().filter_map(|a| a.mana().map(|m| (a, m))).any(|(a, m)| m.only != 0 || m.uncounterable || m.haste || crate::pay::mana_life(a) > 0)
    };
    if !defs.iter().any(|d| d.aa.host_tap_mana != [0; 6]) || defs.iter().find(rider).is_none() {
        return Vec::new();
    }
    defs.iter()
        .filter(|d| d.aa.host_tap_mana != [0; 6])
        .map(|d| (d.name.clone(), "EnchantedTappedForManaAdds(with a land whose mana has a restriction, a rider or a life cost)".to_string()))
        .collect()
}

/// Does a card's program read a dead creature's last known toughness
/// (`AA::ToughnessDamageToEventObjController`)?
pub(crate) fn reads_dead_toughness(d: &CardDef) -> bool {
    use crate::program::{Ext, Op};
    d.triggers.iter().any(|t| t.ability.program.iter().any(|op| matches!(op, Op::Ext(Ext::AlphaA(AA::ToughnessDamageToEventObjController)))))
}

/// Lane A's instructions (`Ext::AlphaA`).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum AA {
    /// An intervening "if enchanted creature <matches>" checked again as the
    /// ability resolves (CR 603.4): jump unless the source's host (as it
    /// last was attached, 608.2h) matches now, or as it last existed.
    JumpUnlessHost { filter: Filter, to: u16 },
    /// The source deals `n` damage to the permanent it enchants (as it last
    /// did if it left; CR 608.2h, 120.3).
    DamageHost { n: i32 },
    /// The source deals `n` damage to the event's player ("to that player").
    DamageEventPlayer { n: i32 },
    /// The source deals `n` damage to the controller of the triggered
    /// ability's event object ("that land's controller": now, or as it last
    /// existed on the battlefield, 608.2h).
    DamageEventObjController { n: i32 },
    /// The source deals damage equal to the event creature's toughness, as
    /// it last existed on the battlefield, to its controller then (CR
    /// 603.10a, 608.2h).
    ToughnessDamageToEventObjController,
    /// "That permanent's controller may attach this Aura to a <permanent> of
    /// their choice" (CR 701.3; the event object's, now or as it last existed
    /// on the battlefield): the choice isn't targeted; only if the Aura is
    /// still on the battlefield, to what it can enchant (701.3a), with a new
    /// timestamp (613.7e).
    EventObjControllerMayAttachSource { filter: Filter },
    /// "That player may pay any amount of mana. <The source> deals `n`
    /// damage to that player. Prevent X of that damage, where X is the amount
    /// of mana that player paid this way" (CR 118.12, 615.1a).
    PayAnyAmountPreventDamage { n: i32 },
    /// "You may remove a <kind> counter from this. If you do, ..." (CR
    /// 122.1): yes or no; jump to `skip` if it isn't done.
    MayRemoveCounter { kind: crate::db::Counter, skip: u16 },
}

impl AA {
    /// Does the op read its triggered ability's event?
    pub fn uses_event(&self) -> bool {
        match self {
            AA::DamageEventPlayer { .. }
            | AA::DamageEventObjController { .. }
            | AA::ToughnessDamageToEventObjController
            | AA::EventObjControllerMayAttachSource { .. }
            | AA::PayAnyAmountPreventDamage { .. } => true,
            AA::JumpUnlessHost { .. } | AA::DamageHost { .. } | AA::MayRemoveCounter { .. } => false,
        }
    }

    /// The forward jump target of a control-flow op.
    pub fn jump_target(&mut self) -> Option<&mut u16> {
        match self {
            AA::JumpUnlessHost { to, .. } => Some(to),
            AA::MayRemoveCounter { skip, .. } => Some(skip),
            AA::DamageHost { .. }
            | AA::DamageEventPlayer { .. }
            | AA::DamageEventObjController { .. }
            | AA::ToughnessDamageToEventObjController
            | AA::EventObjControllerMayAttachSource { .. }
            | AA::PayAnyAmountPreventDamage { .. } => None,
        }
    }
}

impl Game {
    /// The permanent the frame's source is attached to: now, or (the source
    /// left) what it was attached to as it last existed on the battlefield
    /// (CR 608.2h), if that is still the same object there.
    pub(crate) fn host_of_source(&self, f: &Frame) -> Option<CardIdx> {
        let h = self.host_ref(f)?;
        (self.live(h) && self.objs[h.idx.i()].zone == Zone::Battlefield).then_some(h.idx)
    }

    fn host_ref(&self, f: &Frame) -> Option<ObjRef> {
        if self.live(f.source) && self.objs[f.source.idx.i()].zone == Zone::Battlefield {
            self.objs[f.source.idx.i()].attached
        } else {
            self.lki_attached.iter().rev().find(|(o, _)| *o == f.source).map(|&(_, h)| h)
        }
    }

    /// The permanents attached to `c` (Auras, Equipment), in timestamp order.
    pub(crate) fn attached_to(&self, c: CardIdx) -> impl Iterator<Item = CardIdx> + '_ {
        let r = self.obj_ref(c);
        self.battlefield.iter().copied().filter(move |&x| self.objs[x.i()].attached == Some(r))
    }

    /// The controller of the event's object: now if it is still on the
    /// battlefield, else as it last existed there (CR 608.2h).
    fn event_obj_controller(&self, f: &Frame) -> Option<PlayerId> {
        let r = f.ev.obj?;
        if self.live(r) && self.objs[r.idx.i()].zone == Zone::Battlefield {
            return Some(self.objs[r.idx.i()].controller);
        }
        Some(self.lki_qualities.iter().rev().find(|x| x.0 == r).expect("its last known controller").1.controller)
    }

    pub(crate) fn exec_alpha_a(&mut self, f: &mut Frame, op: &AA) -> Flow {
        use crate::decision::{act, Choice, DecisionKind, NumberAnswer, Opt};
        use crate::flow::Task;
        match op {
            AA::JumpUnlessHost { filter, to } => {
                let ctx = crate::cast::Ctx { controller: f.controller, source: Some(f.source) };
                // (The host gone: whether it had the quality as it last
                // existed doesn't matter, nothing is dealt to it.)
                if self.host_of_source(f).is_some_and(|h| self.card_matches(filter, h, &ctx)) {
                    Flow::Next
                } else {
                    Flow::Jump(*to)
                }
            }
            AA::DamageHost { n } => {
                if let Some(h) = self.host_of_source(f) {
                    let src = self.last_known_damage_source(f);
                    let r = self.obj_ref(h);
                    self.deal_damage(src, crate::ids::Target::Obj(r), *n);
                }
                Flow::Next
            }
            AA::DamageEventPlayer { n } => {
                if let Some(p) = self.who(f, crate::program::Who::EventPlayer) {
                    let src = self.last_known_damage_source(f);
                    self.deal_damage(src, crate::ids::Target::Player(p), *n);
                }
                Flow::Next
            }
            AA::DamageEventObjController { n } => {
                if let Some(p) = self.event_obj_controller(f) {
                    let src = self.last_known_damage_source(f);
                    self.deal_damage(src, crate::ids::Target::Player(p), *n);
                }
                Flow::Next
            }
            AA::ToughnessDamageToEventObjController => {
                if let Some(r) = f.ev.obj {
                    let &(_, t, p) = self.lki_toughness.iter().rev().find(|x| x.0 == r).expect("its last known toughness (kept for this ability)");
                    let src = self.last_known_damage_source(f);
                    self.deal_damage(src, crate::ids::Target::Player(p), t);
                }
                Flow::Next
            }
            AA::EventObjControllerMayAttachSource { filter } => self.event_controller_may_attach(f, filter),
            AA::PayAnyAmountPreventDamage { n } => {
                let Some(p) = self.who(f, crate::program::Who::EventPlayer) else { return Flow::Next };
                if f.i == 0 {
                    let most = self.most_generic_payable(p);
                    match self.answer.take() {
                        Some(Choice::Number(k)) => match f.step.answer_amount(0, most, k) {
                            NumberAnswer::Next(s) => {
                                f.step = s;
                                self.agenda.push(Task::Run(f.clone()));
                                return Flow::Suspend;
                            }
                            NumberAnswer::Value(x) => {
                                f.x = i64::try_from(x).expect("an amount of mana");
                                f.i = 1;
                                if x > 0 {
                                    let cost = crate::mana::ManaCost { generic: x, ..Default::default() };
                                    self.note(|_| format!("P{p} pays {cost}"));
                                    self.agenda.push(Task::Run(f.clone()));
                                    self.agenda.push(Task::PayMana(Box::new(crate::pay::PayMana::new(p, cost))));
                                    return Flow::Suspend;
                                }
                            }
                        },
                        Some(other) => unreachable!("amount answer {other:?}"),
                        None => {
                            self.ask_amount(Task::Run(f.clone()), f.step, p, DecisionKind::ChooseMode, 0, most);
                            return Flow::Suspend;
                        }
                    }
                }
                // (CR 615.1a: X of it is prevented; none is dealt if all is.)
                let left = (*n as i64 - f.x).max(0);
                let src = self.last_known_damage_source(f);
                self.deal_damage(src, crate::ids::Target::Player(p), left);
                Flow::Next
            }
            AA::MayRemoveCounter { kind, skip } => {
                let Some(&c) = self.objs_on(f, &On::Source).first() else { return Flow::Jump(*skip) };
                match self.answer.take() {
                    Some(Choice::Yes) => {
                        self.remove_counters(c, *kind, 1);
                        Flow::Next
                    }
                    Some(_) => Flow::Jump(*skip),
                    None => {
                        if self.counters_on(c, *kind) == 0 {
                            return Flow::Jump(*skip);
                        }
                        let opts = vec![Opt { action: act::PASS, choice: Choice::Pass }, Opt { action: act::YES, choice: Choice::Yes }];
                        self.ask(Task::Run(f.clone()), f.controller, DecisionKind::YesNo, opts);
                        Flow::Suspend
                    }
                }
            }
        }
    }

    /// The qualities of the ability's source as it deals damage (CR 113.7a,
    /// 608.2h): now, or as it last existed on the battlefield (its colours
    /// may have been changed), kept for the turn it left.
    fn last_known_damage_source(&self, f: &Frame) -> crate::game::DamageSource {
        match self.lki_qualities.iter().rev().find(|x| x.0 == f.source) {
            Some(&(_, d)) if !self.live(f.source) => crate::game::DamageSource { controller: f.controller, ..d },
            _ => self.frame_damage_source(f),
        }
    }

    /// The most generic mana `p` can pay now (from the pool and mana
    /// abilities): paying n - 1 is possible whenever paying n is.
    fn most_generic_payable(&self, p: PlayerId) -> u64 {
        let can = |n: u64| self.can_pay(p, &crate::mana::ManaCost { generic: n, ..Default::default() });
        let mut hi = 1u64;
        while can(hi) {
            hi *= 2;
        }
        let mut lo = hi / 2; // payable (0 is)
        while hi - lo > 1 {
            let m = lo + (hi - lo) / 2;
            if can(m) {
                lo = m;
            } else {
                hi = m;
            }
        }
        lo
    }

    fn event_controller_may_attach(&mut self, f: &mut Frame, filter: &Filter) -> Flow {
        use crate::decision::{act, Choice, DecisionKind, Opt};
        use crate::flow::Task;
        let Some(&aura) = self.objs_on(f, &On::Source).first() else { return Flow::Next };
        let Some(p) = self.event_obj_controller(f) else { return Flow::Next };
        match self.answer.take() {
            Some(Choice::Card(c)) => {
                let r = self.obj_ref(c);
                self.objs[aura.i()].attached = Some(r);
                self.attached_timestamp(aura);
                self.note(|g| format!("{} attached to {}", g.name(aura), g.name(c)));
                Flow::Next
            }
            Some(_) => Flow::Next,
            None => {
                let ctx = crate::cast::Ctx { controller: p, source: Some(f.source) };
                let you = self.objs[aura.i()].controller;
                let now = self.objs[aura.i()].attached;
                let mut opts: Vec<Opt> = self
                    .battlefield
                    .iter()
                    .copied()
                    // (CR 701.3b: attaching it to what it is attached to
                    // does nothing: not offered, as declining.)
                    .filter(|&c| now != Some(self.obj_ref(c)) && self.card_matches(filter, c, &ctx) && self.aura_enchants(aura, you, c))
                    .map(|c| Opt { action: self.perm_action(p, c), choice: Choice::Card(c) })
                    .collect();
                if opts.is_empty() {
                    return Flow::Next;
                }
                opts.push(Opt { action: act::PASS, choice: Choice::Pass });
                self.ask_object_opts(Task::Run(f.clone()), f.page, p, DecisionKind::ChoosePermanent, opts);
                Flow::Suspend
            }
        }
    }

    /// The mana triggered mana abilities of permanents attached to `x` add as
    /// it is tapped for mana (CR 605.1b, 605.4a: resolved at once, with the
    /// mana ability; "its controller adds": whoever controls the Aura).
    pub(crate) fn host_tap_bonus(&self, x: CardIdx) -> [u64; 6] {
        let mut out = [0u64; 6];
        if self.aa_seen & SEEN_TAP_MANA != 0 && self.objs[x.i()].zone == Zone::Battlefield {
            for a in self.attached_to(x) {
                for (o, &n) in out.iter_mut().zip(&self.abilities(a).aa.host_tap_mana) {
                    *o += n as u64;
                }
            }
        }
        out
    }

    /// An attached Aura's "can't be blocked except by <creatures>" (CR
    /// 509.1b) keeps `b` from blocking `a`.
    pub(crate) fn aura_blocked_only(&self, b: CardIdx, a: CardIdx) -> bool {
        self.aa_seen & SEEN_BLOCKED_ONLY != 0
            && self.attached_to(a).any(|x| {
                self.abilities(x).aa.blocked_only_by.as_ref().is_some_and(|f| {
                    let ctx = crate::cast::Ctx { controller: self.objs[x.i()].controller, source: Some(self.obj_ref(x)) };
                    !self.card_matches(f, b, &ctx)
                })
            })
    }

    /// CR 702.36b: a creature with fear can't be blocked except by artifact
    /// creatures and/or black creatures.
    pub(crate) fn fear_stops(&self, b: CardIdx) -> bool {
        self.types_of(b) & crate::db::types::ARTIFACT == 0 && self.colors_of(b) & (1 << crate::mana::B) == 0
    }

    /// Another Aura on `h` says it "can't be enchanted by other Auras" (CR
    /// 303.4c): `aura` can't enchant it.
    pub(crate) fn no_other_aura(&self, aura: CardIdx, h: CardIdx) -> bool {
        self.aa_seen & SEEN_NO_OTHER_AURAS != 0 && self.attached_to(h).any(|x| x != aura && self.abilities(x).aa.no_other_auras)
    }

    /// The keywords `c` loses by static abilities permanents attached to it
    /// gained (CR 613.1f), each with its timestamp: the later of the
    /// permanent's and of the effect that gave the ability (613.7a).
    pub(crate) fn gained_losses(&self, c: CardIdx) -> Vec<(u32, KwSet)> {
        let mut out = Vec::new();
        for x in self.attached_to(c) {
            let ks = self.db.def(self.objs[x.i()].def).aa.gained_loses;
            if ks.is_empty() {
                continue;
            }
            let on = crate::layers::Affected::Obj(self.obj_ref(x));
            let gained = self.effects().iter().filter(|e| e.on == on && e.m == crate::db::Mod::GainLatent(GAINED_STATIC)).map(|e| e.ts).max();
            if let Some(g) = gained.filter(|&g| self.loss_ts(x).is_none_or(|l| g > l)) {
                out.push((g.max(self.objs[x.i()].timestamp), ks));
            }
        }
        out
    }
}
