//! The game's history (ENGINE.md 286): one entry per public event since the game began, in the order
//! they happened, kept by the engine and read only by the encoding (layout v9's `history` segments, the
//! game `mtg`; the EoE layout 7's, the game `mtg_eoe`). No rule reads it: behaviour is unchanged
//! (`DIGEST_ENCODING=0`), and every layout before v9 (and EoE's layout 6) encodes exactly as before.
//!
//! **Only public state transitions are recorded, never a decision.** The engine answers a priority
//! decision whose only option is a pass itself (`auto_single`, ENGINE.md 10, 149: the pass-only-priority
//! leak, ENGINE.md 286.4), so whether a player was asked, or what they answered, can tell what they hold: an entry exists because
//! the state changed in a way every player sees (a card moved, an item went on or left the stack, life
//! changed, a creature attacked, a look happened), never because someone was asked or declined.
//!
//! **Identities.** An entry that names a card holds its identity as of the event and who knew it then
//! (`known`, bit p: player p) - the rule of `Game::ref_lki` (a public move or a card in a public zone:
//! everyone; hidden to hidden: what each player knew of it, a hand card's other player only where a
//! reference told it apart; a library card a player lost track of: not that player), plus the owner of
//! a card going to its hand (CR 402.3: a player may look at their own hand). The encoding shows an
//! identity only to a viewer whose bit is set. In a world `determinize` dealt for a viewer
//! (`Game::observer`), an entry that viewer did not know shows the other player the identity the deal
//! gave that card (`Game::hist_def`, as `after_deal` does for `ref_lki`): what that player knew is
//! dealt with the world, never the real card.
//!
//! **References.** An entry may name objects (`obj`, `obj2`) by the reference the engine uses
//! everywhere else (`ObjRef`, CR 400.7): the encoding writes it live (zone and place) while the object
//! still exists, else as a gone object's stale key. History references are not references of the
//! public state (`Game::for_each_public_ref`) and not holders of objects (`Game::named_objects`): no
//! rule reads them, so they keep nothing alive and split no payment class (ENGINE.md 286.2).
//!
//! **Storage.** Append-only chunks shared between clones (`HistLog`): a clone of the game (every search
//! simulation's world) copies at most one partial chunk.

use std::sync::Arc;

use crate::db::Counter;
use crate::game::{Game, StackItem, Step};
use crate::ids::{CardIdx, DefId, ObjRef, PlayerId, Zone};

/// What happened (ENGINE.md 286.3's table).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum HistKind {
    /// The player who chose to play or draw (`player`), and the player who starts (`player2`).
    PlayDraw = 0,
    /// `player` takes a mulligan (`amount`: its mulligans so far, this one included).
    Mulligan,
    /// `player` keeps (`amount`: its mulligans).
    Keep,
    /// A turn begins (`player`: the active player; `turn`: its number).
    Turn,
    /// A phase begins (CR 500.1; `how`: [`phase`]).
    Phase,
    /// A card or token changed zones (CR 400; `how`: [`cause`]).
    Move,
    /// `player`'s library was shuffled (CR 701.20).
    Shuffle,
    /// `player` looked at a card in a hidden zone it didn't know (a look or a reveal; `card` its
    /// identity, known to the looker and whoever knew it).
    Look,
    /// An item was put on the stack (`item`: its id; `player`: its controller; `how`: [`item_kind`]).
    StackPush,
    /// The item `item` begins to resolve (CR 608.2): its effects' entries follow.
    Resolving,
    /// The item `item` left the stack (`how`: [`leave`]); `snap` is it as it left.
    StackLeave,
    /// A mana ability of `obj` (or of the hand card `card`) was activated (CR 605.3).
    ManaAbility,
    /// `obj` attacks (CR 508.1): the planeswalker `obj2`, or else the player `player2`.
    Attack,
    /// `obj` blocks `obj2` (CR 509.1).
    Block,
    /// Damage was dealt (CR 120): by `obj` (`card` its identity), to the player `player2` or the
    /// permanent `obj2`; `how` 1: combat damage.
    Damage,
    /// `player`'s life total changed by `amount` (CR 119).
    Life,
    /// `amount` counters of kind `counter` were put on (> 0) or removed from (< 0) `obj` (CR 122).
    Counters,
    /// `player`'s poison (`how` 0) or energy (`how` 1) counters changed by `amount` (CR 122.1).
    PlayerCounters,
}

/// The number of kinds (`HistKind` as usize < KINDS).
pub const KINDS: usize = 18;

/// `Phase`'s `how`: the phases of a turn (CR 500.1).
pub mod phase {
    pub const BEGINNING: u8 = 0;
    pub const MAIN1: u8 = 1;
    pub const COMBAT: u8 = 2;
    pub const MAIN2: u8 = 3;
    pub const ENDING: u8 = 4;
    pub const N: usize = 5;
}

/// `Move`'s `how`: why the card moved, where the engine knows it (0: any other move).
pub mod cause {
    pub const MOVED: u8 = 0;
    pub const DRAW: u8 = 1;
    pub const PLAY_LAND: u8 = 2;
    pub const CAST: u8 = 3;
    pub const DISCARD: u8 = 4;
    pub const SACRIFICE: u8 = 5;
    pub const DESTROY: u8 = 6;
    pub const MILL: u8 = 7;
    pub const RESOLVED: u8 = 8;
    pub const COUNTERED: u8 = 9;
    pub const FIZZLED: u8 = 10;
    pub const MULLIGAN: u8 = 11;
    pub const TOKEN: u8 = 12;
    pub const N: usize = 13;
}

/// `StackPush`'s `how`: the item's kind.
pub mod item_kind {
    pub const SPELL: u8 = 0;
    pub const ACTIVATED: u8 = 1;
    pub const TRIGGERED: u8 = 2;
    pub const COPY: u8 = 3;
    pub const N: usize = 4;
}

/// `StackLeave`'s `how`.
pub mod leave {
    /// It resolved (CR 608.2n, 608.3).
    pub const RESOLVED: u8 = 0;
    /// It was countered (CR 701.6).
    pub const COUNTERED: u8 = 1;
    /// Every target was illegal (CR 608.2b), or an Aura spell's (608.3a).
    pub const FIZZLED: u8 = 2;
    /// Removed otherwise: a modal triggered ability with no mode (CR 700.2b), a spell moved by an effect.
    pub const REMOVED: u8 = 3;
    pub const N: usize = 4;
}

/// One entry (module docs).
#[derive(Clone, Debug)]
pub struct HistEv {
    pub kind: HistKind,
    pub how: u8,
    pub turn: u32,
    pub step: Step,
    pub active: PlayerId,
    pub player: Option<PlayerId>,
    pub player2: Option<PlayerId>,
    /// The card the entry names (its physical slot: the identity a world dealt it, `Game::hist_def`).
    pub card: Option<CardIdx>,
    /// Its identity as of the event, and who knew it then (bit p: player p).
    pub def: Option<DefId>,
    pub known: u8,
    pub obj: Option<ObjRef>,
    pub obj2: Option<ObjRef>,
    pub from: Zone,
    pub to: Zone,
    /// A move into a library: cards above it (0 the top; `u32::MAX` the bottom).
    pub place: Option<u32>,
    pub amount: i64,
    pub counter: Option<Counter>,
    /// A stack item's id (0: none; ids start at 1).
    pub item: u32,
    /// `StackLeave`: the item as it left, and the definition a stack slot shows for it.
    pub snap: Option<Arc<Snap>>,
}

impl HistEv {
    /// Equal in every field, the departed item the same snapshot (`Arc::ptr_eq`): the encoding's memo reuses an
    /// entry's tokens only for such an entry (`history_encode`, ENGINE.md 287.10). (Destructured: a new field is a
    /// compile error here.)
    pub(crate) fn same(&self, o: &HistEv) -> bool {
        let HistEv { kind, how, turn, step, active, player, player2, card, def, known, obj, obj2, from, to, place, amount, counter, item, snap } = self;
        *kind == o.kind
            && *how == o.how
            && *turn == o.turn
            && *step == o.step
            && *active == o.active
            && *player == o.player
            && *player2 == o.player2
            && *card == o.card
            && *def == o.def
            && *known == o.known
            && *obj == o.obj
            && *obj2 == o.obj2
            && *from == o.from
            && *to == o.to
            && *place == o.place
            && *amount == o.amount
            && *counter == o.counter
            && *item == o.item
            && match (snap, &o.snap) {
                (None, None) => true,
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                _ => false,
            }
    }
}

/// A `StackLeave` entry's item as it left (ENGINE.md 287.2).
#[derive(Clone, Debug)]
pub struct Snap {
    /// The definition a stack slot shows for it.
    pub def: DefId,
    pub item: StackItem,
    /// Its references to objects then live in a hidden zone (a hand-activated ability's source, a noted hand card):
    /// the history never names them (as `Game::hist` drops an entry's), so no reference of the public state tells
    /// that card apart.
    pub hidden: Vec<ObjRef>,
}

impl Snap {
    /// Every object `item` names: its source, its targets, its event's objects, its noted objects, the planeswalker
    /// it attacks.
    pub fn objects(item: &StackItem) -> impl Iterator<Item = ObjRef> + '_ {
        let source = match item.kind {
            crate::game::StackKind::Ability { source, .. } => Some(source),
            crate::game::StackKind::Spell { .. } => None,
        };
        let targets = item.targets.iter().filter_map(|&(_, t)| match t {
            crate::ids::Target::Obj(r) => Some(r),
            _ => None,
        });
        source.into_iter().chain(targets).chain([item.ev.obj, item.ev.obj2].into_iter().flatten()).chain(item.noted.iter().copied()).chain(item.attack_as.flatten())
    }

    /// Every stack item `item` names: its targets', its event's.
    pub fn items(item: &StackItem) -> impl Iterator<Item = u32> + '_ {
        let targets = item.targets.iter().filter_map(|&(_, t)| match t {
            crate::ids::Target::Stack(id) => Some(id),
            _ => None,
        });
        targets.chain((item.ev.item != 0).then_some(item.ev.item))
    }
}

/// Entries a chunk (`HistLog`).
pub(crate) const CHUNK: usize = 16;

/// The history: full chunks shared between clones, then the last partial chunk.
#[derive(Clone, Default, Debug)]
pub struct HistLog {
    full: Vec<Arc<[HistEv]>>,
    cur: Vec<HistEv>,
}

impl HistLog {
    pub fn len(&self) -> usize {
        self.full.len() * CHUNK + self.cur.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn push(&mut self, e: HistEv) {
        self.cur.push(e);
        if self.cur.len() == CHUNK {
            let c: Vec<HistEv> = std::mem::take(&mut self.cur);
            self.full.push(Arc::from(c));
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &HistEv> {
        self.full.iter().flat_map(|c| c.iter()).chain(self.cur.iter())
    }

    /// The full chunks, each shared by every clone made after it filled (`CHUNK` entries each): the encoding's memo
    /// tells a game's lineage and its unchanged entries by them (`history_encode`, ENGINE.md 287.10).
    pub(crate) fn chunks(&self) -> &[Arc<[HistEv]>] {
        &self.full
    }

    pub fn get(&self, i: usize) -> Option<&HistEv> {
        let (k, j) = (i / CHUNK, i % CHUNK);
        if k < self.full.len() {
            Some(&self.full[k][j])
        } else if k == self.full.len() {
            self.cur.get(j)
        } else {
            None
        }
    }

    /// Back to the first `n` entries.
    pub fn truncate(&mut self, n: usize) {
        if n >= self.len() {
            return;
        }
        if n >= self.full.len() * CHUNK {
            self.cur.truncate(n - self.full.len() * CHUNK);
            return;
        }
        let mut all: Vec<HistEv> = self.iter().take(n).cloned().collect();
        self.full.clear();
        self.cur.clear();
        for e in all.drain(..) {
            self.push(e);
        }
    }

    /// The last entry.
    pub fn last(&self) -> Option<&HistEv> {
        self.len().checked_sub(1).and_then(|i| self.get(i))
    }

    /// Change the last entry (the public-state gate's perturbations).
    #[doc(hidden)]
    pub fn edit_last(&mut self, f: impl FnOnce(&mut HistEv)) -> bool {
        let n = self.len();
        let Some(mut e) = self.last().cloned() else { return false };
        f(&mut e);
        self.truncate(n - 1);
        self.push(e);
        true
    }

    /// Append an entry built by `f` from a copy of the last one (the public-state gate's perturbation).
    #[doc(hidden)]
    pub fn push_copy(&mut self, f: impl FnOnce(&mut HistEv)) {
        if let Some(mut e) = self.last().cloned() {
            f(&mut e);
            self.push(e);
        }
    }
}

impl Game {
    /// A new entry of kind `k` at this moment of the game (its turn, step and active player).
    pub(crate) fn hist_ev(&self, k: HistKind) -> HistEv {
        HistEv {
            kind: k,
            how: 0,
            turn: self.turn.number,
            step: self.turn.step,
            active: self.turn.active,
            player: None,
            player2: None,
            card: None,
            def: None,
            known: 0,
            obj: None,
            obj2: None,
            from: Zone::Nowhere,
            to: Zone::Nowhere,
            place: None,
            amount: 0,
            counter: None,
            item: 0,
            snap: None,
        }
    }

    /// Record an entry.
    #[inline]
    pub(crate) fn hist(&mut self, mut e: HistEv) {
        // (Only objects of public zones: a reference to a hidden one would tell, by going stale, a move
        // nobody saw - Brainstorm putting back a revealed card. Module docs.)
        for r in [&mut e.obj, &mut e.obj2] {
            if r.is_some_and(|x| self.live(x) && !crate::az::history_encode::public_zone(self.objs[x.idx.i()].zone)) {
                *r = None;
            }
        }
        self.history.push(e);
    }

    /// An entry of kind `k` about player `p`.
    pub(crate) fn hist_player(&mut self, k: HistKind, p: PlayerId, amount: i64, how: u8) {
        let mut e = self.hist_ev(k);
        e.player = Some(p);
        e.amount = amount;
        e.how = how;
        self.hist(e);
    }

    /// The history (the encoding, the view, tests).
    pub fn history(&self) -> &HistLog {
        &self.history
    }

    /// The identity entry `e` shows `viewer`, if `viewer` knew it (module docs): the recorded one, or - in a
    /// world dealt for another viewer (`observer`), an entry that viewer did not know - the identity the deal
    /// gave its card.
    /// Who knew entry `e`'s card, as `viewer` can tell (ENGINE.md 286.4): its own bit, and another player's only
    /// where `viewer` can tell the card apart - it sees the identity, or the card went to a public zone - or that
    /// player knew it by the entry's own kind (its look, a card from or into its hand). A card that stays hidden
    /// and that `viewer` cannot follow may be either of several, which another player knew or not (a card put back
    /// on top after a look, of two where it knew one already).
    pub(crate) fn hist_known(&self, e: &HistEv, viewer: PlayerId) -> u8 {
        if e.card.is_none() || !e.to.is_hidden() && e.kind != HistKind::Look || self.hist_def(e, viewer).is_some() {
            return e.known;
        }
        let mut k = e.known & (1 << viewer);
        if let Some(q) = e.player.filter(|&q| q != viewer) {
            if e.kind == HistKind::Look || e.from == Zone::Hand || e.to == Zone::Hand {
                k |= e.known & (1 << q);
            }
        }
        k
    }

    pub(crate) fn hist_def(&self, e: &HistEv, viewer: PlayerId) -> Option<DefId> {
        if e.known >> viewer & 1 == 0 {
            return None;
        }
        match (self.observer, e.card) {
            (Some(o), Some(c)) if e.known >> o & 1 == 0 => Some(self.ident(c)),
            _ => e.def,
        }
    }

    /// A stack item was just put on the stack (its id `id`): its push entry.
    pub(crate) fn hist_item_pushed(&mut self, id: u32, kind: u8) {
        let Some(it) = self.stack.iter().find(|s| s.id == id) else { return };
        let mut e = self.hist_ev(HistKind::StackPush);
        e.item = id;
        e.player = Some(it.controller);
        e.how = kind;
        match it.kind {
            crate::game::StackKind::Spell { card } => {
                e.card = Some(card);
                e.def = Some(self.ident(card));
                e.known = self.hist_spell_known(card);
                e.obj = Some(self.obj_ref(card));
            }
            crate::game::StackKind::Ability { ability, source } => {
                e.def = Some(ability.def);
                e.known = 0b11;
                e.obj = Some(source);
            }
        }
        self.hist(e);
    }

    /// `n` counters of kind `k` were put on (> 0) or removed from (< 0) `c`.
    pub(crate) fn hist_counters(&mut self, c: CardIdx, k: Counter, n: i64) {
        let mut e = self.hist_ev(HistKind::Counters);
        e.player = Some(self.objs[c.i()].controller);
        e.card = Some(c);
        e.obj = Some(self.obj_ref(c));
        e.counter = Some(k);
        e.amount = n;
        self.hist(e);
    }

    /// Who knows the identity of the spell `card` on the stack: everyone, a face-down spell's
    /// (CR 708.2) only those whose bit its object holds.
    fn hist_spell_known(&self, card: CardIdx) -> u8 {
        if self.hidden_obj(card) {
            self.objs[card.i()].known
        } else {
            0b11
        }
    }

    /// Stack item `item` left the stack (`how`: [`leave`]).
    pub(crate) fn hist_item_left(&mut self, item: &StackItem, how: u8) {
        let def = match item.kind {
            crate::game::StackKind::Spell { card } => self.ident(card),
            crate::game::StackKind::Ability { ability, .. } => ability.def,
        };
        let mut e = self.hist_ev(HistKind::StackLeave);
        e.item = item.id;
        e.player = Some(item.controller);
        e.how = how;
        e.def = Some(def);
        e.known = 0b11;
        if let crate::game::StackKind::Spell { card } = item.kind {
            e.card = Some(card);
            e.known = self.hist_spell_known(card);
        }
        let mut hidden: Vec<ObjRef> =
            Snap::objects(item).filter(|&r| self.live(r) && !crate::az::history_encode::public_zone(self.objs[r.idx.i()].zone)).collect();
        hidden.sort_by_key(|r| (r.idx.i(), r.inc));
        hidden.dedup();
        e.snap = Some(Arc::new(Snap { def, item: item.clone(), hidden }));
        self.hist(e);
    }
}
