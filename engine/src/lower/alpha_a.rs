//! Limited Edition Alpha, lane A: the Auras (ENGINE.md 290.1). The lowering
//! of the printings' board rules about the enchanted permanent and of the
//! effects about it. Same rules as `effect.rs`: every field named, the rest
//! denied; each lowers onto facts and ops named after rules actions.

use super::effect::lower_effect;
use super::Lowerer;
use crate::alpha_a::{AaDef, LandType, AA, GAINED_STATIC};
use crate::db::{EventKind, KwSet, Mod, Scope, StaticDef, TriggerDef};
use crate::layers::Until;
use crate::mana::ManaCost;
use crate::program::{Amount, Builder, Ext, On, Op, Who};
use card_ir::{cats, nodes, slots};

/// The basic land types, W U B R G (CR 305.6).
pub(crate) const BASIC: [&str; 5] = ["Plains", "Island", "Swamp", "Mountain", "Forest"];

/// A static ability about the enchanted permanent.
fn host(m: Mod) -> StaticDef {
    StaticDef { scope: Scope::Equipped, cond: None, mods: vec![m] }
}

/// The board rules of a printing about its enchanted permanent: its lane-A
/// facts, its static abilities (appended to the printing's), and the
/// triggered abilities it gives the enchanted permanent (their slots in
/// `AaDef::granted_to_host` once placed). `aura`: the printing is an Aura
/// that enchants a permanent; on any other card each is refused.
pub(crate) fn printing_board_rules(
    l: &mut Lowerer,
    rules: &[slots::CardPrintingBoardRules],
    aura: bool,
) -> (AaDef, Vec<StaticDef>, Vec<TriggerDef>) {
    use slots::CardPrintingBoardRules as R;
    let mut out = AaDef::default();
    let mut statics = Vec::new();
    let mut granted = Vec::new();
    for r in rules {
        if !handles(r) {
            continue; // (`lands_c::printing_board_rules` names every other rule.)
        }
        if !aura {
            l.unsupported(format!("CardPrinting.board_rules({}: not an Aura that enchants a permanent)", r.tag()));
            continue;
        }
        match r {
            // "Enchanted creature has protection from <colour>. This effect
            // doesn't remove this Aura." (CR 702.16, 702.16n.)
            R::EnchantedHasProtection(nodes::EnchantedHasProtection { protection, keeps_this_aura }) => {
                match super::printing::lower_keyword_full(l, protection) {
                    Some(super::printing::KwOrProt::Prot(p)) => statics.push(host(Mod::Protection(p))),
                    _ => l.unsupported("EnchantedHasProtection.protection(not protection)"),
                }
                out.keeps_itself |= *keeps_this_aura;
            }
            // "Enchanted creature can attack as though it had haste" (CR
            // 702.10b, 609.4): only its attacking.
            R::EnchantedAttacksAsThoughHaste(nodes::EnchantedAttacksAsThoughHaste {}) => statics.push(host(Mod::AttackAsThoughHaste)),
            // "... as though it didn't have defender" (702.3b, 609.4).
            R::EnchantedAttacksAsThoughNoDefender(nodes::EnchantedAttacksAsThoughNoDefender {}) => statics.push(host(Mod::AttackDespiteDefender)),
            // "... can't be blocked except by <creatures>" (509.1b).
            R::EnchantedCantBeBlockedExceptBy(nodes::EnchantedCantBeBlockedExceptBy { blocker_filter }) => {
                if out.blocked_only_by.is_some() {
                    l.unsupported("CardPrinting.board_rules(two EnchantedCantBeBlockedExceptBy)");
                }
                out.blocked_only_by = super::filter::lower_pred(l, blocker_filter);
            }
            // "All creatures able to block enchanted creature do so" (509.1c).
            R::EnchantedMustBeBlockedByAllAble(nodes::EnchantedMustBeBlockedByAllAble {}) => out.lure = true,
            // "Enchanted land can't be enchanted by other Auras" (303.4c).
            R::EnchantedCantBeEnchantedByOtherAuras(nodes::EnchantedCantBeEnchantedByOtherAuras {}) => out.no_other_auras = true,
            // "Enchanted land is a Swamp" / "is the chosen type" (305.7).
            R::EnchantedLandIsType(nodes::EnchantedLandIsType { land_type }) => {
                if out.land_type.is_some() {
                    l.unsupported("CardPrinting.board_rules(two EnchantedLandIsType)");
                }
                out.land_type = match (land_type.as_str(), BASIC.iter().position(|b| b == land_type)) {
                    ("", _) => {
                        for b in BASIC {
                            l.subtype(b);
                        }
                        Some(LandType::Chosen)
                    }
                    (_, Some(i)) => {
                        l.subtype(land_type);
                        Some(LandType::Fixed(i as u8))
                    }
                    (other, None) => {
                        l.unsupported(format!("EnchantedLandIsType.land_type({other})"));
                        None
                    }
                };
            }
            // "As long as enchanted artifact isn't a creature, it's an
            // artifact creature with power and toughness each equal to its
            // mana value" (613.1d, 613.4b).
            R::EnchantedIsArtifactCreatureWithManaValuePT(nodes::EnchantedIsArtifactCreatureWithManaValuePT {}) => {
                out.animates = true;
                statics.push(host(Mod::ArtifactCreatureManaValuePt));
            }
            // "Enchanted creature gets +X/+Y, where X is half the number of
            // <permanents>, rounded down, and Y is half that number, rounded
            // up" (613.4c, 107.4... the Aura's controller's "you").
            R::EnchantedGetsHalfCount(nodes::EnchantedGetsHalfCount { permanent_filter, power_rounds_up, toughness_rounds_up }) => {
                if let Some(f) = super::statics::scope_filter(l, permanent_filter) {
                    let f = crate::db::Filter::And(Box::new(f), Box::new(crate::db::Filter::Controller(true)));
                    statics.push(host(Mod::PtHalfCount { filter: f, power_up: *power_rounds_up, toughness_up: *toughness_rounds_up }));
                }
            }
            // 'Enchanted land has "<triggered ability>"' (613.1f, 113.7).
            R::EnchantedHasTriggeredAbility(nodes::EnchantedHasTriggeredAbility { ability }) => {
                if let Some(t) = super::trigger::lower_trigger(l, ability, 0) {
                    // (A step's beginning: what `Game::event` fires for the
                    // host. Another event is refused.)
                    use EventKind as K;
                    if !matches!(
                        t.event,
                        K::BeginningOfUpkeep | K::BeginningOfDrawStep | K::BeginningOfPrecombatMain | K::BeginningOfCombat | K::BeginningOfEndStep
                    ) {
                        l.unsupported(format!("EnchantedHasTriggeredAbility.ability({:?})", t.event));
                    }
                    granted.push(t);
                }
            }
            // "Whenever enchanted land is tapped for mana, its controller
            // adds an additional {G}" (605.1b, 605.4a).
            R::EnchantedTappedForManaAdds(nodes::EnchantedTappedForManaAdds { mana }) => match ManaCost::parse(mana) {
                Some(c) if c == (ManaCost { pips: c.pips, ..ManaCost::default() }) && c.pips.iter().sum::<u64>() > 0 => {
                    for (i, &n) in c.pips.iter().enumerate() {
                        match u8::try_from(out.host_tap_mana[i] as u64 + n) {
                            Ok(n) => out.host_tap_mana[i] = n,
                            Err(_) => l.unsupported("EnchantedTappedForManaAdds.mana(more than 255)"),
                        }
                    }
                }
                _ => l.unsupported(format!("EnchantedTappedForManaAdds.mana({mana})")),
            },
            // (Only as an ability an effect gives the Aura, below.)
            R::EnchantedLosesKeyword(_) => l.unsupported("CardPrinting.board_rules(EnchantedLosesKeyword: printed)"),
            _ => unreachable!("{} (handles)", r.tag()),
        }
    }
    (out, statics, granted)
}

/// Is it one of the rules above?
pub(crate) fn handles(r: &slots::CardPrintingBoardRules) -> bool {
    use slots::CardPrintingBoardRules as R;
    matches!(
        r,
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
    )
}

/// What the engine keeps once per card: refuse more.
pub(crate) fn check_def(l: &mut Lowerer, def: &crate::db::CardDef) {
    let once = |a: &crate::db::ActivatedDef| a.once_turn;
    // ("Activate only once each turn" is read as "this object activated its
    // one such ability this turn", `Game::done_once`.)
    let n = def.activated.iter().filter(|a| once(a)).count();
    if n > 1 || n > 0 && (def.triggers.len() >= 128 || def.latent > 0 || !def.w3.grants_activated.is_empty()) {
        l.unsupported("ActivatedAbility.activate_only_once_each_turn(more than one, or with granted abilities)");
    }
    if def.hand_abilities.iter().chain(&def.gy_abilities).any(once) {
        l.unsupported("ActivatedAbility.activate_only_once_each_turn(not on the battlefield)");
    }
}

fn aa(b: &mut Builder, x: AA) -> usize {
    b.op(Op::Ext(Ext::AlphaA(x)))
}

pub(crate) fn lower_effect_alpha_a(l: &mut Lowerer, b: &mut Builder, e: &cats::Effect) -> bool {
    use cats::Effect as E;
    match e {
        // "Enchanted creature gets +p/+t until end of turn": the creature it
        // enchants as the ability resolves (611.2c).
        E::PumpEnchantedCreatureUEOT(nodes::PumpEnchantedCreatureUEOT { power_bonus, toughness_bonus }) => {
            let p = l.int("PumpEnchantedCreatureUEOT.power_bonus", *power_bonus, -99, 99);
            let t = l.int("PumpEnchantedCreatureUEOT.toughness_bonus", *toughness_bonus, -99, 99);
            b.op(Op::Ext(Ext::Apply { on: On::Host, mods: vec![Mod::pt(p, t)], until: Until::EndOfTurn }));
        }
        // "Untap enchanted creature." (701.26b.)
        E::UntapEnchantedPermanent(nodes::UntapEnchantedPermanent {}) => {
            b.op(Op::Ext(Ext::Untap { on: On::Host }));
        }
        // "Regenerate enchanted creature." (701.19.)
        E::RegenerateEnchantedCreature(nodes::RegenerateEnchantedCreature {}) => {
            b.op(Op::Ext(Ext::EoeW3(crate::eoe_w3::W3::Regenerate { on: On::Host })));
        }
        // "This Aura deals n damage to that player."
        E::SourceDealsDamageToThatPlayer(nodes::SourceDealsDamageToThatPlayer { amount }) => {
            let n = l.int("SourceDealsDamageToThatPlayer.amount", *amount, 0, 99);
            b.op(Op::DamagePlayer { amount: Amount::Fixed(n), who: Who::EventPlayer });
        }
        // "... to that land's controller."
        E::SourceDealsDamageToThatPermanentsController(nodes::SourceDealsDamageToThatPermanentsController { amount }) => {
            let n = l.int("SourceDealsDamageToThatPermanentsController.amount", *amount, 0, 99);
            aa(b, AA::DamageEventObjController { n });
        }
        // "This Aura deals damage equal to that creature's toughness to the
        // creature's controller."
        E::SourceDealsToughnessDamageToDeadCreaturesController(nodes::SourceDealsToughnessDamageToDeadCreaturesController {}) => {
            aa(b, AA::ToughnessDamageToEventObjController);
        }
        // "It deals n damage to that creature" (the enchanted one).
        E::SourceDealsDamageToEnchantedCreature(nodes::SourceDealsDamageToEnchantedCreature { amount }) => {
            let n = l.int("SourceDealsDamageToEnchantedCreature.amount", *amount, 0, 99);
            aa(b, AA::DamageHost { n });
        }
        // 'This Aura gains "Enchanted creature loses <keyword>."' (613.1f,
        // 613.7a): no duration, as long as it is on the battlefield.
        E::SourceGainsStaticAbility(nodes::SourceGainsStaticAbility { ability }) => match &**ability {
            cats::EnchantedPermanentRule::EnchantedLosesKeyword(nodes::EnchantedLosesKeyword { keyword }) => {
                match super::printing::lower_keyword_full(l, keyword) {
                    Some(super::printing::KwOrProt::Kw(k)) => {
                        l.gained_loses.insert(k);
                        b.op(Op::Ext(Ext::Apply { on: On::Source, mods: vec![Mod::GainLatent(GAINED_STATIC)], until: Until::Forever }));
                    }
                    _ => l.unsupported("EnchantedLosesKeyword.keyword(not a plain keyword)"),
                }
            }
            other => l.unsupported(format!("SourceGainsStaticAbility.ability({})", other.tag())),
        },
        // "Destroy it. That land's controller may attach this Aura to a land
        // of their choice."
        E::DestroyThatPermanentThenItsControllerMayAttachSource(nodes::DestroyThatPermanentThenItsControllerMayAttachSource { host_filter }) => {
            let Some(filter) = super::filter::lower_pred(l, host_filter) else { return true };
            b.op(Op::Ext(Ext::EoeA(crate::program::EoeA::DestroyEventObj)));
            aa(b, AA::EventObjControllerMayAttachSource { filter });
        }
        // "That player may pay {4}. If they do, <effect>." (118.12.)
        E::ThatPlayerMayPayThen(nodes::ThatPlayerMayPayThen { cost_str, inner_effect }) => {
            let Some(cost) = ManaCost::parse(cost_str) else {
                l.unsupported(format!("ThatPlayerMayPayThen.cost_str({cost_str})"));
                return true;
            };
            let pay = b.op(Op::OfferPay { who: Who::EventPlayer, cost, if_paid: 0 });
            let skip = b.op(Op::Jump { to: 0 });
            b.patch(pay);
            lower_effect(l, b, inner_effect);
            b.patch(skip);
        }
        // "That player may pay any amount of mana. This Aura deals n damage
        // to that player. Prevent X of that damage, where X is the amount of
        // mana that player paid this way."
        E::ThatPlayerMayPayAnyAmountToPreventSourceDamage(nodes::ThatPlayerMayPayAnyAmountToPreventSourceDamage { amount }) => {
            let n = l.int("ThatPlayerMayPayAnyAmountToPreventSourceDamage.amount", *amount, 0, 99);
            aa(b, AA::PayAnyAmountPreventDamage { n });
        }
        // "Put that many <kind> counters on this Aura."
        E::PutThatManyCountersOnSource(nodes::PutThatManyCountersOnSource { kind }) => {
            let counter = super::effect_ext::counter_by_name(l, kind);
            b.op(Op::Ext(Ext::PutCounters { on: On::Source, counter, n: Amount::EventAmount }));
        }
        // "You may remove a <kind> counter from this Aura. If you do, ..."
        E::MayRemoveCounterFromSourceThen(nodes::MayRemoveCounterFromSourceThen { kind, inner_effect }) => {
            let kind = super::effect_ext::counter_by_name(l, kind);
            let at = aa(b, AA::MayRemoveCounter { kind, skip: 0 });
            lower_effect(l, b, inner_effect);
            b.patch(at);
        }
        _ => return false,
    }
    true
}

/// The keywords the static abilities its effects gave it make the enchanted
/// creature lose: only an Aura's (`SourceGainsStaticAbility`).
pub(crate) fn take_gained(l: &mut Lowerer, aura: bool) -> KwSet {
    let ks = std::mem::take(&mut l.gained_loses);
    if !ks.is_empty() && !aura {
        l.unsupported("Effect:SourceGainsStaticAbility(not an Aura that enchants a permanent)");
    }
    ks
}
