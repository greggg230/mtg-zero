//! The game history's segments (ENGINE.md 284; `crate::history`): layout v9's (the game `mtg`, after
//! layout v8's segments) and the EoE layout 7's (the game `mtg_eoe`, after layout 6's head). Three
//! tail-only gated segments, so a v8 (EoE: layout 6) network widens onto them bit for bit (zero-core
//! docs/az.md 43.8: a new gated segment's tokens weigh exactly 0 at the widen):
//!
//! * **`history`** (`hs::*`, slot = the entry's index since the game began): one token per entry - its
//!   kind and `how`, when (turn number, turns ago, entries ago, step, the active player), who (its
//!   players, relative to the frame's), the card's identity where the viewer knew it (the card code;
//!   `Game::hist_def`) and who knew it, the zones of a move and a library place, an amount (exact),
//!   the objects it names (`rf::*`: live while the object exists, else a gone object's stale key), the
//!   stack item it is about (its id and, while it is on the stack, its place), a kind of counters.
//! * **`history_items`** (`hi::*`, slot = the entry's index): a `StackLeave` entry's item as it left,
//!   as a stack slot shows an item (`encode::STACK_W`: modes, X, targets' places, ...), and the entry.
//! * **`history_relations`**: that item's targets, divisions, noted objects and spliced cards as
//!   `stack_relations` tokens show an item's, each with the entry's index.
//!
//! The whole game, uncapped: every entry is a token (ENGINE.md 284.5's counts).

use zero_search::tail::TailBuf;

use super::encode::{code, squash, CODE, STACK_W};
use super::tail_encode::{ct, rf, zone_index, Cx, SR_W};
use crate::game::{Game, Step};
use crate::history::{HistEv, HistKind, KINDS};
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

/// The `history` token (after the card code: the entry's identity where the viewer knew it).
pub mod hs {
    use super::{ct, rf, KINDS};
    pub const PRESENT: usize = 0;
    pub const KIND: usize = 1;
    /// `how`: one-hot (every kind's `how` is below 16) and its binary digits.
    pub const HOW: usize = KIND + KINDS;
    pub const HOWS: usize = 16;
    /// The card code holds the identity the viewer knew (else zero).
    pub const HAS_DEF: usize = HOW + HOWS;
    pub const TURN: usize = HAS_DEF + 1;
    pub const TURN_BITS: usize = TURN + 1;
    pub const TURNS_AGO: usize = TURN_BITS + 16;
    pub const TURNS_AGO_BITS: usize = TURNS_AGO + 1;
    /// Entries since this one (0: the last), squashed / 64, and its binary digits.
    pub const AGO: usize = TURNS_AGO_BITS + 16;
    pub const AGO_BITS: usize = AGO + 1;
    pub const STEP: usize = AGO_BITS + 32;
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
    pub const OBJ: usize = AMOUNT_BITS + 64;
    pub const OBJ2: usize = OBJ + rf::W;
    /// The stack item: present, its id's binary digits, a reference (`rf::*`: its place while on the stack).
    pub const ITEM: usize = OBJ2 + rf::W;
    pub const ITEM_BITS: usize = ITEM + 1;
    pub const ITEM_REF: usize = ITEM_BITS + 32;
    /// Counters (`ct::*`'s kind fields; the amount is `AMOUNT`'s).
    pub const COUNTER: usize = ITEM_REF + rf::W;
    pub const W: usize = COUNTER + ct::W;
}
pub const HS_W: usize = CODE + hs::W;

/// The `history_items` token: a stack slot's floats (`encode::STACK_W`, the card code first) of the
/// item as it left, and the entry's index (/ 1024 squashed, binary digits).
pub mod hi {
    pub const ENTRY: usize = super::STACK_W;
    pub const ENTRY_BITS: usize = ENTRY + 1;
    pub const W: usize = ENTRY_BITS + 32;
}
pub const HI_W: usize = hi::W;

/// The `history_relations` token: a `stack_relations` token's floats (the card code first, `sr::*`)
/// of a `history_items` item, and the entry's index.
pub mod hr {
    pub const ENTRY: usize = super::SR_W;
    pub const ENTRY_BITS: usize = ENTRY + 1;
    pub const W: usize = ENTRY_BITS + 32;
}
pub const HR_W: usize = hr::W;

/// The history's three segment ids in a layout: `history`, `history_items`, `history_relations`.
#[derive(Clone, Copy)]
pub(crate) struct HistSegs {
    pub history: u16,
    pub items: u16,
    pub relations: u16,
}

/// The entry's index floats (`hi::ENTRY`, `hr::ENTRY`).
fn entry_floats(x: &mut [f32], at: usize, i: usize) {
    x[at] = squash(i as f32 / 1024.0);
    bits(&mut x[at + 1..at + 33], i as u64);
}

/// The history's tokens (module docs), after every other token of the row: its stale references take
/// keys after theirs.
pub(crate) fn write_history(cx: &Cx, tail: &mut TailBuf, sg: HistSegs) {
    let g = cx.g;
    let h = g.history();
    let n = h.len();
    let mut kr = 0u32;
    // (slot i: the i-th entry in the knower's order, `hist_order`)
    for (i, &at) in hist_order(g, cx.knower).iter().enumerate() {
        let e = h.get(at).expect("an entry");
        let def = g.hist_def(e, cx.knower);
        {
            let x = tail.token(sg.history, i as u32);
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
            let ago = g.turn.number.saturating_sub(e.turn);
            s[hs::TURNS_AGO] = squash(ago as f32 / 4.0);
            bits(&mut s[hs::TURNS_AGO_BITS..hs::TURNS_AGO_BITS + 16], ago as u64);
            let back = n - 1 - i;
            s[hs::AGO] = squash(back as f32 / 64.0);
            bits(&mut s[hs::AGO_BITS..hs::AGO_BITS + 32], back as u64);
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
            if let Some(r) = e.obj {
                cx.write_ref(&mut s[hs::OBJ..hs::OBJ + rf::W], r);
            }
            if let Some(r) = e.obj2 {
                cx.write_ref(&mut s[hs::OBJ2..hs::OBJ2 + rf::W], r);
            }
            if e.item != 0 {
                s[hs::ITEM] = 1.0;
                bits(&mut s[hs::ITEM_BITS..hs::ITEM_BITS + 32], e.item as u64);
                cx.write_item_ref(&mut s[hs::ITEM_REF..hs::ITEM_REF + rf::W], e.item);
            }
            if let Some(k) = e.counter {
                let c = &mut s[hs::COUNTER..hs::COUNTER + ct::W];
                super::tail_encode::counter_floats(g, c, k, 0);
                c[ct::PRESENT] = 1.0;
                c[ct::COUNT] = 0.0;
            }
        }
        // The item as it left (a face-down spell's only to a viewer who knew it: its identity is the slot's).
        if let (Some(snap), true) = (&e.snap, def.is_some()) {
            let (d, item) = (&snap.0, &snap.1);
            // (Its references to live objects in hidden zones: none, `Cx::history_item`.)
            cx.history_item.set(true);
            {
                let x = tail.token(sg.items, i as u32);
                g.write_departed_item(cx, *d, item, &mut x[..STACK_W]);
                entry_floats(x, hi::ENTRY, i);
            }
            super::tail_encode::item_relations(cx, item, None, tail, sg.relations, &mut kr, Some((hr::ENTRY, i, 32)));
            cx.history_item.set(false);
        }
    }
}

// ---- the public view (`Game::view_of`) of the history ------------------------------------------

/// The history as `viewer` observes it (`Game::view_of`, ENGINE.md 284): every field the tokens show,
/// objects by their public place while they exist and gone ones by the order they are first met.
pub(crate) fn history_view(g: &Game, viewer: PlayerId, v: &mut Vec<u64>) {
    use crate::testkit::h64;
    let mut gone: Vec<ObjRef> = Vec::new();
    let mut place = |r: ObjRef| -> u64 {
        if g.live(r) && !public_zone(g.objs[r.idx.i()].zone) {
            // (a departed item's reference to a card now in a hidden zone: none, `Cx::history_item`)
            u64::MAX - 1
        } else if g.live(r) {
            g.view_live_place(viewer, r)
        } else {
            let k = gone.iter().position(|&x| x == r).unwrap_or_else(|| {
                gone.push(r);
                gone.len() - 1
            });
            8000 + k as u64
        }
    };
    v.push(u64::MAX - 283);
    let h = g.history();
    for at in hist_order(g, viewer) {
        let e = h.get(at).expect("an entry");
        let def = g.hist_def(e, viewer);
        v.extend([e.kind as u64, e.how as u64, e.turn as u64, e.step as u64, e.active as u64]);
        v.extend([e.player.map_or(9, |p| p as u64), e.player2.map_or(9, |p| p as u64), def.map_or(u64::MAX, |d| d as u64), g.hist_known(e, viewer) as u64]);
        v.extend([e.from as u64, e.to as u64, e.place.map_or(u64::MAX, |p| p as u64), e.amount as u64, e.item as u64]);
        v.push(e.counter.map_or(u64::MAX, |k| h64(&k)));
        v.push(e.obj.map_or(u64::MAX, &mut place));
        v.push(e.obj2.map_or(u64::MAX, &mut place));
        if let (Some(snap), true) = (&e.snap, def.is_some()) {
            let item = &snap.1;
            v.extend([snap.0 as u64, item.controller as u64, item.cost_option as u64, item.alt as u64, item.x as u64, item.times as u64]);
            v.push(h64(&(&item.modes, &item.division, &item.spliced, &item.from, item.delved)));
            for &(req, t) in &item.targets {
                v.push(req as u64);
                v.push(match t {
                    crate::ids::Target::Player(p) => p as u64,
                    crate::ids::Target::Obj(o) => 100 + place(o),
                    crate::ids::Target::Stack(sid) => 90000 + sid as u64,
                });
            }
            for &r in &item.noted {
                v.push(place(r));
            }
        }
    }
}

/// The order `viewer` reads the history in (ENGINE.md 284.4): the entries' own, but a run of entries of one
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

/// What `viewer` sees of an entry of a run (`hist_order`): its identity where known and who knew it, the library place,
/// the amount, the objects (a live one by its public place, a gone one by the identity the viewer knows of it).
fn entry_key(g: &Game, viewer: PlayerId, e: &HistEv) -> Vec<u64> {
    let r = |x: Option<ObjRef>| match x {
        None => u64::MAX,
        Some(r) if g.live(r) && public_zone(g.objs[r.idx.i()].zone) => g.view_live_place(viewer, r),
        Some(r) if g.live(r) => u64::MAX - 1,
        Some(r) => (1 << 40) | g.lki_identity(viewer, r).map_or(0xFFFF, |d| d as u64),
    };
    let d = g.hist_def(e, viewer).map_or(u64::MAX, |d| d as u64);
    vec![d, g.hist_known(e, viewer) as u64, e.place.map_or(u64::MAX, |p| p as u64), e.amount as u64, r(e.obj), r(e.obj2), e.item as u64]
}

/// Is the zone one whose objects the history may name (module docs of `crate::history`)?
pub(crate) fn public_zone(z: Zone) -> bool {
    !matches!(z, Zone::Hand | Zone::Library | Zone::FaceDown | Zone::Nowhere)
}
