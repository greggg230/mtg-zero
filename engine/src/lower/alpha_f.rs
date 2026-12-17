//! Limited Edition Alpha, lane F (ENGINE.md 290.6): its effects onto the
//! engine's instructions (`alpha_f.rs`, `copies.rs`). Same rules as
//! `effect.rs`: every field named, the rest denied.

use super::Lowerer;
use crate::alpha_f::AF;
use crate::copies::Except;
use crate::db::{types, Filter};
use crate::mana::ManaMask;
use crate::program::{Amount, Builder, Ext, Op, SpellOf, Who};
use card_ir::{cats, nodes};

fn af(op: AF) -> Op {
    Op::Ext(Ext::AlphaF(op))
}

/// "Target spell or permanent" (CR 115.1a): one target, a spell on the stack
/// or a permanent.
fn spell_or_permanent(b: &mut Builder) -> u8 {
    let f = Filter::Or(vec![Filter::Spell(Box::new(Filter::Any)), Filter::Type(types::PERMANENT)]);
    b.target(f, 1, 1)
}

/// One of the five colours, by its letter (CR 105.1).
fn color(l: &mut Lowerer, what: &str, s: &str) -> Option<ManaMask> {
    match crate::mana::letter_index(s) {
        Some(i) if i < 5 => Some(1 << i),
        _ => {
            l.unsupported(format!("{what}({s})"));
            None
        }
    }
}

pub(crate) fn lower_effect_alpha_f(l: &mut Lowerer, b: &mut Builder, e: &cats::Effect) -> bool {
    use cats::Effect as E;
    match e {
        // "Target spell or permanent becomes <color>." (CR 105.3.)
        E::TargetSpellOrPermanentBecomesColor(nodes::TargetSpellOrPermanentBecomesColor { color: c }) => {
            if let Some(colors) = color(l, "TargetSpellOrPermanentBecomesColor.color", c) {
                let tgt = spell_or_permanent(b);
                b.op(af(AF::BecomesColor { tgt, colors }));
            }
        }
        // "Copy target instant or sorcery spell, except that the copy is
        // <color>. You may choose new targets for the copy." (CR 707.10,
        // 707.9b, 707.10c.)
        E::CopyTargetInstantOrSorcerySpellAsColor(nodes::CopyTargetInstantOrSorcerySpellAsColor { color: c }) => {
            if let Some(colors) = color(l, "CopyTargetInstantOrSorcerySpellAsColor.color", c) {
                let t = b.target(Filter::Spell(Box::new(Filter::Type(types::INSTANT | types::SORCERY))), 1, 1);
                let exc = Except { colors: Some(colors), ..Except::default() };
                b.op(Op::Ext(Ext::CopySpell { of: SpellOf::Target(t), who: Who::You, n: Amount::Fixed(1), may: false, new_targets: true, exc }));
            }
        }
        // "You may have this <permanent> become a copy of target <permanent>,
        // except it doesn't copy that <permanent>'s color and it has this
        // ability." ("This ability": `copy_exception_trigger`'s, which refuses
        // the effect in any other ability.)
        E::SourceMayBecomeCopyOfTargetKeepingColor(nodes::SourceMayBecomeCopyOfTargetKeepingColor { target_filter }) => {
            if !l.in_copy_exception {
                l.unsupported("SourceMayBecomeCopyOfTargetKeepingColor(not in an ability a copy exception gives)");
            }
            let Some(p) = target_filter else {
                l.unsupported("SourceMayBecomeCopyOfTargetKeepingColor.target_filter(missing)");
                return true;
            };
            let Some(f) = super::filter::lower_pred(l, p) else { return true };
            let tgt = b.target(f, 1, 1);
            let may = b.op(Op::May { who: Who::You, skip: 0 });
            b.op(af(AF::BecomeCopyKeepingColor { tgt }));
            b.patch(may);
        }
        _ => return false,
    }
    true
}

/// "... except ... it has "<triggered ability>"" (CR 707.9a): the ability as a
/// delayed trigger of the card (it triggers only for the permanents whose copy
/// effect gave it, `Game::exception_observers`).
pub(crate) fn copy_exception_trigger(l: &mut Lowerer, t: &cats::TriggeredAbility, card_types: u16) -> Option<u8> {
    let cats::TriggeredAbility::TriggeredAbility(nodes::TriggeredAbility { once_per_turn, functions_in_graveyard, .. }) = t;
    l.deny("enters_as_copy_add_triggers.functions_in_graveyard", functions_in_graveyard);
    l.deny("enters_as_copy_add_triggers.once_per_turn", once_per_turn);
    let outer = std::mem::replace(&mut l.in_copy_exception, true);
    let td = super::trigger::lower_trigger(l, t, card_types);
    l.in_copy_exception = outer;
    let td = td?;
    if td.event != crate::db::EventKind::BeginningOfUpkeep {
        l.unsupported(format!("enters_as_copy_add_triggers(an ability on {:?})", td.event));
        return None;
    }
    l.delayed.push(td);
    Some((l.delayed.len() - 1) as u8)
}
