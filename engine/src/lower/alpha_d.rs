//! Limited Edition Alpha, lane D (ENGINE.md 290.4): the lowering of its
//! printings' board rules (`CardPrinting.board_rules`) and effects. Same
//! rules as `effect.rs`: every field named, the rest denied; each lowers
//! onto facts and ops named after rules actions.

use super::effect::int_amount;
use super::Lowerer;
use crate::alpha_d::{AdDef, Protects, AD};
use crate::db::types;
use crate::program::{Builder, Ext, Op};
use card_ir::{cats, nodes, slots};

fn ad(op: AD) -> Op {
    Op::Ext(Ext::AlphaD(op))
}

/// Lane D's board rules, which this module lowers.
pub(crate) fn handles(r: &slots::CardPrintingBoardRules) -> bool {
    use slots::CardPrintingBoardRules as R;
    matches!(
        r,
        R::RemoveCounterToPreventEachDamage(_)
            | R::RedirectUnblockedCreaturesDamageToSelf(_)
            | R::LoseLifeEqualToLifeTotalAsEnters(_)
            | R::DontLoseForNoLife(_)
            | R::DrawInsteadOfGainingLife(_)
            | R::MaySkipDrawStepDrawForNoAttacks(_)
    )
}

/// Lane D's board rules of a printing of card types `ty`.
pub(crate) fn printing_board_rules(l: &mut Lowerer, rules: &[slots::CardPrintingBoardRules], ty: u16) -> AdDef {
    use slots::CardPrintingBoardRules as R;
    let mut out = AdDef::default();
    for r in rules.iter().filter(|r| handles(r)) {
        let needs = match r {
            R::RemoveCounterToPreventEachDamage(_) | R::RedirectUnblockedCreaturesDamageToSelf(_) => types::CREATURE,
            _ => types::PERMANENT,
        };
        if ty & needs == 0 {
            l.unsupported(format!("CardPrinting.board_rules({}, on another type of card)", r.tag()));
            continue;
        }
        let twice = match r {
            // "For each 1 damage that would be dealt to this creature, if it
            // has a <kind> counter on it, remove a <kind> counter from it and
            // prevent that 1 damage." (CR 615.1a, 615.12.)
            R::RemoveCounterToPreventEachDamage(nodes::RemoveCounterToPreventEachDamage { counter }) => {
                let k = super::effect_ext::counter_by_name(l, counter);
                out.counter_shield.replace(k).is_some()
            }
            // "[As long as this creature is untapped, ]all damage that would
            // be dealt to you by unblocked creatures is dealt to this creature
            // instead." (CR 614.9.)
            R::RedirectUnblockedCreaturesDamageToSelf(nodes::RedirectUnblockedCreaturesDamageToSelf { while_untapped }) => {
                out.guards.replace(*while_untapped).is_some()
            }
            // "As this enters, you lose life equal to your life total." (CR
            // 614.1c.)
            R::LoseLifeEqualToLifeTotalAsEnters(nodes::LoseLifeEqualToLifeTotalAsEnters {}) => std::mem::replace(&mut out.life_loss_as_enters, true),
            // "You don't lose the game for having 0 or less life." (CR
            // 704.5a.)
            R::DontLoseForNoLife(nodes::DontLoseForNoLife {}) => std::mem::replace(&mut out.no_life_is_no_loss, true),
            // "If you would gain life, draw that many cards instead." (CR
            // 614.1a.)
            R::DrawInsteadOfGainingLife(nodes::DrawInsteadOfGainingLife {}) => std::mem::replace(&mut out.draws_instead_of_life, true),
            // "If you would draw a card during your draw step, instead you may
            // skip that draw. If you do, until your next turn, you can't be
            // attacked except by creatures with <keywords>." (CR 614.10,
            // 508.1c.)
            R::MaySkipDrawStepDrawForNoAttacks(nodes::MaySkipDrawStepDrawForNoAttacks { keywords }) => {
                let mut by = Vec::new();
                for k in keywords {
                    match super::effect_ext::kw_by_name(k) {
                        Some(k) => by.push(k),
                        None => l.unsupported(format!("MaySkipDrawStepDrawForNoAttacks.keywords({k})")),
                    }
                }
                out.skips_draws.replace(by).is_some()
            }
            _ => unreachable!("lane D's board rules (`handles`)"),
        };
        if twice {
            l.unsupported(format!("CardPrinting.board_rules(two {})", r.tag()));
        }
    }
    out
}

/// A colour a source is chosen by.
fn color(l: &mut Lowerer, what: &str, c: &str) -> Option<u8> {
    match crate::mana::letter_index(c) {
        Some(t) if t < 5 => Some(t as u8),
        _ => {
            l.unsupported(format!("{what}({c})"));
            None
        }
    }
}

pub(crate) fn lower_effect_alpha_d(l: &mut Lowerer, b: &mut Builder, e: &cats::Effect) -> bool {
    use cats::Effect as E;
    match e {
        // "Prevent the next <n> damage that would be dealt to <...> this
        // turn." (CR 615.7.)
        E::PreventNextDamageThisTurn(nodes::PreventNextDamageThisTurn { amount, recipient }) => {
            let n = int_amount(l, "PreventNextDamageThisTurn.amount", amount);
            let to = match recipient.as_str() {
                "you" => Protects::You,
                "self" => Protects::Source,
                "any_target" => Protects::Tgt(b.target(super::effect_walkers::any_target(), 1, 1)),
                other => {
                    l.unsupported(format!("PreventNextDamageThisTurn.recipient({other})"));
                    return true;
                }
            };
            b.op(ad(AD::PreventNext { n, to }));
        }
        // "Until end of turn, you may pay <cost> any time you could cast an
        // instant. If you do, prevent the next <n> damage that would be dealt
        // to that permanent or player this turn." ("That": the target of the
        // instruction before it.)
        E::MayPayForMorePreventionThisTurn(nodes::MayPayForMorePreventionThisTurn { cost, amount }) => {
            let n = l.int("MayPayForMorePreventionThisTurn.amount", *amount, 1, 99) as u32;
            let before = b.program.last().and_then(|op| match op {
                Op::Ext(Ext::AlphaD(AD::PreventNext { to: Protects::Tgt(t), .. })) => Some(*t),
                _ => None,
            });
            match (crate::mana::ManaCost::parse(cost), before) {
                // (The row shows a permission's cost as generic mana,
                // `AdToken::cost`.)
                (Some(m), _) if m != (crate::mana::ManaCost { generic: m.generic, ..Default::default() }) => {
                    l.unsupported(format!("MayPayForMorePreventionThisTurn.cost({cost}, not generic mana)"))
                }
                (Some(cost), Some(tgt)) => {
                    b.op(ad(AD::MayPayToPrevent { cost, n, tgt }));
                }
                (None, _) => l.unsupported(format!("MayPayForMorePreventionThisTurn.cost({cost})")),
                (_, None) => l.unsupported("Effect:MayPayForMorePreventionThisTurn(not after \"prevent the next n damage ... to any target\")"),
            }
        }
        // "The next time a [<colour>] source of your choice would deal damage
        // to you this turn, prevent that damage. [You gain life equal to the
        // damage prevented this way.]" (CR 609.7, 615.5, 615.8.)
        E::PreventNextTimeChosenSourceDamagesYou(nodes::PreventNextTimeChosenSourceDamagesYou { color: c, gain_life }) => {
            let c = match c {
                None => None,
                Some(c) => match color(l, "PreventNextTimeChosenSourceDamagesYou.color", c) {
                    Some(c) => Some(c),
                    None => return true,
                },
            };
            b.op(ad(AD::PreventNextTimeSource { color: c, gain: *gain_life }));
        }
        // "The next time an unblocked creature of your choice would deal
        // combat damage to you this turn, prevent all but <n> of that damage."
        E::PreventAllButFromChosenUnblockedCreature(nodes::PreventAllButFromChosenUnblockedCreature { left }) => {
            let left = l.int("PreventAllButFromChosenUnblockedCreature.left", *left, 0, 99) as u32;
            b.op(ad(AD::PreventAllButUnblocked { left }));
        }
        // "The next time a source of your choice would deal damage to target
        // creature this turn, that source deals that damage to you instead."
        // (CR 614.9.)
        E::RedirectNextTimeChosenSourceDamagesTargetToYou(nodes::RedirectNextTimeChosenSourceDamagesTargetToYou {}) => {
            let tgt = b.target(crate::db::Filter::Type(types::CREATURE), 1, 1);
            b.op(ad(AD::RedirectNextTimeSource { tgt }));
        }
        // "The next <n> damage that would be dealt to this creature this turn
        // is dealt to its owner instead." (CR 614.9.)
        E::RedirectNextDamageFromSelfToOwner(nodes::RedirectNextDamageFromSelfToOwner { amount }) => {
            let n = l.int("RedirectNextDamageFromSelfToOwner.amount", *amount, 1, 99) as u32;
            b.op(ad(AD::RedirectNextToOwner { n }));
        }
        // "Its owner loses half their life, rounded up." (CR 107.1a, 119.3.)
        E::SourcesOwnerLosesHalfLifeRoundedUp(nodes::SourcesOwnerLosesHalfLifeRoundedUp {}) => {
            b.op(ad(AD::OwnerLosesHalfLifeUp));
        }
        // "Sacrifice that many nontoken permanents. If you can't, you lose the
        // game." (CR 701.17, 104.3e.)
        E::SacrificeThatManyNontokenPermanentsOrLose(nodes::SacrificeThatManyNontokenPermanentsOrLose {}) => {
            b.op(ad(AD::SacrificeThatManyOrLose));
        }
        _ => return false,
    }
    true
}
