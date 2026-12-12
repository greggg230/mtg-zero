//! The game history's segments (ENGINE.md 285, 286; `crate::history`): layout v9's (the game `mtg`, after
//! layout v8's segments) and the EoE layout 7's (the game `mtg_eoe`, after layout 6's head). Four tail-only
//! **memory** segments (zero-core docs/az.md 88): the network does not run them through its blocks as tokens -
//! each block's tokens read them by a cross-attention -, so a row's cost grows with its state, not with the
//! game's length; a v8 (EoE: layout 6) network widens onto them exactly (the reads' output maps start at 0).
//!
//! **A token is written from its entry alone** (ENGINE.md 286.2): what the viewer saw of the event, never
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
//! The whole game, uncapped: every entry is a token (ENGINE.md 285.6, 286's counts).

use zero_search::tail::TailBuf;

use super::encode::{code, squash, CODE, STACK_W};
use super::tail_encode::{ct, rf, zone_index, Cx, SR_W};
use crate::game::{Game, Step};
use crate::history::{HistEv, HistKind, Snap, KINDS};
use crate::ids::{ObjRef, PlayerId, Zone};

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

/// A history reference (ENGINE.md 286.2): an object (or stack item) by its key - the index of the first entry that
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

/// The keys of the viewer's history (ENGINE.md 286.2): each object (`ObjRef` as (card index, incarnation)) and each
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
            for r in [e.obj, e.obj2].into_iter().flatten() {
                objs.push((obj_word(r), i, r));
            }
            if e.item != 0 {
                items.push((e.item, i));
            }
            if let (Some(s), true) = (&e.snap, g.hist_def(e, viewer).is_some()) {
                for r in Snap::objects(&s.item).filter(|r| !s.hidden.contains(r)) {
                    objs.push((obj_word(r), i, r));
                }
                items.extend(Snap::items(&s.item).map(|id| (id, i)));
            }
        }
        // (the first entry of each: stable sorts keep the order met within a key)
        objs.sort_by_key(|x| x.0);
        objs.dedup_by_key(|x| x.0);
        items.sort_by_key(|x| x.0);
        items.dedup_by_key(|x| x.0);
        HistKeys { objs, items }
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
    write_links(cx, &keys, order.len(), tail, sg.links);
}

/// The places of the live objects with a place (`history_links`): the battlefield, the stack, exile, phased out.
fn linked_zone(z: Zone) -> bool {
    matches!(z, Zone::Battlefield | Zone::Stack | Zone::Exile | Zone::PhasedOut)
}

/// The `history_links` tokens: the now (slot 0), then each keyed live object of a zone with places (`linked_zone`)
/// and each keyed stack item on the stack, by key (objects first at a key an object and an item share).
fn write_links(cx: &Cx, keys: &HistKeys, n: usize, tail: &mut TailBuf, sg: u16) {
    // (no entries, nothing to link: an empty history writes no token at all - a row before the game's first entry has
    // no memory, as a layout without the history, ENGINE.md 286.2)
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
    for (k, r) in keys.objs_by_key() {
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

// ---- the public view (`Game::view_of`) of the history ------------------------------------------

/// The history as `viewer` observes it (`Game::view_of`, ENGINE.md 285, 286): every field the tokens show - objects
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

/// The order `viewer` reads the history in (ENGINE.md 285.4): the entries' own, but a run of entries of one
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
    let mut i = 0;
    while i < n {
        let e = h.get(i).expect("an entry");
        let mut j = i + 1;
        if batched(e) {
            while j < n && h.get(j).is_some_and(|f| batched(f) && alike(e, f)) {
                j += 1;
            }
        }
        if j - i > 1 {
            let mut keyed: Vec<(Vec<u64>, usize)> = (i..j).map(|k| (entry_key(g, viewer, h.get(k).expect("an entry")), k)).collect();
            keyed.sort();
            for (p, (_, k)) in keyed.into_iter().enumerate() {
                order[i + p] = k;
            }
        }
        i = j;
    }
    order
}

/// What `viewer` sees of an entry of a run (`hist_order`), from the entry alone (ENGINE.md 286.2): its identity where
/// known and who knew it, the library place, the amount, which objects it names and whose (their keys follow the
/// order, so they are not part of it).
fn entry_key(g: &Game, viewer: PlayerId, e: &HistEv) -> Vec<u64> {
    let r = |x: Option<ObjRef>| x.map_or(u64::MAX, |r| g.objs[r.idx.i()].owner as u64);
    let d = g.hist_def(e, viewer).map_or(u64::MAX, |d| d as u64);
    vec![d, g.hist_known(e, viewer) as u64, e.place.map_or(u64::MAX, |p| p as u64), e.amount as u64, r(e.obj), r(e.obj2), e.item as u64]
}

/// Is the zone one whose objects the history may name (module docs of `crate::history`)?
pub(crate) fn public_zone(z: Zone) -> bool {
    !matches!(z, Zone::Hand | Zone::Library | Zone::FaceDown | Zone::Nowhere)
}
