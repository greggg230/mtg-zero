//! Limited Edition Alpha, lane E (ENGINE.md 290.5): the lowering of the cards
//! that rewrite combat. Same rules as `effect.rs`: every field named, the rest
//! denied; each lowers onto facts and ops named after rules actions.

use super::effect::lower_targets;
use super::Lowerer;
use crate::alpha_e::{AeDef, Window, AE};
use crate::db::{types, DelayedWhen, Mod};
use crate::layers::Until;
use crate::program::{Builder, EoeD, Ext, On, Op};
use card_ir::{cats, nodes, slots};

/// The part of a turn the IR's key names (`alpha_combat.COMBAT_WINDOWS`).
pub(crate) fn window(l: &mut Lowerer, what: &str, key: &str) -> Option<Window> {
    Some(match key {
        "combat_before_blockers" => Window::CombatBeforeBlockers,
        "your_declare_attackers_step" => Window::YourDeclareAttackers,
        "declare_blockers_step" => Window::DeclareBlockers,
        "opponents_turn_before_attackers" => Window::OpponentsTurnBeforeAttackers,
        _ => {
            l.unsupported(format!("{what}({key})"));
            return None;
        }
    })
}

/// Is board rule `r` lane E's (lowered by [`printing_board_rules_e`])?
pub(crate) fn is_board_rule_e(r: &slots::CardPrintingBoardRules) -> bool {
    matches!(r, slots::CardPrintingBoardRules::CastOnlyDuring(_))
}

/// Lane E's board rules of a printing of card types `ty`.
pub(crate) fn printing_board_rules_e(l: &mut Lowerer, rules: &[slots::CardPrintingBoardRules], ty: u16) -> AeDef {
    let mut out = AeDef::default();
    for r in rules {
        // "Cast this spell only <during a part of the turn>" (CR 506.8).
        if let slots::CardPrintingBoardRules::CastOnlyDuring(nodes::CastOnlyDuring { window: w }) = r {
            if ty & (types::INSTANT | types::SORCERY) == 0 {
                l.unsupported("CardPrinting.board_rules(CastOnlyDuring, not an instant or sorcery)");
            }
            out.cast_windows.extend(window(l, "CastOnlyDuring.window", w));
        }
    }
    out
}

fn ae(b: &mut Builder, op: AE) {
    b.op(Op::Ext(Ext::AlphaE(op)));
}

fn delayed(l: &mut Lowerer, op: AE) -> u8 {
    let mut d = Builder::default();
    ae(&mut d, op);
    l.delayed_ability(d.finish())
}

pub(crate) fn lower_effect_alpha_e(l: &mut Lowerer, b: &mut Builder, e: &cats::Effect) -> bool {
    use cats::Effect as E;
    match e {
        // "Target creature can block any number of creatures this turn. It
        // blocks each attacking creature this turn if able." (CR 509.1b-c.)
        E::TargetBlocksEachAttackerThisTurn(nodes::TargetBlocksEachAttackerThisTurn { targets }) => {
            let Some(tgt) = lower_targets(l, b, targets, "TargetBlocksEachAttackerThisTurn") else { return true };
            ae(b, AE::BlocksEachAttacker { tgt });
        }
        // "This turn, instead of declaring blockers, each defending player ...
        // divides them into ... piles ..." (CR 509.1, 700.3.)
        E::DefendersDividePilesInsteadOfBlocking(nodes::DefendersDividePilesInsteadOfBlocking {}) => ae(b, AE::PilesForBlocks),
        // "Remove target creature from combat. Creatures it was blocking that
        // had become blocked by only that creature this combat become
        // unblocked. You may have it block an attacking creature of your
        // choice." (CR 506.4, 509.1h, 509.3.)
        E::RemoveTargetFromCombatMayReblock(nodes::RemoveTargetFromCombatMayReblock { targets }) => {
            let Some(tgt) = lower_targets(l, b, targets, "RemoveTargetFromCombatMayReblock") else { return true };
            ae(b, AE::LeaveCombat { tgt });
            ae(b, AE::MayBlock { tgt });
        }
        // "Each defending player divides all creatures without flying they
        // control into a "left" pile and a "right" pile. Then, for each
        // attacking creature you control, choose "left" or "right." ..."
        E::DefendersDivideCreaturesIntoLabelledPiles(nodes::DefendersDivideCreaturesIntoLabelledPiles {}) => {
            ae(b, AE::DivideLeftRight);
            ae(b, AE::LabelAttackers);
        }
        // "That creature attacks this turn if able. Destroy it at the
        // beginning of the next end step if it didn't attack this turn." (CR
        // 508.1d, 603.7.)
        E::TargetAttacksThisTurnOrIsDestroyed(nodes::TargetAttacksThisTurnOrIsDestroyed { targets }) => {
            let Some(tgt) = lower_targets(l, b, targets, "TargetAttacksThisTurnOrIsDestroyed") else { return true };
            b.op(Op::Ext(Ext::Apply { on: On::Target(tgt), mods: vec![Mod::MustAttack], until: Until::EndOfTurn }));
            let k = delayed(l, AE::DestroyEventObjUnlessAttacked);
            b.op(Op::Ext(Ext::EoeD(EoeD::DelayAboutTarget { k, when: DelayedWhen::NextEndStep, tgt })));
        }
        // "Creatures the active player controls attack this turn if able. At
        // the beginning of the next end step, destroy all non-Wall creatures
        // that player controls that didn't attack this turn ..." (CR 508.1d,
        // 603.7.) The requirement isn't a characteristic: it applies to the
        // creatures that player controls at any time this turn (611.2c).
        E::ActivePlayersCreaturesAttackOrAreDestroyed(nodes::ActivePlayersCreaturesAttackOrAreDestroyed { except_subtype }) => {
            ae(b, AE::ActivePlayersCreaturesAttack);
            let except = l.subtype(except_subtype);
            let k = delayed(l, AE::DestroyEventPlayersUnlessAttacked { except });
            ae(b, AE::DelayAboutActivePlayer { k });
        }
        _ => return false,
    }
    true
}
