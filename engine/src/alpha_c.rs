//! Limited Edition Alpha, lane C (ENGINE.md 290.3): the rules its artifacts,
//! triggered and taxing enchantments, X spells and other spells need. Named
//! after the rules actions, each citing its rule; never after a card.
//!
//! * "Players can't untap more than n <permanents> during their untap steps"
//!   (CR 502.3): [`AcDef::untap_limits`]; the active player determines which
//!   permanents untap ([`Game::untap_step`], `Task::ChooseUntaps`).
//! * "Players skip their untap steps" (CR 614.10): [`AcDef::skips_untap`]
//!   ([`Game::untap_step_skipped`]).
//! * "Cast this spell only before the combat damage step" (CR 506.7):
//!   [`AcDef::cast_before_combat_damage`], [`AcState::combat_damage_point`].
//! * "Activated abilities of <permanents> cost {n} more to activate" (CR
//!   601.2f, 602.2b): [`AcDef::ability_tax`] ([`Game::activation_tax`]).
//! * "The damage dealt to you this turn": [`AcState::damage_taken`]; "the
//!   number of untapped lands that player controlled at the beginning of this
//!   turn": [`AcState::turn_untapped_lands`].
//! * "It can't be regenerated this turn" (CR 701.19c): [`AcState::no_regen`].

use crate::db::Filter;
use crate::game::{Game, Step};
use crate::ids::{CardIdx, ObjRef, PlayerId, Target, Zone};
use crate::program::{Amount, Who};
use crate::resolve::{Flow, Frame};

/// "Players can't untap more than `n` <permanents matching it> during their
/// untap steps" (CR 502.3); `while_untapped`: "as long as this is untapped".
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct UntapLimit {
    pub filter: Filter,
    pub n: u8,
    pub while_untapped: bool,
}

/// The printing facts of lane C's cards (`CardDef::ac`).
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct AcDef {
    pub untap_limits: Vec<UntapLimit>,
    /// "Players skip their untap steps" (CR 614.10).
    pub skips_untap: bool,
    /// "As this enters, choose an opponent" (CR 614.12a; `Obj::chosen_player`).
    pub chooses_opponent: bool,
    /// "Cast this spell only before the combat damage step" (CR 506.7).
    pub cast_before_combat_damage: bool,
    /// "Activated abilities of <permanents> cost {n} more to activate" (CR
    /// 602.2b, 601.2f).
    pub ability_tax: Vec<(Filter, u8)>,
    /// A spell with a target "with mana value X" (CR 601.2b-c: X is announced
    /// before its targets are chosen; set from the lowered spell).
    pub mv_is_x: bool,
    /// A spell that reads the mana value of the permanent sacrificed for its
    /// cost (CR 608.2h; set from the lowered spell).
    pub cost_mv: bool,
}

impl AcDef {
    /// The facts of the lowered spell (`mv_is_x`, `cost_mv`).
    pub(crate) fn of_spell(&mut self, ab: &crate::db::AbilityDef) {
        use crate::program::{Ext, Op};
        self.mv_is_x = ab.targets.iter().any(|t| matches!(&t.filter, Filter::Spell(f) if **f == Filter::MvIsX));
        self.cost_mv = ab.program.iter().any(|op| matches!(op, Op::Ext(Ext::AlphaC(AC::AddManaOf { n: Amount::CostMvPlus(_), .. }))));
    }
}

/// Which of lane C's rules some definition of the table has (`CardDb::ac`):
/// the hot paths look only then.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct AcDb {
    pub untap_limits: bool,
    pub skips_untap: bool,
    pub cast_before_combat_damage: bool,
    pub ability_tax: bool,
    /// An ability reads the damage dealt to a player this turn.
    pub damage_taken: bool,
    /// An ability reads the lands that were untapped as the turn began.
    pub turn_untapped_lands: bool,
    /// An intervening "if" reads whether the ability's source is tapped.
    pub source_tapped: bool,
    /// A spell targets a spell "with mana value X".
    pub mv_is_x: bool,
}

impl AcDb {
    pub(crate) fn of(defs: &[crate::db::CardDef]) -> AcDb {
        use crate::program::{Ext, Op};
        let has = |f: &dyn Fn(&Op) -> bool| {
            defs.iter().any(|d| {
                let of = |ab: &crate::db::AbilityDef| ab.program.iter().any(f) || ab.modes.as_ref().is_some_and(|m| m.list.iter().any(|x| x.program.iter().any(f)));
                d.spell.as_ref().is_some_and(of)
                    || d.triggers.iter().any(|t| of(&t.ability))
                    || d.activated.iter().any(|a| matches!(&a.effect, crate::db::ActEffect::Stack(ab) if of(ab)))
            })
        };
        AcDb {
            untap_limits: defs.iter().any(|d| !d.ac.untap_limits.is_empty()),
            skips_untap: defs.iter().any(|d| d.ac.skips_untap),
            cast_before_combat_damage: defs.iter().any(|d| d.ac.cast_before_combat_damage),
            ability_tax: defs.iter().any(|d| !d.ac.ability_tax.is_empty()),
            mv_is_x: defs.iter().any(|d| d.ac.mv_is_x),
            damage_taken: has(&|op| matches!(op, Op::Ext(Ext::AlphaC(AC::RememberDamageTaken)))),
            turn_untapped_lands: has(&|op| matches!(op, Op::Ext(Ext::AlphaC(AC::DamageEventPlayerTurnLands)))),
            source_tapped: has(&|op| matches!(op, Op::Ext(Ext::JumpUnlessSource { filter, .. }) if tapped_filter(filter).is_some())),
        }
    }
}

/// Is the filter exactly "tapped" (`Some(true)`) or "untapped" (`Some(false)`)?
fn tapped_filter(f: &Filter) -> Option<bool> {
    match f {
        Filter::Tapped => Some(true),
        Filter::Not(a) if **a == Filter::Tapped => Some(false),
        _ => None,
    }
}

/// The game state lane C's rules keep (`Game::ac`), each kept only in a game
/// whose table has a card that reads it (`AcDb`).
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct AcState {
    /// The damage dealt to each player this turn.
    pub damage_taken: [i64; 2],
    /// The untapped lands the active player controlled as the turn began:
    /// kept until the upkeep's triggers take it (`EventAmount`).
    pub turn_untapped_lands: u32,
    /// The combat damage point of the turn's first combat phase is past (CR
    /// 506.7d-e: its combat damage step began, or its declare attackers step
    /// ended with no attackers).
    pub combat_damage_point: bool,
    /// The objects that can't be regenerated this turn (CR 701.19c).
    pub no_regen: Vec<ObjRef>,
}

impl AcState {
    pub(crate) fn is_default(&self) -> bool {
        self.damage_taken == [0, 0] && self.turn_untapped_lands == 0 && !self.combat_damage_point && self.no_regen.is_empty()
    }
}

/// Lane C's instructions (`Ext::AlphaC`).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum AC {
    /// Remember "the number of cards in that player's hand minus n" (the
    /// event's player; less than zero: zero, CR 107.1b).
    RememberEventPlayersHandMinus(u8),
    /// Remember "the number of <permanents> that player controls".
    RememberEventPlayersPermanents(Filter),
    /// "Deals X damage to that player, where X is the number of untapped
    /// lands they controlled at the beginning of this turn" (the upkeep
    /// event's amount).
    DamageEventPlayerTurnLands,
    /// "Deals n damage to that <permanent>'s controller": the event's
    /// object's controller now, or as it last existed on the battlefield (CR
    /// 608.2h).
    DamageEventObjController { amount: Amount },
    /// "Deals n damage to each <creature> and each player" (one event).
    DamageEachAndPlayers { amount: Amount, filter: Filter },
    /// "Deals n damage to <target> and m damage to you" (one event).
    DamageTargetAndYou { amount: Amount, tgt: u8, you: Amount },
    /// "Deals n damage to any target. If it's a creature, it can't be
    /// regenerated this turn, and if it would die this turn, exile it
    /// instead" (CR 701.19c, 614.1a).
    DamageNoRegenerationExileIfDies { amount: Amount, tgt: u8 },
    /// Remember the damage dealt to you this turn.
    RememberDamageTaken,
    /// "Tap all <permanents> target player controls."
    TapAllOf { who: Who, filter: Filter },
    /// "That player loses all unspent mana" (CR 106.4).
    LoseUnspentMana { who: Who },
    /// "Add an amount of <mana of one type> equal to ..." (the pool's type).
    AddManaOf { ty: u8, n: Amount },
    /// "Destroy <targets>", remembering them: how many of them were put into
    /// a graveyard this way is `RememberPutIntoGraveyard`'s.
    DestroyTargets { tgt: u8 },
    RememberPutIntoGraveyard,
    /// "Target creature gets +X/+0 until end of turn, where X is its power"
    /// (its power as the effect applies; negative: zero, CR 107.1b).
    GetsPlusItsPower { tgt: u8 },
    /// "Destroy that creature if it attacked this turn" (the event's object:
    /// the same object on the battlefield, CR 400.7, a creature still or
    /// not).
    DestroyEventObjIfAttacked,
}

impl AC {
    /// Does the op read its triggered ability's event?
    pub fn uses_event(&self) -> bool {
        match self {
            AC::RememberEventPlayersHandMinus(_) | AC::RememberEventPlayersPermanents(_) | AC::DamageEventPlayerTurnLands | AC::DamageEventObjController { .. } | AC::DestroyEventObjIfAttacked => true,
            AC::TapAllOf { who, .. } | AC::LoseUnspentMana { who } => *who == Who::EventPlayer,
            AC::DamageEachAndPlayers { .. }
            | AC::DamageTargetAndYou { .. }
            | AC::DamageNoRegenerationExileIfDies { .. }
            | AC::RememberDamageTaken
            | AC::AddManaOf { .. }
            | AC::DestroyTargets { .. }
            | AC::RememberPutIntoGraveyard
            | AC::GetsPlusItsPower { .. } => false,
        }
    }

}

/// Does a card's program read the last known controller of the event's object?
pub(crate) fn reads_lki_controller(d: &crate::db::CardDef) -> bool {
    d.triggers.iter().any(|t| t.ability.program.iter().any(|op| matches!(op, crate::program::Op::Ext(crate::program::Ext::AlphaC(AC::DamageEventObjController { .. })))))
}

impl Game {
    pub(crate) fn exec_alpha_c(&mut self, f: &mut Frame, op: &AC) -> Flow {
        match op {
            AC::RememberEventPlayersHandMinus(n) => {
                f.x = f.ev.player.map_or(0, |p| self.players[p as usize].hand.len() as i64 - *n as i64).max(0);
            }
            AC::RememberEventPlayersPermanents(filter) => {
                let ctx = crate::cast::Ctx { controller: f.controller, source: Some(f.source) };
                f.x = f.ev.player.map_or(0, |p| self.permanents_of(p).filter(|&c| self.card_matches(filter, c, &ctx)).count() as i64);
            }
            AC::DamageEventPlayerTurnLands => {
                if let Some(p) = f.ev.player {
                    let src = self.frame_damage_source(f);
                    self.deal_damage(src, Target::Player(p), f.ev.amount);
                }
            }
            AC::DamageEventObjController { amount } => {
                let p = match f.ev.obj {
                    Some(r) if self.live(r) && self.objs[r.idx.i()].zone == Zone::Battlefield => Some(self.objs[r.idx.i()].controller),
                    // (`CardDb::watch_lki_controller` keeps it.)
                    Some(r) => self.lki_toughness.iter().rev().find(|x| x.0 == r).map(|x| x.2),
                    None => None,
                };
                if let Some(p) = p {
                    let n = self.amount(f, *amount);
                    let src = self.frame_damage_source(f);
                    self.deal_damage(src, Target::Player(p), n);
                }
            }
            AC::DamageEachAndPlayers { amount, filter } => {
                let n = self.amount(f, *amount);
                let src = self.frame_damage_source(f);
                let ctx = crate::cast::Ctx { controller: f.controller, source: Some(f.source) };
                let all: Vec<CardIdx> = self.battlefield.iter().copied().filter(|&c| self.card_matches(filter, c, &ctx)).collect();
                for c in all {
                    let t = Target::Obj(self.obj_ref(c));
                    self.deal_damage(src, t, n);
                }
                let ap = self.turn.active;
                for p in [ap, crate::ids::opp(ap)] {
                    self.deal_damage(src, Target::Player(p), n);
                }
            }
            AC::DamageTargetAndYou { amount, tgt, you } => {
                let (n, m) = (self.amount(f, *amount), self.amount(f, *you));
                let src = self.frame_damage_source(f);
                for t in self.targets_of(f, *tgt) {
                    self.deal_damage(src, t, n);
                }
                self.deal_damage(src, Target::Player(f.controller), m);
            }
            AC::DamageNoRegenerationExileIfDies { amount, tgt } => {
                let n = self.amount(f, *amount);
                let src = self.frame_damage_source(f);
                for t in self.targets_of(f, *tgt) {
                    self.deal_damage(src, t, n);
                    // (Whether the damage was dealt or not: the ruling.)
                    if let Target::Obj(r) = t {
                        if self.live(r) && self.objs[r.idx.i()].zone == Zone::Battlefield && self.is_creature(r.idx) {
                            if !self.ac.no_regen.contains(&r) {
                                self.ac.no_regen.push(r);
                            }
                            self.add_effect(crate::layers::Affected::Obj(r), crate::db::Mod::ExileIfDies, crate::layers::Until::EndOfTurn, f.controller);
                        }
                    }
                }
            }
            AC::RememberDamageTaken => f.x = self.ac.damage_taken[f.controller as usize],
            AC::TapAllOf { who, filter } => {
                if let Some(p) = self.who(f, *who) {
                    let ctx = crate::cast::Ctx { controller: f.controller, source: Some(f.source) };
                    let all: Vec<CardIdx> = self.permanents_of(p).filter(|&c| self.card_matches(filter, c, &ctx)).collect();
                    for c in all {
                        self.tap(c);
                    }
                }
            }
            AC::LoseUnspentMana { who } => {
                if let Some(p) = self.who(f, *who) {
                    self.lose_unspent_mana(p);
                }
            }
            AC::AddManaOf { ty, n } => {
                // (The pool keeps a `u8` a type: past it the game aborts.)
                let n = self.amount(f, *n).max(0);
                let n = self.exact_u8(n, "mana of one type");
                let mut mana = [0u8; 6];
                mana[*ty as usize] = n;
                self.add_mana(f.controller, &mana);
            }
            AC::DestroyTargets { tgt } => {
                let all: Vec<CardIdx> = self
                    .targets_of(f, *tgt)
                    .into_iter()
                    .filter_map(|t| match t {
                        Target::Obj(o) if self.objs[o.idx.i()].zone == Zone::Battlefield => Some(o.idx),
                        _ => None,
                    })
                    .collect();
                self.destroy_together(&all);
                f.picked = all;
            }
            AC::RememberPutIntoGraveyard => {
                f.x = std::mem::take(&mut f.picked).into_iter().filter(|c| self.objs[c.i()].zone == Zone::Graveyard).count() as i64;
            }
            AC::GetsPlusItsPower { tgt } => {
                for t in self.targets_of(f, *tgt) {
                    if let Target::Obj(r) = t {
                        if self.objs[r.idx.i()].zone == Zone::Battlefield && self.is_creature(r.idx) {
                            let x = self.power(r.idx).max(0);
                            let x = self.exact(x, "a power");
                            self.add_effect(crate::layers::Affected::Obj(r), crate::db::Mod::Pt(x, 0), crate::layers::Until::EndOfTurn, f.controller);
                        }
                    }
                }
            }
            AC::DestroyEventObjIfAttacked => {
                if let Some(r) = f.ev.obj {
                    if self.live(r) && self.objs[r.idx.i()].zone == Zone::Battlefield && self.players.iter().any(|p| p.attacked_with.contains(&r)) {
                        self.destroy(r.idx);
                    }
                }
            }
        }
        Flow::Next
    }

    /// `p` loses all unspent mana (CR 106.4).
    pub(crate) fn lose_unspent_mana(&mut self, p: PlayerId) {
        self.players[p as usize].pool.clear();
        self.pool_restr.retain(|k| k.0 != p);
    }

    /// Destroy these permanents at once (CR 701.8; each one's leave abilities
    /// see the others leave, 603.10a).
    fn destroy_together(&mut self, all: &[CardIdx]) {
        self.begin_batch();
        for &c in all {
            self.destroy(c);
        }
        self.end_batch();
    }

    // ---- the untap step (CR 502, 614.10) ----------------------------------

    /// Does a permanent say "players skip their untap steps" (CR 614.10: the
    /// step, phasing and the day/night check included, doesn't happen)?
    pub(crate) fn untap_step_skipped(&self) -> bool {
        self.db.ac.skips_untap && self.battlefield.iter().any(|&c| self.abilities(c).ac.skips_untap)
    }

    /// The untap step's third part (CR 502.3): the active player determines
    /// which permanents they control will untap, then they untap at once.
    /// Every one untaps but those an effect keeps from untapping; with "players
    /// can't untap more than n <permanents>" effects that some of them exceed,
    /// the player picks one at a time (`picked` so far) a permanent such an
    /// effect limits that can still untap with those picked, until no effect
    /// limits the rest: every largest legal set is reachable (one that could
    /// untap one more permanent isn't legal: nothing keeps that one from
    /// untapping). The limits are read as the step's determination begins.
    pub(crate) fn choose_untaps(&mut self, mut picked: Vec<CardIdx>) {
        use crate::decision::{Choice, DecisionKind, Opt};
        let ap = self.turn.active;
        match self.answer.take() {
            Some(Choice::Card(c)) => picked.push(c),
            Some(other) => unreachable!("untap answer {other:?}"),
            None => {}
        }
        // The limits, each one's permanents among those that could untap.
        let cands: Vec<CardIdx> = self.permanents_of(ap).filter(|&c| self.objs[c.i()].tapped && !self.kept_tapped(c)).collect();
        let mut limits: Vec<(u8, Vec<CardIdx>)> = Vec::new();
        for &s in &self.battlefield {
            for l in &self.abilities(s).ac.untap_limits {
                if l.while_untapped && self.objs[s.i()].tapped {
                    continue;
                }
                let ctx = crate::cast::Ctx { controller: self.objs[s.i()].controller, source: Some(self.obj_ref(s)) };
                let set: Vec<CardIdx> = cands.iter().copied().filter(|&c| self.card_matches(&l.filter, c, &ctx)).collect();
                limits.push((l.n, set));
            }
        }
        // Those that can still untap beside the picked ones.
        let full = |picked: &[CardIdx], c: CardIdx| {
            limits.iter().any(|(n, set)| set.contains(&c) && picked.iter().filter(|x| set.contains(x)).count() >= *n as usize)
        };
        let open: Vec<CardIdx> = cands.iter().copied().filter(|c| !picked.contains(c) && !full(&picked, *c)).collect();
        // The ones some limit can't all allow.
        let contested: Vec<CardIdx> = open
            .iter()
            .copied()
            .filter(|c| {
                limits.iter().any(|(n, set)| {
                    set.contains(c) && open.iter().chain(&picked).filter(|x| set.contains(x)).count() > *n as usize
                })
            })
            .collect();
        if contested.is_empty() {
            let chosen: Vec<CardIdx> = picked.into_iter().chain(open).collect();
            self.untap_all(Some(&chosen));
            return;
        }
        let opts = contested.iter().map(|&c| Opt { action: self.perm_action(ap, c), choice: Choice::Card(c) }).collect();
        self.ask(crate::flow::Task::ChooseUntaps { picked }, ap, DecisionKind::ChoosePermanent, opts);
    }

    /// Does an effect keep permanent `c` from untapping during this untap step
    /// (CR 502.3)?
    pub(crate) fn kept_tapped(&self, c: CardIdx) -> bool {
        // CR 701.39b: an exerted permanent doesn't untap during its
        // controller's next untap step.
        (!self.marks.is_empty() && self.marks.contains(&(self.obj_ref(c), crate::game::Mark::Exerted)))
            || self.abilities(c).no_untap
            || (self.w6.seen & crate::eoe_w6::SEEN_W6_NO_UNTAP != 0 && self.w6_no_untap(c))
            // ("<Permanents> don't untap during their controllers' untap
            // steps", Choke: ENGINE.md 270.3.)
            || self.untap_prevented(c)
    }

    /// The active player's permanents untap (CR 502.3), all that can or the
    /// `chosen` ones; a stun counter is removed instead of untapping (122.1d).
    pub(crate) fn untap_all(&mut self, chosen: Option<&[CardIdx]>) {
        let mine: Vec<CardIdx> = self.permanents_of(self.turn.active).collect();
        // (Determined first, then untapped at once.)
        let up: Vec<CardIdx> = match chosen {
            Some(v) => mine.iter().copied().filter(|c| v.contains(c)).collect(),
            None => mine.iter().copied().filter(|&c| self.objs[c.i()].tapped && !self.kept_tapped(c)).collect(),
        };
        if !self.marks.is_empty() {
            let gone: Vec<(ObjRef, crate::game::Mark)> = mine.iter().map(|&c| (self.obj_ref(c), crate::game::Mark::Exerted)).collect();
            // (One exertion each: CR 701.39b.)
            for m in gone {
                if let Some(i) = self.marks.iter().position(|&x| x == m) {
                    self.marks.remove(i);
                }
            }
        }
        for c in up {
            self.untap(c);
        }
    }

    // ---- facts of the turn --------------------------------------------------

    /// As a turn begins: the turn's facts of lane C (`AcState`).
    pub(crate) fn ac_turn_begins(&mut self) {
        let ap = self.turn.active;
        let lands = if self.db.ac.turn_untapped_lands { self.lands_of(ap).filter(|&c| !self.objs[c.i()].tapped).count() as u32 } else { 0 };
        self.ac.turn_untapped_lands = lands;
        self.ac.damage_taken = [0, 0];
        self.ac.combat_damage_point = false;
    }

    /// "Only before the combat damage step" (CR 506.7): the step `from` ends
    /// and `to` begins.
    pub(crate) fn ac_step_changes(&mut self, from: Step, to: Step) {
        if self.db.ac.cast_before_combat_damage
            && (matches!(to, Step::FirstStrikeDamage | Step::CombatDamage) || from == Step::DeclareAttackers && to == Step::EndCombat)
        {
            self.ac.combat_damage_point = true;
        }
    }

    /// Permanent `old` leaves the battlefield: the abilities waiting or on the
    /// stack whose intervening "if" reads whether their source is tapped
    /// remember it as it last existed there (CR 603.4, 608.2h), in their
    /// event's amount: 1 untapped, 2 tapped (`JumpUnlessSource`).
    pub(crate) fn ac_source_leaves(&mut self, old: ObjRef, tapped: bool) {
        let n = 1 + tapped as u64;
        let db = self.db;
        let reads = |def: crate::ids::DefId, slot: u8| {
            let t = &db.def(def).triggers[slot as usize];
            matches!(t.ability.program.first(), Some(crate::program::Op::Ext(crate::program::Ext::JumpUnlessSource { filter, .. })) if tapped_filter(filter).is_some())
        };
        for w in &mut self.waiting {
            if w.source == old && reads(w.source_def, w.slot) {
                w.ev.amount = n;
            }
        }
        for s in &mut self.stack {
            if let crate::game::StackKind::Ability { ability, source } = s.kind {
                if let crate::db::AbilitySlot::Trigger(i) = ability.slot {
                    if source == old && reads(ability.def, i) {
                        s.ev.amount = n;
                    }
                }
            }
        }
    }

    /// `JumpUnlessSource`'s filter on a source that left the battlefield, if it
    /// reads only whether it was tapped (`ac_source_leaves`).
    pub(crate) fn ac_gone_source_matches(&self, filter: &Filter, f: &Frame) -> Option<bool> {
        let want = tapped_filter(filter)?;
        match f.ev.amount {
            1 => Some(!want),
            2 => Some(want),
            _ => None,
        }
    }

    // ---- "target spell with mana value X" (CR 601.2b-c, 107.3, 202.3) --------

    /// The values of X in `lo..=hi` with which spell `pos` of the stack, one
    /// with a target "with mana value X", has a target (sorted); `None` for
    /// another stack item. X is announced before the targets (CR 601.2b-c).
    pub(crate) fn x_target_values(&self, pos: usize, lo: u64, hi: u64) -> Option<Vec<u64>> {
        use crate::game::StackKind;
        let item = &self.stack[pos];
        let StackKind::Spell { card } = item.kind else { return None };
        let def = self.def_of(card);
        if !def.ac.mv_is_x {
            return None;
        }
        let ab = def.spell.as_ref().expect("its spell ability");
        let (p, src) = (item.controller, Some(self.obj_ref(card)));
        let mut v: Vec<u64> = self
            .stack
            .iter()
            .filter_map(|s| match s.kind {
                StackKind::Spell { card: c } if c != card => Some(self.mana_value_of(c)),
                _ => None,
            })
            .filter(|n| (lo..=hi).contains(n))
            .collect();
        v.sort_unstable();
        v.dedup();
        let mut g = self.clone();
        v.retain(|&x| {
            g.stack[pos].x = x as u32;
            g.targets_available(ab, p, src)
        });
        Some(v)
    }

    /// Can `p` cast `card`, a spell with a target "with mana value X", the way
    /// `from` says: is there an X with a target that can be paid? On a copy
    /// with the spell announced, as `begin_cast` announces it.
    pub(crate) fn x_target_castable(&self, p: PlayerId, card: CardIdx, from: crate::game::CastFrom) -> bool {
        let mut g = self.clone();
        g.pending = None;
        g.answer = None;
        let origin = g.objs[card.i()].zone;
        g.move_card_to_stack(card, p);
        let id = g.new_stack_id();
        let item = crate::game::StackItem::announced(id, card, p, from, origin);
        g.stack.push(item);
        let pos = g.stack.len() - 1;
        g.x_range(pos).and_then(|(lo, hi)| g.x_target_values(pos, lo, hi)).is_some_and(|v| !v.is_empty())
    }

    /// "Activated abilities of <permanents> cost {n} more to activate" (CR
    /// 602.2b, 601.2f): the increase for an ability of `card`, a permanent.
    pub(crate) fn activation_tax(&self, card: CardIdx) -> u64 {
        if !self.db.ac.ability_tax || self.objs[card.i()].zone != Zone::Battlefield {
            return 0;
        }
        self.battlefield
            .iter()
            .flat_map(|&s| self.abilities(s).ac.ability_tax.iter().map(move |t| (s, t)))
            .filter(|(s, (f, _))| {
                let ctx = crate::cast::Ctx { controller: self.objs[s.i()].controller, source: Some(self.obj_ref(*s)) };
                self.card_matches(f, card, &ctx)
            })
            .map(|(_, (_, n))| *n as u64)
            .sum()
    }
}
