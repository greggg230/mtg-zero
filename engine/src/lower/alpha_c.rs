//! Limited Edition Alpha, lane C (ENGINE.md 290.3): the lowering of its
//! printings' board rules (`CardPrinting.board_rules`) and effects. Same
//! rules as `effect.rs`: every field named, the rest denied; each lowers
//! onto facts and ops named after rules actions.

use super::effect::{int_amount, lower_targets};
use super::Lowerer;
use crate::alpha_c::{AcDef, UntapLimit, AC};
use crate::db::{types, Filter};
use crate::layers::Until;
use crate::program::{Amount, Builder, EoeD, Ext, On, Op, PileDest, Who};
use card_ir::{cats, nodes, slots, unions};

fn ac(op: AC) -> Op {
    Op::Ext(Ext::AlphaC(op))
}

/// Lane C's board rules of a printing of card types `ty`. (The others are
/// `lands_c::printing_board_rules`' and `lands_a::lower_board_rules`'.)
pub(crate) fn printing_board_rules(l: &mut Lowerer, rules: &[slots::CardPrintingBoardRules], ty: u16) -> AcDef {
    use slots::CardPrintingBoardRules as R;
    let mut out = AcDef::default();
    let permanent = |l: &mut Lowerer, r: &R| {
        if ty & types::PERMANENT == 0 {
            l.unsupported(format!("CardPrinting.board_rules({}, not a permanent)", r.tag()));
        }
    };
    let spell = |l: &mut Lowerer, r: &R| {
        if ty & types::PERMANENT != 0 {
            l.unsupported(format!("CardPrinting.board_rules({}, on a permanent card)", r.tag()));
        }
    };
    for r in rules {
        match r {
            // "[As long as this is untapped, ]players can't untap more than n
            // <permanents> during their untap steps." (CR 502.3.)
            R::UntapLimit(nodes::UntapLimit { permanent_filter, limit, while_source_untapped, label: _ }) => {
                permanent(l, r);
                let n = l.int("UntapLimit.limit", *limit, 0, 99) as u8;
                if let Some(filter) = super::filter::lower_pred(l, permanent_filter) {
                    out.untap_limits.push(UntapLimit { filter, n, while_untapped: *while_source_untapped });
                }
            }
            // "Players skip their untap steps." (CR 614.10.)
            R::PlayersSkipUntapSteps(nodes::PlayersSkipUntapSteps {}) => {
                permanent(l, r);
                out.skips_untap = true;
            }
            // "As this enters, choose an opponent." (CR 614.12a.)
            R::ChooseOpponentAsEnters(nodes::ChooseOpponentAsEnters {}) => {
                permanent(l, r);
                out.chooses_opponent = true;
            }
            // "Cast this spell only before the combat damage step." (CR 506.7.)
            R::CastOnlyBeforeStep(nodes::CastOnlyBeforeStep { step }) => {
                spell(l, r);
                if step != "combat_damage" {
                    l.unsupported(format!("CastOnlyBeforeStep.step({step})"));
                }
                out.cast_before_combat_damage = true;
            }
            // "Activated abilities of <permanents> cost {n} more to activate."
            // (CR 602.2b, 601.2f.)
            R::ActivatedAbilitiesCostMore(nodes::ActivatedAbilitiesCostMore { permanent_filter, amount, label: _ }) => {
                permanent(l, r);
                let n = l.int("ActivatedAbilitiesCostMore.amount", *amount, 1, 99) as u8;
                if let Some(f) = super::filter::lower_pred(l, permanent_filter) {
                    out.ability_tax.push((f, n));
                }
            }
            // "You may spend <colour> mana as though it were <colour> mana."
            R::SpendManaAsThoughAnotherColor(nodes::SpendManaAsThoughAnotherColor { spend, as_though }) => {
                permanent(l, r);
                match (crate::mana::letter_index(spend), crate::mana::letter_index(as_though)) {
                    // (A colour as itself, what a text change may make of it:
                    // no more than anyone may do.)
                    (Some(s), Some(t)) if s < 5 && t < 5 => out.spend_as.push((s as u8, t as u8)),
                    _ => l.unsupported(format!("SpendManaAsThoughAnotherColor({spend}, {as_though})")),
                }
            }
            // "This spell costs {n} more to cast for each target beyond the
            // first." (CR 601.2f.)
            R::CostsMorePerTargetBeyondFirst(nodes::CostsMorePerTargetBeyondFirst { amount }) => {
                spell(l, r);
                out.more_per_target = l.int("CostsMorePerTargetBeyondFirst.amount", *amount, 1, 99) as u8;
            }
            // "Spend only <colour> mana on X."
            R::SpendOnlyColorOnX(nodes::SpendOnlyColorOnX { color }) => {
                spell(l, r);
                match crate::mana::letter_index(color) {
                    Some(t) => out.x_color = Some(t as u8),
                    None => l.unsupported(format!("SpendOnlyColorOnX.color({color})")),
                }
            }
            // "If an effect causes you to discard a card, discard it, but you
            // may put it on top of your library instead of into your
            // graveyard." (CR 614.1a, 701.9c.)
            R::DiscardToTopOfLibraryInstead(_) => {
                permanent(l, r);
                out.discards_to_top = true;
            }
            // (The enchanted permanent's: `alpha_a::printing_board_rules`.)
            R::EnchantedHasProtection(_)
            | R::EnchantedAttacksAsThoughHaste(_)
            | R::EnchantedAttacksAsThoughNoDefender(_)
            | R::EnchantedCantBeBlockedExceptBy(_)
            | R::EnchantedMustBeBlockedByAllAble(_)
            | R::EnchantedCantBeEnchantedByOtherAuras(_)
            | R::EnchantedLandIsType(_)
            | R::EnchantedIsArtifactCreatureWithManaValuePT(_)
            | R::EnchantedGetsHalfCount(_)
            | R::EnchantedHasTriggeredAbility(_)
            | R::EnchantedTappedForManaAdds(_)
            | R::EnchantedLosesKeyword(_)
            // (Lane b's: `alpha_b::printing_board_rules_b`.)
            | R::PermanentsGet(_)
            // (Lane e's: `alpha_e::printing_board_rules_e`.)
            | R::CastOnlyDuring(_)
            | R::PermanentsHaveActivatedAbility(_)
            | R::CantBlockMatching(_)
            | R::CantAttackUnlessDefenderControls(_)
            | R::CanBlockAdditional(_)
            | R::LandsOfTypeAreCreatures(_)
            | R::LandsOfTypeAreType(_)
            | R::LandOfTypeTappedForManaAddsMana(_)
            | R::StateTrigger(_)
            | R::DoesntUntap(_)
            | R::EnteringDoesntCauseTriggers(_)
            | R::MultiManaLandsProduceColorless(_)
            | R::SpellTaxPerOtherSpellThisTurn(_)
            | R::GrantsTriggerToCreatures(_)
            // (Lane d's: `alpha_d::printing_board_rules`.)
            | R::RemoveCounterToPreventEachDamage(_)
            | R::RedirectUnblockedCreaturesDamageToSelf(_)
            | R::LoseLifeEqualToLifeTotalAsEnters(_)
            | R::DontLoseForNoLife(_)
            | R::DrawInsteadOfGainingLife(_)
            | R::MaySkipDrawStepDrawForNoAttacks(_) => {}
        }
    }
    out
}

/// "Whenever a player taps a land for mana, that player adds one mana of any
/// type that land produced" (CR 605.1b: a triggered mana ability): exactly
/// that ability (its other parts are then absent); another with the effect is
/// refused.
pub(crate) fn adds_mana_the_land_produced(l: &mut Lowerer, t: &cats::TriggeredAbility) -> bool {
    use crate::db::{Slot, TrigPred};
    let cats::TriggeredAbility::TriggeredAbility(nodes::TriggeredAbility {
        effect,
        requires_void,
        once_per_turn,
        tier_threshold,
        event,
        predicate,
        room_half,
        functions_in_graveyard,
    }) = t;
    if !matches!(effect.as_deref(), Some(cats::Effect::AddOneManaOfTypeProduced(nodes::AddOneManaOfTypeProduced {}))) {
        return false;
    }
    l.deny("TriggeredAbility.requires_void(mana the land produced)", requires_void);
    l.deny("TriggeredAbility.tier_threshold(mana the land produced)", tier_threshold);
    l.deny("TriggeredAbility.room_half(mana the land produced)", room_half);
    l.deny("TriggeredAbility.functions_in_graveyard(mana the land produced)", functions_in_graveyard);
    let pred = predicate.as_deref().and_then(|p| super::trigger::lower_trig_pred(l, p));
    if *once_per_turn || *event != Some(card_ir::enums::Event::TappedForMana) || pred != Some(TrigPred::Subject(Slot::Obj, Filter::Type(types::LAND))) {
        l.unsupported("Effect:AddOneManaOfTypeProduced(not \"whenever a player taps a land for mana\")");
    }
    true
}

/// "That player" is the event's player: refused outside an ability whose
/// event has one (`lower_trigger` lowers the ability; a spell's effect can't
/// say it).
fn that_players_amount(l: &mut Lowerer, b: &mut Builder, what: &str, v: &unions::IntOrFormula) -> Option<Op> {
    use cats::Formula as F;
    let to = |amount| Some(Op::DamagePlayer { amount, who: Who::EventPlayer });
    match v {
        unions::IntOrFormula::Int(n) => to(Amount::Fixed(l.int(what, *n, 0, 99))),
        unions::IntOrFormula::Formula(f) => match &**f {
            F::ThatPlayersCardsInHandMinus(nodes::ThatPlayersCardsInHandMinus { n }) => {
                let n = l.int("ThatPlayersCardsInHandMinus.n", *n, 0, 99) as u8;
                b.op(ac(AC::RememberEventPlayersHandMinus(n)));
                to(Amount::Remembered)
            }
            F::ThatPlayersPermanentsMatching(nodes::ThatPlayersPermanentsMatching { predicate }) => {
                let f = super::filter::lower_pred(l, predicate)?;
                b.op(ac(AC::RememberEventPlayersPermanents(f)));
                to(Amount::Remembered)
            }
            F::ThatPlayersUntappedLandsAsTurnBegan(nodes::ThatPlayersUntappedLandsAsTurnBegan {}) => Some(ac(AC::DamageEventPlayerTurnLands)),
            other => {
                l.unsupported(format!("{what}(Formula:{})", other.tag()));
                None
            }
        },
    }
}

pub(crate) fn lower_effect_alpha_c(l: &mut Lowerer, b: &mut Builder, e: &cats::Effect) -> bool {
    use cats::Effect as E;
    match e {
        // "This deals <n> damage to that player."
        E::DealDamageToThatPlayer(nodes::DealDamageToThatPlayer { amount }) => {
            if let Some(op) = that_players_amount(l, b, "DealDamageToThatPlayer.amount", amount) {
                b.op(op);
            }
        }
        // "This deals <n> damage to that land's controller."
        E::DealDamageToItsController(nodes::DealDamageToItsController { amount }) => {
            let amount = Amount::Fixed(l.int("DealDamageToItsController.amount", *amount, 0, 99));
            b.op(ac(AC::DamageEventObjController { amount }));
        }
        // "That player draws an additional card."
        E::ThatPlayerDraws(nodes::ThatPlayerDraws { count }) => {
            let n = Amount::Fixed(l.int("ThatPlayerDraws.count", *count, 1, 99));
            b.op(Op::Draw { who: Who::EventPlayer, n });
        }
        // "This deals <n> damage to each <creature> and each player."
        E::DealDamageToEachCreatureAndEachPlayer(nodes::DealDamageToEachCreatureAndEachPlayer { amount, creature_filter }) => {
            let amount = int_amount(l, "DealDamageToEachCreatureAndEachPlayer.amount", amount);
            if let Some(filter) = super::filter::lower_pred(l, creature_filter) {
                b.op(ac(AC::DamageEachAndPlayers { amount, filter }));
            }
        }
        // "This deals <n> damage to any target and <m> damage to you."
        E::DealDamageAnyTargetAndYou(nodes::DealDamageAnyTargetAndYou { amount, to_you, targets }) => {
            let amount = Amount::Fixed(l.int("DealDamageAnyTargetAndYou.amount", *amount, 0, 99));
            let you = Amount::Fixed(l.int("DealDamageAnyTargetAndYou.to_you", *to_you, 0, 99));
            if let Some(tgt) = lower_targets(l, b, targets, "DealDamageAnyTargetAndYou") {
                b.op(ac(AC::DamageTargetAndYou { amount, tgt, you }));
            }
        }
        // "This deals <n> damage to any target. If it's a creature, it can't
        // be regenerated this turn, and if it would die this turn, exile it
        // instead."
        E::DealDamageNoRegenerationExileIfDies(nodes::DealDamageNoRegenerationExileIfDies { amount, targets }) => {
            let amount = int_amount(l, "DealDamageNoRegenerationExileIfDies.amount", amount);
            if let Some(tgt) = lower_targets(l, b, targets, "DealDamageNoRegenerationExileIfDies") {
                b.op(ac(AC::DamageNoRegenerationExileIfDies { amount, tgt }));
            }
        }
        // "Until end of turn, any time you could activate a mana ability, you
        // may pay 1 life. If you do, add {C}."
        E::GrantLifeForColorlessUntilEndOfTurn(nodes::GrantLifeForColorlessUntilEndOfTurn {}) => {
            b.op(ac(AC::LifeForColorless));
        }
        // "This deals <n> damage divided evenly, rounded down, among any number
        // of targets." (Divided as it resolves among the targets still legal:
        // no one chooses anything, so nothing is announced, CR 601.2d.)
        E::DealDamageDividedEvenlyAmongAnyNumberOfTargets(nodes::DealDamageDividedEvenlyAmongAnyNumberOfTargets { amount }) => {
            let amount = int_amount(l, "DealDamageDividedEvenlyAmongAnyNumberOfTargets.amount", amount);
            let tgt = b.target(super::effect_walkers::any_target(), 0, crate::db::ANY_NUMBER);
            b.op(ac(AC::DamageDividedEvenly { amount, tgt }));
        }
        // "This deals <n> damage to any target. You gain life equal to the
        // damage dealt, but not more life than the player's life total before
        // the damage was dealt, the planeswalker's loyalty before the damage
        // was dealt, or the creature's toughness."
        E::DealDamageGainLifeCappedByTarget(nodes::DealDamageGainLifeCappedByTarget { amount, targets }) => {
            let amount = int_amount(l, "DealDamageGainLifeCappedByTarget.amount", amount);
            if let Some(tgt) = lower_targets(l, b, targets, "DealDamageGainLifeCappedByTarget") {
                b.op(ac(AC::DamageGainLifeCapped { amount, tgt }));
            }
        }
        // "Counter target spell unless its controller pays {X}. If that player
        // doesn't, they tap all lands with mana abilities they control and
        // lose all unspent mana." (CR 118.12.)
        E::CounterUnlessPaysXElseTapsLandsLosesMana(nodes::CounterUnlessPaysXElseTapsLandsLosesMana {}) => {
            let tgt = b.target(Filter::Spell(Box::new(Filter::Any)), 1, 1);
            let at = b.op(ac(AC::OfferPayX { who: Who::ControllerOfTarget(tgt), if_paid: 0 }));
            b.op(ac(AC::CounterTapLandsLoseMana { tgt }));
            b.patch(at);
        }
        // "Target player activates a mana ability of each land they control.
        // Then that player loses all unspent mana and you add the mana lost
        // this way."
        E::TargetPlayerActivatesLandsManaYouAddIt(nodes::TargetPlayerActivatesLandsManaYouAddIt {}) => {
            let t = b.target(Filter::Player, 1, 1);
            b.op(ac(AC::ActivateManaOfEachLand { who: Who::TargetPlayer(t) }));
            b.op(ac(AC::AddManaLost { who: Who::TargetPlayer(t) }));
        }
        // "Look at the top n cards of target player's library, then put them
        // back in any order. You may have that player shuffle."
        E::ReorderTargetPlayersTopCardsMayShuffle(nodes::ReorderTargetPlayersTopCardsMayShuffle { count }) => {
            let n = l.int("ReorderTargetPlayersTopCardsMayShuffle.count", *count, 1, 64) as u8;
            let t = b.target(Filter::Player, 1, 1);
            let who = Who::TargetPlayer(t);
            b.op(ac(AC::LookTopOf { who, n }));
            b.op(Op::PileTo { who: Who::You, dest: PileDest::Top, filter: Filter::Any, min: 0, max: 0, rest: true, reveal: false });
            let may = b.op(Op::May { who: Who::You, skip: 0 });
            b.op(Op::Shuffle { who });
            b.patch(may);
        }
        // "Target player gains <n> life."
        E::TargetPlayerGainsLife(nodes::TargetPlayerGainsLife { amount }) => {
            let n = int_amount(l, "TargetPlayerGainsLife.amount", amount);
            let t = b.target(Filter::Player, 1, 1);
            b.op(Op::GainLife { who: Who::TargetPlayer(t), n });
        }
        // "Tap all lands target player controls and that player loses all
        // unspent mana."
        E::TapTargetPlayersLandsAndEmptyManaPool(nodes::TapTargetPlayersLandsAndEmptyManaPool {}) => {
            let t = b.target(Filter::Player, 1, 1);
            b.op(ac(AC::TapAllOf { who: Who::TargetPlayer(t), filter: Filter::Type(types::LAND) }));
            b.op(ac(AC::LoseUnspentMana { who: Who::TargetPlayer(t) }));
        }
        // "Add an amount of <mana> equal to the sacrificed creature's mana
        // value." (The additional cost's permanent, as it last existed on the
        // battlefield: CR 608.2h.)
        E::AddManaEqualToSacrificedManaValue(nodes::AddManaEqualToSacrificedManaValue { color }) => {
            match crate::mana::letter_index(color) {
                Some(ty) => {
                    b.op(ac(AC::AddManaOf { ty: ty as u8, n: Amount::CostMvPlus(0) }));
                }
                None => l.unsupported(format!("AddManaEqualToSacrificedManaValue.color({color})")),
            }
        }
        // "You gain life equal to the damage dealt to you this turn. This
        // deals damage to target creature you control equal to the damage
        // dealt to you this turn."
        E::GainLifeAndDamageYourCreatureByDamageDealtToYouThisTurn(nodes::GainLifeAndDamageYourCreatureByDamageDealtToYouThisTurn {}) => {
            let f = Filter::And(Box::new(Filter::Type(types::CREATURE)), Box::new(Filter::Controller(true)));
            let to = b.target(f, 1, 1);
            b.op(ac(AC::RememberDamageTaken));
            b.op(Op::GainLife { who: Who::You, n: Amount::Remembered });
            b.op(Op::DealDamage { amount: Amount::Remembered, to });
        }
        // "Counter target spell with mana value X." (CR 107.3, 202.3.)
        E::CounterTargetSpellWithManaValueX(nodes::CounterTargetSpellWithManaValueX {}) => {
            let tgt = b.target(Filter::Spell(Box::new(Filter::MvIsX)), 1, 1);
            b.op(Op::Counter { tgt, dest: crate::program::SpellDest::Graveyard });
        }
        // "Destroy X target <permanents>. This deals damage to each creature
        // and each player equal to the number of <them> put into a graveyard
        // this way."
        E::DestroyXTargetsThenDamagePerDestroyed(nodes::DestroyXTargetsThenDamagePerDestroyed { target_filter }) => {
            if let Some(f) = super::filter::lower_pred(l, target_filter) {
                let tgt = b.target(f, 0, crate::db::X_TARGETS);
                b.op(ac(AC::DestroyTargets { tgt }));
                b.op(ac(AC::RememberPutIntoGraveyard));
                b.op(ac(AC::DamageEachAndPlayers { amount: Amount::Remembered, filter: Filter::Type(types::CREATURE) }));
            }
        }
        // "Target creature gains <keywords> and gets +X/+0 until end of turn,
        // where X is its power. At the beginning of the next end step, destroy
        // that creature if it attacked this turn."
        E::PowerPumpThenDestroyIfAttacked(nodes::PowerPumpThenDestroyIfAttacked { keywords, targets }) => {
            let mods = super::effect_ext::keyword_mods(l, keywords);
            let Some(tgt) = lower_targets(l, b, targets, "PowerPumpThenDestroyIfAttacked") else { return true };
            if !mods.is_empty() {
                b.op(Op::Ext(Ext::Apply { on: On::Target(tgt), mods, until: Until::EndOfTurn }));
            }
            b.op(ac(AC::GetsPlusItsPower { tgt }));
            let mut d = Builder::default();
            d.op(ac(AC::DestroyEventObjIfAttacked));
            let k = l.delayed_ability(d.finish());
            b.op(Op::Ext(Ext::EoeD(EoeD::DelayAboutTarget { k, when: crate::db::DelayedWhen::NextEndStep, tgt })));
        }
        _ => return false,
    }
    true
}
