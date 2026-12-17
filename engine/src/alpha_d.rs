//! Limited Edition Alpha, lane D (ENGINE.md 290.4): damage prevention,
//! redirection and the other replacement effects of its cards, each named
//! after the rules action with its rule; never after a card.
//!
//! * Shields (CR 615.3, 614.9; [`Shield`], [`AdState::shields`]): "prevent the
//!   next n damage" (615.7), "the next time <a source> would deal damage,
//!   prevent it" or "all but n of it" (615.8, 609.7), and the redirections
//!   "the next n damage is dealt to <its owner> instead", "the next time <a
//!   source> would deal damage ..., it deals it to you instead" (614.9).
//! * Static abilities that prevent or redirect damage: [`AdDef::counter_shield`],
//!   [`AdDef::guards`]; protection and "prevent all combat damage" effects
//!   (CR 702.16e, 615.1a), which the engine had.
//! * [`Game::settle_damage`]: all of them applied to one damage event (every
//!   hit dealt at once, CR 120.4b) in the order the affected object's
//!   controller or the affected player chooses (616.1), each once to a hit
//!   (614.5), before anything is dealt. A choice it needs is asked by running
//!   the instruction again from before it began ([`Game::damage_question`],
//!   `Task::DamageChoice`): what it did is undone, so every instruction that
//!   deals damage has the same choices.
//! * "A source of your choice" (CR 609.7a): [`Game::ask_damage_source`].
//! * "You don't lose the game for having 0 or less life", "if you would gain
//!   life, draw that many cards instead" (614.1a), "as this enters, you lose
//!   life equal to your life total" (614.1c).
//! * "If you would draw a card during your draw step, instead you may skip
//!   that draw. If you do, ... you can't be attacked except by <creatures>"
//!   (614.10, 508.1c): `Task::SkipDraw`, [`NoAttack`].
//! * A special action an effect allows until end of turn (116.2c):
//!   [`MayPrevent`].

use crate::db::{Counter, Kw};
use crate::decision::{act, Choice, DecisionKind, NumberAnswer, NumberStep, Opt, Page, PagedRange};
use crate::flow::Task;
use crate::game::{DamageSource, Game, Step};
use crate::ids::{opp, CardIdx, ObjRef, PlayerId, Target, Zone};
use crate::mana::ManaCost;
use crate::num::Wide;
use crate::program::Amount;
use crate::resolve::{Flow, Frame};

// ---- printing facts ---------------------------------------------------------

/// The printing facts of lane D's cards (`CardDef::ad`).
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct AdDef {
    /// "For each 1 damage that would be dealt to this creature, if it has a
    /// <kind> counter on it, remove a <kind> counter from it and prevent that
    /// 1 damage."
    pub counter_shield: Option<Counter>,
    /// "[As long as this creature is untapped, ]all damage that would be dealt
    /// to you by unblocked creatures is dealt to this creature instead."
    /// (`Some(true)`: only while untapped.)
    pub guards: Option<bool>,
    /// "As this enters, you lose life equal to your life total" (CR 614.1c).
    pub life_loss_as_enters: bool,
    /// "You don't lose the game for having 0 or less life" (CR 704.5a).
    pub no_life_is_no_loss: bool,
    /// "If you would gain life, draw that many cards instead" (CR 614.1a).
    pub draws_instead_of_life: bool,
    /// "If you would draw a card during your draw step, instead you may skip
    /// that draw. If you do, until your next turn, you can't be attacked
    /// except by creatures with <any of these keywords>."
    pub skips_draws: Option<Vec<Kw>>,
}

/// Which of lane D's rules some definition of the table has (`CardDb::ad`):
/// the hot paths look only then.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct AdDb {
    /// Something can prevent or redirect damage by this module's rules.
    pub damage: bool,
    pub guards: bool,
    pub no_life_is_no_loss: bool,
    pub draws_instead_of_life: bool,
    pub skips_draws: bool,
    /// An ability "only its source's owner may activate".
    pub owner_activates: bool,
}

impl AdDb {
    pub(crate) fn of(defs: &[crate::db::CardDef]) -> AdDb {
        use crate::program::{Ext, Op};
        let shield = |ab: &crate::db::AbilityDef| {
            let has = |p: &[Op]| p.iter().any(|op| matches!(op, Op::Ext(Ext::AlphaD(x)) if x.makes_shield()));
            has(&ab.program) || ab.modes.as_ref().is_some_and(|m| m.list.iter().any(|x| has(&x.program)))
        };
        let makes = |d: &crate::db::CardDef| {
            d.spell.as_ref().is_some_and(shield)
                || d.triggers.iter().any(|t| shield(&t.ability))
                || d.activated.iter().any(|a| matches!(&a.effect, crate::db::ActEffect::Stack(ab) if shield(ab)))
        };
        let guards = defs.iter().any(|d| d.ad.guards.is_some());
        let db = AdDb {
            damage: guards || defs.iter().any(|d| d.ad.counter_shield.is_some() || makes(d)),
            guards,
            no_life_is_no_loss: defs.iter().any(|d| d.ad.no_life_is_no_loss),
            draws_instead_of_life: defs.iter().any(|d| d.ad.draws_instead_of_life),
            skips_draws: defs.iter().any(|d| d.ad.skips_draws.is_some()),
            owner_activates: defs.iter().any(|d| d.activated.iter().any(|a| a.owner_only())),
        };
        db.check(defs);
        db
    }

    /// What this module leaves to a table that needs it (no table has both
    /// sides; a new one fails here, loudly, not in play).
    fn check(&self, defs: &[crate::db::CardDef]) {
        let mana = |f: &dyn Fn(&crate::db::ManaAbility) -> bool| {
            defs.iter().find(|d| d.activated.iter().chain(d.hand_abilities.iter()).filter_map(|a| a.mana()).any(f)).map(|d| d.name.as_str())
        };
        if self.damage {
            // (Damage dealt inside a payment, where no choice about it can be
            // asked.)
            assert_eq!(mana(&|m| m.damage_to_you > 0), None, "a mana ability that deals damage beside effects that prevent or redirect it (ENGINE.md 290.4)");
        }
        if self.draws_instead_of_life {
            assert_eq!(mana(&|m| m.opp_life > 0), None, "a mana ability that gains life beside \"draw that many cards instead\" (ENGINE.md 290.4)");
        }
        if self.skips_draws {
            let other = defs.iter().find(|d| d.lands_b.dredge > 0 || d.opp_draw_token.is_some() || d.draw_plus.is_some() || d.wins_on_empty_draw || d.miracle.is_some());
            assert_eq!(other.map(|d| d.name.as_str()), None, "another replacement of a draw beside a skipped draw: their order is the drawer's (CR 616.1, ENGINE.md 290.4)");
        }
        for d in defs {
            let n = d.activated.iter().filter(|a| a.owner_only()).count();
            let late = d.activated.iter().position(|a| a.owner_only()).is_some_and(|i| i >= crate::activate::ACTIVATE_SLOTS - 1);
            assert!(n <= 1 && !late, "{}: {n} abilities only its owner may activate (one id per permanent, ENGINE.md 290.4)", d.name);
        }
    }
}

// ---- state ------------------------------------------------------------------

/// What a shield does with the damage it applies to.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ShieldKind {
    /// "Prevent the next `n` damage that would be dealt" (CR 615.7; `n` left).
    PreventNext { n: u64 },
    /// "The next time <`src`> would deal damage, prevent that damage" (CR
    /// 615.8); `color`: only while the source is of that colour (609.7b);
    /// `gain`: "you gain life equal to the damage prevented this way" (615.5).
    PreventNextTime { src: ObjRef, color: Option<u8>, gain: bool },
    /// "The next time <unblocked creature `src`> would deal combat damage,
    /// prevent all but `left` of that damage."
    PreventAllBut { src: ObjRef, left: u64 },
    /// "The next time <`src`> would deal damage, it deals that damage to
    /// <the shield's controller> instead" (CR 614.9).
    RedirectNextTime { src: ObjRef },
    /// "The next `n` damage that would be dealt to this is dealt to its owner
    /// instead" (CR 614.9; `n` left).
    RedirectNextToOwner { n: u64 },
}

impl ShieldKind {
    pub fn source(&self) -> Option<ObjRef> {
        match *self {
            ShieldKind::PreventNextTime { src, .. } | ShieldKind::PreventAllBut { src, .. } | ShieldKind::RedirectNextTime { src } => Some(src),
            ShieldKind::PreventNext { .. } | ShieldKind::RedirectNextToOwner { .. } => None,
        }
    }

    fn set_source(&mut self, new: ObjRef) {
        match self {
            ShieldKind::PreventNextTime { src, .. } | ShieldKind::PreventAllBut { src, .. } | ShieldKind::RedirectNextTime { src } => *src = new,
            ShieldKind::PreventNext { .. } | ShieldKind::RedirectNextToOwner { .. } => {}
        }
    }

    /// Its amount left, where it counts one.
    pub fn amount(&self) -> u64 {
        match *self {
            ShieldKind::PreventNext { n } | ShieldKind::RedirectNextToOwner { n } => n,
            ShieldKind::PreventAllBut { left, .. } => left,
            ShieldKind::PreventNextTime { .. } | ShieldKind::RedirectNextTime { .. } => 0,
        }
    }
}

/// A prevention or redirection effect of a resolved spell or ability, waiting
/// for damage until it is used up or the turn ends (CR 615.3, 611.2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Shield {
    pub kind: ShieldKind,
    /// The player or permanent it applies to damage to.
    pub to: Target,
    /// "You" of the effect.
    pub controller: PlayerId,
}

/// "Until end of turn, you may pay <`cost`> any time you could cast an instant.
/// If you do, prevent the next `n` damage that would be dealt to <`to`> this
/// turn" (a special action, CR 116.2c).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct MayPrevent {
    pub player: PlayerId,
    pub to: Target,
    pub cost: ManaCost,
    pub n: u64,
}

/// "Until your next turn, you can't be attacked except by creatures with <any
/// of `by`>" (CR 508.1c, 611.2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct NoAttack {
    pub player: PlayerId,
    pub by: Vec<Kw>,
}

/// One source's damage to one recipient within a damage event.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Hit {
    pub src: DamageSource,
    pub to: Target,
    pub n: Wide,
    /// Its place among the damage the instruction deals (a redirected part
    /// keeps the place of the damage it was).
    pub from: u32,
    /// The effects already applied to it (CR 614.5).
    pub applied: Vec<Modifier>,
}

/// An effect that can modify damage.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Modifier {
    /// Shield k of the list ([`AdState::shields`]).
    Shield(u32),
    /// A static or continuous effect that prevents all of it: protection (CR
    /// 702.16e), "prevent all combat damage that would be dealt to / by".
    Prevented(Target),
    /// [`AdDef::counter_shield`] of this creature.
    Counters(ObjRef),
    /// [`AdDef::guards`] of this creature.
    Guard(ObjRef),
}

/// Damage being settled: the event as modified so far.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Settling {
    pub hits: Vec<Hit>,
    /// The shields as they are after the effects applied so far; a "next time"
    /// one used stays for damage of the same event (`used`).
    pub shields: Vec<Shield>,
    pub used: Vec<u32>,
    /// Counters removed so far by effects applied.
    pub removed: Vec<(ObjRef, u64)>,
    /// Life to gain once the damage is dealt (CR 615.5).
    pub gains: Vec<(PlayerId, i64)>,
}

/// What `Task::DamageChoice` asks.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum DamageQuestion {
    /// Which of these effects applies next (CR 616.1): `NUMBER` + k.
    Which { options: Vec<Modifier> },
    /// How much of the damage of `hits[hit]` the effect `by`, which can't
    /// apply to all of it, applies to (CR 615.7): an amount in `lo..=hi`.
    Share { by: Modifier, hit: u32, lo: u64, hi: u64 },
}

/// A choice about damage an instruction deals: asked with the game as it was
/// before the instruction, whose task waits next on the agenda and then runs
/// again with `picks` (the answers so far) and its own `answer`.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DamageAsk {
    pub answer: Option<Choice>,
    pub picks: Vec<u64>,
    pub player: PlayerId,
    pub question: DamageQuestion,
    pub state: Settling,
    pub step: NumberStep,
    pub page: Page,
}

/// The game state lane D's rules keep (`Game::ad`).
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct AdState {
    /// In the order they were made.
    pub shields: Vec<Shield>,
    pub may_prevent: Vec<MayPrevent>,
    pub no_attack: Vec<NoAttack>,
    /// The permanents that left the battlefield this turn as unblocked
    /// creatures (CR 608.2h: what an ability of one deals is damage by an
    /// unblocked creature).
    pub gone_unblocked: Vec<ObjRef>,
    // ---- within one instruction (always empty between tasks) ----
    /// The answers given to this instruction's damage choices, in order, and
    /// how many it has read.
    pub(crate) picks: Vec<u64>,
    pub(crate) read: u32,
    /// The choice it needs next.
    pub(crate) question: Option<Box<(PlayerId, DamageQuestion, Settling)>>,
    /// The instruction can be run again with an answer.
    pub(crate) catching: bool,
    /// Damage of one event is being dealt: its "is dealt damage" and "deals
    /// damage" events follow, one each (`deal_settled`).
    pub(crate) batch: bool,
    /// Life to gain right after the event (CR 615.5).
    pub(crate) gains: Vec<(PlayerId, i64)>,
}

impl AdState {
    pub(crate) fn is_default(&self) -> bool {
        *self == AdState::default()
    }
}

/// What one public fact of this module is, for the network's rows and the
/// viewers' views ([`Game::ad_tokens`]; ENGINE.md 290.4).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum AdKind {
    /// A shield ([`ShieldKind`], in order; the gain of life its own kind).
    PreventNext,
    PreventNextTime,
    PreventNextTimeGain,
    PreventAllBut,
    RedirectNextTime,
    RedirectNextToOwner,
    /// [`MayPrevent`]: `amount` the damage, `cost` the mana.
    MayPrevent,
    /// [`NoAttack`]: `amount` the keywords' mask (by `Kw`).
    NoAttack,
    /// [`AdState::gone_unblocked`].
    GoneUnblocked,
    // ---- a pending `Task::DamageChoice` ----
    /// Damage about to be dealt ([`Hit`]; `index` its place).
    Hit,
    /// `amount` counters removed from `src` so far.
    Removed,
    /// `amount` life `ctl` gains after the damage.
    Gains,
    /// An effect already applied to hit `index`: the shield `index2`, or the
    /// static ability or effect of `src` / on damage to `to`.
    AppliedShield,
    AppliedPrevented,
    AppliedCounters,
    AppliedGuard,
    /// A static ability or effect offered or asked about.
    Prevented,
    Counters,
    Guard,
    /// The share asked of hit `index`: at least `amount`; at most.
    ShareLeast,
    ShareMost,
    // ---- a pending choice of a source ----
    /// `NUMBER` + `number` is object `src`.
    Source,
}

/// One public fact ([`AdKind`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AdToken {
    pub kind: AdKind,
    pub src: Option<ObjRef>,
    pub to: Option<Target>,
    pub amount: u64,
    /// A permission's cost (generic mana: lowering).
    pub cost: u64,
    /// How many like it there are.
    pub count: u64,
    pub color: Option<u8>,
    pub ctl: Option<PlayerId>,
    /// The option (`NUMBER` + this) of the pending choice that takes it.
    pub number: Option<u32>,
    pub index: Option<u32>,
    pub index2: Option<u32>,
    /// A "next time" shield used by damage of the event being settled.
    pub used: bool,
    /// The effect whose share is asked.
    pub asked: bool,
}

impl AdToken {
    fn new(kind: AdKind) -> AdToken {
        AdToken { kind, src: None, to: None, amount: 0, cost: 0, count: 1, color: None, ctl: None, number: None, index: None, index2: None, used: false, asked: false }
    }

    fn shield(s: &Shield) -> AdToken {
        let (kind, color) = match s.kind {
            ShieldKind::PreventNext { .. } => (AdKind::PreventNext, None),
            ShieldKind::PreventNextTime { color, gain: false, .. } => (AdKind::PreventNextTime, color),
            ShieldKind::PreventNextTime { color, gain: true, .. } => (AdKind::PreventNextTimeGain, color),
            ShieldKind::PreventAllBut { .. } => (AdKind::PreventAllBut, None),
            ShieldKind::RedirectNextTime { .. } => (AdKind::RedirectNextTime, None),
            ShieldKind::RedirectNextToOwner { .. } => (AdKind::RedirectNextToOwner, None),
        };
        AdToken { src: s.kind.source(), to: Some(s.to), amount: s.kind.amount(), color, ctl: Some(s.controller), ..AdToken::new(kind) }
    }
}

/// Damage that was dealt: the instruction's place, the recipient, the amount.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Dealt {
    pub from: u32,
    pub to: Target,
    pub n: i64,
}

/// Damage ready to be dealt ([`Game::settle_damage`]).
pub(crate) struct Settled {
    pub hits: Vec<Hit>,
    /// Effects could apply (the hits are one event's, merged).
    live: bool,
}

// ---- instructions -------------------------------------------------------------

/// What a "prevent the next n damage" effect protects.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Protects {
    You,
    /// The ability's source ("this creature").
    Source,
    Tgt(u8),
}

/// Lane D's instructions (`Ext::AlphaD`).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum AD {
    /// "Prevent the next n damage that would be dealt to <...> this turn."
    PreventNext { n: Amount, to: Protects },
    /// "Until end of turn, you may pay <cost> any time you could cast an
    /// instant. If you do, prevent the next n damage ..."
    MayPayToPrevent { cost: ManaCost, n: u32, tgt: u8 },
    /// "The next time a [<colour>] source of your choice would deal damage to
    /// you this turn, prevent that damage. [You gain life equal to the damage
    /// prevented this way.]"
    PreventNextTimeSource { color: Option<u8>, gain: bool },
    /// "The next time an unblocked creature of your choice would deal combat
    /// damage to you this turn, prevent all but n of that damage."
    PreventAllButUnblocked { left: u32 },
    /// "The next time a source of your choice would deal damage to <target>
    /// this turn, that source deals that damage to you instead."
    RedirectNextTimeSource { tgt: u8 },
    /// "The next n damage that would be dealt to this creature this turn is
    /// dealt to its owner instead."
    RedirectNextToOwner { n: u32 },
    /// "<The source's> owner loses half their life, rounded up."
    OwnerLosesHalfLifeUp,
    /// "Sacrifice that many nontoken permanents. If you can't, you lose the
    /// game." (The event's amount.)
    SacrificeThatManyOrLose,
}

impl AD {
    pub(crate) fn makes_shield(&self) -> bool {
        !matches!(self, AD::OwnerLosesHalfLifeUp | AD::SacrificeThatManyOrLose)
    }

    /// Does the op read its triggered ability's event?
    pub fn uses_event(&self) -> bool {
        matches!(self, AD::SacrificeThatManyOrLose)
    }
}

impl Game {
    pub(crate) fn exec_alpha_d(&mut self, f: &mut Frame, op: &AD) -> Flow {
        let you = f.controller;
        match op {
            AD::PreventNext { n, to } => {
                let n = self.amount(f, *n).max(0);
                let n = self.exact_count(n, "damage to prevent");
                let to: Vec<Target> = match to {
                    Protects::You => vec![Target::Player(you)],
                    Protects::Source => vec![Target::Obj(f.source)],
                    Protects::Tgt(t) => self.targets_of(f, *t),
                };
                for to in to {
                    self.add_shield(Shield { kind: ShieldKind::PreventNext { n }, to, controller: you });
                }
            }
            AD::MayPayToPrevent { cost, n, tgt } => {
                for to in self.targets_of(f, *tgt) {
                    let m = MayPrevent { player: you, to, cost: *cost, n: *n as u64 };
                    // (A second same permission lets the player do nothing more.)
                    if !self.ad.may_prevent.contains(&m) {
                        self.ad.may_prevent.push(m);
                    }
                }
            }
            AD::PreventNextTimeSource { color, gain } => {
                let (color, gain) = (*color, *gain);
                return self.ask_damage_source(f, color, |src| Shield { kind: ShieldKind::PreventNextTime { src, color, gain }, to: Target::Player(you), controller: you });
            }
            AD::RedirectNextTimeSource { tgt } => {
                let Some(to) = self.targets_of(f, *tgt).first().copied() else { return Flow::Next };
                return self.ask_damage_source(f, None, |src| Shield { kind: ShieldKind::RedirectNextTime { src }, to, controller: you });
            }
            AD::PreventAllButUnblocked { left } => {
                let left = *left as u64;
                match self.answer.take() {
                    Some(Choice::Card(c)) => {
                        let src = self.obj_ref(c);
                        self.add_shield(Shield { kind: ShieldKind::PreventAllBut { src, left }, to: Target::Player(you), controller: you });
                    }
                    Some(other) => unreachable!("unblocked creature answer {other:?}"),
                    None => {
                        let opts: Vec<Opt> = self
                            .battlefield
                            .iter()
                            .filter(|&&c| self.unblocked_creature(self.obj_ref(c)))
                            .map(|&c| Opt { action: self.perm_action(you, c), choice: Choice::Card(c) })
                            .collect();
                        if !opts.is_empty() {
                            self.ask(Task::Run(f.clone()), you, DecisionKind::ChoosePermanent, opts);
                            return Flow::Suspend;
                        }
                        // (None to choose: no effect.)
                    }
                }
            }
            AD::RedirectNextToOwner { n } => {
                self.add_shield(Shield { kind: ShieldKind::RedirectNextToOwner { n: *n as u64 }, to: Target::Obj(f.source), controller: you });
            }
            AD::OwnerLosesHalfLifeUp => {
                let p = self.objs[f.source.idx.i()].owner;
                let life = self.players[p as usize].life as Wide;
                // (CR 107.1a, rounded up; half of a negative life total is 0:
                // the card's ruling.)
                let half = if life > 0 { (life + 1) / 2 } else { 0 };
                self.note(|_| format!("P{p} loses half their life, rounded up: {half}"));
                self.lose_life(p, half);
            }
            AD::SacrificeThatManyOrLose => return self.sacrifice_that_many_or_lose(f),
        }
        Flow::Next
    }

    // ---- what the players see ---------------------------------------------------

    /// Every public fact of this module's state, as `viewer` sees it: the
    /// shields (like ones once, counted), the permissions, who can't be
    /// attacked, the unblocked creatures gone this turn; and what a pending
    /// choice of it is about, with the options' numbers (ENGINE.md 290.4).
    pub(crate) fn ad_tokens(&self, viewer: PlayerId) -> Vec<AdToken> {
        let mut out = Vec::new();
        let asking = if self.pending.is_some() { self.agenda.last() } else { None };
        let decides = self.pending.as_ref().is_some_and(|d| self.decider_of(d.player) == viewer);
        let ask = match asking {
            Some(Task::DamageChoice(a)) => Some(&**a),
            _ => None,
        };
        // The shields: while damage is settled, as they are by then, with the
        // hits each was applied to (like ones differ in that).
        let shields = ask.map_or(&self.ad.shields, |a| &a.state.shields);
        let state = |i: usize| -> (bool, Vec<u32>) {
            let Some(a) = ask else { return (false, Vec::new()) };
            let m = Modifier::Shield(i as u32);
            let hits = a.state.hits.iter().enumerate().filter(|(_, h)| h.applied.contains(&m)).map(|x| x.0 as u32).collect();
            (a.state.used.contains(&(i as u32)), hits)
        };
        let (options, asked) = match ask.map(|a| &a.question) {
            Some(DamageQuestion::Which { options }) => (&options[..], None),
            Some(DamageQuestion::Share { by, .. }) => (&[][..], Some(*by)),
            None => (&[][..], None),
        };
        let number = |m: Modifier| options.iter().position(|&x| x == m).map(|k| k as u32);
        let mut groups: Vec<(usize, (bool, Vec<u32>), AdToken)> = Vec::new();
        let mut group_of: Vec<u32> = Vec::with_capacity(shields.len());
        for (i, s) in shields.iter().enumerate() {
            let m = Modifier::Shield(i as u32);
            let st = state(i);
            let g = match groups.iter().position(|(j, x, _)| shields[*j] == *s && *x == st) {
                Some(g) => {
                    groups[g].2.count += 1;
                    g
                }
                None => {
                    groups.push((i, st.clone(), AdToken { used: st.0, ..AdToken::shield(s) }));
                    groups.len() - 1
                }
            };
            let t = &mut groups[g].2;
            t.number = t.number.or(number(m));
            t.asked |= asked == Some(m);
            if ask.is_some() {
                t.index = Some(g as u32);
            }
            group_of.push(g as u32);
        }
        out.extend(groups.into_iter().map(|x| x.2));
        // The permissions, with the numbers of a pending choice among them.
        let usable = match asking {
            Some(Task::PayToPrevent { p, .. }) if decides => self.may_prevent_now(*p, &self.mana_classes(*p, None)),
            _ => Vec::new(),
        };
        out.extend(self.ad.may_prevent.iter().map(|m| AdToken {
            to: Some(m.to),
            amount: m.n,
            cost: m.cost.generic,
            ctl: Some(m.player),
            number: usable.iter().position(|x| x == m).map(|k| k as u32),
            ..AdToken::new(AdKind::MayPrevent)
        }));
        for x in &self.ad.no_attack {
            let mask = x.by.iter().fold(0u64, |m, &k| m | 1 << k as u32);
            out.push(AdToken { amount: mask, ctl: Some(x.player), ..AdToken::new(AdKind::NoAttack) });
        }
        out.extend(self.ad.gone_unblocked.iter().map(|&r| AdToken { src: Some(r), ..AdToken::new(AdKind::GoneUnblocked) }));
        if let Some(a) = ask {
            let modifier = |m: Modifier, kinds: [AdKind; 4]| match m {
                Modifier::Shield(i) => AdToken { index2: Some(group_of[i as usize]), ..AdToken::new(kinds[0]) },
                Modifier::Prevented(t) => AdToken { to: Some(t), ..AdToken::new(kinds[1]) },
                Modifier::Counters(r) => AdToken { src: Some(r), ..AdToken::new(kinds[2]) },
                Modifier::Guard(r) => AdToken { src: Some(r), ..AdToken::new(kinds[3]) },
            };
            for (i, h) in a.state.hits.iter().enumerate() {
                let n = u64::try_from(h.n).unwrap_or(u64::MAX);
                out.push(AdToken { src: h.src.obj, to: Some(h.to), amount: n, ctl: Some(h.src.controller), index: Some(i as u32), ..AdToken::new(AdKind::Hit) });
                let kinds = [AdKind::AppliedShield, AdKind::AppliedPrevented, AdKind::AppliedCounters, AdKind::AppliedGuard];
                let mut seen: Vec<AdToken> = Vec::new();
                for &m in &h.applied {
                    let t = AdToken { index: Some(i as u32), ..modifier(m, kinds) };
                    if !seen.contains(&t) {
                        seen.push(t);
                    }
                }
                out.extend(seen);
            }
            out.extend(a.state.removed.iter().map(|&(r, n)| AdToken { src: Some(r), amount: n, ..AdToken::new(AdKind::Removed) }));
            out.extend(a.state.gains.iter().map(|&(p, n)| AdToken { ctl: Some(p), amount: n as u64, ..AdToken::new(AdKind::Gains) }));
            let kinds = [AdKind::PreventNext, AdKind::Prevented, AdKind::Counters, AdKind::Guard];
            for &m in options.iter().chain(&asked).filter(|m| !matches!(m, Modifier::Shield(_))) {
                out.push(AdToken { number: number(m), asked: asked == Some(m), ..modifier(m, kinds) });
            }
            if let DamageQuestion::Share { hit, lo, hi, .. } = a.question {
                for (kind, n) in [(AdKind::ShareLeast, lo), (AdKind::ShareMost, hi)] {
                    out.push(AdToken { index: Some(hit), amount: n, ..AdToken::new(kind) });
                }
            }
        }
        // The objects a choice of a source names by number (the chooser's: it
        // is asked only about those it can identify).
        if let (Some(Task::Run(f)), true) = (asking, decides && self.db.ad.damage) {
            if let Some(color) = self.asked_source(f) {
                out.extend(self.source_ranges(f, color)[3].iter().map(|&(k, c)| {
                    let Choice::Target(Target::Obj(r)) = c else { unreachable!("a source") };
                    AdToken { src: Some(r), number: Some(k), ..AdToken::new(AdKind::Source) }
                }));
            }
        }
        out
    }

    fn damage_to_text(&self, t: Target) -> String {
        match t {
            Target::Player(p) => format!("P{}", p + 1),
            Target::Obj(r) => self.name(r.idx).to_string(),
            Target::Stack(_) => unreachable!("damage to an ability"),
        }
    }

    /// Option `k` of "which effect applies next" in words (the viewer's).
    pub(crate) fn damage_option_text(&self, a: &DamageAsk, k: u32) -> String {
        let DamageQuestion::Which { options } = &a.question else { return format!("Effect {}", k + 1) };
        match options.get(k as usize) {
            Some(&m) => self.modifier_text(a, m),
            None => format!("Effect {}", k + 1),
        }
    }

    /// The damage a share is asked of, and by which effect.
    pub(crate) fn damage_share_text(&self, a: &DamageAsk) -> String {
        let DamageQuestion::Share { by, hit, .. } = a.question else { return "the damage".into() };
        let h = &a.state.hits[hit as usize];
        let by_src = h.src.obj.map_or(String::new(), |r| format!(" by {}", self.name(r.idx)));
        format!("the {} damage{by_src} to {}: {}", h.n, self.damage_to_text(h.to), self.modifier_text(a, by))
    }

    fn modifier_text(&self, a: &DamageAsk, m: Modifier) -> String {
        match m {
            Modifier::Prevented(t) => format!("All damage to {} prevented", self.damage_to_text(t)),
            Modifier::Counters(r) => format!("{}: a counter removed for each damage", self.name(r.idx)),
            Modifier::Guard(r) => format!("{} is dealt it instead", self.name(r.idx)),
            Modifier::Shield(i) => {
                let s = &a.state.shields[i as usize];
                let to = self.damage_to_text(s.to);
                let of = |r: ObjRef| self.name(r.idx).to_string();
                match s.kind {
                    ShieldKind::PreventNext { n } => format!("Prevent the next {n} damage to {to}"),
                    ShieldKind::PreventNextTime { src, gain, .. } => {
                        format!("Prevent {}'s damage to {to}{}", of(src), if gain { " and gain that much life" } else { "" })
                    }
                    ShieldKind::PreventAllBut { src, left } => format!("Prevent all but {left} of {}'s damage to {to}", of(src)),
                    ShieldKind::RedirectNextTime { src } => format!("{}'s damage to {to} is dealt to P{} instead", of(src), s.controller + 1),
                    ShieldKind::RedirectNextToOwner { n } => format!("The next {n} damage to {to} is dealt to its owner instead"),
                }
            }
        }
    }

    /// The objects this module's public state refers to (as
    /// `for_each_public_ref`'s others).
    pub(crate) fn ad_refs(&self) -> Vec<ObjRef> {
        if !self.db.ad.damage || self.ad.is_default() && !matches!(self.agenda.last(), Some(Task::DamageChoice(_))) {
            return Vec::new();
        }
        self.ad_tokens(0)
            .into_iter()
            .filter(|t| t.kind != AdKind::Source)
            .flat_map(|t| {
                let to = match t.to {
                    Some(Target::Obj(r)) => Some(r),
                    _ => None,
                };
                t.src.into_iter().chain(to)
            })
            .collect()
    }

    /// Is the frame `f` asking for a source of damage, and of which colour?
    fn asked_source(&self, f: &Frame) -> Option<Option<u8>> {
        use crate::program::{Ext, Op};
        match self.db.ability(f.ability).program.get(f.pc as usize) {
            Some(Op::Ext(Ext::AlphaD(AD::PreventNextTimeSource { color, .. }))) => Some(*color),
            Some(Op::Ext(Ext::AlphaD(AD::RedirectNextTimeSource { .. }))) => Some(None),
            _ => None,
        }
    }

    // ---- making shields -------------------------------------------------------

    pub(crate) fn add_shield(&mut self, s: Shield) {
        // (An effect that applies to 0 damage, or to a permanent that isn't
        // there any more, never does anything.)
        let nothing = matches!(s.kind, ShieldKind::PreventNext { n: 0 } | ShieldKind::RedirectNextToOwner { n: 0 });
        if nothing || matches!(s.to, Target::Obj(r) if !self.live(r) || self.objs[r.idx.i()].zone != Zone::Battlefield) {
            return;
        }
        self.note(|g| format!("a shield for {}: {:?}", g.describe_target(s.to), s.kind));
        self.ad.shields.push(s);
    }

    /// The colours of an object as a source of damage (CR 609.7b): what it is
    /// now, or as it last existed (608.2h).
    fn source_colors(&self, r: ObjRef, viewer: PlayerId) -> crate::mana::ManaMask {
        if self.live(r) {
            return self.colors_of(r.idx);
        }
        if let Some(&(_, d)) = self.lki_qualities.iter().rev().find(|x| x.0 == r) {
            return d.colors;
        }
        self.lki_identity(viewer, r).map_or(0, |d| self.db.def(d).colors)
    }

    /// The sources of damage `p` may choose among as an effect of `f` is
    /// created (CR 609.7a): the permanents; the spells on the stack; the
    /// objects that an object on the stack (the resolving one too), a waiting
    /// prevention or replacement effect or a waiting delayed triggered ability
    /// refers to, in whatever zone they are or were. (No game of this engine
    /// has a face-up card in the command zone.) Those `p` can't identify (a
    /// reference to a card that was hidden from them) are not offered. Each
    /// once: the permanents, then the others in the order met, from the top of
    /// the stack; with the stack item that names it (its spell, or an ability
    /// of it).
    pub(crate) fn damage_sources(&self, f: &Frame, p: PlayerId, color: Option<u8>) -> Vec<(Option<u32>, ObjRef)> {
        use crate::game::StackKind;
        let mut out: Vec<(Option<u32>, ObjRef)> = self.battlefield.iter().map(|&c| (None, self.obj_ref(c))).collect();
        let mut add = |item: Option<u32>, r: ObjRef| {
            if !out.iter().any(|x| x.1 == r) {
                out.push((item, r));
            }
        };
        let obj = |t: Target| match t {
            Target::Obj(r) => Some(r),
            _ => None,
        };
        // The spells and the abilities' sources first (by their items) ...
        for s in self.stack.iter().rev() {
            match s.kind {
                StackKind::Spell { card } => add(Some(s.id), self.obj_ref(card)),
                StackKind::Ability { source, .. } => add(Some(s.id), source),
            }
        }
        add(None, f.source);
        // ... then what they refer to.
        for s in self.stack.iter().rev() {
            for r in s.targets.iter().filter_map(|x| obj(x.1)).chain(s.ev.obj).chain(s.ev.obj2).chain(s.noted.iter().copied()) {
                add(None, r);
            }
        }
        for r in f.targets.iter().filter_map(|x| obj(x.1)).chain(f.ev.obj).chain(f.ev.obj2).chain(f.noted.iter().copied()) {
            add(None, r);
        }
        for s in &self.ad.shields {
            for r in s.kind.source().into_iter().chain(obj(s.to)) {
                add(None, r);
            }
        }
        for d in &self.delayed {
            for r in std::iter::once(d.source).chain(d.ev.obj).chain(d.ev.obj2) {
                add(None, r);
            }
        }
        for t in &self.temp_triggers {
            for r in std::iter::once(t.source).chain(t.obj) {
                add(None, r);
            }
        }
        out.retain(|&(_, r)| {
            let seen = if self.live(r) { self.knows(p, r.idx) } else { self.lki_identity(p, r).is_some() };
            seen && color.is_none_or(|c| self.source_colors(r, p) & (1 << c) != 0)
        });
        out
    }

    /// [`Game::damage_sources`] by the ids that name them: the chooser's
    /// permanents, the other player's, the stack, the others.
    fn source_ranges(&self, f: &Frame, color: Option<u8>) -> [Vec<(u32, Choice)>; 4] {
        let p = f.controller;
        let (mut mine, mut theirs, mut stack, mut others) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for (item, r) in self.damage_sources(f, p, color) {
            let c = Choice::Target(Target::Obj(r));
            if self.live(r) && self.objs[r.idx.i()].zone == Zone::Battlefield {
                let l = if self.objs[r.idx.i()].controller == p { &mut mine } else { &mut theirs };
                l.push((self.perm_slot(r.idx), c));
            } else if let Some(id) = item {
                stack.push((self.stack_slot(id), c));
            } else {
                others.push((others.len() as u32, c));
            }
        }
        for v in [&mut mine, &mut theirs, &mut stack] {
            v.sort_by_key(|x: &(u32, Choice)| x.0);
        }
        [mine, theirs, stack, others]
    }

    /// "A [<colour>] source of your choice" (CR 609.7a), chosen by the
    /// resolving effect's controller as the effect is created: the shield
    /// `make` gives for it. `MY_PERM` / `OPP_PERM` = a permanent, `STACK` + k =
    /// the k-th item from the top: that spell, or the source, no longer a
    /// permanent, of that ability; `NUMBER` + k = the k-th of the other objects
    /// ([`Game::damage_sources`]' order). With none, there is no effect.
    fn ask_damage_source(&mut self, f: &mut Frame, color: Option<u8>, make: impl Fn(ObjRef) -> Shield) -> Flow {
        let p = f.controller;
        match self.answer.take() {
            Some(Choice::Target(Target::Obj(r))) => {
                self.add_shield(make(r));
                Flow::Next
            }
            Some(other) => unreachable!("source answer {other:?}"),
            None => {
                let [mine, theirs, stack, others] = self.source_ranges(f, color);
                if [&mine, &theirs, &stack, &others].iter().all(|v| v.is_empty()) {
                    return Flow::Next;
                }
                let ranges = [
                    PagedRange::new(act::MY_PERM, act::PERM_N, &mine),
                    PagedRange::new(act::OPP_PERM, act::PERM_N, &theirs),
                    PagedRange::new(act::STACK, act::STACK_N, &stack),
                    PagedRange::new(act::NUMBER, act::NUMBER_N, &others),
                ];
                self.ask_paged_ranges(Task::Run(f.clone()), f.page, p, DecisionKind::ChoosePermanent, &ranges, Vec::new());
                Flow::Suspend
            }
        }
    }

    /// Is the object an unblocked creature (CR 509.1h), or was it as it last
    /// existed (608.2h)?
    pub(crate) fn unblocked_creature(&self, r: ObjRef) -> bool {
        if !self.live(r) {
            return self.ad.gone_unblocked.contains(&r);
        }
        let o = &self.objs[r.idx.i()];
        o.zone == Zone::Battlefield
            && o.attacking
            && !o.blocked
            && matches!(self.turn.step, Step::DeclareBlockers | Step::FirstStrikeDamage | Step::CombatDamage | Step::EndCombat)
            && self.is_creature(r.idx)
    }

    // ---- state changes ----------------------------------------------------------

    /// Permanent `old` is about to leave the battlefield: what its last known
    /// information must keep.
    pub(crate) fn ad_leaves(&mut self, old: ObjRef) {
        if self.db.ad.guards && self.as_it_was(|g| g.unblocked_creature(old)) {
            self.ad.gone_unblocked.push(old);
        }
    }

    /// Object `old` moved and is `new` now: an effect about damage from a
    /// permanent spell goes on with the permanent it became (CR 400.7c,
    /// 609.7a); a shield for a permanent that left never applies again (400.7).
    pub(crate) fn ad_moved(&mut self, old: ObjRef, new: ObjRef, from: Zone, to: Zone) {
        if from == Zone::Stack && to == Zone::Battlefield {
            for s in &mut self.ad.shields {
                if s.kind.source() == Some(old) {
                    s.kind.set_source(new);
                }
            }
        }
        if from == Zone::Battlefield {
            self.ad.shields.retain(|s| s.to != Target::Obj(old));
        }
    }

    /// "This turn" and "until end of turn" end (CR 514.2).
    pub(crate) fn ad_turn_ends(&mut self) {
        self.ad.shields.clear();
        self.ad.may_prevent.clear();
    }

    /// `p`'s turn begins: "until your next turn" ends; the facts of the last
    /// turn go.
    pub(crate) fn ad_turn_begins(&mut self, p: PlayerId) {
        self.ad.no_attack.retain(|x| x.player != p);
        self.ad.gone_unblocked.clear();
    }

    // ---- damage (CR 120.4b, 614, 615, 616) -----------------------------------------

    /// Can an effect of this module modify damage dealt now?
    pub(crate) fn damage_modified(&self) -> bool {
        self.db.ad.damage
            && (!self.ad.shields.is_empty()
                || self.battlefield.iter().any(|&c| {
                    let a = &self.abilities(c).ad;
                    a.counter_shield.is_some() || a.guards.is_some()
                }))
    }

    /// Before an instruction that may deal damage: the game to come back to for
    /// a choice about that damage, if there can be one.
    pub(crate) fn before_damage(&mut self) -> Option<Box<Game>> {
        if !self.damage_modified() {
            return None;
        }
        let snap = Box::new(self.clone());
        self.ad.catching = true;
        Some(snap)
    }

    /// After the instruction `task` ran: did its damage need a choice? Then the
    /// game is as it was before it and the choice is asked.
    pub(crate) fn damage_question(&mut self, snap: Box<Game>, task: impl FnOnce() -> Task) -> bool {
        self.ad.catching = false;
        let Some(q) = self.ad.question.take() else {
            debug_assert_eq!(self.ad.read as usize, self.ad.picks.len(), "every answer to a damage choice is read");
            self.ad.picks.clear();
            self.ad.read = 0;
            return false;
        };
        *self = *snap;
        let (player, question, state) = *q;
        let picks = std::mem::take(&mut self.ad.picks);
        self.ad.read = 0;
        let answer = self.answer.take();
        self.agenda.push(task());
        self.damage_choice(Box::new(DamageAsk { answer, picks, player, question, state, step: NumberStep::FIRST, page: Page::FIRST }));
        true
    }

    /// `Task::CombatDamage` with its choices (`damage_question`).
    pub(crate) fn combat_damage_task(&mut self, first: bool, att: u32) {
        let snap = self.before_damage();
        self.combat_damage(first, att);
        if let Some(snap) = snap {
            self.damage_question(snap, || Task::CombatDamage { first, att });
        }
    }

    /// `Task::DamageChoice`: ask the question, or run the instruction again
    /// with its answer.
    pub(crate) fn damage_choice(&mut self, mut a: Box<DamageAsk>) {
        let pick = match (self.answer.take(), &a.question) {
            (None, _) => None,
            (Some(Choice::Page(p)), _) => {
                a.page = p;
                None
            }
            (Some(Choice::Number(k)), DamageQuestion::Share { lo, hi, .. }) => match a.step.answer_amount(*lo, *hi, k) {
                NumberAnswer::Next(s) => {
                    a.step = s;
                    None
                }
                NumberAnswer::Value(v) => Some(v),
            },
            (Some(Choice::Item(k)), DamageQuestion::Which { .. }) => Some(k as u64),
            (Some(other), _) => unreachable!("damage choice answer {other:?}"),
        };
        if let Some(v) = pick {
            // (The instruction, next on the agenda, runs again.)
            let DamageAsk { answer, mut picks, .. } = *a;
            picks.push(v);
            self.ad.picks = picks;
            self.ad.read = 0;
            self.answer = answer;
            return;
        }
        let (p, page, step) = (a.player, a.page, a.step);
        match a.question.clone() {
            DamageQuestion::Which { options } => {
                let items: Vec<(u32, Choice)> = (0..options.len() as u32).map(|k| (k, Choice::Item(k))).collect();
                let ranges = [PagedRange::new(act::NUMBER, act::NUMBER_N, &items)];
                self.ask_paged_ranges(Task::DamageChoice(a), page, p, DecisionKind::ChooseReplacement, &ranges, Vec::new());
            }
            DamageQuestion::Share { lo, hi, .. } => self.ask_amount(Task::DamageChoice(a), step, p, DecisionKind::DivideDamage, lo, hi),
        }
    }

    /// The next answer to a damage choice of the running instruction; without
    /// one, the question is left for `damage_question`.
    fn damage_pick(&mut self, p: PlayerId, question: DamageQuestion, state: &Settling) -> Option<u64> {
        if let Some(&v) = self.ad.picks.get(self.ad.read as usize) {
            self.ad.read += 1;
            return Some(v);
        }
        assert!(self.ad.catching, "a choice about damage outside an instruction that can be run again (ENGINE.md 290.4)");
        self.ad.question = Some(Box::new((p, question, state.clone())));
        None
    }

    /// Is damage from `src` to `to` prevented by a static or continuous effect
    /// the engine had before (protection, CR 702.16e, j; "prevent all combat
    /// damage that would be dealt to / by", 615.1a)?
    fn damage_all_prevented(&self, src: &DamageSource, to: Target) -> bool {
        if self.combat_damage_now && !self.effects.is_empty() && self.combat_damage_prevented(src) {
            return true;
        }
        match to {
            Target::Player(p) => self.player_protected(p),
            Target::Obj(r) => {
                self.protected_from(r.idx, src) || self.combat_damage_now && !self.effects.is_empty() && self.flags_of(r.idx).prevent_combat_damage_to
            }
            Target::Stack(_) => false,
        }
    }

    /// Can it be prevented at all (CR 615.12)?
    fn damage_preventable(&self, src: &DamageSource) -> bool {
        !(self.combat_damage_now && self.combat_unpreventable(src.controller))
    }

    /// Can `to` be dealt damage now (CR 120.1, 614.9)?
    fn damageable(&self, to: Target) -> bool {
        match to {
            Target::Player(_) => true,
            Target::Obj(r) => {
                self.live(r)
                    && self.objs[r.idx.i()].zone == Zone::Battlefield
                    && (self.is_creature(r.idx) || self.is_type(r.idx, crate::db::types::PLANESWALKER))
            }
            Target::Stack(_) => false,
        }
    }

    /// Who orders the effects on damage to `to` (CR 616.1).
    fn prevention_chooser(&self, to: Target) -> PlayerId {
        match to {
            Target::Player(p) => p,
            Target::Obj(r) => self.objs[r.idx.i()].controller,
            Target::Stack(_) => unreachable!("damage to an ability"),
        }
    }

    /// The hits of `s` that effect `m` could apply to now (CR 614.5: not to one
    /// it was applied to; 609.7b: the source's qualities as it would deal the
    /// damage), in order; none if it would do nothing.
    fn modifiable(&self, s: &Settling, m: Modifier) -> Vec<usize> {
        let pick = |f: &dyn Fn(&Hit) -> bool| -> Vec<usize> {
            s.hits.iter().enumerate().filter(|(_, h)| h.n > 0 && !h.applied.contains(&m) && f(h)).map(|x| x.0).collect()
        };
        match m {
            Modifier::Prevented(to) => pick(&|h| h.to == to && self.damage_preventable(&h.src) && self.damage_all_prevented(&h.src, to)),
            Modifier::Counters(r) => {
                let Some(k) = self.abilities(r.idx).ad.counter_shield else { return Vec::new() };
                if self.counters_on(r.idx, k) == 0 {
                    return Vec::new();
                }
                // (Damage that can't be prevented still removes counters: the
                // ruling, CR 615.12.)
                pick(&|h| h.to == Target::Obj(r))
            }
            Modifier::Guard(r) => {
                let Some(untapped) = self.abilities(r.idx).ad.guards else { return Vec::new() };
                let o = &self.objs[r.idx.i()];
                if untapped && o.tapped || !self.damageable(Target::Obj(r)) {
                    return Vec::new();
                }
                pick(&|h| h.to == Target::Player(o.controller) && h.src.obj.is_some_and(|x| self.unblocked_creature(x)))
            }
            Modifier::Shield(i) => {
                let sh = &s.shields[i as usize];
                match sh.kind {
                    ShieldKind::PreventNext { n } if n > 0 => pick(&|h| h.to == sh.to && self.damage_preventable(&h.src)),
                    ShieldKind::RedirectNextToOwner { n } if n > 0 => pick(&|h| h.to == sh.to),
                    ShieldKind::PreventNext { .. } | ShieldKind::RedirectNextToOwner { .. } => Vec::new(),
                    ShieldKind::PreventNextTime { src, color, .. } => {
                        pick(&|h| h.to == sh.to && h.src.obj == Some(src) && color.is_none_or(|c| h.src.colors & (1 << c) != 0) && self.damage_preventable(&h.src))
                    }
                    ShieldKind::PreventAllBut { src, left } => {
                        if !self.combat_damage_now || !self.unblocked_creature(src) {
                            return Vec::new();
                        }
                        let v = pick(&|h| h.to == sh.to && h.src.obj == Some(src) && self.damage_preventable(&h.src));
                        // (At most `left`: it prevents nothing and isn't used
                        // up, CR 609.7b.)
                        if v.iter().map(|&i| s.hits[i].n).sum::<Wide>() <= left as Wide {
                            return Vec::new();
                        }
                        v
                    }
                    ShieldKind::RedirectNextTime { src } => pick(&|h| h.to == sh.to && h.src.obj == Some(src)),
                }
            }
        }
    }

    /// The effects player `p` may apply next to the damage being settled (CR
    /// 616.1), the same ones once.
    fn modifiers_for(&self, s: &Settling, p: PlayerId) -> Vec<Modifier> {
        let mut to: Vec<Target> = Vec::new();
        for h in s.hits.iter().filter(|h| h.n > 0 && self.prevention_chooser(h.to) == p) {
            if !to.contains(&h.to) {
                to.push(h.to);
            }
        }
        let mut all: Vec<Modifier> = Vec::new();
        for &t in &to {
            all.push(Modifier::Prevented(t));
            if let Target::Obj(r) = t {
                all.push(Modifier::Counters(r));
            }
            if t == Target::Player(p) && self.db.ad.guards {
                all.extend(self.permanents_of(p).map(|c| Modifier::Guard(self.obj_ref(c))));
            }
        }
        all.extend(s.shields.iter().enumerate().filter(|(_, x)| to.contains(&x.to)).map(|(i, _)| Modifier::Shield(i as u32)));
        let mut out: Vec<(Modifier, Vec<usize>)> = Vec::new();
        for m in all {
            let hits = self.modifiable(s, m);
            let same = |x: &(Modifier, Vec<usize>)| {
                matches!((x.0, m), (Modifier::Shield(a), Modifier::Shield(b)) if s.shields[a as usize] == s.shields[b as usize]) && x.1 == hits
            };
            if !hits.is_empty() && !out.iter().any(same) {
                out.push((m, hits));
            }
        }
        out.into_iter().map(|x| x.0).collect()
    }

    /// How much of each of the damage amounts `hits` (places in `s.hits`)
    /// effect `m` applies to when it applies to `most` damage in all (CR
    /// 615.7: `p` chooses which). `None`: not chosen yet.
    fn damage_shares(&mut self, p: PlayerId, s: &Settling, m: Modifier, hits: &[usize], most: Wide) -> Option<Vec<Wide>> {
        let mut rest: Wide = hits.iter().map(|&i| s.hits[i].n).sum();
        let mut left = most.min(rest);
        let mut out = Vec::with_capacity(hits.len());
        for &i in hits {
            let n = s.hits[i].n;
            rest -= n;
            let (lo, hi) = ((left - rest).max(0), n.min(left));
            let k = if lo == hi {
                lo
            } else {
                let (lo, hi) = (lo as u64, hi as u64);
                self.damage_pick(p, DamageQuestion::Share { by: m, hit: i as u32, lo, hi }, s)? as Wide
            };
            left -= k;
            out.push(k);
        }
        Some(out)
    }

    /// Apply effect `m` to the damage being settled. `None`: a choice isn't
    /// made yet.
    fn apply_modifier(&mut self, p: PlayerId, s: &mut Settling, m: Modifier) -> Option<()> {
        let hits = self.modifiable(s, m);
        debug_assert!(!hits.is_empty());
        self.note(|g| {
            let what = match m {
                Modifier::Shield(i) => format!("{:?}", s.shields[i as usize].kind),
                Modifier::Prevented(_) => "prevented (protection or all combat damage)".into(),
                Modifier::Counters(r) | Modifier::Guard(r) => g.name(r.idx).to_string(),
            };
            let of: Vec<String> = hits.iter().map(|&i| format!("{} to {}", s.hits[i].n, g.describe_target(s.hits[i].to))).collect();
            format!("damage ({}): {what}", of.join(", "))
        });
        // How much it applies to, and whether that much is then dealt to
        // another recipient.
        let total: Wide = hits.iter().map(|&i| s.hits[i].n).sum();
        let (most, instead) = match m {
            Modifier::Prevented(_) => (total, None),
            Modifier::Counters(r) => {
                let k = self.abilities(r.idx).ad.counter_shield.expect("its ability");
                (self.counters_on(r.idx, k) as Wide, None)
            }
            Modifier::Guard(r) => (total, Some(Target::Obj(r))),
            Modifier::Shield(i) => {
                let sh = s.shields[i as usize];
                match sh.kind {
                    ShieldKind::PreventNext { n } => (n as Wide, None),
                    ShieldKind::PreventNextTime { .. } => (total, None),
                    ShieldKind::PreventAllBut { left, .. } => (total - left as Wide, None),
                    ShieldKind::RedirectNextTime { .. } => (total, Some(Target::Player(sh.controller))),
                    ShieldKind::RedirectNextToOwner { n } => {
                        let Target::Obj(r) = sh.to else { unreachable!("a permanent's shield") };
                        (n as Wide, Some(Target::Player(self.objs[r.idx.i()].owner)))
                    }
                }
            }
        };
        let shares = self.damage_shares(p, s, m, &hits, most)?;
        let sum: Wide = shares.iter().sum();
        for (&i, &k) in hits.iter().zip(&shares) {
            let preventable = self.damage_preventable(&s.hits[i].src);
            s.hits[i].applied.push(m);
            match instead {
                Some(to) => {
                    s.hits[i].n -= k;
                    if k > 0 {
                        let h = Hit { to, n: k, ..s.hits[i].clone() };
                        s.hits.push(h);
                    }
                }
                None if preventable => s.hits[i].n -= k,
                None => {}
            }
        }
        match m {
            Modifier::Prevented(_) | Modifier::Guard(_) => {}
            Modifier::Counters(r) => {
                let k = self.abilities(r.idx).ad.counter_shield.expect("its ability");
                let n = self.exact_count(sum, "counters to remove");
                self.remove_counters(r.idx, k, n);
                s.removed.push((r, n));
            }
            Modifier::Shield(i) => {
                let gainer = s.shields[i as usize].controller;
                match &mut s.shields[i as usize].kind {
                    ShieldKind::PreventNext { n } | ShieldKind::RedirectNextToOwner { n } => *n -= sum as u64,
                    ShieldKind::PreventAllBut { left, .. } => {
                        // (What is dealt of it is the `left`: more damage of
                        // the same event has none to spare.)
                        *left = 0;
                        s.used.push(i);
                    }
                    ShieldKind::RedirectNextTime { .. } => s.used.push(i),
                    ShieldKind::PreventNextTime { gain, .. } => {
                        s.used.push(i);
                        if *gain {
                            let n = self.exact(sum, "damage prevented");
                            s.gains.push((gainer, n));
                        }
                    }
                }
            }
        }
        // (A hit all prevented or redirected is none: its place isn't used
        // again, every later question names the hits left.)
        s.hits.retain(|h| h.n > 0);
        Some(())
    }

    /// The damage of one event (each: the source, the recipient, the amount)
    /// with every prevention and redirection effect applied (CR 120.4b): the
    /// affected object's controller or affected player chooses one at a time
    /// (616.1; both players': the active player first, 101.4), each once to a
    /// hit (614.5), until none applies. `None`: a choice is needed first (the
    /// instruction runs again with its answer; what it does now is undone).
    /// Without any such effect the damage is as given, dealt one after another
    /// with the effects [`Game::deal_damage_now`] applies by itself.
    pub(crate) fn settle_damage(&mut self, list: Vec<(DamageSource, Target, Wide)>) -> Option<Settled> {
        let hits = list.into_iter().enumerate().map(|(i, (src, to, n))| Hit { src, to, n, from: i as u32, applied: Vec::new() });
        if !self.damage_modified() {
            return Some(Settled { hits: hits.collect(), live: false });
        }
        // (A second question of the instruction can't come before the first is
        // answered.)
        if self.ad.question.is_some() {
            return None;
        }
        let mut s = Settling { hits: hits.filter(|h| h.n > 0 && self.damageable(h.to)).collect(), shields: self.ad.shields.clone(), ..Default::default() };
        loop {
            let ap = self.turn.active;
            let Some((p, options)) = [ap, opp(ap)].into_iter().map(|p| (p, self.modifiers_for(&s, p))).find(|x| !x.1.is_empty()) else { break };
            let k = if options.len() == 1 { 0 } else { self.damage_pick(p, DamageQuestion::Which { options: options.clone() }, &s)? };
            self.apply_modifier(p, &mut s, options[k as usize])?;
        }
        let mut i = 0;
        s.shields.retain(|x| {
            let used = s.used.contains(&i);
            i += 1;
            !used && !matches!(x.kind, ShieldKind::PreventNext { n: 0 } | ShieldKind::RedirectNextToOwner { n: 0 })
        });
        self.ad.shields = s.shields;
        self.ad.gains.extend(s.gains);
        // One source's damage to one recipient is dealt as one.
        let mut hits: Vec<Hit> = Vec::with_capacity(s.hits.len());
        for h in s.hits {
            match hits.iter_mut().find(|x| x.src == h.src && x.to == h.to && (self.combat_damage_now || x.from == h.from)) {
                Some(x) => x.n += h.n,
                None => hits.push(h),
            }
        }
        Some(Settled { hits, live: true })
    }

    /// Deal settled damage that isn't combat damage (CR 120.3), then what the
    /// effects that prevented some of it do next (615.5). What was dealt, in
    /// order. The events of one damage event are one for each recipient and
    /// one for each source, for all of it.
    pub(crate) fn deal_settled(&mut self, s: Settled) -> Vec<Dealt> {
        use crate::db::EventKind;
        use crate::triggers::{Event, Subj};
        let mut out = Vec::with_capacity(s.hits.len());
        self.ad.batch = s.live;
        let mut to: Vec<(Target, Wide)> = Vec::new();
        let mut by: Vec<(ObjRef, Target, Wide)> = Vec::new();
        for h in s.hits {
            let n = self.deal_damage_now(h.src, h.to, h.n);
            if n == 0 {
                continue;
            }
            out.push(Dealt { from: h.from, to: h.to, n });
            match to.iter_mut().find(|x| x.0 == h.to) {
                Some(x) => x.1 += n as Wide,
                None => to.push((h.to, n as Wide)),
            }
            if let Some(o) = h.src.obj {
                match by.iter_mut().find(|x| x.0 == o && x.1 == h.to) {
                    Some(x) => x.2 += n as Wide,
                    None => by.push((o, h.to, n as Wide)),
                }
            }
        }
        self.ad.batch = false;
        if !s.live {
            return out;
        }
        for (t, n) in to {
            let amount = self.exact_count(n, "damage dealt to one recipient");
            match t {
                Target::Player(p) if self.db.aa.player_damage => {
                    self.event(Event { kind: EventKind::PlayerDealtDamage, a: Subj::Player(p), b: Subj::None, amount });
                }
                Target::Obj(r) => {
                    let mut ev = Event::obj(EventKind::DealtDamage, r);
                    ev.amount = amount;
                    self.event(ev);
                }
                _ => {}
            }
        }
        let mut sources: Vec<ObjRef> = Vec::new();
        for x in &by {
            if !sources.contains(&x.0) {
                sources.push(x.0);
            }
        }
        for o in sources {
            let n: Wide = by.iter().filter(|x| x.0 == o).map(|x| x.2).sum();
            let amount = self.exact_count(n, "damage dealt by one source");
            self.event(Event { kind: EventKind::DealsDamage, a: Subj::Obj(o), b: Subj::None, amount });
        }
        for (o, t, n) in by {
            if let Target::Player(p) = t {
                let n = self.exact(n, "damage dealt to one player by one source");
                self.dealt_to_player(o, p, n);
            }
        }
        self.after_prevention();
        out
    }

    /// "You gain life equal to the damage prevented this way": right after the
    /// damage event (CR 615.5), each effect's on its own.
    pub(crate) fn after_prevention(&mut self) {
        for (p, n) in std::mem::take(&mut self.ad.gains) {
            self.gain_life(p, n);
        }
    }

    /// Deal the damage of one event that isn't combat damage (CR 120.3,
    /// 120.4); what was dealt, to whom.
    pub(crate) fn deal_damage_batch(&mut self, list: Vec<(DamageSource, Target, Wide)>) -> Vec<Dealt> {
        match self.settle_damage(list) {
            Some(s) => self.deal_settled(s),
            None => Vec::new(),
        }
    }

    /// One source deals `n` damage to each of `to` at once.
    pub(crate) fn deal_damage_each(&mut self, src: DamageSource, to: impl IntoIterator<Item = Target>, n: impl Into<Wide>) -> Vec<Dealt> {
        let n = n.into();
        self.deal_damage_batch(to.into_iter().map(|t| (src, t, n)).collect())
    }

    /// One source deals damage to one recipient: the damage dealt in all (to
    /// whomever it was redirected to).
    pub(crate) fn deal_damage(&mut self, src: DamageSource, t: Target, amount: impl Into<Wide>) -> i64 {
        // (The usual case: nothing can modify it.)
        if !self.damage_modified() {
            return self.deal_damage_now(src, t, amount);
        }
        let n: Wide = self.deal_damage_batch(vec![(src, t, amount.into())]).iter().map(|x| x.n as Wide).sum();
        self.exact(n, "damage")
    }

    // ---- a permission to prevent more (CR 116.2c) --------------------------------

    /// The permissions `p` can use now, in order.
    pub(crate) fn may_prevent_now(&self, p: PlayerId, classes: &[crate::pay::Class]) -> Vec<MayPrevent> {
        self.ad
            .may_prevent
            .iter()
            .copied()
            .filter(|m| m.player == p && self.can_pay_without(p, &m.cost, classes, &Default::default(), None))
            .collect()
    }

    /// `Task::PayToPrevent`: which of several permissions `p` uses (`NUMBER` +
    /// k, the k-th it can pay for), its cost, then the shield (a special
    /// action: no stack).
    pub(crate) fn pay_to_prevent(&mut self, p: PlayerId, page: Page) {
        let now = self.may_prevent_now(p, &self.mana_classes(p, None));
        let k = match self.answer.take() {
            Some(Choice::Page(page)) => {
                self.agenda.push(Task::PayToPrevent { p, page });
                return;
            }
            Some(Choice::Item(k)) => k as usize,
            Some(other) => unreachable!("permission answer {other:?}"),
            None if now.len() == 1 => 0,
            None => {
                let items: Vec<(u32, Choice)> = (0..now.len() as u32).map(|k| (k, Choice::Item(k))).collect();
                let ranges = [PagedRange::new(act::NUMBER, act::NUMBER_N, &items)];
                self.ask_paged_ranges(Task::PayToPrevent { p, page }, page, p, DecisionKind::ChooseMode, &ranges, Vec::new());
                return;
            }
        };
        let m = now[k];
        self.note(|g| format!("P{p} pays {} to prevent damage to {}", m.cost, g.describe_target(m.to)));
        self.agenda.push(Task::Prevent { to: m.to, n: m.n, p });
        if !m.cost.is_zero() {
            self.agenda.push(Task::PayMana(Box::new(crate::pay::PayMana::new(p, m.cost))));
        }
    }

    /// `Task::Prevent`: the shield paid for.
    pub(crate) fn prevent_next(&mut self, to: Target, n: u64, p: PlayerId) {
        self.add_shield(Shield { kind: ShieldKind::PreventNext { n }, to, controller: p });
    }

    // ---- "only its owner may activate this ability" (CR 602.2) ----------------------

    /// The activated abilities `p` may activate now of permanents they own and
    /// another player controls.
    pub(crate) fn owner_activations(&self, p: PlayerId, classes: &[crate::pay::Class], sorcery_ok: bool) -> Vec<(CardIdx, u8)> {
        let locks = self.activation_locks();
        let hash = std::cell::OnceCell::new();
        let mut out = Vec::new();
        for c in self.permanents_of(opp(p)).filter(|&c| self.objs[c.i()].owner == p) {
            if !self.abilities(c).activated.iter().any(|a| a.owner_only()) {
                continue;
            }
            for i in self.permanent_activations(p, c, classes, sorcery_ok, locks, &hash) {
                if self.abilities(c).activated.get(i as usize).is_some_and(|a| a.owner_only()) {
                    out.push((c, i));
                }
            }
        }
        out
    }

    // ---- life (CR 119, 704.5a) --------------------------------------------------------

    /// Does a permanent of `p`'s say they don't lose for having 0 or less life?
    pub(crate) fn survives_no_life(&self, p: PlayerId) -> bool {
        self.db.ad.no_life_is_no_loss && self.permanents_of(p).any(|c| self.abilities(c).ad.no_life_is_no_loss)
    }

    /// "If you would gain life, draw that many cards instead" (CR 614.1a): one
    /// effect replaces the gain, then there is none for another to replace.
    pub(crate) fn life_gain_drawn(&mut self, p: PlayerId, n: Wide) -> bool {
        if !self.db.ad.draws_instead_of_life || !self.permanents_of(p).any(|c| self.abilities(c).ad.draws_instead_of_life) {
            return false;
        }
        self.note(|_| format!("P{p} draws {n} instead of gaining life"));
        let n = self.exact_u32(n, "cards to draw");
        self.draw_cards(p, n);
        true
    }

    /// "Sacrifice that many nontoken permanents. If you can't, you lose the
    /// game": all at once (the ruling). As many as there are when there are too
    /// few (CR 609.3). Chosen one at a time in increasing slot order (each set
    /// once).
    fn sacrifice_that_many_or_lose(&mut self, f: &mut Frame) -> Flow {
        let p = f.controller;
        if let Some(a) = self.answer.take() {
            let Choice::Card(c) = a else { unreachable!("sacrifice answer {a:?}") };
            f.picked.push(c);
        }
        let mine: Vec<CardIdx> = self.permanents_of(p).filter(|&c| !self.is_token(c)).collect();
        let n = f.ev.amount;
        if n < mine.len() as u64 {
            let after = f.picked.last().map_or(0, |c| mine.iter().position(|x| x == c).expect("a permanent picked") + 1);
            let need = n as usize - f.picked.len();
            if mine.len() - after > need && need > 0 {
                let opts = mine[after..=mine.len() - need].iter().map(|&c| Opt { action: self.perm_action(p, c), choice: Choice::Card(c) }).collect();
                self.ask(Task::Run(f.clone()), p, DecisionKind::ChoosePermanent, opts);
                return Flow::Suspend;
            }
            // (The last ones all taken: no choice left.)
            f.picked.extend_from_slice(&mine[mine.len() - need..]);
        } else {
            f.picked = mine.clone();
        }
        self.begin_batch();
        for c in std::mem::take(&mut f.picked) {
            self.sacrifice(c);
        }
        self.end_batch();
        if n > mine.len() as u64 {
            self.note(|_| format!("P{p} can't sacrifice {n} nontoken permanents: loses the game"));
            self.players[p as usize].lost = true;
            self.end_game(Some(opp(p)), crate::game::EndReason::Effect);
        }
        Flow::Next
    }

    // ---- skipped draws (CR 614.10, 121.6) ----------------------------------------------

    /// May `p` skip the card they would draw now?
    pub(crate) fn may_skip_draw(&self, p: PlayerId) -> bool {
        self.db.ad.skips_draws
            && self.turn.number > 0
            && self.turn.step == Step::Draw
            && self.turn.active == p
            && !self.draw_disallowed(p)
            && self.permanents_of(p).any(|c| self.abilities(c).ad.skips_draws.is_some())
    }

    /// Queue the question about `p`'s next draw, then the `left` draws of its
    /// instruction and, `step`, the draw step's beginning event (CR 121.6b, as
    /// `queue_dredge`).
    pub(crate) fn queue_skip_draw(&mut self, p: PlayerId, left: u32, step: bool) {
        if left > 0 || step {
            self.agenda.push(Task::DrawRest { p, n: left, ev: self.ev_seq, step });
        }
        self.agenda.push(Task::SkipDraw { p, ev: self.ev_seq });
    }

    /// `Task::SkipDraw`: `MY_PERM` = skip the draw with that permanent's
    /// effect (of several same ones, the first's); `PASS` = draw the card.
    pub(crate) fn skip_draw(&mut self, p: PlayerId, ev: u32) {
        match self.answer.take() {
            Some(Choice::Card(c)) => {
                let by = self.abilities(c).ad.skips_draws.clone().expect("its ability");
                self.note(|g| format!("P{p} skips a draw ({})", g.name(c)));
                let x = NoAttack { player: p, by };
                // (A second same effect adds nothing: the ruling.)
                if !self.ad.no_attack.contains(&x) {
                    self.ad.no_attack.push(x);
                }
            }
            Some(Choice::Pass) => {
                let saved = std::mem::replace(&mut self.ev_seq, ev);
                let miracle = self.draw(p);
                assert!(miracle.is_none(), "no miracle beside a skipped draw (AdDb::check)");
                self.ev_seq = saved;
            }
            Some(other) => unreachable!("skipped draw answer {other:?}"),
            None => {
                let mut opts = vec![Opt { action: act::PASS, choice: Choice::Pass }];
                let mut seen: Vec<&Vec<Kw>> = Vec::new();
                for c in self.permanents_of(p) {
                    if let Some(by) = &self.abilities(c).ad.skips_draws {
                        if !seen.contains(&by) {
                            opts.push(Opt { action: self.perm_action(p, c), choice: Choice::Card(c) });
                            seen.push(by);
                        }
                    }
                }
                self.ask(Task::SkipDraw { p, ev }, p, DecisionKind::ChoosePermanent, opts);
            }
        }
    }

    /// Is creature `c` kept from attacking player `p` ("you can't be attacked
    /// except by creatures with ...", CR 508.1c)?
    pub(crate) fn cant_attack_player(&self, c: CardIdx, p: PlayerId) -> bool {
        self.ad.no_attack.iter().any(|x| x.player == p && !x.by.iter().any(|&k| self.has_kw(c, k)))
    }
}
