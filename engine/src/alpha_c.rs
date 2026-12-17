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
//! * "Whenever a player taps a land for mana, that player adds one mana of any
//!   type that land produced" (CR 605.1b, 605.4a, 106.12a):
//!   [`AcDef::mana_flare`], applied to the productions of a land tapped for
//!   mana ([`Game::flares`], [`flared`]); "whenever a player taps a land for
//!   mana" of an ability that isn't a mana ability:
//!   `EventKind::TappedForMana` ([`Game::note_tapped_for_mana`]).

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
    /// "Whenever a player taps a land for mana, that player adds one mana of
    /// any type that land produced" (a triggered mana ability, CR 605.1b).
    pub mana_flare: bool,
    /// "You may spend <colour> mana as though it were <colour> mana": (the
    /// colour spent, the colour it counts as).
    pub spend_as: Vec<(u8, u8)>,
    /// "This spell costs {n} more to cast for each target beyond the first"
    /// (CR 601.2f).
    pub more_per_target: u8,
    /// "Spend only <colour> mana on X."
    pub x_color: Option<u8>,
    /// "If an effect causes you to discard a card, discard it, but you may put
    /// it on top of your library instead of into your graveyard" (CR 614.1a,
    /// 701.9c).
    pub discards_to_top: bool,
}

/// The cards an instruction discards while their owners say where they go
/// (`Frame::discarding`; `AcDef::discards_to_top`). Hashed only when there are
/// some.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Discarding {
    /// Not yet put anywhere, in the order discarded.
    pub cards: Vec<CardIdx>,
    /// The players (a bit each) who want none (more) of theirs on top.
    pub done: u8,
    /// Every player saw which card it is (another player chose it).
    pub seen: bool,
}

impl Discarding {
    pub(crate) fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }
}

impl std::hash::Hash for Discarding {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        if !self.is_empty() {
            (&self.cards, self.done, self.seen).hash(h);
        }
    }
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
    pub mana_flare: bool,
    pub spend_as: bool,
    /// An ability triggers whenever a permanent is tapped for mana
    /// (`EventKind::TappedForMana`).
    pub tapped_for_mana: bool,
    /// `AcDef::discards_to_top` of a card.
    pub discards_to_top: bool,
}

impl AcDb {
    pub(crate) fn of(defs: &[crate::db::CardDef]) -> AcDb {
        use crate::program::{Ext, Op};
        let mana_flare = defs.iter().any(|d| d.ac.mana_flare);
        if mana_flare {
            Self::check_flare(defs);
        }
        let spend_as = defs.iter().any(|d| !d.ac.spend_as.is_empty());
        if spend_as {
            Self::check_spend_as(defs);
        }
        let has = |f: &dyn Fn(&Op) -> bool| {
            defs.iter().any(|d| {
                let of = |ab: &crate::db::AbilityDef| ab.program.iter().any(f) || ab.modes.as_ref().is_some_and(|m| m.list.iter().any(|x| x.program.iter().any(f)));
                d.spell.as_ref().is_some_and(of)
                    || d.triggers.iter().any(|t| of(&t.ability))
                    || d.activated.iter().any(|a| matches!(&a.effect, crate::db::ActEffect::Stack(ab) if of(ab)))
            })
        };
        let discards_to_top = defs.iter().any(|d| d.ac.discards_to_top);
        // An instruction that goes on with the card it discarded as the one in
        // the graveyard (Currency Converter's, Containment Construct's) would
        // need the undefined characteristics of CR 701.9c: such a table
        // doesn't load (loud, never a wrong discard).
        assert!(
            !(discards_to_top && has(&|op| Self::uses_the_discarded_card(op))),
            "a table with a replacement of where a discarded card goes and an instruction about the discarded card: not built (ENGINE.md 290.3)"
        );
        AcDb {
            discards_to_top,
            untap_limits: defs.iter().any(|d| !d.ac.untap_limits.is_empty()),
            skips_untap: defs.iter().any(|d| d.ac.skips_untap),
            cast_before_combat_damage: defs.iter().any(|d| d.ac.cast_before_combat_damage),
            ability_tax: defs.iter().any(|d| !d.ac.ability_tax.is_empty()),
            mv_is_x: defs.iter().any(|d| d.ac.mv_is_x),
            mana_flare,
            spend_as,
            tapped_for_mana: defs.iter().any(|d| d.triggers.iter().any(|t| t.event == crate::db::EventKind::TappedForMana)),
            damage_taken: has(&|op| matches!(op, Op::Ext(Ext::AlphaC(AC::RememberDamageTaken)))),
            turn_untapped_lands: has(&|op| matches!(op, Op::Ext(Ext::AlphaC(AC::DamageEventPlayerTurnLands)))),
            source_tapped: has(&|op| matches!(op, Op::Ext(Ext::JumpUnlessSource { filter, .. }) if tapped_filter(filter).is_some())),
        }
    }
}

impl AcDb {
    /// Does the op go on with the card it discarded (as the card in the
    /// graveyard)?
    fn uses_the_discarded_card(op: &crate::program::Op) -> bool {
        use crate::program::{Ext, Op};
        matches!(op, Op::Ext(Ext::LootMayCastFree { .. }))
    }

    /// A table with a "adds one mana of any type that land produced" ability
    /// has no mana ability with {T} whose payment class can't carry that mana
    /// beside its own: one with a cost of life, sacrificing or tapping another
    /// permanent, with {X}, or whose mana keeps a restriction or a rider (the
    /// added mana has none, its ruling). Such a table doesn't load: loud,
    /// never a wrong payment.
    fn check_flare(defs: &[crate::db::CardDef]) {
        for d in defs {
            for a in &d.activated {
                let Some(m) = a.mana() else { continue };
                let k = &a.cost;
                let bad = k.life > 0 || k.sacrifice.is_some() || k.tap_untapped.is_some() || a.x || m.only != 0 || m.uncounterable || m.haste;
                assert!(!(k.tap && bad), "a table with a mana-adding land trigger and {}'s mana ability: not built (ENGINE.md 290.3)", d.name);
            }
        }
    }
}

impl AcDb {
    /// A table with a "spend <colour> mana as though it were <colour> mana"
    /// ability writes it as a hybrid pip (`Game::spend_as`): at most one colour
    /// counts as another, no cost has a hybrid pip of the colour with a third
    /// one, and no mana ability may remove another permanent (the one with the
    /// ability, between the payment's options and its end). Another table
    /// doesn't load: loud, never a wrong payment.
    fn check_spend_as(defs: &[crate::db::CardDef]) {
        let mut all: Vec<(u8, u8)> = defs.iter().flat_map(|d| d.ac.spend_as.iter().copied()).collect();
        all.sort_unstable();
        all.dedup();
        for &(s, t) in &all {
            assert!(all.iter().filter(|x| x.1 == t).count() == 1, "two colours spent as though another one: not built (ENGINE.md 290.3)");
            for d in defs {
                for c in std::iter::once(&d.cost).chain(d.activated.iter().map(|a| &a.cost.mana)) {
                    let bad = (0..10).any(|i| c.hybrid[i] > 0 && crate::mana::pair_mask(i) & (1 << t) != 0 && crate::mana::pair_mask(i) & (1 << s) == 0);
                    assert!(!bad, "a hybrid cost of {} with mana spent as though another colour: not built (ENGINE.md 290.3)", d.name);
                }
                assert!(
                    !d.activated.iter().any(|a| a.mana().is_some() && a.cost.sacrifice.is_some()),
                    "{}'s mana ability sacrifices another permanent, with mana spent as though another colour: not built (ENGINE.md 290.3)",
                    d.name
                );
            }
        }
    }
}

/// `prods`, the productions of a land tapped for mana, each with one mana of
/// a type it has added `n` times (CR 605.4a: each such triggered mana ability
/// resolves at once; a mana one of them added was not produced by the land).
/// In order, without repeats.
pub(crate) fn flared(prods: Vec<[u8; 6]>, n: usize) -> Vec<[u8; 6]> {
    let mut out: Vec<[u8; 6]> = Vec::with_capacity(prods.len());
    fn go(v: &[u8; 6], from: usize, left: usize, cur: &mut [u8; 6], out: &mut Vec<[u8; 6]>) {
        if left == 0 {
            if !out.contains(cur) {
                out.push(*cur);
            }
            return;
        }
        for t in from..6 {
            if v[t] > 0 {
                let was = cur[t];
                // (Saturating: past 255 the game has ended aborted before
                // this is read, `Game::mana_past_bound`.)
                cur[t] = was.saturating_add(1);
                go(v, t, left - 1, cur, out);
                cur[t] = was;
            }
        }
    }
    for v in &prods {
        go(v, 0, n, &mut v.clone(), &mut out);
    }
    out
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
    /// "Until end of turn, any time you could activate a mana ability, you may
    /// pay 1 life. If you do, add {C}": the players with such an effect (CR
    /// 611.2; a second one lets them do nothing more).
    pub life_for_mana: [bool; 2],
}

impl AcState {
    pub(crate) fn is_default(&self) -> bool {
        self.damage_taken == [0, 0] && self.turn_untapped_lands == 0 && !self.combat_damage_point && self.no_regen.is_empty() && self.life_for_mana == [false; 2]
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
    /// "Until end of turn, any time you could activate a mana ability, you may
    /// pay 1 life. If you do, add {C}."
    LifeForColorless,
    /// "Deals n damage divided evenly, rounded down, among any number of
    /// targets" (those still legal, CR 608.2b; one event).
    DamageDividedEvenly { amount: Amount, tgt: u8 },
    /// "Deals n damage to any target. You gain life equal to the damage dealt,
    /// but not more life than the player's life total before the damage was
    /// dealt, the planeswalker's loyalty before the damage was dealt, or the
    /// creature's toughness."
    DamageGainLifeCapped { amount: Amount, tgt: u8 },
    /// `who` may pay {X} (the spell's X); if they do, continue at `if_paid`
    /// (CR 118.12: "... unless its controller pays {X}"; `Op::OfferPay`).
    OfferPayX { who: Who, if_paid: u16 },
    /// "Counter <the target spell>. Its controller taps all lands with mana
    /// abilities they control and loses all unspent mana."
    CounterTapLandsLoseMana { tgt: u8 },
    /// "<A player> activates a mana ability of each land they control" (CR
    /// 608.2f): of each land with one they can activate, in the order the
    /// resolving spell's controller chooses, until none is left. Choices: the
    /// land (`ChoosePermanent`, that controller), which of its mana abilities
    /// (`ChooseMode`, `who`), then the ability's own (`who`).
    ActivateManaOfEachLand { who: Who },
    /// "Then that player loses all unspent mana and you add the mana lost this
    /// way" (CR 106.4: mana of those types, with no restriction or rider).
    AddManaLost { who: Who },
    /// "Look at the top n cards of target player's library" (they become the
    /// frame's pile; `Op::PileTo` puts them back in any order): the owner, if
    /// another player, then no longer knows which is which
    /// (`Game::owner_loses_order`).
    LookTopOf { who: Who, n: u8 },
}

impl AC {
    /// The forward jump target of a control-flow op.
    pub(crate) fn jump_target(&mut self) -> Option<&mut u16> {
        match self {
            AC::OfferPayX { if_paid, .. } => Some(if_paid),
            _ => None,
        }
    }

    /// Does the op read its triggered ability's event?
    pub fn uses_event(&self) -> bool {
        match self {
            AC::RememberEventPlayersHandMinus(_) | AC::RememberEventPlayersPermanents(_) | AC::DamageEventPlayerTurnLands | AC::DamageEventObjController { .. } | AC::DestroyEventObjIfAttacked => true,
            AC::TapAllOf { who, .. } | AC::LoseUnspentMana { who } | AC::OfferPayX { who, .. } | AC::ActivateManaOfEachLand { who } | AC::AddManaLost { who } | AC::LookTopOf { who, .. } => *who == Who::EventPlayer,
            AC::DamageEachAndPlayers { .. }
            | AC::DamageTargetAndYou { .. }
            | AC::DamageNoRegenerationExileIfDies { .. }
            | AC::RememberDamageTaken
            | AC::AddManaOf { .. }
            | AC::DestroyTargets { .. }
            | AC::RememberPutIntoGraveyard
            | AC::GetsPlusItsPower { .. }
            | AC::LifeForColorless
            | AC::DamageDividedEvenly { .. }
            | AC::DamageGainLifeCapped { .. }
            | AC::CounterTapLandsLoseMana { .. } => false,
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
                let ap = self.turn.active;
                let players = [ap, crate::ids::opp(ap)].map(Target::Player);
                let to: Vec<Target> = all.into_iter().map(|c| Target::Obj(self.obj_ref(c))).chain(players).collect();
                self.deal_damage_each(src, to, n);
            }
            AC::DamageTargetAndYou { amount, tgt, you } => {
                let (n, m) = (self.amount(f, *amount), self.amount(f, *you));
                let src = self.frame_damage_source(f);
                let mut list: Vec<_> = self.targets_of(f, *tgt).into_iter().map(|t| (src, t, n)).collect();
                list.push((src, Target::Player(f.controller), m));
                self.deal_damage_batch(list);
            }
            AC::DamageNoRegenerationExileIfDies { amount, tgt } => {
                let n = self.amount(f, *amount);
                let src = self.frame_damage_source(f);
                let ts = self.targets_of(f, *tgt);
                self.deal_damage_each(src, ts.iter().copied(), n);
                for t in ts {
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
            AC::DamageDividedEvenly { amount, tgt } => {
                let ts = self.targets_of(f, *tgt);
                if !ts.is_empty() {
                    let n = self.amount(f, *amount) / ts.len() as crate::num::Wide;
                    let src = self.frame_damage_source(f);
                    self.deal_damage_each(src, ts, n);
                }
            }
            AC::DamageGainLifeCapped { amount, tgt } => {
                let n = self.amount(f, *amount);
                let src = self.frame_damage_source(f);
                // (What is about to be dealt, to whom: part of it may be
                // prevented or redirected, ENGINE.md 290.4; "the player",
                // "the creature" is who is dealt it.)
                let list = self.targets_of(f, *tgt).into_iter().map(|t| (src, t, n)).collect();
                let Some(settled) = self.settle_damage(list) else { return Flow::Next };
                let caps: Vec<(Target, crate::num::Wide)> = settled
                    .hits
                    .iter()
                    .filter_map(|h| {
                        let cap = match h.to {
                            Target::Player(p) => Some(self.players[p as usize].life as crate::num::Wide),
                            Target::Obj(r) => {
                                let walker = self.is_type(r.idx, crate::db::types::PLANESWALKER).then(|| self.counters_on(r.idx, crate::db::Counter::Loyalty) as crate::num::Wide);
                                let creature = self.is_creature(r.idx).then(|| self.toughness(r.idx) as crate::num::Wide);
                                [walker, creature].into_iter().flatten().min()
                            }
                            Target::Stack(_) => None,
                        };
                        cap.map(|c| (h.to, c.max(0)))
                    })
                    .collect();
                let dealt = self.deal_settled(settled);
                let gain: crate::num::Wide = dealt
                    .iter()
                    .map(|d| {
                        let n = d.n as crate::num::Wide;
                        caps.iter().find(|x| x.0 == d.to).map_or(n, |x| n.min(x.1))
                    })
                    .sum();
                if !dealt.is_empty() {
                    self.gain_life(f.controller, gain);
                }
            }
            AC::OfferPayX { who, if_paid } => {
                let cost = crate::mana::ManaCost { generic: f.spell_x as u64, ..Default::default() };
                return self.exec(f, &crate::program::Op::OfferPay { who: *who, cost, if_paid: *if_paid });
            }
            AC::CounterTapLandsLoseMana { tgt } => {
                let p = self.who(f, Who::ControllerOfTarget(*tgt));
                let flow = self.exec(f, &crate::program::Op::Counter { tgt: *tgt, dest: crate::program::SpellDest::Graveyard });
                assert!(matches!(flow, Flow::Next), "countering a spell asks nothing");
                if let Some(p) = p {
                    let all: Vec<CardIdx> = self.lands_of(p).filter(|&c| self.land_has_mana_ability(c)).collect();
                    for c in all {
                        // (Not "tapped for mana": no ability is activated.)
                        self.tap(c);
                    }
                    self.lose_unspent_mana(p);
                }
            }
            AC::ActivateManaOfEachLand { who } => {
                let Some(p) = self.who(f, *who) else { return Flow::Next };
                return self.activate_each_land(f, p);
            }
            AC::AddManaLost { who } => {
                if let Some(p) = self.who(f, *who) {
                    let lost = self.players[p as usize].pool.amt;
                    self.lose_unspent_mana(p);
                    self.add_mana(f.controller, &lost);
                }
            }
            AC::LookTopOf { who, n } => {
                let Some(q) = self.who(f, *who) else { return Flow::Next };
                let p = f.controller;
                if p == q {
                    self.look_top(f, p, *n as usize, false);
                    return Flow::Next;
                }
                let pile: Vec<CardIdx> = self.players[q as usize].library.iter().rev().take(*n as usize).copied().collect();
                for &c in &pile {
                    self.force_library_card(c, crate::hidden::KEY_LOOK, p);
                    self.learn(p, c);
                    let d = self.objs[c.i()].def;
                    self.emit_private(crate::hidden::KEY_LOOK, p, d as u64);
                }
                self.owner_loses_order(q, &pile);
                self.note(|_| format!("P{p} looks at the top {} card(s) of P{q}'s library", pile.len()));
                f.pile = pile;
            }
            AC::LifeForColorless => self.ac.life_for_mana[f.controller as usize] = true,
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

    /// May `p` put a card an effect makes them discard on top of their library
    /// instead of into their graveyard (`AcDef::discards_to_top`, CR 614.1a)?
    pub(crate) fn discards_replaced(&self, p: PlayerId) -> bool {
        self.db.ac.discards_to_top && self.permanents_of(p).any(|c| self.abilities(c).ac.discards_to_top)
    }

    /// An effect makes `c`'s owner discard it (CR 701.9; not a cost, 118.12,
    /// nor the cleanup step's turn-based action, 514.1). -> true: its owner
    /// is asked where it goes before the frame goes on (`discard_question`; a
    /// loop of one choice after another returns `Flow::Again`). `seen`: another
    /// player chose it, every player knows which card it is.
    pub(crate) fn discard_by_effect(&mut self, f: &mut Frame, c: CardIdx, seen: bool) -> bool {
        if !self.discards_replaced(self.objs[c.i()].owner) {
            self.discard(c);
            return false;
        }
        f.discarding.cards.push(c);
        f.discarding.seen = seen;
        true
    }

    /// The cards of `p` a frame discards that aren't put anywhere yet, in the
    /// canonical order of a pile's list.
    pub(crate) fn discards_of(&self, f: &Frame, p: PlayerId) -> Vec<CardIdx> {
        let mine: Vec<CardIdx> = f.discarding.cards.iter().copied().filter(|&c| self.objs[c.i()].owner == p).collect();
        self.pile_sorted(&mine)
    }

    /// "... but you may put it on top of your library instead of into your
    /// graveyard": each player who may says it of the cards of one instruction
    /// together, the active player first (CR 101.4, 616.1): the next card to
    /// put on top (`PutOnTop`; so in any order), or `PASS`: the others into
    /// the graveyard. A card put on top isn't revealed (701.9c). Once everyone
    /// has chosen, the others are discarded. -> true: a player is asked.
    pub(crate) fn discard_question(&mut self, f: &mut Frame) -> bool {
        use crate::decision::{act, Choice, DecisionKind, Opt};
        let ap = self.turn.active;
        let asked = |g: &Game, f: &Frame| [ap, 1 - ap].into_iter().find(|&p| f.discarding.done & (1 << p) == 0 && g.discards_replaced(p) && f.discarding.cards.iter().any(|&c| g.objs[c.i()].owner == p));
        match self.answer.take() {
            Some(Choice::Card(c)) => {
                f.discarding.cards.retain(|&x| x != c);
                self.discard_on_top(c, f.discarding.seen);
            }
            Some(Choice::Pass) => f.discarding.done |= 1 << asked(self, f).expect("the player asked"),
            Some(other) => unreachable!("discard to the top: answer {other:?}"),
            None => {}
        }
        if let Some(p) = asked(self, f) {
            let mine = self.discards_of(f, p);
            let mut items: Vec<(u32, Choice)> = Vec::new();
            for (k, &c) in mine.iter().enumerate() {
                if k == 0 || self.objs[mine[k - 1].i()].def != self.objs[c.i()].def {
                    items.push((k as u32, Choice::Card(c)));
                }
            }
            let extra = vec![Opt { action: act::PASS, choice: Choice::Pass }];
            self.ask_paged(crate::flow::Task::Run(f.clone()), f.page, p, DecisionKind::PutOnTop, act::LIBRARY, act::LIBRARY_N, &items, extra);
            return true;
        }
        for c in std::mem::take(&mut f.discarding).cards {
            self.discard(c);
        }
        false
    }

    /// Discard `c`, put on top of its owner's library instead of into their
    /// graveyard (CR 701.9c): the other player sees that a card went there,
    /// not which (unless `seen`).
    fn discard_on_top(&mut self, c: CardIdx, seen: bool) {
        let owner = self.objs[c.i()].owner;
        if !seen {
            self.scramble(owner, &[], true, false);
        }
        self.note(|g| format!("P{owner} discards {} to the top of their library", g.name(c)));
        self.hist_cause = Some((c, crate::history::cause::DISCARD));
        let r = self.move_card(c, Zone::Library, crate::game::Pos::Top);
        self.event(crate::triggers::Event { kind: crate::db::EventKind::CardDiscarded, a: crate::triggers::Subj::Player(owner), b: crate::triggers::Subj::Obj(r), amount: 0 });
    }

    /// Does land `c` have a mana ability (CR 605.1: its own or one an effect
    /// gives it, activated or triggered)?
    fn land_has_mana_ability(&self, c: CardIdx) -> bool {
        let d = self.abilities(c);
        d.activated.iter().enumerate().any(|(i, a)| a.mana().is_some() && (d.latent == 0 || self.has_activated(c, i)))
            || self.granted_activated(c).iter().any(|g| self.db.def(g.def).activated_def(crate::db::AbilitySlot::Activated(g.slot)).mana().is_some())
            || self.sac_mana_of(c) != 0
            || !d.extra_mana_on_tap.is_empty()
            || d.extra_mana_creature != [0; 6]
            || d.ac.mana_flare
    }

    /// The mana abilities of land `c` that its controller `p` could activate
    /// now, as a spell or ability resolving tells them to (CR 605.3a-b): those
    /// of the 601.2g step (`cast_mana_sources`).
    fn land_mana_slots(&self, p: PlayerId, c: CardIdx, classes: &[crate::pay::Class], locks: u16) -> Vec<crate::db::AbilitySlot> {
        use crate::db::AbilitySlot;
        let d = self.abilities(c);
        let mut out = Vec::new();
        for (i, ad) in d.activated.iter().enumerate() {
            let there = (d.latent == 0 || self.has_activated(c, i)) && !(ad.exhaust && self.exhausted(c, i as u8));
            if ad.mana().is_some() && !ad.instant_only && there && self.mana_ability_now(p, c, ad, classes, false, locks) {
                out.push(AbilitySlot::Activated(i as u8));
            }
        }
        let own = self.own_ability_slots(c);
        for (j, g) in self.granted_activated(c).into_iter().enumerate() {
            let ad = self.db.def(g.def).activated_def(AbilitySlot::Activated(g.slot));
            if ad.mana().is_some() && !ad.instant_only && self.mana_ability_now(p, c, ad, classes, false, locks) {
                out.push(AbilitySlot::Activated((own + j) as u8));
            }
        }
        if self.sac_mana_of(c) != 0 && !(locks != 0 && self.types_of(c) & locks != 0) {
            out.push(crate::pay::SAC_FOR);
        }
        out
    }

    /// "<`p`> activates a mana ability of each land they control"
    /// (`AC::ActivateManaOfEachLand`): `f.picked` the lands done, `f.i` 1 while
    /// the last of them is asked which ability.
    fn activate_each_land(&mut self, f: &mut Frame, p: PlayerId) -> Flow {
        use crate::db::AbilitySlot;
        use crate::decision::{act, Choice, DecisionKind, Opt};
        use crate::flow::Task;
        let classes = self.mana_classes(p, None);
        let locks = self.activation_locks();
        let run = |g: &mut Game, f: &mut Frame, c: CardIdx, slot: AbilitySlot| {
            // (The next land once this ability's choices are made.)
            f.i = 0;
            g.agenda.push(Task::Run(f.clone()));
            if slot == crate::pay::SAC_FOR {
                let mask = g.sac_mana_of(c);
                g.activate_sac_for(crate::pay::Src::of(c, slot), None);
                let prods: Vec<[u8; 6]> = (0..6).filter(|&t| mask & (1 << t) != 0).map(|t| std::array::from_fn(|i| (i == t) as u8)).collect();
                g.agenda.push(Task::ManaNowPick { p, prods, only: 0, page: crate::decision::Page::FIRST });
            } else {
                g.begin_activate(p, c, slot);
            }
            Flow::Suspend
        };
        match self.answer.take() {
            Some(Choice::Card(c)) => {
                f.picked.push(c);
                f.i = 1;
            }
            Some(Choice::Number(k)) => {
                let c = *f.picked.last().expect("the land picked");
                let slot = self.land_mana_slots(p, c, &classes, locks)[k as usize];
                return run(self, f, c, slot);
            }
            Some(other) => unreachable!("activate each land: answer {other:?}"),
            None => {}
        }
        if f.i == 1 {
            let c = *f.picked.last().expect("the land picked");
            let slots = self.land_mana_slots(p, c, &classes, locks);
            if let [slot] = slots[..] {
                return run(self, f, c, slot);
            }
            let opts = (0..slots.len()).map(|k| Opt { action: act::NUMBER + k as u16, choice: Choice::Number(k as u8) }).collect();
            self.ask(Task::Run(f.clone()), p, DecisionKind::ChooseMode, opts);
            return Flow::Suspend;
        }
        let left: Vec<CardIdx> = self.lands_of(p).filter(|c| !f.picked.contains(c)).filter(|&c| !self.land_mana_slots(p, c, &classes, locks).is_empty()).collect();
        if left.is_empty() {
            f.picked.clear();
            return Flow::Next;
        }
        // (One after another, in the order the controller of the resolving
        // spell or ability chooses: CR 608.2f.)
        let q = f.controller;
        let opts = left.iter().map(|&c| Opt { action: self.perm_action(q, c), choice: Choice::Card(c) }).collect();
        self.ask(Task::Run(f.clone()), q, DecisionKind::ChoosePermanent, opts);
        Flow::Suspend
    }

    /// `cost` as `p` may pay it with "you may spend <colour> mana as though it
    /// were <colour> mana": each of its pips of the second colour either
    /// colour's (`AcDb::check_spend_as`).
    pub(crate) fn spend_as(&self, p: PlayerId, cost: &crate::mana::ManaCost) -> crate::mana::ManaCost {
        let mut c = *cost;
        if self.db.ac.spend_as {
            for x in self.permanents_of(p) {
                for &(s, t) in &self.abilities(x).ac.spend_as {
                    let n = std::mem::take(&mut c.pips[t as usize]);
                    let i = crate::mana::pair_index(s as usize, t as usize).expect("two colours");
                    c.hybrid[i] = c.hybrid[i].saturating_add(n);
                }
            }
        }
        c
    }

    /// `p` loses all unspent mana (CR 106.4).
    pub(crate) fn lose_unspent_mana(&mut self, p: PlayerId) {
        self.players[p as usize].pool.clear();
        self.pool_restr.retain(|k| k.0 != p);
    }

    /// Destroy these permanents at once (CR 701.8; each one's leave abilities
    /// see the others leave, 603.10a).
    pub(crate) fn destroy_together(&mut self, all: &[CardIdx]) {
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
            db.def(def).triggers.get(slot as usize).is_some_and(|t| {
                matches!(t.ability.program.first(), Some(crate::program::Op::Ext(crate::program::Ext::JumpUnlessSource { filter, .. })) if tapped_filter(filter).is_some())
            })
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

    // ---- lands tapped for mana (CR 106.12) -------------------------------------

    /// How many "whenever a player taps a land for mana, that player adds one
    /// mana of any type that land produced" abilities a mana ability of `src`
    /// with {T} (`tap`) triggers (CR 106.12a: a land, tapped for mana).
    pub(crate) fn flares(&self, src: Option<CardIdx>, tap: bool) -> usize {
        if !tap || !self.db.ac.mana_flare || !src.is_some_and(|c| self.objs[c.i()].zone == Zone::Battlefield && self.is_type(c, crate::db::types::LAND)) {
            return 0;
        }
        self.battlefield.iter().filter(|&&s| self.abilities(s).ac.mana_flare).count()
    }

    /// Can `p` pay 1 life for {C} any time they could activate a mana ability
    /// (`AcState::life_for_mana`; CR 119.4: with life to pay)?
    pub(crate) fn life_for_mana_now(&self, p: PlayerId) -> bool {
        self.ac.life_for_mana[p as usize] && self.players[p as usize].life > 0
    }

    /// `p` pays 1 life for {C}, which a payment spends or the caller adds.
    pub(crate) fn pay_life_for_mana(&mut self, p: PlayerId) {
        self.note(|_| format!("P{p} pays 1 life for {{C}}"));
        self.lose_life(p, 1);
    }

    /// `p` pays 1 life; {C} is added to their pool.
    pub(crate) fn add_mana_for_life(&mut self, p: PlayerId) {
        self.pay_life_for_mana(p);
        let mut v = [0u8; 6];
        v[crate::mana::C] = 1;
        self.add_mana(p, &v);
    }

    /// Permanent `c` is tapped for mana (CR 106.12a: its controller activates
    /// a mana ability of it with {T} that makes mana): abilities that trigger
    /// on it and aren't mana abilities wait to be put on the stack (603.3).
    /// Recorded before the ability's costs are paid, the permanent as it was
    /// tapped.
    pub(crate) fn note_tapped_for_mana(&mut self, c: CardIdx) {
        if !self.db.ac.tapped_for_mana {
            return;
        }
        let r = self.obj_ref(c);
        let p = self.objs[c.i()].controller;
        self.event(crate::triggers::Event { kind: crate::db::EventKind::TappedForMana, a: crate::triggers::Subj::Obj(r), b: crate::triggers::Subj::Player(p), amount: 0 });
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
