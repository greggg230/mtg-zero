//! The game history's segments (ENGINE.md 286, 287; `crate::history`): layout v9's (the game `mtg`, after
//! layout v8's segments) and the EoE layout 7's (the game `mtg_eoe`, after layout 6's head). Four tail-only
//! **memory** segments (zero-core docs/az.md 88): the network does not run them through its blocks as tokens -
//! each block's tokens read them by a cross-attention -, so a row's cost grows with its state, not with the
//! game's length; a v8 (EoE: layout 6) network widens onto them exactly (the reads' output maps start at 0).
//!
//! **A token is written from its entry alone** (ENGINE.md 287.2): what the viewer saw of the event, never
//! where its objects are now. So an entry's token is the same in every later row of the viewer (bar the
//! simultaneous moves of `hist_order`, sorted as a run grows), and the shards store a game's history once a
//! seat (the three **prefix** segments, zero-core docs/az.md 88.3). An object an entry names is written by its
//! **key**: the index (in the viewer's order) of the first entry that named it - a card entering a public zone
//! is named by its move's own entry -, a stack item by the first entry about it (its push). What exists now
//! is the fourth segment's (`history_links`, mutable): each live object of a public zone with a place (the
//! battlefield, the stack, exile, phased out) and each stack item that has a key, by its key and its live
//! reference (`rf::*`, as the state's tokens name it), and the history's length and the turn.
//!
//! * **`history`** (`hs::*`, slot = the entry's index since the game began): one token per entry - its kind
//!   and `how`, when (turn number, step, the active player), who (its players, relative to the frame's), the
//!   card's identity where the viewer knew it (the card code; `Game::hist_def`) and who knew it, the zones of
//!   a move and a library place, an amount (exact), the objects it names (`hk::*`: their owner and key), the
//!   stack item it is about (its key), a kind of counters.
//! * **`history_items`** (slot = the entry's index): a `StackLeave` entry's item as it left, as a stack slot
//!   shows an item (`encode::STACK_W`: modes, X, costs, its source and event by key), from the item alone.
//! * **`history_relations`** (`hr::*`): that item's targets, divisions, noted objects and spliced cards as
//!   `stack_relations` tokens show an item's (objects by key), each with the entry's index.
//! * **`history_links`** (`hl::*`): the now (the history's length, the turn), then the live objects and stack
//!   items of the history in key order.
//!
//! The whole game, uncapped: every entry is a token (ENGINE.md 286.6, 287's counts).

use zero_search::tail::TailBuf;

use super::encode::{code, squash, CODE, STACK_W};
use super::tail_encode::{ct, rf, zone_index, Cx, SR_W};
use crate::game::{Game, Step};
use crate::history::{HistEv, HistKind, Snap, KINDS};
use crate::ids::{ObjRef, PlayerId, Zone};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

/// n's binary digits, least significant first.
fn bits(out: &mut [f32], n: u64) {
    for (b, x) in out.iter_mut().enumerate() {
        *x = (n >> b & 1) as f32;
    }
}

/// The index of a step in the `STEP` one-hot (exhaustive: a new step is a compile error here).
fn step_index(s: Step) -> usize {
    match s {
        Step::Setup => 0,
        Step::Untap => 1,
        Step::Upkeep => 2,
        Step::Draw => 3,
        Step::Main1 => 4,
        Step::BeginCombat => 5,
        Step::DeclareAttackers => 6,
        Step::DeclareBlockers => 7,
        Step::FirstStrikeDamage => 8,
        Step::CombatDamage => 9,
        Step::EndCombat => 10,
        Step::Main2 => 11,
        Step::End => 12,
        Step::Cleanup => 13,
    }
}

/// A history reference (ENGINE.md 287.2): an object (or stack item) by its key - the index of the first entry that
/// named it, in the viewer's order - and its owner (an item: its controller) relative to the frame, never by where it
/// is now. `KEYED` 0: named by no entry before (a target the history never met).
pub mod hk {
    pub const PRESENT: usize = 0;
    pub const MINE: usize = 1;
    pub const THEIRS: usize = 2;
    pub const KEYED: usize = 3;
    /// The key / 256 squashed, and its 32 binary digits.
    pub const KEY: usize = 4;
    pub const KEY_BITS: usize = 5;
    pub const W: usize = KEY_BITS + 32;
}
const _: () = assert!(hk::W <= rf::W);

/// The `history` token (after the card code: the entry's identity where the viewer knew it).
pub mod hs {
    use super::{ct, hk, rf, KINDS};
    pub const PRESENT: usize = 0;
    pub const KIND: usize = 1;
    /// `how`: one-hot (every kind's `how` is below 16).
    pub const HOW: usize = KIND + KINDS;
    pub const HOWS: usize = 16;
    /// The card code holds the identity the viewer knew (else zero).
    pub const HAS_DEF: usize = HOW + HOWS;
    pub const TURN: usize = HAS_DEF + 1;
    pub const TURN_BITS: usize = TURN + 1;
    pub const STEP: usize = TURN_BITS + 16;
    pub const STEPS: usize = 14;
    pub const ACTIVE_ME: usize = STEP + STEPS;
    pub const ACTIVE_OPP: usize = ACTIVE_ME + 1;
    pub const PLAYER_ME: usize = ACTIVE_OPP + 1;
    pub const PLAYER_OPP: usize = PLAYER_ME + 1;
    pub const PLAYER2_ME: usize = PLAYER_OPP + 1;
    pub const PLAYER2_OPP: usize = PLAYER2_ME + 1;
    /// Who knew the identity as of the entry: the frame's player, the other.
    pub const KNOWN_ME: usize = PLAYER2_OPP + 1;
    pub const KNOWN_OPP: usize = KNOWN_ME + 1;
    pub const FROM: usize = KNOWN_OPP + 1;
    pub const TO: usize = FROM + rf::ZONES;
    /// A move into a library: top, bottom, or cards above it (/ 8, squashed; binary digits).
    pub const PLACE: usize = TO + rf::ZONES;
    pub const PLACE_TOP: usize = PLACE + 1;
    pub const PLACE_BOTTOM: usize = PLACE_TOP + 1;
    pub const PLACE_N: usize = PLACE_BOTTOM + 1;
    pub const PLACE_BITS: usize = PLACE_N + 1;
    /// The amount: / 8 squashed with its sign, negative, its magnitude's 64 binary digits.
    pub const AMOUNT: usize = PLACE_BITS + 32;
    pub const NEG: usize = AMOUNT + 1;
    pub const AMOUNT_BITS: usize = NEG + 1;
    /// The objects it names (`hk::*`).
    pub const OBJ: usize = AMOUNT_BITS + 64;
    pub const OBJ2: usize = OBJ + hk::W;
    /// The stack item it is about (`hk::*`: its key; its controller's side).
    pub const ITEM: usize = OBJ2 + hk::W;
    /// Counters: their kind (`ct::*`'s kind floats, KIND .. COUNT; the amount is `AMOUNT`'s).
    pub const COUNTER: usize = ITEM + hk::W;
    pub const COUNTER_W: usize = ct::COUNT - ct::KIND;
    pub const W: usize = COUNTER + COUNTER_W;
}
pub const HS_W: usize = CODE + hs::W;

/// The `history_items` token: a stack slot's floats (`encode::STACK_W`, the card code first) of the item as it left,
/// written from the item alone (`Cx::hist`: its references by key, nothing of where things are now). Its slot is the
/// entry's index.
pub const HI_W: usize = STACK_W;

/// The `history_relations` token: a `stack_relations` token's floats (the card code first, `sr::*`; an object by key,
/// `hk::*` in `sr::OBJ`) of a `history_items` item, and the entry's index.
pub mod hr {
    pub const ENTRY: usize = super::SR_W;
    pub const ENTRY_BITS: usize = ENTRY + 1;
    pub const W: usize = ENTRY_BITS + 32;
}
pub const HR_W: usize = hr::W;

/// The `history_links` token (after the card code: a live object's identity as the state shows it): the now (slot
/// 0: the history's length and the turn), or a live object / stack item of the history by its key and where it is.
pub mod hl {
    use super::rf;
    pub const PRESENT: usize = 0;
    pub const NOW: usize = 1;
    pub const OBJECT: usize = 2;
    pub const ITEM: usize = 3;
    /// The key / 256 squashed, and its 32 binary digits.
    pub const KEY: usize = 4;
    pub const KEY_BITS: usize = KEY + 1;
    /// The now: the history's entries / 256 squashed and their 32 binary digits; the turn / 16 and its 16.
    pub const N: usize = KEY_BITS + 32;
    pub const N_BITS: usize = N + 1;
    pub const TURN: usize = N_BITS + 32;
    pub const TURN_BITS: usize = TURN + 1;
    /// The object's (item's) live reference (`rf::*`: zone, side, place, identity digits).
    pub const REF: usize = TURN_BITS + 16;
    pub const W: usize = REF + rf::W;
}
pub const HL_W: usize = CODE + hl::W;

/// The history's four segment ids in a layout: `history`, `history_items`, `history_relations`, `history_links`.
#[derive(Clone, Copy)]
pub(crate) struct HistSegs {
    pub history: u16,
    pub items: u16,
    pub relations: u16,
    pub links: u16,
}

/// The keys of the viewer's history (ENGINE.md 287.2): each object (`ObjRef` as (card index, incarnation)) and each
/// stack item id the history names, with the index (in the viewer's order) of the first entry naming it.
#[derive(Default, Clone, Debug)]
pub(crate) struct HistKeys {
    objs: Vec<(u64, u32, ObjRef)>,
    items: Vec<(u32, u32)>,
}

fn obj_word(r: ObjRef) -> u64 {
    ((r.idx.i() as u64) << 32) | r.inc as u64
}

impl HistKeys {
    /// The keys of the entries `order` (`viewer`'s order of the history, `hist_order`): each object and item at its
    /// first entry - the entry's own, then those of its departed item where `viewer` sees it (`write_history`; not
    /// one that was in a hidden zone then, `Snap::hidden`: it stays unkeyed, written as no reference).
    pub(crate) fn of(g: &Game, viewer: PlayerId, order: &[usize]) -> HistKeys {
        let h = g.history();
        let mut objs: Vec<(u64, u32, ObjRef)> = Vec::new();
        let mut items: Vec<(u32, u32)> = Vec::new();
        for (i, &at) in order.iter().enumerate() {
            let e = h.get(at).expect("an entry");
            let i = i as u32;
            keyed_of(g, viewer, e, |x| match x {
                Ok(r) => objs.push((obj_word(r), i, r)),
                Err(id) => items.push((id, i)),
            });
        }
        // (the first entry of each: stable sorts keep the order met within a key)
        objs.sort_by_key(|x| x.0);
        objs.dedup_by_key(|x| x.0);
        items.sort_by_key(|x| x.0);
        items.dedup_by_key(|x| x.0);
        HistKeys { objs, items }
    }

    /// Key what entry `i` (in the viewer's order) names that no entry before it named (`keyed_of`): `of`, one entry
    /// at a time, in order (the memo's, ENGINE.md 287.10).
    /// -> whether it keyed a new object.
    fn add(&mut self, x: Result<ObjRef, u32>, i: u32) -> bool {
        match x {
            Ok(r) => {
                let w = obj_word(r);
                match self.objs.binary_search_by_key(&w, |x| x.0) {
                    Err(at) => {
                        self.objs.insert(at, (w, i, r));
                        true
                    }
                    Ok(_) => false,
                }
            }
            Err(id) => {
                if let Err(at) = self.items.binary_search_by_key(&id, |x| x.0) {
                    self.items.insert(at, (id, i));
                }
                false
            }
        }
    }

    /// Back to the keys of the first `p` entries.
    fn truncate(&mut self, p: u32) {
        self.objs.retain(|x| x.1 < p);
        self.items.retain(|x| x.1 < p);
    }

    pub(crate) fn obj(&self, r: ObjRef) -> Option<u32> {
        let w = obj_word(r);
        self.objs.binary_search_by_key(&w, |x| x.0).ok().map(|i| self.objs[i].1)
    }

    /// Keys a fact of an entry (`history_view`): its key, or an unkeyed reference's mark.
    pub(crate) fn obj_or(&self, r: ObjRef) -> u64 {
        self.obj(r).map_or(u64::MAX - 1, |k| k as u64)
    }

    pub(crate) fn item(&self, id: u32) -> Option<u32> {
        self.items.binary_search_by_key(&id, |x| x.0).ok().map(|i| self.items[i].1)
    }

    /// The keyed objects, by key (several at a key: by card slot - an entry names two objects, `obj` and `obj2`, of
    /// one card at most when one is a new object of the other, of which one is gone).
    fn objs_by_key(&self) -> Vec<(u32, ObjRef)> {
        let mut v: Vec<(u32, u64, ObjRef)> = self.objs.iter().map(|&(w, k, r)| (k, w, r)).collect();
        v.sort_by_key(|x| (x.0, x.1));
        v.into_iter().map(|x| (x.0, x.2)).collect()
    }
}

/// What entry `e` keys for `viewer` (`HistKeys::of`), in order: its objects (Ok) and stack items (Err) - the entry's own,
/// then its departed item's where `viewer` sees it, but not an object that was in a hidden zone then (`Snap::hidden`).
fn keyed_of(g: &Game, viewer: PlayerId, e: &HistEv, mut f: impl FnMut(Result<ObjRef, u32>)) {
    for r in [e.obj, e.obj2].into_iter().flatten() {
        f(Ok(r));
    }
    if e.item != 0 {
        f(Err(e.item));
    }
    if let (Some(s), true) = (&e.snap, g.hist_def(e, viewer).is_some()) {
        for r in Snap::objects(&s.item).filter(|r| !s.hidden.contains(r)) {
            f(Ok(r));
        }
        for id in Snap::items(&s.item) {
            f(Err(id));
        }
    }
}

/// A history reference (`hk::*`) of key `key`, side `mine` (None: not written). An unkeyed object (`Snap::hidden`)
/// is written as no reference; an unkeyed item, present.
pub(crate) fn write_hkey(out: &mut [f32], key: Option<u32>, mine: Option<bool>) {
    if key.is_none() && mine.is_some() {
        return;
    }
    out[hk::PRESENT] = 1.0;
    if let Some(m) = mine {
        out[if m { hk::MINE } else { hk::THEIRS }] = 1.0;
    }
    if let Some(k) = key {
        out[hk::KEYED] = 1.0;
        out[hk::KEY] = squash(k as f32 / 256.0);
        bits(&mut out[hk::KEY_BITS..hk::KEY_BITS + 32], k as u64);
    }
}

/// One `history` token's floats (`HS_W`) of entry `e`, the `i`-th in the viewer's order, for `cx`'s viewer (its
/// frame, its knowledge): from the entry alone and the viewer's keys.
fn history_token(cx: &Cx, keys: &HistKeys, e: &HistEv, x: &mut [f32]) {
    let g = cx.g;
    let def = g.hist_def(e, cx.knower);
    if let Some(d) = def {
        code(&mut x[..CODE], g.db, cx.ids, d);
    }
    let s = &mut x[CODE..];
    s[hs::PRESENT] = 1.0;
    s[hs::KIND + e.kind as usize] = 1.0;
    s[hs::HOW + (e.how as usize).min(hs::HOWS - 1)] = 1.0;
    s[hs::HAS_DEF] = def.is_some() as u8 as f32;
    s[hs::TURN] = squash(e.turn as f32 / 16.0);
    bits(&mut s[hs::TURN_BITS..hs::TURN_BITS + 16], e.turn as u64);
    s[hs::STEP + step_index(e.step)] = 1.0;
    let side = |p: PlayerId, me: usize, opp: usize| if p == cx.me { me } else { opp };
    s[side(e.active, hs::ACTIVE_ME, hs::ACTIVE_OPP)] = 1.0;
    if let Some(p) = e.player {
        s[side(p, hs::PLAYER_ME, hs::PLAYER_OPP)] = 1.0;
    }
    if let Some(p) = e.player2 {
        s[side(p, hs::PLAYER2_ME, hs::PLAYER2_OPP)] = 1.0;
    }
    let known = g.hist_known(e, cx.knower);
    s[hs::KNOWN_ME] = (known >> cx.me & 1) as f32;
    s[hs::KNOWN_OPP] = (known >> cx.op_ & 1) as f32;
    if e.kind == HistKind::Move || e.kind == HistKind::Look || e.kind == HistKind::ManaAbility {
        s[hs::FROM + zone_index(e.from)] = 1.0;
    }
    if e.kind == HistKind::Move {
        s[hs::TO + zone_index(e.to)] = 1.0;
    }
    if let Some(p) = e.place {
        s[hs::PLACE] = 1.0;
        match p {
            0 => s[hs::PLACE_TOP] = 1.0,
            u32::MAX => s[hs::PLACE_BOTTOM] = 1.0,
            k => {
                s[hs::PLACE_N] = squash(k as f32 / 8.0);
                bits(&mut s[hs::PLACE_BITS..hs::PLACE_BITS + 32], k as u64);
            }
        }
    }
    if e.amount != 0 {
        s[hs::AMOUNT] = squash(e.amount as f32 / 8.0);
        s[hs::NEG] = (e.amount < 0) as u8 as f32;
        bits(&mut s[hs::AMOUNT_BITS..hs::AMOUNT_BITS + 64], e.amount.unsigned_abs());
    }
    let owner = |r: ObjRef| g.objs[r.idx.i()].owner == cx.me;
    if let Some(r) = e.obj {
        write_hkey(&mut s[hs::OBJ..hs::OBJ + hk::W], keys.obj(r), Some(owner(r)));
    }
    if let Some(r) = e.obj2 {
        write_hkey(&mut s[hs::OBJ2..hs::OBJ2 + hk::W], keys.obj(r), Some(owner(r)));
    }
    if e.item != 0 {
        // (the item's controller: the entry's player for the kinds about an item - push, resolving, leave)
        write_hkey(&mut s[hs::ITEM..hs::ITEM + hk::W], keys.item(e.item), e.player.map(|p| p == cx.me));
    }
    if let Some(k) = e.counter {
        let mut c = [0.0f32; ct::W];
        super::tail_encode::counter_floats(g, &mut c, k, 0);
        s[hs::COUNTER..hs::COUNTER + hs::COUNTER_W].copy_from_slice(&c[ct::KIND..ct::COUNT]);
    }
}

/// The history's tokens (module docs), after every other token of the row.
pub(crate) fn write_history(cx: &Cx, tail: &mut TailBuf, sg: HistSegs) {
    let g = cx.g;
    let h = g.history();
    let order = hist_order(g, cx.knower);
    // (a history of a full chunk or more: through the memo, written bit for bit as below, ENGINE.md 287.10)
    if memo_on() && !h.chunks().is_empty() {
        let mut memo = memo_of(cx, false);
        if memo.is_poisoned() {
            memo = memo_of(cx, true);
        }
        // (a memo another thread is writing through - a copy of the game searched at once elsewhere - is not waited
        // for: this row is written afresh, the same row)
        let guard = memo.try_lock().ok();
        if let Some(mut m) = guard {
            let mut st = history_memo_stats();
            write_history_memo(cx, tail, sg, &order, &mut m, &mut st);
            STATS.with(|s| s.set(st));
            return;
        }
    }
    cx.set_hist(Some(HistKeys::of(g, cx.knower, &order)));
    {
        let kb = cx.hist_keys();
        let keys = kb.as_ref().expect("the keys");
        let mut kr = 0u32;
        // (slot i: the i-th entry in the knower's order, `hist_order`)
        for (i, &at) in order.iter().enumerate() {
            let e = h.get(at).expect("an entry");
            history_token(cx, keys, e, tail.token(sg.history, i as u32));
            // The item as it left (a face-down spell's only to a viewer who knew it: its identity is the slot's), from
            // the item alone: its references by key (`Cx::hist`).
            if let (Some(s), true) = (&e.snap, g.hist_def(e, cx.knower).is_some()) {
                g.write_departed_item(cx, s.def, &s.item, tail.token(sg.items, i as u32));
                super::tail_encode::item_relations(cx, &s.item, None, tail, sg.relations, &mut kr, Some((hr::ENTRY, i, 32)));
            }
        }
    }
    let keys = cx.set_hist(None).expect("the keys");
    write_links(cx, &keys, &keys.objs_by_key(), order.len(), tail, sg.links);
}

/// The places of the live objects with a place (`history_links`): the battlefield, the stack, exile, phased out.
fn linked_zone(z: Zone) -> bool {
    matches!(z, Zone::Battlefield | Zone::Stack | Zone::Exile | Zone::PhasedOut)
}

/// The `history_links` tokens: the now (slot 0), then each keyed live object of a zone with places (`linked_zone`)
/// and each keyed stack item on the stack, by key (objects first at a key an object and an item share).
/// (`by_key`: `keys.objs_by_key()`.)
fn write_links(cx: &Cx, keys: &HistKeys, by_key: &[(u32, ObjRef)], n: usize, tail: &mut TailBuf, sg: u16) {
    // (no entries, nothing to link: an empty history writes no token at all - a row before the game's first entry has
    // no memory, as a layout without the history, ENGINE.md 287.2)
    if n == 0 {
        return;
    }
    let g = cx.g;
    {
        let x = tail.token(sg, 0);
        let s = &mut x[CODE..];
        s[hl::PRESENT] = 1.0;
        s[hl::NOW] = 1.0;
        s[hl::N] = squash(n as f32 / 256.0);
        bits(&mut s[hl::N_BITS..hl::N_BITS + 32], n as u64);
        s[hl::TURN] = squash(g.turn.number as f32 / 16.0);
        bits(&mut s[hl::TURN_BITS..hl::TURN_BITS + 16], g.turn.number as u64);
    }
    // (key, then an object before an item, then the object's card slot / the item's place from the top)
    let mut links: Vec<(u32, u8, u64, Result<ObjRef, u32>)> = Vec::new();
    for &(k, r) in by_key {
        if cx.live(r) && linked_zone(g.objs[r.idx.i()].zone) {
            links.push((k, 0, obj_word(r), Ok(r)));
        }
    }
    for it in g.stack.iter() {
        if let Some(k) = keys.item(it.id) {
            links.push((k, 1, cx.stack_pos(it.id).unwrap_or(0) as u64, Err(it.id)));
        }
    }
    links.sort_by_key(|x| (x.0, x.1, x.2));
    for (j, &(k, _, _, what)) in links.iter().enumerate() {
        let x = tail.token(sg, j as u32 + 1);
        if let Ok(r) = what {
            if let Some(d) = cx.ref_def(r) {
                code(&mut x[..CODE], g.db, cx.ids, d);
            }
        }
        let s = &mut x[CODE..];
        s[hl::PRESENT] = 1.0;
        s[if what.is_ok() { hl::OBJECT } else { hl::ITEM }] = 1.0;
        s[hl::KEY] = squash(k as f32 / 256.0);
        bits(&mut s[hl::KEY_BITS..hl::KEY_BITS + 32], k as u64);
        match what {
            Ok(r) => cx.write_ref(&mut s[hl::REF..hl::REF + rf::W], r),
            Err(id) => cx.write_item_ref(&mut s[hl::REF..hl::REF + rf::W], id),
        }
    }
}

// ---- the memo: a row re-encodes only the entries that changed (ENGINE.md 287.10) ------------------

/// What an entry's tokens read beyond the entry itself (`history_token`, `write_departed_item`, `item_relations`
/// in history mode) and the viewer's frame (a memo's `knower`, `me`, `db`): the identity the viewer sees
/// (`Game::hist_def`: a world's deal), whether the departed spell's card is a copy (`Game::is_copy_obj`), and the owner of
/// every object it writes (`hk::MINE`). The keys it writes are checked apart (`Slot::keys`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Desc {
    def: Option<crate::ids::DefId>,
    copy: bool,
    /// Bit j: the j-th object written (`written_objs`) is the frame player's (the first 64).
    owners: u64,
    n: u32,
}

impl Desc {
    /// An entry writing more than 64 objects is never reused (its owners are not all in `owners`).
    fn reusable(&self) -> bool {
        self.n <= 64
    }
}

/// The objects whose owner (and key) entry `e`'s tokens write (`vis`: its departed item is shown): `obj`, `obj2`, and
/// every object of the item (`Snap::objects`: its source, targets, event's objects, noted objects, the planeswalker it
/// attacks).
fn written_objs(e: &HistEv, vis: bool, mut f: impl FnMut(ObjRef)) {
    for r in [e.obj, e.obj2].into_iter().flatten() {
        f(r);
    }
    if let (Some(s), true) = (&e.snap, vis) {
        for r in Snap::objects(&s.item) {
            f(r);
        }
    }
}

fn desc_of(cx: &Cx, e: &HistEv) -> Desc {
    let g = cx.g;
    let def = g.hist_def(e, cx.knower);
    let (mut owners, mut n) = (0u64, 0u32);
    written_objs(e, def.is_some(), |r| {
        if n < 64 && g.objs[r.idx.i()].owner == cx.me {
            owners |= 1 << n;
        }
        n += 1;
    });
    let copy = match (&e.snap, def) {
        (Some(s), Some(_)) => match s.item.kind {
            crate::game::StackKind::Spell { card } => g.is_copy_obj(card),
            crate::game::StackKind::Ability { .. } => false,
        },
        _ => false,
    };
    Desc { def, copy, owners, n }
}

/// The keys entry `e`'s tokens write, in a fixed order: each written object's (`written_objs`; none: `u32::MAX`), its
/// item's, its departed item's items' (`Snap::items`).
fn slot_keys(keys: &HistKeys, e: &HistEv, vis: bool, mut f: impl FnMut(u32)) {
    written_objs(e, vis, |r| f(keys.obj(r).unwrap_or(u32::MAX)));
    if e.item != 0 {
        f(keys.item(e.item).unwrap_or(u32::MAX));
    }
    if let (Some(s), true) = (&e.snap, vis) {
        for id in Snap::items(&s.item) {
            f(keys.item(id).unwrap_or(u32::MAX));
        }
    }
}

/// A memoized token: its segment and its non-zero floats (column, value; a float is non-zero by its bits, so a -0.0
/// is kept).
struct Tok {
    seg: u16,
    col: Vec<u16>,
    val: Vec<f32>,
}

/// A memo's entry at a place of the viewer's order: the entry (a copy: its departed item shared), what its tokens
/// read beyond it (`Desc`), the keys they write (`slot_keys`) and its tokens (`history`, `history_items`,
/// `history_relations`; a relation's slot is the row's count of relations before it, given when it is written).
struct Slot {
    at: usize,
    ev: HistEv,
    desc: Desc,
    keys: Vec<u32>,
    toks: Vec<Tok>,
}

/// One viewer's memo of one game's lineage (every clone of a game shares the history's full chunks: the first one
/// names the lineage), as of the last row written through it: its slots are that row's entries in order, `keys` that
/// order's keys (`HistKeys::of`) and `by_key` their `objs_by_key`, `chunks` that history's full chunks.
struct Memo {
    chunks: Vec<Arc<[HistEv]>>,
    slots: Vec<Slot>,
    keys: HistKeys,
    by_key: Vec<(u32, ObjRef)>,
    raw: Vec<bool>,
    /// Which of the last row's places reused the memo's tokens.
    reuse: Vec<bool>,
    /// The last row's tokens of each entry segment (`history`, `history_items`, `history_relations`), contiguous;
    /// `next` the row being built.
    flat: [Flat; 3],
    next: [Flat; 3],
    /// A new entry's tokens are written here first (`capture`).
    scratch: Option<TailBuf>,
}

/// A row's tokens of one segment (ENGINE.md 287.16): token j is (`slots[j]`, its non-zeros `col` / `val` up to
/// `ends[j]`); `ent[i]`: the tokens of the row's places up to i. A run of places whose tokens are the memo's is one copy.
#[derive(Default)]
struct Flat {
    slots: Vec<u32>,
    ends: Vec<u32>,
    col: Vec<u16>,
    val: Vec<f32>,
    ent: Vec<u32>,
}

impl Flat {
    fn clear(&mut self) {
        self.slots.clear();
        self.ends.clear();
        self.col.clear();
        self.val.clear();
        self.ent.clear();
    }
    /// The places a..b's tokens of `old` appended.
    fn copy_run(&mut self, old: &Flat, a: usize, b: usize) {
        let t0 = if a == 0 { 0 } else { old.ent[a - 1] as usize };
        let t1 = old.ent[b - 1] as usize;
        let nz = |t: usize| if t == 0 { 0 } else { old.ends[t - 1] };
        let (z0, z1) = (nz(t0), nz(t1));
        let (tb, zb) = (self.slots.len() as u32, self.col.len() as u32);
        self.slots.extend_from_slice(&old.slots[t0..t1]);
        self.ends.extend(old.ends[t0..t1].iter().map(|&e| e - z0 + zb));
        self.col.extend_from_slice(&old.col[z0 as usize..z1 as usize]);
        self.val.extend_from_slice(&old.val[z0 as usize..z1 as usize]);
        self.ent.extend(old.ent[a..b].iter().map(|&e| e - t0 as u32 + tb));
    }
}

/// What this thread did through the memos (`history_memo_stats`): rows written through a memo, entries whose tokens were
/// reused and entries written, rows whose order of the memo's places differed from the memo's (`hist_order` sorted a
/// run otherwise: another world, another entry), rows whose keys were rebuilt from an earlier entry than the memo's
/// last.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct MemoStats {
    pub rows: u64,
    pub reused: u64,
    pub written: u64,
    pub reordered: u64,
    pub rekeyed: u64,
}

/// The memos of every live game lineage and viewer, shared by every thread (ENGINE.md 287.16): a search's games
/// move between the driver's threads from batch to batch, so a memo kept per thread met each game once in a while
/// (a thread holding at most 64 against hundreds of games and viewers: most rows missed). Keyed by the lineage's first
/// chunk (its address: the entry holds the chunk, so the address is not reused while it lives), the knower, the frame
/// seat and the card database; `used` the clock at its last use.
type MemoKey = (usize, PlayerId, PlayerId, usize);

struct MemoEntry {
    root: Arc<[HistEv]>,
    used: u64,
    memo: Arc<Mutex<Memo>>,
}

#[derive(Default)]
struct Memos {
    clock: u64,
    v: HashMap<MemoKey, MemoEntry>,
}

/// The memos at most (the oldest used goes first; a game no clone holds any more goes at the next new memo): a
/// backstop above the live games' (two viewers a game).
const MEMO_CAP: usize = 2048;

static MEMOS: Mutex<Option<Memos>> = Mutex::new(None);

thread_local! {
    static MEMO_ON: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    static STATS: std::cell::Cell<MemoStats> = const { std::cell::Cell::new(MemoStats { rows: 0, reused: 0, written: 0, reordered: 0, rekeyed: 0 }) };
}

/// Write this thread's rows through the memo (`on`, the default) or every entry afresh (as before the memo: the same
/// rows; the tests' and measurements' reference). The default is read once a thread from `MTGZ_HISTORY_MEMO` (`0`:
/// off).
pub fn set_history_memo(on: bool) {
    MEMO_ON.with(|c| c.set(Some(on)));
}

/// This thread's memo counters since it began (`MemoStats`): the rows this thread wrote through a memo.
pub fn history_memo_stats() -> MemoStats {
    STATS.with(|s| s.get())
}

/// Drop every memo (a memo in use is dropped when its row is written).
pub fn clear_history_memo() {
    memos().take();
}

fn memos() -> std::sync::MutexGuard<'static, Option<Memos>> {
    MEMOS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn memo_on() -> bool {
    MEMO_ON.with(|c| match c.get() {
        Some(on) => on,
        None => {
            let on = std::env::var("MTGZ_HISTORY_MEMO").map_or(true, |v| v.trim() != "0");
            c.set(Some(on));
            on
        }
    })
}

/// The memo of `cx`'s game lineage and viewer: a new one if none, or if `fresh` (the old one poisoned: a panic while
/// a row was written through it left it half updated).
fn memo_of(cx: &Cx, fresh: bool) -> Arc<Mutex<Memo>> {
    let root = &cx.g.history().chunks()[0];
    let db = cx.g.db as *const crate::db::CardDb as usize;
    let key: MemoKey = (Arc::as_ptr(root) as *const HistEv as usize, cx.knower, cx.me, db);
    let mut ms = memos();
    let ms = ms.get_or_insert_with(Memos::default);
    ms.clock += 1;
    let clock = ms.clock;
    if !fresh {
        if let Some(e) = ms.v.get_mut(&key) {
            e.used = clock;
            return e.memo.clone();
        }
    }
    if !ms.v.contains_key(&key) {
        // (a lineage no game holds any more: its first chunk is held by its memos only, each entry and its memo
        // holding one)
        let mut holders: HashMap<usize, usize> = HashMap::new();
        for (k, _) in ms.v.iter() {
            *holders.entry(k.0).or_default() += 2;
        }
        ms.v.retain(|k, e| Arc::strong_count(&e.root) > holders[&k.0]);
        if ms.v.len() >= MEMO_CAP {
            let old = *ms.v.iter().min_by_key(|(_, e)| e.used).expect("a memo").0;
            ms.v.remove(&old);
        }
    }
    let memo = Arc::new(Mutex::new(Memo {
        chunks: vec![root.clone()],
        slots: Vec::new(),
        keys: HistKeys::default(),
        by_key: Vec::new(),
        raw: Vec::new(),
        reuse: Vec::new(),
        flat: Default::default(),
        next: Default::default(),
        scratch: None,
    }));
    ms.v.insert(key, MemoEntry { root: root.clone(), used: clock, memo: memo.clone() });
    memo
}

/// The tokens written since token `t0` (its floats from `v0`), sparse.
fn capture(tail: &TailBuf, t0: usize, v0: usize) -> Vec<Tok> {
    let mut off = v0;
    let mut out = Vec::with_capacity(tail.len() - t0);
    for t in t0..tail.len() {
        let seg = tail.seg()[t];
        let w = tail.seg_info(seg).expect("a tail segment").width;
        let x = &tail.val()[off..off + w];
        let (mut col, mut val) = (Vec::new(), Vec::new());
        for (c, &v) in x.iter().enumerate() {
            if v.to_bits() != 0 {
                col.push(c as u16);
                val.push(v);
            }
        }
        out.push(Tok { seg, col, val });
        off += w;
    }
    out
}

/// `write_history` through memo `m` (ENGINE.md 287.10): every token as `write_history` writes it, but an entry's
/// tokens are the memo's when they would be written identically. They are when
///
/// 1. the entry is the memo's at that place of the order: the same chunk (`Arc::ptr_eq`: the same memory, which no
///    one changes) at the same index, or else equal in every field (`HistEv::same`) - the entry's own content;
/// 2. what its tokens read of the game beyond the entry is the same (`Desc`: the identity the viewer sees in this
///    world, the departed spell's copy flag, the owners of the objects it writes);
/// 3. the keys it writes are the same: certainly for an entry before the first place whose keyed objects differ from
///    the memo's (a key is the first place naming an object, so it is fixed by the places up to the entry's own),
///    else compared (`Slot::keys`).
///
/// The viewer, its frame and the card database are the memo's (`with_memo`). The keys are kept from row to row and
/// rebuilt from the first place whose keyed objects differ; the links are written afresh (they are live state).
fn write_history_memo(cx: &Cx, tail: &mut TailBuf, sg: HistSegs, order: &[usize], m: &mut Memo, st: &mut MemoStats) {
    let g = cx.g;
    let h = g.history();
    let kn = cx.knower;
    let n = order.len();
    let chunks = h.chunks();
    let nk = chunks.len().min(m.chunks.len());
    let same_chunk: Vec<bool> = (0..nk).map(|k| Arc::ptr_eq(&chunks[k], &m.chunks[k])).collect();
    let old = m.slots.len().min(n);
    // 1: which places hold the memo's entry; the first whose keyed objects differ
    m.raw.clear();
    let mut p_key = old;
    let mut reordered = false;
    for i in 0..old {
        let at = order[i];
        let s = &m.slots[i];
        reordered |= s.at != at;
        let e = h.get(at).expect("an entry");
        let k = at / crate::history::CHUNK;
        let same = (s.at == at && k < nk && same_chunk[k]) || s.ev.same(e);
        m.raw.push(same);
        if !same && p_key == old {
            let (mut a, mut b) = (Vec::new(), Vec::new());
            keyed_of(g, kn, &s.ev, |x| a.push(x));
            keyed_of(g, kn, e, |x| b.push(x));
            if a != b {
                p_key = i;
            }
        }
    }
    // the keys: back to the places before `p_key`, then each later entry's
    let keys_n = m.slots.len();
    if p_key < keys_n {
        st.rekeyed += (p_key < old) as u64;
        m.keys.truncate(p_key as u32);
        let cut = m.by_key.partition_point(|x| (x.0 as usize) < p_key);
        m.by_key.truncate(cut);
    }
    let mut new: Vec<(u64, ObjRef)> = Vec::new();
    for (i, &at) in order.iter().enumerate().skip(p_key.min(keys_n)) {
        let e = h.get(at).expect("an entry");
        let keys = &mut m.keys;
        keyed_of(g, kn, e, |x| {
            if keys.add(x, i as u32) {
                if let Ok(r) = x {
                    new.push((obj_word(r), r));
                }
            }
        });
        new.sort_by_key(|x| x.0);
        m.by_key.extend(new.drain(..).map(|(_, r)| (i as u32, r)));
    }
    // 2: the links (afresh: live state), first - their segment is the first of the four, so the row's tokens come in
    // (segment, slot) order and `TailBuf::seal` moves nothing
    write_links(cx, &m.keys, &m.by_key, n, tail, sg.links);
    // 3: each entry's tokens, the memo's or written afresh (as `write_history` writes them; a relation's slot is given
    // below)
    cx.set_hist(Some(std::mem::take(&mut m.keys)));
    let mut scratch = m.scratch.take().unwrap_or_else(|| TailBuf::new(tail.segs()));
    m.reuse.clear();
    m.reuse.resize(n, false);
    {
        let kb = cx.hist_keys();
        let keys = kb.as_ref().expect("the keys");
        for (i, &at) in order.iter().enumerate() {
            let e = h.get(at).expect("an entry");
            let d = desc_of(cx, e);
            let vis = d.def.is_some();
            if i < old
                && m.raw[i]
                && d.reusable()
                && m.slots[i].desc == d
                && (i < p_key || {
                    let (mut j, mut ok) = (0usize, true);
                    let ks = &m.slots[i].keys;
                    slot_keys(keys, e, vis, |k| {
                        ok &= ks.get(j) == Some(&k);
                        j += 1;
                    });
                    ok && j == ks.len()
                })
            {
                m.slots[i].at = at;
                m.reuse[i] = true;
                st.reused += 1;
                continue;
            }
            scratch.clear();
            let mut k0 = 0u32;
            history_token(cx, keys, e, scratch.token(sg.history, i as u32));
            if let (Some(s), true) = (&e.snap, vis) {
                g.write_departed_item(cx, s.def, &s.item, scratch.token(sg.items, i as u32));
                super::tail_encode::item_relations(cx, &s.item, None, &mut scratch, sg.relations, &mut k0, Some((hr::ENTRY, i, 32)));
            }
            let mut ks = Vec::new();
            slot_keys(keys, e, vis, |k| ks.push(k));
            let slot = Slot { at, ev: e.clone(), desc: d, keys: ks, toks: capture(&scratch, 0, 0) };
            if i < m.slots.len() {
                m.slots[i] = slot;
            } else {
                m.slots.push(slot);
            }
            st.written += 1;
        }
    }
    m.scratch = Some(scratch);
    m.slots.truncate(n);
    m.keys = cx.set_hist(None).expect("the keys");
    // 4: the tokens, a segment at a time (a relation's slot: the relations before it in the row): a run of reused
    // places copied from the last row's (the same tokens, contiguous), a written place's from its slot; then the
    // segment's tokens at once, by their non-zeros as they are (a sparse segment's token is kept so, no dense slice -
    // zero-core docs/az.md 88.6)
    let Memo { slots, reuse, flat, next, .. } = &mut *m;
    for (k, seg) in [sg.history, sg.items, sg.relations].into_iter().enumerate() {
        let (old, new) = (&flat[k], &mut next[k]);
        new.clear();
        let mut i = 0;
        while i < n {
            if reuse[i] {
                let mut j = i + 1;
                while j < n && reuse[j] {
                    j += 1;
                }
                new.copy_run(old, i, j);
                i = j;
                continue;
            }
            for t in slots[i].toks.iter().filter(|t| t.seg == seg) {
                new.slots.push(i as u32);
                new.col.extend_from_slice(&t.col);
                new.val.extend_from_slice(&t.val);
                new.ends.push(new.col.len() as u32);
            }
            new.ent.push(new.slots.len() as u32);
            i += 1;
        }
        if seg == sg.relations {
            for (j, s) in new.slots.iter_mut().enumerate() {
                *s = j as u32;
            }
        }
        tail.tokens_sparse(seg, &new.slots, &new.ends, &new.col, &new.val);
    }
    std::mem::swap(flat, next);
    // (a written place's tokens are the row's now: its slot keeps none)
    for (s, &r) in slots.iter_mut().zip(reuse.iter()) {
        if !r {
            s.toks = Vec::new();
        }
    }
    m.chunks.truncate(chunks.len());
    for (k, c) in chunks.iter().enumerate() {
        if k == m.chunks.len() {
            m.chunks.push(c.clone());
        } else if !Arc::ptr_eq(&m.chunks[k], c) {
            m.chunks[k] = c.clone();
        }
    }
    st.rows += 1;
    st.reordered += reordered as u64;
}

// ---- the public view (`Game::view_of`) of the history ------------------------------------------

/// The history as `viewer` observes it (`Game::view_of`, ENGINE.md 286, 287): every field the tokens show - objects
/// and items by key, a departed item from the item alone - and the links (each keyed live object's public place, each
/// keyed item's place on the stack).
pub(crate) fn history_view(g: &Game, viewer: PlayerId, v: &mut Vec<u64>) {
    use crate::testkit::h64;
    v.push(u64::MAX - 286);
    let h = g.history();
    let order = hist_order(g, viewer);
    let keys = HistKeys::of(g, viewer, &order);
    let key = |r: ObjRef| keys.obj_or(r);
    for &at in &order {
        let e = h.get(at).expect("an entry");
        let def = g.hist_def(e, viewer);
        v.extend([e.kind as u64, e.how as u64, e.turn as u64, e.step as u64, e.active as u64]);
        v.extend([e.player.map_or(9, |p| p as u64), e.player2.map_or(9, |p| p as u64), def.map_or(u64::MAX, |d| d as u64), g.hist_known(e, viewer) as u64]);
        v.extend([e.from as u64, e.to as u64, e.place.map_or(u64::MAX, |p| p as u64), e.amount as u64]);
        v.push(if e.item != 0 { keys.item(e.item).map_or(u64::MAX - 1, |k| k as u64) } else { u64::MAX });
        v.push(e.counter.map_or(u64::MAX, |k| h64(&k)));
        for r in [e.obj, e.obj2] {
            v.push(r.map_or(u64::MAX, |r| key(r)));
            v.push(r.map_or(9, |r| g.objs[r.idx.i()].owner as u64));
        }
        if let (Some(snap), true) = (&e.snap, def.is_some()) {
            let item = &snap.item;
            v.extend([snap.def as u64, item.controller as u64, item.cost_option as u64, item.alt as u64, item.x as u64, item.times as u64]);
            v.push(h64(&(&item.modes, &item.division, &item.spliced, &item.from, item.delved, item.origin, &item.attack_as.map(|x| x.is_some()))));
            v.push(h64(&(item.ev.player, item.ev.amount, item.ev.item != 0)));
            v.extend([item.ev.obj.map_or(u64::MAX, key), item.ev.obj2.map_or(u64::MAX, key)]);
            if let crate::game::StackKind::Ability { ability, source } = item.kind {
                v.extend([h64(&ability.slot), key(source)]);
            }
            for &(req, t) in &item.targets {
                v.push(req as u64);
                v.push(match t {
                    crate::ids::Target::Player(p) => p as u64,
                    crate::ids::Target::Obj(o) => 100 + key(o),
                    crate::ids::Target::Stack(sid) => (1 << 40) + keys.item(sid).map_or(u64::MAX >> 2, |k| k as u64),
                });
            }
            for &r in &item.noted {
                v.push(key(r));
            }
            if let Some(Some(pw)) = item.attack_as {
                v.push(key(pw));
            }
        }
    }
    // the links: each keyed live object's place, each keyed item's place on the stack
    v.push(u64::MAX - 2850);
    for (k, r) in keys.objs_by_key() {
        if g.ref_seen_live(viewer, r) && linked_zone(g.objs[r.idx.i()].zone) {
            v.extend([k as u64, g.view_live_place(viewer, r)]);
        }
    }
    for (pos, it) in g.stack.iter().enumerate() {
        if let Some(k) = keys.item(it.id) {
            v.extend([(1 << 40) + k as u64, pos as u64]);
        }
    }
}

/// The order `viewer` reads the history in (ENGINE.md 286.4): the entries' own, but a run of entries of one
/// simultaneous event about cards from a hidden zone - consecutive `Move`s or `Look`s alike in kind, `how`, turn,
/// step, players and zones (a hand exiled or discarded, a library's top cards rearranged, looked at or milled) - in the
/// order of what `viewer` sees of each (`entry_key`). The engine writes such a run in its cards' slot order, which no
/// player sees: in two worlds that differ only in which slot holds which hidden card, the runs read the same.
pub(crate) fn hist_order(g: &Game, viewer: PlayerId) -> Vec<usize> {
    let h = g.history();
    let n = h.len();
    let mut order: Vec<usize> = (0..n).collect();
    let batched = |e: &HistEv| matches!(e.kind, HistKind::Move | HistKind::Look) && !public_zone(e.from);
    let alike = |a: &HistEv, b: &HistEv| {
        (a.kind, a.how, a.turn, a.step, a.player, a.player2, a.from, a.to) == (b.kind, b.how, b.turn, b.step, b.player, b.player2, b.from, b.to)
    };
    // (a run: consecutive batched entries alike - `alike` is an equality, so each alike its predecessor - sorted)
    let sort_run = |order: &mut [usize], i: usize, j: usize| {
        if j - i > 1 {
            let mut keyed: Vec<([u64; 7], usize)> = (i..j).map(|k| (entry_key(g, viewer, h.get(k).expect("an entry")), k)).collect();
            keyed.sort();
            for (p, (_, k)) in keyed.into_iter().enumerate() {
                order[i + p] = k;
            }
        }
    };
    let mut i = 0;
    let mut prev: Option<&HistEv> = None;
    for (j, e) in h.iter().enumerate() {
        if !prev.is_some_and(|p| batched(p) && batched(e) && alike(p, e)) {
            sort_run(&mut order, i, j);
            i = j;
        }
        prev = Some(e);
    }
    sort_run(&mut order, i, n);
    order
}

/// What `viewer` sees of an entry of a run (`hist_order`), from the entry alone (ENGINE.md 287.2): its identity where
/// known and who knew it, the library place, the amount, which objects it names and whose (their keys follow the
/// order, so they are not part of it).
fn entry_key(g: &Game, viewer: PlayerId, e: &HistEv) -> [u64; 7] {
    let r = |x: Option<ObjRef>| x.map_or(u64::MAX, |r| g.objs[r.idx.i()].owner as u64);
    let d = g.hist_def(e, viewer).map_or(u64::MAX, |d| d as u64);
    [d, g.hist_known(e, viewer) as u64, e.place.map_or(u64::MAX, |p| p as u64), e.amount as u64, r(e.obj), r(e.obj2), e.item as u64]
}

/// Is the zone one whose objects the history may name (module docs of `crate::history`)?
pub(crate) fn public_zone(z: Zone) -> bool {
    !matches!(z, Zone::Hand | Zone::Library | Zone::FaceDown | Zone::Nowhere)
}
