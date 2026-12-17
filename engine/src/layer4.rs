//! Layer 4 with dependency (CR 613.1d, 613.8, 305.7; ENGINE.md 290.2): the
//! type-changing effects of static abilities that apply to every land of a
//! basic land type ("All Forests are 1/1 creatures that are still lands",
//! "All Mountains are Plains") and of resolved effects that set a land's type
//! ("target land becomes a Forest") or of an attached Aura ("enchanted land is
//! a Swamp", ENGINE.md 290.1), applied together to the lands on the
//! battlefield.
//!
//! * The effects apply in timestamp order (613.7), but one that depends on
//!   another (613.8a: applying the other would change whether it exists or
//!   what it applies to) waits for it; effects that depend on each other in a
//!   loop apply in timestamp order (613.8b); the order is worked out again
//!   after each (613.8c).
//! * An effect that sets a land's basic land type replaces its land types and
//!   the abilities of its rules text by the type's mana ability (305.7): the
//!   land's abilities are those of [`Game::moon_def`].
//! * A static ability that started to apply to an object in layer 4 applies
//!   to it in the later layers too (the 1/1, the black), whatever its source
//!   has become (613.6).
//!
//! Only a table with such cards has it (`AbDb::layer4`), and only a game with
//! one of them looks (`Game::moon_game`).

use crate::db::{types, Filter, Mod, Scope, StaticDef};
use crate::game::Game;
use crate::ids::{CardIdx, ObjRef, PlayerId, Zone};
use crate::layers::Affected;
use std::rc::Rc;

/// Does static ability `st` change types of what its scope matches (layer 4;
/// a permanent's own "this is a creature" statics are
/// `Game::own_type_mods`)?
pub(crate) fn changes_types(st: &StaticDef) -> bool {
    st.scope != Scope::This && st.mods.iter().any(is_layer4)
}

fn is_layer4(m: &Mod) -> bool {
    matches!(m, Mod::Types { .. } | Mod::BecomeTypes { .. } | Mod::AllCreatureTypes | Mod::LandType(_))
}

/// A land's types as layer 4's effects apply.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct LandTypes {
    pub types: u16,
    pub subtypes: Vec<u16>,
    /// It has every creature type (CR 205.3m).
    pub all_creature: bool,
    /// The basic land type (W U B R G) an effect set (CR 305.7), and that
    /// effect's timestamp: its rules text's abilities are gone.
    pub set: Option<(u32, u8)>,
    /// The static abilities that applied to it: the source and the ability's
    /// place among its static abilities.
    pub by: Vec<(CardIdx, u8)>,
}

impl LandTypes {
    pub fn has_subtype(&self, db: &crate::db::CardDb, s: u16) -> bool {
        self.subtypes.contains(&s) || self.all_creature && crate::eoe_w1::is_creature_type(db.subtype_name(s))
    }
}

/// One type-changing effect.
struct Fx<'a> {
    ts: u32,
    on: On<'a>,
    mods: &'a [Mod],
}

enum On<'a> {
    /// The effect of a resolved spell or ability on one object.
    Obj(ObjRef),
    /// Static ability `k` of permanent `s`, whose controller is `you`.
    Static { s: CardIdx, k: u8, st: &'a StaticDef, you: PlayerId },
}

/// The lands looked at, with their types so far.
type Board = Vec<(CardIdx, LandTypes)>;

/// What [`Game::land_types`] read of a permanent: a land, or the source of
/// a type-changing static ability.
#[derive(PartialEq, Eq)]
struct Read {
    r: ObjRef,
    def: crate::ids::DefId,
    exc: (u16, u8),
    controller: PlayerId,
    timestamp: u32,
    attached: Option<ObjRef>,
}

/// The last board worked out on this thread, with everything it was worked
/// out from (a pure function of it): `types_of` and `has_subtype` ask for it
/// many times between two changes of the game.
struct Memo {
    db: *const crate::db::CardDb,
    read: Vec<Read>,
    fx: Vec<(u32, ObjRef, Mod)>,
    auras: Vec<(u32, ObjRef, u16)>,
    lands: Vec<(CardIdx, Rc<LandTypes>)>,
}

thread_local! {
    static MEMO: std::cell::RefCell<Option<Memo>> = const { std::cell::RefCell::new(None) };
}

impl Game {
    /// The types of land `c` on the battlefield as the layer 4 effects that
    /// apply to lands leave them; None when no such effect is in play or `c`
    /// is no land (its types are then its own and its own effects':
    /// `Game::types_of`).
    pub(crate) fn land_types(&self, c: CardIdx) -> Option<Rc<LandTypes>> {
        if self.objs[c.i()].zone != Zone::Battlefield || self.base_types(c) & types::LAND == 0 || !self.land_types_change(u32::MAX) {
            return None;
        }
        MEMO.with_borrow_mut(|memo| {
            if !memo.as_ref().is_some_and(|m| self.same_board(m)) {
                let lands = self.battlefield.iter().copied().filter(|&x| self.base_types(x) & types::LAND != 0).collect();
                *memo = Some(Memo {
                    db: self.db,
                    read: self.board_reads().collect(),
                    fx: self.layer4_effects().map(|(ts, r, m)| (ts, r, m.clone())).collect(),
                    auras: self.aura_effects().collect(),
                    lands: self.land_board(lands, u32::MAX).into_iter().map(|(x, t)| (x, Rc::new(t))).collect(),
                });
            }
            memo.as_ref().and_then(|m| m.lands.iter().find(|x| x.0 == c)).map(|x| x.1.clone())
        })
    }

    /// [`land_types`](Self::land_types) with only the effects of permanents
    /// with a timestamp before `since`, `c` as it enters the battlefield
    /// included (CR 614.12, 614.12a).
    pub(crate) fn land_types_before(&self, c: CardIdx, since: u32) -> Option<LandTypes> {
        if self.base_types(c) & types::LAND == 0 || !self.land_types_change(since) {
            return None;
        }
        let mut cards: Vec<CardIdx> = vec![c];
        cards.extend(self.battlefield.iter().copied().filter(|&x| x != c && self.base_types(x) & types::LAND != 0));
        Some(self.land_board(cards, since).swap_remove(0).1)
    }

    /// Is an effect this module applies in play (a static ability of a
    /// permanent with a timestamp before `since`, a land's type set by an
    /// effect or an Aura)?
    fn land_types_change(&self, since: u32) -> bool {
        self.battlefield.iter().any(|&s| self.db.def(self.objs[s.i()].def).ab.type_statics && self.objs[s.i()].timestamp < since)
            || self.effects.iter().any(|e| matches!(e.m, Mod::LandType(_)))
            || self.aura_effects().next().is_some()
    }

    /// The type-changing effects on one object: timestamp, object, mod.
    fn layer4_effects(&self) -> impl Iterator<Item = (u32, ObjRef, &Mod)> + '_ {
        self.effects.iter().filter(|e| is_layer4(&e.m)).filter_map(|e| match &e.on {
            Affected::Obj(r) => Some((e.ts, *r, &e.m)),
            Affected::Group(_) => None,
        })
    }

    /// The attached Auras that set their land's type: the Aura's timestamp,
    /// the enchanted permanent, the subtype. (Read from the Aura's definition:
    /// this applies in layer 4, before an effect removes its abilities, 613.6.)
    fn aura_effects(&self) -> impl Iterator<Item = (u32, ObjRef, u16)> + '_ {
        let auras: &[CardIdx] = if self.db.aa.land_type { &self.battlefield } else { &[] };
        auras.iter().filter_map(|&x| {
            let t = self.aura_land_type(x)?;
            let o = &self.objs[x.i()];
            Some((o.timestamp, o.attached?, self.db.basic_subs[t as usize].expect("a basic land type of the table")))
        })
    }

    fn board_reads(&self) -> impl Iterator<Item = Read> + '_ {
        self.battlefield.iter().filter(|&&x| self.base_types(x) & types::LAND != 0 || self.db.def(self.objs[x.i()].def).ab.type_statics).map(|&x| {
            let o = &self.objs[x.i()];
            Read {
                r: self.obj_ref(x),
                def: o.def,
                exc: self.exc(x).map_or((0, 0), |e| (e.types, e.supers)),
                controller: o.controller,
                timestamp: o.timestamp,
                attached: o.attached,
            }
        })
    }

    fn same_board(&self, m: &Memo) -> bool {
        std::ptr::eq(m.db, self.db)
            && self.board_reads().eq(m.read.iter().map(|x| Read { ..*x }))
            && self.layer4_effects().eq(m.fx.iter().map(|(ts, r, x)| (*ts, *r, x)))
            && self.aura_effects().eq(m.auras.iter().copied())
    }

    /// The types of `cards` (lands; every land on the battlefield is there).
    fn land_board(&self, cards: Vec<CardIdx>, since: u32) -> Board {
        let auras: Vec<(u32, ObjRef, Mod)> = self.aura_effects().filter(|x| x.0 < since).map(|(ts, r, s)| (ts, r, Mod::LandType(s))).collect();
        let mut fx: Vec<Fx> = Vec::new();
        for &s in &self.battlefield {
            let d = self.db.def(self.objs[s.i()].def);
            if !d.ab.type_statics || self.objs[s.i()].timestamp >= since {
                continue;
            }
            for (k, st) in d.statics.iter().enumerate().filter(|(_, st)| changes_types(st)) {
                fx.push(Fx { ts: self.objs[s.i()].timestamp, on: On::Static { s, k: k as u8, st, you: self.objs[s.i()].controller }, mods: &st.mods });
            }
        }
        fx.extend(self.layer4_effects().map(|(ts, r, m)| Fx { ts, on: On::Obj(r), mods: std::slice::from_ref(m) }));
        fx.extend(auras.iter().map(|(ts, r, m)| Fx { ts: *ts, on: On::Obj(*r), mods: std::slice::from_ref(m) }));
        let mut board: Board = cards.into_iter().map(|x| (x, self.printed_land(x))).collect();
        // (A stable order of equal timestamps: statics in battlefield order,
        // then the effects'.)
        fx.sort_by_key(|f| f.ts);
        // (Effects that only make lands creatures change nothing another
        // looks at: no dependency.)
        let sets = fx.iter().any(|f| f.mods.iter().any(|m| !matches!(m, Mod::Types { subtypes, .. } if subtypes.is_empty()) && is_layer4(m)));
        while !fx.is_empty() {
            let i = if fx.len() == 1 || !sets { 0 } else { self.next_effect(&fx, &board) };
            let f = fx.remove(i);
            self.apply_types(&f, &mut board);
        }
        board
    }

    /// Card types before layer 4: printed or copied, a copy exception's.
    fn base_types(&self, c: CardIdx) -> u16 {
        self.def_of(c).types | self.exc(c).map_or(0, |e| e.types)
    }

    fn printed_land(&self, c: CardIdx) -> LandTypes {
        LandTypes { types: self.base_types(c), subtypes: self.def_of(c).subtypes.clone(), all_creature: false, set: None, by: Vec::new() }
    }

    /// The effect to apply next (its index in `fx`, in timestamp order): the
    /// earliest that depends on no other, or only on others that depend on
    /// it in turn (CR 613.8b).
    fn next_effect(&self, fx: &[Fx], board: &Board) -> usize {
        let n = fx.len();
        let now: Vec<Option<Vec<CardIdx>>> = fx.iter().map(|f| self.affected(f, board)).collect();
        let mut dep = vec![vec![false; n]; n];
        for (b, g) in fx.iter().enumerate() {
            // (Only a change of types can change what another applies to.)
            let mut after = board.clone();
            self.apply_types(g, &mut after);
            for (a, f) in fx.iter().enumerate() {
                dep[a][b] = a != b && matches!(f.on, On::Static { .. }) && self.affected(f, &after) != now[a];
            }
        }
        for k in 0..n {
            for a in 0..n {
                for b in 0..n {
                    dep[a][b] |= dep[a][k] && dep[k][b];
                }
            }
        }
        (0..n).find(|&a| (0..n).all(|b| !dep[a][b] || dep[b][a])).expect("a dependency order (CR 613.8b)")
    }

    /// What effect `f` applies to on `board`; None if it doesn't exist (a
    /// static ability of a land whose rules text's abilities are gone, CR
    /// 305.7).
    fn affected(&self, f: &Fx, board: &Board) -> Option<Vec<CardIdx>> {
        match &f.on {
            On::Obj(r) => Some(board.iter().filter(|(c, _)| self.obj_ref(*c) == *r).map(|x| x.0).collect()),
            On::Static { s, st, you, .. } => {
                if board.iter().any(|(c, t)| c == s && t.set.is_some()) {
                    return None;
                }
                Some(board.iter().filter(|(c, t)| self.type_scope(st, *s, *you, *c, t)).map(|x| x.0).collect())
            }
        }
    }

    fn type_scope(&self, st: &StaticDef, s: CardIdx, you: PlayerId, c: CardIdx, t: &LandTypes) -> bool {
        match &st.scope {
            Scope::This => s == c,
            Scope::Equipped => self.objs[s.i()].attached == Some(self.obj_ref(c)),
            Scope::Matching { filter, other } => !(*other && s == c) && self.type_filter(filter, c, t, you),
        }
    }

    /// A type-changing static ability's filter on land `c` with types `t` (the
    /// lowering allows only these: what layer 4 reads is what it has so far).
    fn type_filter(&self, f: &Filter, c: CardIdx, t: &LandTypes, you: PlayerId) -> bool {
        match f {
            Filter::Any => true,
            Filter::Type(bits) => t.types & bits != 0,
            Filter::Subtype(s) => t.has_subtype(self.db, *s),
            Filter::Supertype(bits) => self.supertypes_of(c) & bits != 0,
            Filter::Controller(y) => (self.objs[c.i()].controller == you) == *y,
            Filter::And(a, b) => self.type_filter(a, c, t, you) && self.type_filter(b, c, t, you),
            Filter::Or(v) => v.iter().any(|x| self.type_filter(x, c, t, you)),
            Filter::Not(x) => !self.type_filter(x, c, t, you),
            other => unreachable!("a type-changing static ability's filter {other:?} (the lowering checks)"),
        }
    }

    fn apply_types(&self, f: &Fx, board: &mut Board) {
        let Some(on) = self.affected(f, board) else { return };
        for (c, t) in board.iter_mut().filter(|(c, _)| on.contains(c)) {
            if let On::Static { s, k, .. } = &f.on {
                t.by.push((*s, *k));
            }
            let _ = c;
            for m in f.mods {
                match m {
                    Mod::Types { add, subtypes, replace } => {
                        t.types |= add;
                        if *replace {
                            // CR 205.1b: its creature types.
                            let db = self.db;
                            t.subtypes.retain(|&s| !crate::eoe_w1::is_creature_type(db.subtype_name(s)));
                            t.all_creature = false;
                        }
                        for &s in subtypes {
                            if !t.subtypes.contains(&s) {
                                t.subtypes.push(s);
                            }
                        }
                    }
                    Mod::BecomeTypes { types, subtypes } => {
                        t.types = *types;
                        t.subtypes = subtypes.clone();
                        t.all_creature = false;
                    }
                    Mod::AllCreatureTypes => t.all_creature = true,
                    // CR 305.7: "sets a land's subtype to one or more of the
                    // basic land types": its old land types are gone (other
                    // subtypes stay), and so are its rules text's abilities.
                    Mod::LandType(sub) => {
                        if t.types & types::LAND != 0 {
                            t.subtypes.retain(|s| !self.db.land_subtypes.contains(s));
                            t.subtypes.push(*sub);
                            let k = self.db.basic_subs.iter().position(|b| *b == Some(*sub)).expect("a basic land type");
                            t.set = Some((f.ts, k as u8));
                        }
                    }
                    // (The later layers' part: `Game::land_types`' `by`.)
                    _ => {}
                }
            }
        }
    }

    /// Does type-changing static ability `st` of `s` apply to `c` in the
    /// layers after the fourth (CR 613.6: to what it applied to there)?
    pub(crate) fn type_static_applies(&self, s: CardIdx, st: &StaticDef, c: CardIdx) -> bool {
        let d = self.db.def(self.objs[s.i()].def);
        self.land_types(c).is_some_and(|t| t.by.iter().any(|&(x, k)| x == s && std::ptr::eq(&d.statics[k as usize], st)))
    }

    /// The colours type-changing static abilities set ("1/1 black creatures",
    /// layer 5), with their timestamps.
    pub(crate) fn type_static_colors(&self, c: CardIdx) -> Vec<(u32, crate::mana::ManaMask)> {
        let Some(t) = self.land_types(c) else { return Vec::new() };
        t.by.iter()
            .flat_map(|&(s, k)| {
                let o = &self.objs[s.i()];
                self.db.def(o.def).statics[k as usize].mods.iter().filter_map(move |m| match m {
                    Mod::Colors(x) => Some((o.timestamp, *x)),
                    _ => None,
                })
            })
            .collect()
    }

    /// Creatures in combat that stopped being creatures leave it (CR 506.4).
    /// Looked at after each instruction and before state-based actions.
    pub(crate) fn noncreatures_leave_combat(&mut self) {
        if !self.db.ab.animates || !self.turn.step.in_combat() {
            return;
        }
        for i in 0..self.battlefield.len() {
            let c = self.battlefield[i];
            let o = &self.objs[c.i()];
            if (o.attacking || o.blocking.is_some()) && !self.is_creature(c) {
                self.leave_combat(c);
                self.note(|g| format!("{} is no creature and leaves combat", g.name(c)));
            }
        }
    }

    /// Permanent `c` is removed from combat (CR 506.4): it stops being an
    /// attacking or blocking creature; what it blocked stays blocked (509.1h).
    pub(crate) fn leave_combat(&mut self, c: CardIdx) {
        let o = &mut self.objs[c.i()];
        o.attacking = false;
        o.blocked = false;
        o.blocking = None;
        o.attacks = None;
        self.drop_also_blocks(c);
    }
}

/// The basic land types (CR 305.6) with their mana.
pub(crate) const BASIC_LAND_TYPES: [(&str, usize); 5] =
    [("Plains", crate::mana::W), ("Island", crate::mana::U), ("Swamp", crate::mana::B), ("Mountain", crate::mana::R), ("Forest", crate::mana::G)];

/// Does a type-changing static ability's filter match only lands?
fn only_lands(f: &Filter, land_subtypes: &[u16]) -> bool {
    match f {
        Filter::Type(t) => *t == types::LAND,
        Filter::Subtype(s) => land_subtypes.contains(s),
        Filter::And(a, b) => only_lands(a, land_subtypes) || only_lands(b, land_subtypes),
        Filter::Or(v) => v.iter().all(|x| only_lands(x, land_subtypes)),
        _ => false,
    }
}

/// Mark the definitions whose static abilities or effects change land types;
/// are there any? (Then the table gets the definitions of a land's abilities
/// once an effect set its type, CR 305.7: `CardDb::moon_base`.) A table that
/// mixes them with a type-changing rule this module doesn't apply fails
/// loudly.
pub(crate) fn prepare(db: &mut crate::db::CardDb) -> bool {
    for d in &mut db.defs {
        d.ab.type_statics = d.statics.iter().any(changes_types);
        d.ab.sets_land_type = crate::lower::graveyard_order::programs(d).iter().any(|ab| {
            ab.program.iter().any(|o| matches!(o, crate::program::Op::Ext(crate::program::Ext::Apply { mods, .. }) if mods.iter().any(|m| matches!(m, Mod::LandType(_)))))
        });
    }
    if !db.defs.iter().any(|d| d.ab.type_statics || d.ab.sets_land_type) {
        return false;
    }
    assert!(db.exc_subtypes.is_empty(), "a copy exception's subtypes on a table with layer 4's dependency (layer4.rs)");
    for d in &db.defs {
        assert!(
            !d.nonbasic_lands_are_mountains && !d.gives_basic_land_type && d.w3.grants_subtype.is_empty(),
            "{}: another kind of type-changing static ability on a table with layer 4's dependency (layer4.rs)",
            d.name
        );
        assert!(
            !(d.types & types::LAND != 0 && d.statics.iter().any(|st| st.scope == Scope::This && st.mods.iter().any(is_layer4))),
            "{}: a land that changes its own types on a table with layer 4's dependency (layer4.rs)",
            d.name
        );
        for st in d.statics.iter().filter(|st| changes_types(st)) {
            let ok = match &st.scope {
                Scope::Matching { filter, .. } => only_lands(filter, &db.land_subtypes),
                // (On a permanent that is no land it changes nothing, 305.7.)
                Scope::Equipped => st.mods.iter().all(|m| matches!(m, Mod::LandType(_))),
                Scope::This => unreachable!("changes_types"),
            };
            assert!(ok && st.cond.is_none(), "{}: a type-changing static ability of permanents that may be no lands, or with a condition (layer4.rs)", d.name);
        }
    }
    true
}
