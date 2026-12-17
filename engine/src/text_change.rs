//! Text-changing effects (CR 612, 613.1c: layer 3; ENGINE.md 290.6): "change
//! the text of target spell or permanent by replacing all instances of one
//! color word with another" and "... of one basic land type with another".
//!
//! * What an object is once its words changed is a definition of its own,
//!   lowered from the card's changed rules text and type line as any card's is
//!   (the card IR's `texts`, `ir/mtgz_ir/cards/text_change.py`): every ability a
//!   word is in changes, whatever reads it - a filter, protection, landwalk, a
//!   land's type and the mana it taps for (305.6) -, and nothing else does (no
//!   name, 612.2a; no colour, mana cost or mana symbol).
//! * An effect (`Mod::TextWords`) replaces one word by another; the effects on
//!   an object, in timestamp order, are one function of the printed words
//!   ([`WordMap`]). `Obj::def` is the definition with it applied
//!   ([`Game::worded`]), whatever the object's copiable values are then: the
//!   text of what it becomes a copy of changes too, and what copies it copies
//!   the printed text (707.2, 613.2).
//! * An ability on the stack is the one its source had (113.7a): a later
//!   change doesn't reach it.

use crate::db::{CardDb, CardDef, Mod};
use crate::game::Game;
use crate::ids::{CardIdx, DefId, ObjRef};
use crate::layers::Affected;

/// The colour words, in W U B R G order.
pub const COLOR_WORDS: [&str; 5] = ["white", "blue", "black", "red", "green"];

/// What each colour word and each basic land type (`layer4::BASIC_LAND_TYPES`'
/// order) was replaced by.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct WordMap {
    pub colors: [u8; 5],
    pub lands: [u8; 5],
}

impl Default for WordMap {
    fn default() -> WordMap {
        WordMap { colors: [0, 1, 2, 3, 4], lands: [0, 1, 2, 3, 4] }
    }
}

impl WordMap {
    /// All instances of word `from` become `to`.
    pub fn replace(&mut self, lands: bool, from: u8, to: u8) {
        let m = if lands { &mut self.lands } else { &mut self.colors };
        for w in m.iter_mut().filter(|w| **w == from) {
            *w = to;
        }
    }

    fn of(words: &std::collections::BTreeMap<String, String>) -> Result<WordMap, String> {
        let mut m = WordMap::default();
        for (a, b) in words {
            let color = |w: &str| COLOR_WORDS.iter().position(|x| *x == w);
            let land = |w: &str| crate::layer4::BASIC_LAND_TYPES.iter().position(|x| x.0 == w);
            match (color(a), color(b), land(a), land(b)) {
                (Some(x), Some(y), _, _) => m.colors[x] = y as u8,
                (_, _, Some(x), Some(y)) => m.lands[x] = y as u8,
                _ => return Err(format!("{a:?} -> {b:?}: not a colour word or a basic land type for another")),
            }
        }
        Ok(m)
    }

    /// Only the words of `has` (the masks of the colour words and the land
    /// types a text holds) are replaced.
    fn on(mut self, has: (u8, u8)) -> WordMap {
        for k in 0..5u8 {
            if has.0 >> k & 1 == 0 {
                self.colors[k as usize] = k;
            }
            if has.1 >> k & 1 == 0 {
                self.lands[k as usize] = k;
            }
        }
        self
    }
}

/// The definitions of changed texts of a card table (none without a
/// text-changing card in it).
#[derive(Clone, Default, Debug)]
pub struct TextDb {
    /// The table has a text-changing card.
    pub any: bool,
    /// The words each definition holds: (definition, colour words, land types), by definition.
    words: Vec<(DefId, u8, u8)>,
    /// The definition of a card's text under a function of its words, sorted.
    changed: Vec<((DefId, WordMap), DefId)>,
    /// Each changed definition's card and function, from `first` on.
    first: DefId,
    of: Vec<(DefId, WordMap)>,
}

/// Is this effect a text change ("change the text of ...")?
fn changes_text(d: &CardDef) -> bool {
    crate::lower::graveyard_order::programs(d).iter().any(|ab| {
        ab.program.iter().any(|o| matches!(o, crate::program::Op::Ext(crate::program::Ext::AlphaF(crate::alpha_f::AF::ChangeText { .. }))))
    })
}

/// The changed texts lowered, before the table has its last definitions:
/// each's card, function and definition; or why the text-changing cards are
/// refused (a text the parser or the lowering doesn't claim).
pub(crate) type Lowered = Result<Vec<(DefId, WordMap, CardDef)>, Vec<String>>;

/// Lower the table's changed texts, if a supported card of it changes texts.
/// Every card's words are known only from there: no texts is a refusal.
pub(crate) fn lower(db: &mut CardDb, texts: &[card_ir::CardText], tokens: &mut Vec<CardDef>, faces: &[DefId]) -> Lowered {
    if !db.defs.iter().any(changes_text) {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    let mut why = Vec::new();
    if texts.is_empty() {
        why.push("text changes(no changed texts in the card IR)".to_string());
    }
    for t in texts {
        let Some(base) = db.by_name.get(&t.name).copied() else { continue };
        let refuse = |s: String| format!("text changes({} with {:?}: {s})", t.name, t.words);
        let map = match WordMap::of(&t.words) {
            Ok(m) => m,
            Err(e) => {
                why.push(refuse(e));
                continue;
            }
        };
        let Some(printing) = &t.printing else {
            why.push(refuse("the parser claims no such text".into()));
            continue;
        };
        if faces.contains(&base) {
            why.push(refuse("a card with faces".into()));
            continue;
        }
        let card = card_ir::Card { oracle_id: None, name: t.name.clone(), custom: false, printing: printing.clone() };
        match crate::lower::lower_card_in(&card, &mut db.subtypes, tokens, &mut db.exc_subtypes) {
            Ok((def, fs)) if fs.is_empty() => {
                if let Some(e) = other_shape(&db.defs[base as usize], &def) {
                    why.push(refuse(e));
                }
                out.push((base, map, def));
            }
            Ok(_) => why.push(refuse("a card with faces".into())),
            Err(b) => why.push(refuse(b.join("; "))),
        }
    }
    for t in tokens.iter().filter(|t| token_may_have_words(t)) {
        why.push(format!("text changes(the token {}: its text's words)", t.name));
    }
    if why.is_empty() {
        Ok(out)
    } else {
        Err(why)
    }
}

/// What names an ability by its place (an activation counted this turn, a
/// granted trigger) must name the same one once the text changed. (A land's
/// mana abilities by its types may be fewer: "Land - Mountain Mountain".)
fn other_shape(a: &CardDef, b: &CardDef) -> Option<String> {
    let same = a.triggers.len() == b.triggers.len()
        && a.delayed_base == b.delayed_base
        && a.statics.len() == b.statics.len()
        && a.latent == b.latent
        && a.spell.is_some() == b.spell.is_some()
        && a.hand_abilities.len() == b.hand_abilities.len()
        && a.gy_abilities.len() == b.gy_abilities.len();
    let mana_land = |d: &CardDef| d.is(crate::db::types::LAND) && d.activated.iter().all(|x| x.mana().is_some());
    let acts = a.activated.len() == b.activated.len() || mana_land(a) && mana_land(b);
    (!same || !acts).then(|| "its abilities are others".to_string())
}

/// May a token's text (the one the spell or ability that created it gave it, CR
/// 612.5) hold a word that changes? None of its characteristics does if it has
/// no ability but plain keywords and no basic land type.
fn token_may_have_words(t: &CardDef) -> bool {
    use crate::db::Kw;
    let walks = [Kw::Plainswalk, Kw::Islandwalk, Kw::Swampwalk, Kw::Mountainwalk, Kw::Forestwalk];
    !t.statics.is_empty()
        || !t.triggers.is_empty()
        || !t.activated.is_empty()
        || t.is(crate::db::types::LAND)
        || walks.iter().any(|k| t.keywords.has(*k))
        || t.protection != Default::default()
}

impl CardDb {
    /// Add the changed texts' definitions (after every card, token and face).
    pub(crate) fn add_changed_texts(&mut self, lowered: Lowered) {
        let list = match lowered {
            Ok(v) if v.is_empty() => return,
            Ok(v) => v,
            Err(why) => {
                let changers: Vec<String> =
                    self.by_name.iter().filter(|(_, d)| changes_text(&self.defs[**d as usize])).map(|(n, _)| n.clone()).collect();
                for n in changers {
                    self.by_name.remove(&n);
                    self.unsupported.insert(n, why.clone());
                }
                return;
            }
        };
        let mut t = TextDb { any: true, first: self.defs.len() as DefId, ..TextDb::default() };
        for (base, map, mut def) in list {
            let id = WordMap::default();
            let bit = |a: &[u8; 5], b: &[u8; 5]| (0..5).filter(|&k| a[k] != b[k]).fold(0u8, |m, k| m | 1 << k);
            let (c, l) = (bit(&map.colors, &id.colors), bit(&map.lands, &id.lands));
            match t.words.iter_mut().find(|w| w.0 == base) {
                Some(w) => {
                    w.1 |= c;
                    w.2 |= l;
                }
                None => t.words.push((base, c, l)),
            }
            def.text_of = Some(base);
            t.changed.push(((base, map), self.defs.len() as DefId));
            t.of.push((base, map));
            self.defs.push(def);
        }
        t.words.sort_unstable();
        t.changed.sort_unstable();
        self.texts = t;
    }

    /// Definition `d` with the words `m` replaces replaced; `d` itself where
    /// its text has none of them (CR 612.2). `d` is a printed text's (not a
    /// changed one's).
    pub fn worded(&self, d: DefId, m: &WordMap) -> DefId {
        if !self.texts.any {
            return d;
        }
        debug_assert!(self.def(d).text_of.is_none(), "a changed text changed again: compose the functions");
        let Ok(i) = self.texts.words.binary_search_by_key(&d, |w| w.0) else { return d };
        let (_, c, l) = self.texts.words[i];
        let m = m.on((c, l));
        if m == WordMap::default() {
            return d;
        }
        let k = self.texts.changed.binary_search_by_key(&(d, m), |x| x.0).expect("every function of a text's words (text_change.py variants)");
        self.texts.changed[k].1
    }

    /// The printed text's definition of a changed one's; any other's itself.
    #[inline]
    pub fn printed(&self, d: DefId) -> DefId {
        self.def(d).text_of.unwrap_or(d)
    }

    /// Does the table hold changed texts?
    pub fn texts_any(&self) -> bool {
        self.texts.any
    }

    /// The words replaced in definition `d`, if it is a changed text's.
    pub fn words_changed(&self, d: DefId) -> Option<&WordMap> {
        self.def(d).text_of?;
        Some(&self.texts.of[(d - self.texts.first) as usize].1)
    }
}

impl Game {
    /// The words the text-changing effects on `r` replace (CR 613.7: in
    /// timestamp order).
    pub(crate) fn word_map(&self, r: ObjRef) -> WordMap {
        let mut m = WordMap::default();
        for e in self.effects.iter().filter(|e| e.on == Affected::Obj(r)) {
            if let Mod::TextWords { lands, from, to } = e.m {
                m.replace(lands, from, to);
            }
        }
        m
    }

    /// Definition `d` (a printed text's) as object `c`'s, the text-changing
    /// effects on it applied.
    pub(crate) fn worded(&self, c: CardIdx, d: DefId) -> DefId {
        if !self.db.texts.any || self.effects.is_empty() {
            return d;
        }
        self.db.worded(d, &self.word_map(self.obj_ref(c)))
    }

    /// "Change the text of `c` by replacing all instances of `from` with
    /// `to`", with no duration.
    pub(crate) fn change_text(&mut self, c: CardIdx, lands: bool, from: u8, to: u8, controller: crate::ids::PlayerId) {
        let r = self.obj_ref(c);
        self.add_effect(Affected::Obj(r), Mod::TextWords { lands, from, to }, crate::layers::Until::Forever, controller);
        self.reword(c);
        self.note(|g| format!("{}'s text: {} becomes {}", g.name(c), word(lands, from), word(lands, to)));
        // (It may have lost or gained an ability with a state of its own.)
        self.day_night_any_time();
    }

    /// `c`'s definition again, after its text-changing effects or its copiable
    /// values changed.
    pub(crate) fn reword(&mut self, c: CardIdx) {
        if !self.db.texts.any {
            return;
        }
        let d = self.worded(c, self.db.printed(self.objs[c.i()].def));
        if d != self.objs[c.i()].def {
            self.note_seen(d);
            self.set_face(c, d);
            self.effects_changed();
        }
    }
}

impl Game {
    /// Is the pending question which word becomes which (`AF::ChangeText`)?
    /// Whether they are basic land types.
    pub(crate) fn choosing_words(&self) -> Option<bool> {
        let crate::flow::Task::Run(f) = self.agenda.last()? else { return None };
        match self.db.ability(f.ability).program.get(f.pc as usize)? {
            crate::program::Op::Ext(crate::program::Ext::AlphaF(crate::alpha_f::AF::ChangeText { lands, .. })) => Some(*lands),
            _ => None,
        }
    }
}

/// A word by its kind and index.
pub fn word(lands: bool, k: u8) -> &'static str {
    if lands {
        crate::layer4::BASIC_LAND_TYPES[k as usize].0
    } else {
        COLOR_WORDS[k as usize]
    }
}
