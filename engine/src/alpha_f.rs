//! Limited Edition Alpha, lane F (ENGINE.md 290.6): colour changes on spells
//! and permanents, copies with exceptions, text changes, a land type kept by
//! a counter, casting face down for mana spent, and controlling a player while
//! they play a card. Each instruction is named after the rules action and
//! cites its rule.

use crate::game::Game;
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
}

impl AF {
    /// Does the op read its triggered ability's event?
    pub fn uses_event(&self) -> bool {
        match self {
            AF::BecomesColor { .. } | AF::BecomeCopyKeepingColor { .. } => false,
        }
    }

    /// The forward jump target of a control-flow op.
    pub fn jump_target(&mut self) -> Option<&mut u16> {
        match self {
            AF::BecomesColor { .. } | AF::BecomeCopyKeepingColor { .. } => None,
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
