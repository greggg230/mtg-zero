//! Limited Edition Alpha, lane B (ENGINE.md 290.2): the lowering of its
//! creatures', lords' and type-changing enchantments' board rules and
//! instructions (`alpha_b.rs`). Same rules as `effect.rs`: every field named,
//! the rest denied; each lowers onto facts and ops named after rules actions.

use super::Lowerer;
use crate::alpha_b::{AbDef, AB};
use crate::db::{types, DelayedWhen, Filter, Mod, Scope, StaticDef};
use crate::layers::Until;
use crate::program::{About, Amount, Builder, EoeA, EoeD, Ext, On, Op, Who};
use card_ir::{cats, nodes, slots};

fn and(a: Filter, b: Filter) -> Filter {
    Filter::And(Box::new(a), Box::new(b))
}

/// What lane B's board rules of a printing add to its definition.
#[derive(Default)]
pub(crate) struct BoardRulesB {
    pub ab: AbDef,
    pub statics: Vec<StaticDef>,
    /// "<Permanents> have '<activated ability>'": the filter and the ability
    /// (a latent ability of the card, `W3Def::grants_activated`).
    pub grants: Vec<(Filter, crate::db::ActivatedDef)>,
}

/// Is board rule `r` lane B's (lowered by [`printing_board_rules_b`])?
pub(crate) fn is_board_rule_b(r: &slots::CardPrintingBoardRules) -> bool {
    use slots::CardPrintingBoardRules as R;
    matches!(
        r,
        R::PermanentsGet(_)
            | R::PermanentsHaveActivatedAbility(_)
            | R::CantBlockMatching(_)
            | R::CantAttackUnlessDefenderControls(_)
            | R::CanBlockAdditional(_)
            | R::LandsOfTypeAreCreatures(_)
            | R::LandsOfTypeAreType(_)
            | R::LandOfTypeTappedForManaAddsMana(_)
    )
}

/// A permanent filter a static ability may read.
fn scope_pred(l: &mut Lowerer, what: &str, p: &cats::ObjectPredicate) -> Option<Filter> {
    let f = super::filter::lower_pred(l, p)?;
    if !super::statics::scope_filter_ok(&f) {
        l.unsupported(format!("{what}(not a static scope)"));
        return None;
    }
    Some(f)
}

/// The interned basic land type `name` (CR 305.6).
fn basic_land_type(l: &mut Lowerer, what: &str, name: &str) -> Option<u16> {
    if !crate::layer4::BASIC_LAND_TYPES.iter().any(|x| x.0 == name) {
        l.unsupported(format!("{what}({name}: no basic land type)"));
        return None;
    }
    Some(l.subtype(name))
}

/// The mana type a symbol's letter names.
fn mana_type(s: &str) -> Option<usize> {
    ["W", "U", "B", "R", "G", "C"].iter().position(|x| *x == s)
}

/// Lane B's board rules of a printing of card types `ty`.
pub(crate) fn printing_board_rules_b(l: &mut Lowerer, rules: &[slots::CardPrintingBoardRules], ty: u16) -> BoardRulesB {
    use slots::CardPrintingBoardRules as R;
    let mut out = BoardRulesB::default();
    for r in rules.iter().filter(|r| is_board_rule_b(r)) {
        if ty & types::PERMANENT == 0 {
            l.unsupported(format!("CardPrinting.board_rules({}, not a permanent)", r.tag()));
            continue;
        }
        match r {
            // "<[Other] permanents> get +p/+t and have <keywords>" (CR 604.3,
            // 613.1f, 613.4c).
            R::PermanentsGet(nodes::PermanentsGet { permanent_filter, other, power_bonus, toughness_bonus, keywords, label: _ }) => {
                let Some(filter) = scope_pred(l, "PermanentsGet.permanent_filter", permanent_filter) else { continue };
                let mut mods = Vec::new();
                if *power_bonus != 0 || *toughness_bonus != 0 {
                    mods.push(Mod::pt(
                        l.int("PermanentsGet.power_bonus", *power_bonus, -99, 99),
                        l.int("PermanentsGet.toughness_bonus", *toughness_bonus, -99, 99),
                    ));
                }
                if !keywords.is_empty() {
                    mods.extend(super::effect_ext::keyword_mods(l, keywords));
                }
                if mods.is_empty() {
                    l.unsupported("PermanentsGet(nothing)");
                }
                out.statics.push(StaticDef { scope: Scope::Matching { filter, other: *other }, cond: None, mods });
            }
            // "<[Other] permanents> have '<activated ability>'" (CR 613.1f,
            // 113.7: the ability's source is the permanent that has it).
            R::PermanentsHaveActivatedAbility(nodes::PermanentsHaveActivatedAbility { permanent_filter, ability, other, label: _ }) => {
                let f = scope_pred(l, "PermanentsHaveActivatedAbility.permanent_filter", permanent_filter);
                let a = super::activated::lower_activated(l, ability, super::activated::From::Battlefield, false);
                let (Some(f), Some(a)) = (f, a) else { continue };
                // (A granted mana ability is W6's, with its payment sources.)
                if a.mana().is_some() {
                    l.unsupported("PermanentsHaveActivatedAbility.ability(a mana ability)");
                }
                let f = if *other { and(f, Filter::Not(Box::new(Filter::Source))) } else { f };
                out.grants.push((f, a));
            }
            // "This creature can't block <creatures>" (CR 509.1b).
            R::CantBlockMatching(nodes::CantBlockMatching { attacker_filter, label: _ }) => {
                if out.ab.cant_block.is_some() {
                    l.unsupported("CardPrinting.board_rules(two CantBlockMatching)");
                }
                out.ab.cant_block = super::filter::lower_pred(l, attacker_filter);
            }
            // "This creature can't attack unless defending player controls
            // <a permanent>" (CR 508.1c).
            R::CantAttackUnlessDefenderControls(nodes::CantAttackUnlessDefenderControls { permanent_filter, label: _ }) => {
                out.ab.attack_needs.extend(super::filter::lower_pred(l, permanent_filter));
            }
            // "This creature can block an additional creature each combat"
            // (CR 509.1b).
            R::CanBlockAdditional(nodes::CanBlockAdditional { count }) => {
                out.ab.extra_blocks += l.int("CanBlockAdditional.count", *count, 1, 9) as u8;
            }
            // "All <basic land type>s are p/t <colour> creatures that are
            // still lands" (CR 613.1d-e, 613.4b; `layer4.rs`).
            R::LandsOfTypeAreCreatures(nodes::LandsOfTypeAreCreatures { land_type, power, toughness, color }) => {
                let Some(sub) = basic_land_type(l, "LandsOfTypeAreCreatures.land_type", land_type) else { continue };
                let mut mods = vec![
                    Mod::Types { add: types::CREATURE, subtypes: Vec::new(), replace: false },
                    Mod::set_pt(
                        l.int("LandsOfTypeAreCreatures.power", *power, 0, 99),
                        l.int("LandsOfTypeAreCreatures.toughness", *toughness, 0, 99),
                    ),
                ];
                if let Some(c) = color.as_deref() {
                    match mana_type(c) {
                        Some(i) if i < 5 => mods.push(Mod::Colors(1 << i)),
                        _ => l.unsupported(format!("LandsOfTypeAreCreatures.color({c})")),
                    }
                }
                out.statics.push(StaticDef { scope: Scope::Matching { filter: Filter::Subtype(sub), other: false }, cond: None, mods });
            }
            // "All Mountains are Plains" (CR 305.7, 613.1d; `layer4.rs`).
            R::LandsOfTypeAreType(nodes::LandsOfTypeAreType { land_type, becomes }) => {
                let from = basic_land_type(l, "LandsOfTypeAreType.land_type", land_type);
                let to = basic_land_type(l, "LandsOfTypeAreType.becomes", becomes);
                let (Some(from), Some(to)) = (from, to) else { continue };
                let scope = Scope::Matching { filter: Filter::Subtype(from), other: false };
                out.statics.push(StaticDef { scope, cond: None, mods: vec![Mod::LandType(to)] });
            }
            // "Whenever a <basic land type> is tapped for mana, its controller
            // adds an additional <mana>" (CR 605.1b, 605.4a).
            R::LandOfTypeTappedForManaAddsMana(nodes::LandOfTypeTappedForManaAddsMana { land_type, mana }) => {
                let Some(sub) = basic_land_type(l, "LandOfTypeTappedForManaAddsMana.land_type", land_type) else { continue };
                match mana_type(mana) {
                    Some(i) => out.ab.land_tap_mana.push((sub, i as u8)),
                    None => l.unsupported(format!("LandOfTypeTappedForManaAddsMana.mana({mana})")),
                }
            }
            _ => unreachable!("is_board_rule_b"),
        }
    }
    out
}

/// Attach the abilities the printing gives other permanents: latent abilities
/// of the card (`CardDef::latent`: the last ones; the card itself never has
/// them by that), and note which of its activated abilities count their
/// activations.
pub(crate) fn finish_def(def: &mut crate::db::CardDef, grants: Vec<(Filter, crate::db::ActivatedDef)>) {
    for (f, a) in grants {
        let k = def.activated.len();
        def.activated.push(a);
        def.latent += 1;
        def.w3.grants_activated.push((f, k as u8));
        // (A "have '<ability>'" alone: layer 6 only, so it's gone with the
        // granter's abilities, CR 613.8a.)
        def.w3.grants_in_layer_6 = true;
    }
    for (i, a) in def.activated.iter().enumerate() {
        if let crate::db::ActEffect::Stack(ab) = &a.effect {
            if ab.program.iter().any(|o| matches!(o, Op::Ext(Ext::AlphaB(AB::JumpUnlessActivated { .. })))) {
                def.ab.counts_activations |= 1 << i;
            }
        }
    }
}

fn ab(b: &mut Builder, op: AB) -> usize {
    b.op(Op::Ext(Ext::AlphaB(op)))
}

/// Delayed "destroy that creature" / "sacrifice this creature".
fn delayed(l: &mut Lowerer, op: Ext) -> u8 {
    let mut d = Builder::default();
    d.op(Op::Ext(op));
    l.delayed_ability(d.finish())
}

pub(crate) fn lower_effect_alpha_b(l: &mut Lowerer, b: &mut Builder, e: &cats::Effect) -> bool {
    use cats::Effect as E;
    match e {
        // "Sacrifice a creature other than this creature. If you can't,
        // <effect>" (CR 701.21a, 608.2c).
        E::SacrificeAnotherCreatureOrElse(nodes::SacrificeAnotherCreatureOrElse { otherwise }) => {
            let filter = and(Filter::Type(types::CREATURE), Filter::Not(Box::new(Filter::Source)));
            let at = ab(b, AB::SacrificeElse { filter, to: 0 });
            super::effect::lower_effect(l, b, otherwise);
            b.patch(at);
        }
        // "Tap this creature and sacrifice a land of an opponent's choice"
        // (CR 701.26a, 701.21a).
        E::TapSelfAndSacrificeLandOfOpponentsChoice(nodes::TapSelfAndSacrificeLandOfOpponentsChoice {}) => {
            b.op(Op::Ext(Ext::Tap { on: On::Source }));
            ab(b, AB::SacrificeOpponentsChoice { filter: Filter::Type(types::LAND) });
        }
        // "Put a corpse counter on this creature for each creature that died
        // this turn" (CR 122.6, 700.4).
        E::PutNamedCounterPerCreatureDiedThisTurn(nodes::PutNamedCounterPerCreatureDiedThisTurn { kind }) => {
            if kind.is_empty() {
                l.unsupported("PutNamedCounterPerCreatureDiedThisTurn.kind(empty)");
                return true;
            }
            let counter = super::effect_ext::counter_by_name(l, kind);
            ab(b, AB::CountersPerCreatureDied { counter });
        }
        // "Put up to X +1/+0 counters on this creature. This ability can't
        // cause the total number of +1/+0 counters on this creature to be
        // greater than seven." (CR 107.3, 122.6.)
        E::PutUpToXCountersWithCap(nodes::PutUpToXCountersWithCap { kind, cap }) => {
            if !l.act_x {
                l.unsupported("PutUpToXCountersWithCap(no {X} in the cost)");
            }
            let counter = super::effect_ext::counter_by_name(l, kind);
            let cap = l.int("PutUpToXCountersWithCap.cap", *cap, 1, 99) as u8;
            ab(b, AB::UpToXCounters { counter, cap });
        }
        // "If this ability has been activated four or more times this turn,
        // sacrifice this creature at the beginning of the next end step."
        // (CR 603.7; counted as the ability resolves.)
        E::SacrificeSelfAtNextEndStepIfActivatedAtLeast(nodes::SacrificeSelfAtNextEndStepIfActivatedAtLeast { times }) => {
            let n = l.int("SacrificeSelfAtNextEndStepIfActivatedAtLeast.times", *times, 1, 99) as u8;
            let k = delayed(l, Ext::SacrificeSource);
            let at = ab(b, AB::JumpUnlessActivated { n, to: 0 });
            b.op(Op::Ext(Ext::Delay { k, when: DelayedWhen::NextEndStep, about: About::Nothing }));
            b.patch(at);
        }
        // "Target creature ... gains <keyword> until end of turn. Destroy
        // that creature at the beginning of the next end step." (CR 603.7.)
        E::TargetGainsKeywordThenDestroyAtNextEndStep(nodes::TargetGainsKeywordThenDestroyAtNextEndStep { keyword, targets }) => {
            let Some(t) = super::effect::lower_targets(l, b, targets, "TargetGainsKeywordThenDestroyAtNextEndStep") else { return true };
            let mods = super::effect_ext::keyword_mods(l, std::slice::from_ref(&**keyword));
            b.op(Op::Ext(Ext::Apply { on: On::Target(t), mods, until: Until::EndOfTurn }));
            let k = delayed(l, Ext::EoeA(EoeA::DestroyEventObj));
            b.op(Op::Ext(Ext::EoeD(EoeD::DelayAboutTarget { k, when: DelayedWhen::NextEndStep, tgt: t })));
        }
        // "Destroy that creature at end of combat" (CR 603.7, 511.2).
        E::DestroyThatCreatureAtEndOfCombat(nodes::DestroyThatCreatureAtEndOfCombat {}) => {
            let k = delayed(l, Ext::EoeA(EoeA::DestroyEventObj));
            ab(b, AB::DelayOtherAtEndOfCombat { k });
        }
        // "It deals n damage to any target and m damage to you" (CR 120.3:
        // dealt at once).
        E::DealDamageToAnyTargetAndYou(nodes::DealDamageToAnyTargetAndYou { amount, to_you, targets }) => {
            let n = Amount::Fixed(l.int("DealDamageToAnyTargetAndYou.amount", *amount, 1, 99));
            let m = Amount::Fixed(l.int("DealDamageToAnyTargetAndYou.to_you", *to_you, 1, 99));
            let Some(to) = super::effect::lower_targets(l, b, targets, "DealDamageToAnyTargetAndYou") else { return true };
            b.op(Op::DealDamage { amount: n, to });
            b.op(Op::DamagePlayer { amount: m, who: Who::You });
        }
        // "Target land becomes a <basic land type> until this creature leaves
        // the battlefield" (CR 305.7, 611.2b; `layer4.rs`).
        E::TargetLandBecomesBasicTypeWhileSourceRemains(nodes::TargetLandBecomesBasicTypeWhileSourceRemains { land_type, targets }) => {
            let Some(sub) = basic_land_type(l, "TargetLandBecomesBasicTypeWhileSourceRemains.land_type", land_type) else { return true };
            let Some(t) = super::effect::lower_targets(l, b, targets, "TargetLandBecomesBasicTypeWhileSourceRemains") else { return true };
            b.op(Op::Ext(Ext::Apply { on: On::Target(t), mods: vec![Mod::LandType(sub)], until: Until::WhileSource }));
        }
        // "This artifact becomes a p/t <subtype> artifact creature until end
        // of combat" (CR 205.1b: it keeps its types and subtypes; 511.3).
        E::SourceBecomesCreatureUntilEndOfCombat(nodes::SourceBecomesCreatureUntilEndOfCombat { power, toughness, creature_type }) => {
            let sub = l.subtype(creature_type);
            let mods = vec![
                Mod::Types { add: types::ARTIFACT | types::CREATURE, subtypes: vec![sub], replace: false },
                Mod::set_pt(
                    l.int("SourceBecomesCreatureUntilEndOfCombat.power", *power, 0, 99),
                    l.int("SourceBecomesCreatureUntilEndOfCombat.toughness", *toughness, 0, 99),
                ),
            ];
            b.op(Op::Ext(Ext::Apply { on: On::Source, mods, until: Until::EndOfCombat }));
        }
        _ => return false,
    }
    true
}
