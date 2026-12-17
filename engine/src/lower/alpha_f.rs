//! Limited Edition Alpha, lane F (ENGINE.md 290.6): its effects onto the
//! engine's instructions (`alpha_f.rs`, `copies.rs`). Same rules as
//! `effect.rs`: every field named, the rest denied.

use super::Lowerer;
use crate::alpha_f::AF;
use crate::copies::Except;
use crate::db::{types, Counter, Filter, Mod};
use crate::layers::Until;
use crate::mana::ManaMask;
use crate::program::{Amount, Builder, Ext, On, Op, SpellOf, Who};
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
        // "Change the text of target spell or permanent by replacing all
        // instances of one <color word / basic land type> with another." (CR
        // 612; the table must hold the changed texts, `text_change::lower`.)
        E::ChangeTextOfTargetSpellOrPermanent(nodes::ChangeTextOfTargetSpellOrPermanent { words }) => {
            let lands = match words.as_str() {
                "color" => false,
                "basic_land_type" => true,
                other => {
                    l.unsupported(format!("ChangeTextOfTargetSpellOrPermanent.words({other})"));
                    return true;
                }
            };
            let tgt = spell_or_permanent(b);
            b.op(af(AF::ChangeText { tgt, lands }));
        }
        // "Put a <counter> counter on target non-<type> land. That land is a
        // <type> for as long as it has a <counter> counter on it." (CR
        // 305.7, 611.2b; `layer4.rs`.)
        E::PutCounterOnTargetLandItIsTypeWhileItHasIt(nodes::PutCounterOnTargetLandItIsTypeWhileItHasIt { counter, land_type, excluded }) => {
            const WHAT: &str = "PutCounterOnTargetLandItIsTypeWhileItHasIt";
            let Some(sub) = super::alpha_b::basic_land_type(l, &format!("{WHAT}.land_type"), land_type) else { return true };
            let Some(not) = super::alpha_b::basic_land_type(l, &format!("{WHAT}.excluded"), excluded) else { return true };
            let Some(k) = named_counter(l, WHAT, counter) else { return true };
            let f = Filter::And(Box::new(Filter::Type(types::LAND)), Box::new(Filter::Not(Box::new(Filter::Subtype(not)))));
            let tgt = b.target(f, 1, 1);
            b.op(af(AF::PutCounterFromThis { tgt, counter: k }));
            b.op(Op::Ext(Ext::Apply { on: On::Target(tgt), mods: vec![Mod::LandType(sub)], until: Until::WhileCounter(k) }));
        }
        // "At the beginning of each of your upkeeps for the rest of the game,
        // remove all <counter> counters from a land that a <counter> counter
        // was put onto with this <permanent> but that a <counter> counter has
        // not been removed from with this <permanent>." (CR 603.7.)
        E::EachOfYourUpkeepsUnmarkALandOfThisPermanent(nodes::EachOfYourUpkeepsUnmarkALandOfThisPermanent { counter }) => {
            let Some(k) = named_counter(l, "EachOfYourUpkeepsUnmarkALandOfThisPermanent", counter) else { return true };
            let mut d = Builder::default();
            d.op(af(AF::RemoveCountersPutWithThis { counter: k }));
            let k = l.delayed_ability(d.finish());
            b.op(Op::Ext(Ext::Delay { k, when: crate::db::DelayedWhen::EachOfYourUpkeeps, about: crate::program::About::Nothing }));
        }
        // "Look at target opponent's hand and choose a card from it. You
        // control that player until ~ finishes resolving. The player plays that
        // card if able. <the mana restriction> If the chosen card is cast as a
        // spell, you control the player while that spell is resolving." (CR
        // 724.2, 724.7; `command.rs`.)
        E::ControlTargetOpponentWhileTheyPlayAChosenCard(nodes::ControlTargetOpponentWhileTheyPlayAChosenCard {}) => {
            let tgt = b.target(Filter::And(Box::new(Filter::Player), Box::new(Filter::Opponent)), 1, 1);
            b.op(Op::RevealHand { whose: Who::TargetPlayer(tgt), to: Some(Who::You) });
            b.op(af(AF::CommandPlay { tgt }));
        }
        _ => return false,
    }
    true
}

/// A counter with a name and no rules of its own (CR 122.1): what
/// `Until::WhileCounter` is encoded with.
fn named_counter(l: &mut Lowerer, what: &str, s: &str) -> Option<Counter> {
    match super::effect_ext::counter_by_name(l, s) {
        k @ Counter::Named(_) if !s.is_empty() => Some(k),
        _ => {
            l.unsupported(format!("{what}.counter({s})"));
            None
        }
    }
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
