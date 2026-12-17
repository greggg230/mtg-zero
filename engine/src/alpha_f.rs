//! Limited Edition Alpha, lane F (ENGINE.md 290.6): colour changes on spells
//! and permanents, copies with exceptions, text changes, a land type kept by
//! a counter, casting face down for mana spent, and controlling a player while
//! they play a card. Each instruction is named after the rules action and
//! cites its rule.

use crate::db::Counter;
use crate::decision::{Choice, DecisionKind, Opt};
use crate::game::{Game, Mark};
use crate::ids::{CardIdx, Target, Zone};
use crate::layers::{Affected, Until};
use crate::mana::ManaMask;
use crate::resolve::{Flow, Frame};

/// The instructions (`Ext::AlphaF`).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum AF {
    /// Each legal target of `tgt`, a spell or a permanent, becomes exactly
    /// these colours (CR 105.3, 613.1e), with no duration; on a permanent
    /// spell the effect goes on applying to the permanent it becomes (400.7a).
    BecomesColor { tgt: u8, colors: ManaMask },
    /// The source becomes a copy of the legal target of `tgt`, except it
    /// doesn't copy its colour (it keeps its own, CR 707.9c) and it has "this
    /// ability" (707.9a: the table's `CardDb::exc_trigger`). No duration.
    BecomeCopyKeepingColor { tgt: u8 },
    /// "Change the text of <each legal target of `tgt`, a spell or permanent>
    /// by replacing all instances of one color word (`lands`: basic land type)
    /// with another" (CR 612): the source's controller chooses both words as it
    /// resolves, the second another than the first; no duration
    /// (`text_change.rs`).
    ChangeText { tgt: u8, lands: bool },
    /// Put a counter on each legal target of `tgt` (CR 122.6) and record that
    /// it was put there with the source (`Mark::CounterPutWith`).
    PutCounterFromThis { tgt: u8, counter: Counter },
    /// The source's controller chooses a permanent that one of these counters
    /// was put onto with the source, that none has been removed from with it
    /// and that has one, and removes all of them (as it resolves, CR 608.2d).
    RemoveCountersPutWithThis { counter: Counter },
    /// The source's controller chooses a card from the hand of target `tgt`, a
    /// player, controls that player until the source finishes resolving (CR
    /// 724.2), and the player plays the card if able (`command.rs`).
    CommandPlay { tgt: u8 },
}

impl AF {
    /// Does the op read its triggered ability's event?
    pub fn uses_event(&self) -> bool {
        match self {
            AF::BecomesColor { .. }
            | AF::ChangeText { .. }
            | AF::BecomeCopyKeepingColor { .. }
            | AF::PutCounterFromThis { .. }
            | AF::CommandPlay { .. }
            | AF::RemoveCountersPutWithThis { .. } => false,
        }
    }

    /// The forward jump target of a control-flow op.
    pub fn jump_target(&mut self) -> Option<&mut u16> {
        match self {
            AF::BecomesColor { .. }
            | AF::ChangeText { .. }
            | AF::BecomeCopyKeepingColor { .. }
            | AF::PutCounterFromThis { .. }
            | AF::CommandPlay { .. }
            | AF::RemoveCountersPutWithThis { .. } => None,
        }
    }
}

impl Game {
    /// The legal targets of requirement `tgt` that are spells on the stack or
    /// permanents ("target spell or permanent").
    fn spells_and_permanents(&self, f: &Frame, tgt: u8) -> Vec<CardIdx> {
        self.targets_of(f, tgt)
            .into_iter()
            .filter_map(|t| match t {
                Target::Obj(r) if self.live(r) && matches!(self.objs[r.idx.i()].zone, Zone::Battlefield | Zone::Stack) => Some(r.idx),
                _ => None,
            })
            .collect()
    }

    pub(crate) fn exec_alpha_f(&mut self, f: &mut Frame, op: &AF) -> Flow {
        match op {
            AF::CommandPlay { tgt } => match self.targets_of(f, *tgt).first() {
                Some(&Target::Player(owner)) => self.command_play(f, owner),
                _ => Flow::Next,
            },
            AF::BecomesColor { tgt, colors } => {
                for c in self.spells_and_permanents(f, *tgt) {
                    let r = self.obj_ref(c);
                    self.add_effect(Affected::Obj(r), crate::db::Mod::Colors(*colors), Until::Forever, f.controller);
                    self.note(|g| format!("{} becomes {}", g.name(c), crate::mana::mask_letters(*colors)));
                }
                Flow::Next
            }
            AF::BecomeCopyKeepingColor { tgt } => {
                if !self.live(f.source) || self.objs[f.source.idx.i()].zone != Zone::Battlefield {
                    return Flow::Next;
                }
                let Some(base) = self.copy_source(f, crate::program::CopyOf::Target { i: *tgt, lki: false }) else { return Flow::Next };
                let exc = crate::copies::Except { trigs: 1, ..Default::default() };
                let vals = crate::copies::CopyVals { def: base.def, exc: exc.over(base.exc), dfc: false };
                self.add_copy_effect_keeping_color(f.source.idx, vals, Until::Forever);
                self.day_night_any_time();
                Flow::Next
            }
            AF::ChangeText { tgt, lands } => match self.answer.take() {
                Some(Choice::Number(n)) => {
                    for c in self.spells_and_permanents(f, *tgt) {
                        self.change_text(c, *lands, n / 5, n % 5, f.controller);
                    }
                    Flow::Next
                }
                Some(other) => unreachable!("two words, not {other:?}"),
                None => {
                    // (One answer: five times the word replaced and the other.)
                    let opts = (0..25u8)
                        .filter(|n| n / 5 != n % 5)
                        .map(|n| Opt { action: crate::decision::act::NUMBER + n as u16, choice: Choice::Number(n) })
                        .collect();
                    self.ask(crate::flow::Task::Run(f.clone()), f.controller, DecisionKind::ChooseColor, opts);
                    Flow::Suspend
                }
            },
            AF::PutCounterFromThis { tgt, counter } => {
                for c in self.objs_on(f, &crate::program::On::Target(*tgt)) {
                    self.add_counters(c, *counter, 1);
                    let m = (self.obj_ref(c), Mark::CounterPutWith(f.source));
                    if self.counters_on(c, *counter) > 0 && !self.marks.contains(&m) {
                        self.marks.push(m);
                    }
                }
                Flow::Next
            }
            AF::RemoveCountersPutWithThis { counter } => {
                let with = Mark::CounterPutWith(f.source);
                let p = f.controller;
                match self.answer.take() {
                    Some(Choice::Card(c)) => {
                        let r = self.obj_ref(c);
                        let n = self.remove_counters(c, *counter, crate::num::Count::MAX);
                        self.marks.retain(|m| *m != (r, with));
                        self.note(|g| format!("P{p} removes {n} counters from {}", g.name(c)));
                        Flow::Next
                    }
                    Some(other) => unreachable!("a permanent to remove counters from, not {other:?}"),
                    None => {
                        let opts: Vec<Opt> = self
                            .battlefield
                            .iter()
                            .copied()
                            .filter(|&c| self.marks.contains(&(self.obj_ref(c), with)) && self.counters_on(c, *counter) > 0)
                            .map(|c| Opt { action: self.perm_action(p, c), choice: Choice::Card(c) })
                            .collect();
                        if opts.is_empty() {
                            return Flow::Next;
                        }
                        self.ask(crate::flow::Task::Run(f.clone()), p, DecisionKind::ChoosePermanent, opts);
                        Flow::Suspend
                    }
                }
            }
        }
    }

    /// What tells the object `r` a counter was put on a land with
    /// (`Mark::CounterPutWith`) from another, for a hash of the game: its
    /// place (`live`), or once it is gone the delayed or waiting ability or
    /// the stack item it is the source of.
    pub(crate) fn put_with_key(&self, r: crate::ids::ObjRef, live: u64) -> (u64, u64) {
        if self.live(r) {
            return (0, live);
        }
        if let Some(i) = self.delayed.iter().position(|d| d.source == r) {
            return (1, i as u64);
        }
        let on_stack = |s: &crate::game::StackItem| matches!(s.kind, crate::game::StackKind::Ability { source, .. } if source == r);
        if let Some(i) = self.stack.iter().position(on_stack) {
            return (2, i as u64);
        }
        match self.waiting.iter().position(|t| t.source == r) {
            Some(i) => (3, i as u64),
            // (No ability of it is left to read the record.)
            None => (4, 0),
        }
    }

    /// The triggered abilities copy effects gave permanents on the
    /// battlefield by an exception (CR 707.9a; `Except::trigs`, each instance
    /// triggers): (object, definition, trigger slot, controller). One that
    /// lost all its abilities has none (613.1f, after layer 1).
    pub(crate) fn exception_observers(&self) -> Vec<(crate::ids::ObjRef, crate::ids::DefId, u8, crate::ids::PlayerId)> {
        let Some((def, slot)) = self.db.exc_trigger else { return Vec::new() };
        let mut out = Vec::new();
        for &c in &self.battlefield {
            let n = self.exc(c).map_or(0, |e| e.trigs);
            if n > 0 && !self.lost_abilities(c) {
                out.extend((0..n).map(|_| (self.obj_ref(c), def, slot, self.objs[c.i()].controller)));
            }
        }
        out
    }
}

/// A card's record of the permanents a counter was put onto with it
/// (`Mark::CounterPutWith`) names no kind of counter: each card's abilities
/// that write or read it are about one kind.
pub(crate) fn check(defs: &[crate::db::CardDef]) {
    for d in defs {
        let kinds: Vec<Counter> = crate::lower::graveyard_order::programs(d)
            .iter()
            .flat_map(|ab| ab.program.iter())
            .filter_map(|o| match o {
                crate::program::Op::Ext(crate::program::Ext::AlphaF(AF::PutCounterFromThis { counter, .. } | AF::RemoveCountersPutWithThis { counter })) => Some(*counter),
                _ => None,
            })
            .collect();
        assert!(kinds.windows(2).all(|w| w[0] == w[1]), "{}: counters of two kinds put on with it (Mark::CounterPutWith)", d.name);
    }
}

/// The triggered ability the table's copy exceptions give ("except ... it has
/// "<ability>"", CR 707.9a): its definition and trigger slot. `Except::trigs`
/// counts its instances, so the table has at most one such ability.
pub(crate) fn exc_trigger(defs: &[crate::db::CardDef]) -> Option<(crate::ids::DefId, u8)> {
    let mut found = None;
    for (i, d) in defs.iter().enumerate() {
        let Some(k) = d.enters_as_copy.as_ref().and_then(|e| e.gain_k) else { continue };
        let slot = d.delayed_base + k;
        let t = &d.triggers[slot as usize];
        // (Only an ability that looks at no object leaving: `exception_observers`
        // reads the battlefield.)
        assert!(t.event == crate::db::EventKind::BeginningOfUpkeep, "{}: a copy exception's triggered ability on {:?}", d.name, t.event);
        assert!(found.is_none(), "{}: a second triggered ability given by a copy exception (Except::trigs counts one)", d.name);
        found = Some((i as crate::ids::DefId, slot));
    }
    found
}
