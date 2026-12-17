//! Limited Edition Alpha, lane E (ENGINE.md 290.5): banding and the cards that
//! rewrite combat. Named after the rules actions, each citing its rule; never
//! after a card.
//!
//! * Banding (CR 702.22): bands are announced with the attackers
//!   ([`AeTask::Bands`], 508.1e), a band becomes blocked as a whole
//!   (`Game::bands_become_blocked`, 702.22h), and the other player divides the
//!   damage of a creature in combat with a banding creature
//!   (`Game::damage_chooser`, 702.22j-k).
//! * When a spell or ability may be used within combat (CR 506.8):
//!   [`Window`].
//! * Trample with blockers several attackers share (CR 702.19b, 510.1e):
//!   `Game::trample_amounts`.
//! * Piles instead of a declaration of blockers ([`AeTask::Piles`]); left and
//!   right piles and labelled attackers (`Game::piles_stop`).
//! * Instructions: [`AE`].
//!
//! What lasts for the turn or the combat is a public fact
//! (`alpha_b::FactKind`), so it is encoded with the others.

use crate::alpha_b::{Fact, FactKind};
use crate::db::{types, EventKind, Kw, Mod};
use crate::decision::{act, Choice, DecisionKind, NumberAnswer, NumberStep, Opt};
use crate::flow::Task;
use crate::game::{Game, Step};
use crate::ids::{opp, CardIdx, ObjRef, PlayerId, Target, Zone};
use crate::num::Wide;
use crate::resolve::{Flow, Frame};
use crate::triggers::{Event, Subj};

/// A part of a turn in which a spell may be cast or an ability activated (CR
/// 506.8, 506.8g).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Window {
    /// "During combat before blockers are declared": the steps before the
    /// declare blockers step of any combat phase (506.8b-c, e).
    CombatBeforeBlockers,
    /// "During your declare attackers step."
    YourDeclareAttackers,
    /// "During the declare blockers step."
    DeclareBlockers,
    /// "During an opponent's turn, before attackers are declared": before the
    /// declare attackers step of the turn's first combat phase begins
    /// (506.8a, d).
    OpponentsTurnBeforeAttackers,
}

/// The printing facts lane E adds (`CardDef::ae`).
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct AeDef {
    /// "Cast this spell only <during a part of the turn>" (each must be open).
    pub cast_windows: Vec<Window>,
}

/// What of lane E some definition of the table reads (`CardDb::ae`): its
/// facts are recorded in every game on such a table, whatever the decks hold.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct AeDb {
    /// A creature can have banding.
    pub banding: bool,
    /// "Can block any number of creatures" ([`AE::BlocksEachAttacker`]).
    pub blocks_all: bool,
    /// Piles instead of a declaration of blockers ([`AE::PilesForBlocks`]).
    pub piles: bool,
    /// What an attacker became blocked by is read ([`AE::LeaveCombat`]).
    pub blocked_by: bool,
    /// Left and right piles ([`AE::DivideLeftRight`]).
    pub side_piles: bool,
    /// Whether this turn had a declare attackers step is read
    /// ([`Window::OpponentsTurnBeforeAttackers`]).
    pub attack_step: bool,
}

/// Does `m` give keyword `kw`?
fn gives(m: &Mod, kw: Kw) -> bool {
    matches!(m, Mod::Keywords(k) if k.has(kw))
}

/// Can `d` have `kw` or give it: printed, by a static ability or by an effect
/// (`Ext::Apply`)?
fn has_or_gives(d: &crate::db::CardDef, kw: Kw) -> bool {
    use crate::program::{Ext, Op};
    d.keywords.has(kw)
        || d.statics.iter().any(|s| s.mods.iter().any(|m| gives(m, kw)))
        || crate::lower::graveyard_order::programs(d)
            .iter()
            .any(|ab| ab.program.iter().any(|o| matches!(o, Op::Ext(Ext::Apply { mods, .. }) if mods.iter().any(|m| gives(m, kw)))))
}

fn cond_windows(c: &crate::db::Cond) -> Vec<Window> {
    match c {
        crate::db::Cond::InWindow(w) => vec![*w],
        crate::db::Cond::All(v) => v.iter().flat_map(cond_windows).collect(),
        _ => Vec::new(),
    }
}

impl AeDb {
    pub(crate) fn of(defs: &[crate::db::CardDef]) -> AeDb {
        use crate::program::{Ext, Op};
        let op = |p: &dyn Fn(&Ext) -> bool| {
            defs.iter().any(|d| crate::lower::graveyard_order::programs(d).iter().any(|ab| ab.program.iter().any(|o| matches!(o, Op::Ext(x) if p(x)))))
        };
        let ae = |p: &dyn Fn(&AE) -> bool| op(&|x| matches!(x, Ext::AlphaE(e) if p(e)));
        let windows = |w: Window| {
            defs.iter()
                .any(|d| d.ae.cast_windows.contains(&w) || d.activated.iter().any(|a| a.only_if.as_ref().is_some_and(|c| cond_windows(c).contains(&w))))
        };
        AeDb {
            // (Its routes: a printed keyword, a static ability, an effect's
            // `Ext::Apply`; `Game::add_effect` refuses any other loudly.)
            banding: defs.iter().any(|d| has_or_gives(d, Kw::Banding)),
            blocks_all: ae(&|x| matches!(x, AE::BlocksEachAttacker { .. })),
            piles: ae(&|x| matches!(x, AE::PilesForBlocks)),
            blocked_by: ae(&|x| matches!(x, AE::LeaveCombat { .. })),
            side_piles: ae(&|x| matches!(x, AE::DivideLeftRight)),
            attack_step: windows(Window::OpponentsTurnBeforeAttackers),
        }
    }

    /// Can a game of the table hold a fact of kind `k` of lane E's?
    pub(crate) fn records(&self, k: FactKind) -> bool {
        match k {
            FactKind::Banded => self.banding,
            FactKind::BlocksAll => self.blocks_all,
            FactKind::PilesForBlocks | FactKind::BlockPile => self.piles,
            FactKind::SidePile | FactKind::SideLabel => self.side_piles,
            FactKind::BlockedBy => self.blocked_by,
            FactKind::AttackStep => self.attack_step,
            FactKind::DealtDamage | FactKind::Activated | FactKind::Fought | FactKind::AlsoBlocks | FactKind::CreaturesDied | FactKind::Commanded => false,
        }
    }

    /// Can a creature block several attackers because of these rules (a band
    /// blocked as a whole, "can block any number")?
    pub(crate) fn several_blocked(&self) -> bool {
        self.banding || self.blocks_all
    }
}

/// A question of lane E's turn-based actions (`Task::AlphaE`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AeTask {
    /// The active player announces the bands (CR 508.1e, 702.22c): attacker by
    /// attacker from the `next`-th on, which earlier attacker it is banded
    /// with (the first of a band stands for it), or none. Then the attack is
    /// declared.
    Bands { next: u32 },
    /// "Instead of declaring blockers, [the] defending player ... divides them
    /// into piles": the `i`-th creature that can block, the next pile it is
    /// put into, or no more.
    Piles { i: u32, step: NumberStep },
}

/// Lane E's instructions (`Ext::AlphaE`).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum AE {
    /// "Target creature can block any number of creatures this turn. It blocks
    /// each attacking creature this turn if able" (CR 509.1b-c).
    BlocksEachAttacker { tgt: u8 },
    /// "This turn, instead of declaring blockers, each defending player ...
    /// divides them into ... piles" (CR 509.1).
    PilesForBlocks,
    /// "Remove target creature from combat. Creatures it was blocking that had
    /// become blocked by only that creature this combat become unblocked" (CR
    /// 506.4, 509.1h).
    LeaveCombat { tgt: u8 },
    /// "You may have it block an attacking creature of your choice" (CR
    /// 509.3a-d). Choice: `ChoosePermanent`, an attacker or `PASS`.
    MayBlock { tgt: u8 },
    /// "Each defending player divides all creatures without flying they
    /// control into a "left" pile and a "right" pile" (CR 700.3). Choice:
    /// `ChooseMode`, 0 left, 1 right, per creature.
    DivideLeftRight,
    /// "For each attacking creature you control, choose "left" or "right.""
    /// Choice: `ChooseMode`, 0 left, 1 right, per creature.
    LabelAttackers,
    /// The event's creature is destroyed if it didn't attack this turn (a
    /// delayed triggered ability's, CR 603.7).
    DestroyEventObjUnlessAttacked,
    /// "Creatures the active player controls attack this turn if able" (CR
    /// 508.1d; every creature that player controls meanwhile, 611.2c).
    ActivePlayersCreaturesAttack,
    /// Delayed triggered ability `k` about the active player ("that player"),
    /// at the beginning of the next end step.
    DelayAboutActivePlayer { k: u8 },
    /// "Destroy all non-<subtype> creatures that player controls that didn't
    /// attack this turn" but those they didn't control continuously since the
    /// beginning of the turn: the event's player's.
    DestroyEventPlayersUnlessAttacked { except: u16 },
}

impl AE {
    /// Does the op read its triggered ability's event?
    pub fn uses_event(&self) -> bool {
        matches!(self, AE::DestroyEventObjUnlessAttacked | AE::DestroyEventPlayersUnlessAttacked { .. })
    }
}

/// The most that can be sent from `supply` (an amount, the sinks it reaches)
/// to `demand`: a maximum flow (shortest augmenting paths).
fn flow(supply: &[(Wide, Vec<usize>)], demand: &[Wide]) -> Wide {
    let mut have: Vec<Wide> = supply.iter().map(|x| x.0).collect();
    let mut need = demand.to_vec();
    let mut sent = vec![vec![0 as Wide; demand.len()]; supply.len()];
    let mut total = 0;
    loop {
        // (Suppliers with something left, then a sink they reach, then a
        // supplier that sent it something and can send elsewhere, ...)
        let mut from_s: Vec<Option<usize>> = vec![None; demand.len()];
        let mut from_d: Vec<Option<usize>> = vec![None; supply.len()];
        let mut seen: Vec<bool> = have.iter().map(|&h| h > 0).collect();
        let mut queue: std::collections::VecDeque<usize> = (0..supply.len()).filter(|&s| seen[s]).collect();
        let mut end = None;
        'search: while let Some(s) = queue.pop_front() {
            for &d in &supply[s].1 {
                if from_s[d].is_some() {
                    continue;
                }
                from_s[d] = Some(s);
                if need[d] > 0 {
                    end = Some(d);
                    break 'search;
                }
                for t in 0..supply.len() {
                    if !seen[t] && sent[t][d] > 0 {
                        seen[t] = true;
                        from_d[t] = Some(d);
                        queue.push_back(t);
                    }
                }
            }
        }
        let Some(end) = end else { return total };
        let mut path = Vec::new();
        let (mut d, mut amount) = (end, need[end]);
        let first = loop {
            let s = from_s[d].expect("a path");
            path.push((s, d));
            match from_d[s] {
                Some(prev) => {
                    amount = amount.min(sent[s][prev]);
                    d = prev;
                }
                None => break s,
            }
        };
        amount = amount.min(have[first]);
        have[first] -= amount;
        need[end] -= amount;
        for (i, &(s, d)) in path.iter().enumerate() {
            sent[s][d] += amount;
            if let Some(&(_, prev)) = path.get(i + 1) {
                sent[s][prev] -= amount;
            }
        }
        total += amount;
    }
}

impl Game {
    // ---- when (CR 506.8) ------------------------------------------------------

    /// Is it `w` now, for player `p`?
    pub(crate) fn in_window(&self, w: Window, p: PlayerId) -> bool {
        let s = self.turn.step;
        match w {
            Window::CombatBeforeBlockers => matches!(s, Step::BeginCombat | Step::DeclareAttackers),
            Window::YourDeclareAttackers => s == Step::DeclareAttackers && self.turn.active == p,
            Window::DeclareBlockers => s == Step::DeclareBlockers,
            Window::OpponentsTurnBeforeAttackers => {
                self.turn.active != p
                    && matches!(s, Step::Untap | Step::Upkeep | Step::Draw | Step::Main1 | Step::BeginCombat)
                    && !self.facts.iter().any(|x| x.kind == FactKind::AttackStep)
            }
        }
    }

    /// A declare attackers step begins.
    pub(crate) fn note_attack_step(&mut self) {
        if self.db.ae.attack_step && !self.facts.iter().any(|x| x.kind == FactKind::AttackStep) {
            self.facts.push(Fact { kind: FactKind::AttackStep, a: None, b: None, slot: 0, n: 1 });
        }
    }

    // ---- facts ------------------------------------------------------------------

    fn set_fact(&mut self, kind: FactKind, a: ObjRef, b: Option<ObjRef>, slot: u8, n: u32) {
        self.facts.push(Fact { kind, a: Some(a), b, slot, n });
    }

    /// Creature `c` left combat (CR 506.4): it blocks no attacker besides
    /// `Obj::blocking`'s any more and is in no band (702.22f), and what it
    /// became blocked by as an attacker is over.
    pub(crate) fn drop_also_blocks(&mut self, c: CardIdx) {
        if !self.facts.is_empty() {
            let r = self.obj_ref(c);
            self.facts.retain(|x| !(matches!(x.kind, FactKind::AlsoBlocks | FactKind::Banded | FactKind::BlockedBy) && x.a == Some(r)));
        }
    }

    /// An attacker that became blocked by an object that no longer exists
    /// became blocked by a creature that isn't there any more
    /// ([`FactKind::BlockedBy`] without it), before the facts about it go.
    pub(crate) fn blocked_by_gone(&mut self) {
        if self.db.ae.blocked_by {
            for i in 0..self.facts.len() {
                let x = self.facts[i];
                if x.kind == FactKind::BlockedBy && x.b.is_some_and(|b| !self.live(b)) {
                    self.facts[i].b = None;
                    self.facts[i].n = 2;
                }
            }
        }
    }

    // ---- bands (CR 702.22) --------------------------------------------------------

    /// The band attacking creature `c` is in, if any.
    pub(crate) fn band_of(&self, c: CardIdx) -> Option<u32> {
        if !self.db.ae.banding {
            return None;
        }
        let r = self.obj_ref(c);
        self.facts.iter().find(|x| x.kind == FactKind::Banded && x.a == Some(r)).map(|x| x.n)
    }

    /// The creatures of `c`'s band, `c` too, in slot order; `c` alone if it is
    /// in none.
    pub fn band(&self, c: CardIdx) -> Vec<CardIdx> {
        match self.band_of(c) {
            Some(n) => self.attackers().into_iter().filter(|&x| self.band_of(x) == Some(n)).collect(),
            None => vec![c],
        }
    }

    /// Run [`AeTask::Bands`]: each way to band the attackers is reached once (an
    /// attacker joins the band of an earlier one, or not).
    pub(crate) fn declare_bands(&mut self, mut next: u32) {
        let ap = self.turn.active;
        let atts = self.attackers();
        if let Some(ch) = self.answer.take() {
            let c = atts[next as usize];
            match ch {
                Choice::Card(a) => {
                    let n = match self.band_of(a) {
                        Some(n) => n,
                        None => {
                            let n = 1 + self.facts.iter().filter(|x| x.kind == FactKind::Banded).map(|x| x.n).max().unwrap_or(0);
                            let r = self.obj_ref(a);
                            self.set_fact(FactKind::Banded, r, None, 0, n);
                            n
                        }
                    };
                    let r = self.obj_ref(c);
                    self.set_fact(FactKind::Banded, r, None, 0, n);
                    self.note(|g| format!("{} attacks in a band with {}", g.name(c), g.name(a)));
                }
                Choice::Pass => {}
                other => unreachable!("band answer {other:?}"),
            }
            next += 1;
        }
        for i in next as usize..atts.len() {
            let c = atts[i];
            // CR 702.22c: any number with banding and up to one without;
            // 702.22d: all attacking the same player or planeswalker.
            let without = |x: CardIdx| !self.has_kw(x, Kw::Banding);
            let mut opts = vec![Opt { action: act::PASS, choice: Choice::Pass }];
            for (j, &a) in atts[..i].iter().enumerate() {
                let band = self.band_of(a);
                if band.is_some() && atts[..j].iter().any(|&x| self.band_of(x) == band) {
                    continue; // (its first creature stands for it)
                }
                let n = without(c) as usize + self.band(a).into_iter().filter(|&x| without(x)).count();
                if n <= 1 && self.attack_dest(a) == self.attack_dest(c) {
                    opts.push(Opt { action: self.perm_action(ap, a), choice: Choice::Card(a) });
                }
            }
            if opts.len() > 1 {
                self.ask(Task::AlphaE(AeTask::Bands { next: i as u32 }), ap, DecisionKind::ChoosePermanent, opts);
                return;
            }
        }
        self.attackers_declared();
    }

    /// CR 702.22h: "If an attacking creature becomes blocked by a creature,
    /// each other creature in the same band as the attacking creature becomes
    /// blocked by that same blocking creature."
    pub(crate) fn bands_become_blocked(&mut self) {
        if !self.db.ae.banding || !self.facts.iter().any(|x| x.kind == FactKind::Banded) {
            return;
        }
        for i in 0..self.battlefield.len() {
            let b = self.battlefield[i];
            for a in self.blocked_by(b) {
                for m in self.band(a) {
                    if !self.blocked_by(b).contains(&m) {
                        let (br, mr) = (self.obj_ref(b), self.obj_ref(m));
                        self.note_fact(FactKind::AlsoBlocks, br, Some(mr));
                    }
                }
            }
        }
    }

    /// Attacker `a` became blocked by creature `b` ([`FactKind::BlockedBy`]:
    /// the only creature it became blocked by this combat, or several).
    pub(crate) fn note_blocked_by(&mut self, a: CardIdx, b: CardIdx) {
        if !self.db.ae.blocked_by {
            return;
        }
        let (ar, br) = (self.obj_ref(a), self.obj_ref(b));
        match self.facts.iter().position(|x| x.kind == FactKind::BlockedBy && x.a == Some(ar)) {
            None => self.set_fact(FactKind::BlockedBy, ar, Some(br), 0, 1),
            Some(i) if self.facts[i].b != Some(br) => {
                self.facts[i].b = None;
                self.facts[i].n = 2;
            }
            Some(_) => {}
        }
    }

    // ---- restrictions and requirements of blocks (CR 509.1b-c) -----------------------

    /// How many effects say creature `b` can block any number of creatures
    /// this turn and blocks each attacking creature if able.
    pub(crate) fn blocks_each_attacker(&self, b: CardIdx) -> u32 {
        if !self.db.ae.blocks_all || self.facts.is_empty() {
            return 0;
        }
        self.fact_count(FactKind::BlocksAll, Some(self.obj_ref(b)), 0)
    }

    /// "That creature can't be blocked this combat except by creatures with
    /// flying and creatures in a pile with the chosen label": does a label of
    /// attacker `a` stop `b` from blocking it?
    pub(crate) fn piles_stop(&self, b: CardIdx, a: CardIdx) -> bool {
        if !self.db.ae.side_piles || self.facts.is_empty() {
            return false;
        }
        let (ar, br) = (self.obj_ref(a), self.obj_ref(b));
        self.facts.iter().filter(|x| x.kind == FactKind::SideLabel && x.a == Some(ar)).any(|l| {
            !self.has_kw(b, Kw::Flying)
                && !self.facts.iter().any(|x| x.kind == FactKind::SidePile && x.a == Some(br) && x.n == l.n && x.slot == l.slot)
        })
    }

    // ---- piles instead of blocks (CR 509.1, 700.3) --------------------------------------

    /// Do piles replace this turn's declarations of blockers?
    pub(crate) fn piles_for_blocks(&self) -> bool {
        self.db.ae.piles && self.facts.iter().any(|x| x.kind == FactKind::PilesForBlocks)
    }

    /// The creatures a pile can matter for: those that can block some attacker
    /// (one that can't does nothing in any pile, "each creature in a pile that
    /// can block ... does so").
    pub(crate) fn pile_creatures(&self) -> Vec<CardIdx> {
        let atts = self.attackers();
        self.potential_blockers().into_iter().filter(|&b| atts.iter().any(|&a| self.can_block(b, a))).collect()
    }

    /// The piles creature `c` is in, in increasing order.
    fn block_piles(&self, c: CardIdx) -> Vec<u32> {
        let r = self.obj_ref(c);
        self.facts.iter().filter(|x| x.kind == FactKind::BlockPile && x.a == Some(r)).map(|x| x.n).collect()
    }

    /// Run [`AeTask::Piles`]: the piles are alike until they are assigned, so a
    /// creature goes to a pile in use or to the first empty one.
    pub(crate) fn divide_block_piles(&mut self, mut i: u32, mut step: NumberStep) {
        let dp = opp(self.turn.active);
        let n = self.attackers().len() as u64;
        let cs = self.pile_creatures();
        let mut answer = self.answer.take();
        while let Some(&c) = cs.get(i as usize) {
            let mine = self.block_piles(c);
            let used = self.facts.iter().filter(|x| x.kind == FactKind::BlockPile).map(|x| x.n as u64).max().unwrap_or(0);
            let from = mine.last().map_or(0, |&x| x as u64) + 1;
            let to = (used + 1).min(n);
            if mine.len() >= self.block_capacity(c) || from > to {
                i += 1;
                continue;
            }
            match answer.take() {
                Some(Choice::Number(k)) => match step.answer_amount(0, to, k) {
                    NumberAnswer::Next(s) => step = s,
                    NumberAnswer::Value(0) => {
                        i += 1;
                        step = NumberStep::FIRST;
                        continue;
                    }
                    NumberAnswer::Value(v) => {
                        let r = self.obj_ref(c);
                        self.set_fact(FactKind::BlockPile, r, None, 0, v as u32);
                        self.note(|g| format!("{} is put into pile {v}", g.name(c)));
                        step = NumberStep::FIRST;
                        continue;
                    }
                },
                Some(other) => unreachable!("pile answer {other:?}"),
                None => {}
            }
            let values: Vec<u64> = std::iter::once(0).chain(from..=to).collect();
            self.ask_amount_among(Task::AlphaE(AeTask::Piles { i, step }), step, dp, DecisionKind::ChooseMode, &values);
            return;
        }
        self.assign_block_piles();
    }

    /// "Assign each pile to a different one of those attacking creatures at
    /// random. Each creature in a pile that can block the creature that pile is
    /// assigned to does so." (The empty piles go to the others.)
    fn assign_block_piles(&mut self) {
        let dp = opp(self.turn.active);
        let mut left = self.attackers();
        let cs = self.pile_creatures();
        let used = self.facts.iter().filter(|x| x.kind == FactKind::BlockPile).map(|x| x.n).max().unwrap_or(0);
        let mut blocks: Vec<(CardIdx, CardIdx)> = Vec::new();
        for pile in 1..=used {
            let k = match left.len() {
                1 => 0,
                n => {
                    // (A public chance key, as a die's, CR 706: which of the
                    // attackers left, in slot order.)
                    let k = self.forced_one_of(dp, n).unwrap_or_else(|| self.rng.below(n as u32) as usize);
                    self.emit_public(crate::hidden::KEY_DIE, dp, k as u64 + 1);
                    k
                }
            };
            let a = left.remove(k);
            self.note(|g| format!("pile {pile} is assigned to {}", g.name(a)));
            let in_pile: Vec<CardIdx> = cs.iter().copied().filter(|&c| self.block_piles(c).contains(&pile) && self.can_block(c, a)).collect();
            // ("Can't be blocked except by two or more": fewer can't.)
            if in_pile.len() >= self.min_blockers(a) {
                blocks.extend(in_pile.into_iter().map(|b| (b, a)));
            }
        }
        for (b, a) in blocks {
            self.add_block(b, a);
            self.note(|g| format!("{} blocks {}", g.name(b), g.name(a)));
        }
        self.facts.retain(|x| x.kind != FactKind::BlockPile);
        self.blockers_declared();
    }

    /// The queued outcome of a random choice of one of `n` (`force_chance`).
    fn forced_one_of(&self, p: PlayerId, n: usize) -> Option<usize> {
        let k = *self.forced.get(self.forced_at)?;
        let v = crate::hidden::key_payload(k) as usize;
        (crate::hidden::key_kind(k) == crate::hidden::KEY_DIE && crate::hidden::key_player(k) == p && (1..=n).contains(&v)).then(|| v - 1)
    }

    /// Creature `b` blocks attacking creature `a` (too).
    pub(crate) fn add_block(&mut self, b: CardIdx, a: CardIdx) {
        if self.objs[b.i()].blocking.is_none() {
            self.objs[b.i()].blocking = Some(a);
        } else {
            let (br, ar) = (self.obj_ref(b), self.obj_ref(a));
            self.note_fact(FactKind::AlsoBlocks, br, Some(ar));
        }
    }

    /// The history's entries and the events of creatures blocking attackers
    /// (CR 509.1i, 509.3a-d), one per pair of `blocks`.
    pub(crate) fn blocks_happened(&mut self, blocks: &[(CardIdx, CardIdx)]) {
        for &(c, a) in blocks {
            let mut e = self.hist_ev(crate::history::HistKind::Block);
            e.player = Some(self.objs[c.i()].controller);
            e.obj = Some(self.obj_ref(c));
            e.obj2 = Some(self.obj_ref(a));
            self.hist(e);
        }
        for &(c, a) in blocks {
            let (r, ar) = (self.obj_ref(c), self.obj_ref(a));
            self.event(Event { kind: EventKind::Blocks, a: Subj::Obj(r), b: Subj::Obj(ar), amount: 0 });
        }
    }

    // ---- who divides combat damage, and how (CR 510.1, 702.19b, 702.22j-k) --------------

    /// The player who chooses how attacking or blocking creature `c`'s combat
    /// damage is assigned: its controller, but the defending player if a
    /// creature with banding blocks it (CR 702.22j), and the active player if it
    /// blocks a creature with banding (702.22k). Read as the damage is
    /// assigned.
    pub(crate) fn damage_chooser(&self, c: CardIdx) -> PlayerId {
        let own = self.objs[c.i()].controller;
        if self.db.ae.banding && self.damage_recipients(c).into_iter().any(|x| self.has_kw(x, Kw::Banding)) {
            opp(own)
        } else {
            own
        }
    }

    /// The order combat damage is assigned in (CR 510.1: the attackers', then
    /// the blockers'), as two lists `Task::CombatDamage::att` counts through:
    /// the attacking creatures and the permanents (those blocking count). On a
    /// table where a creature can block several, the active player's choices
    /// come before the defending player's (101.4), and a player's attackers
    /// without trample before those with it (one announcement, 510.1e: the
    /// order in it says nothing, and a trampler's lethal damage counts the
    /// others'); else in canonical order.
    pub(crate) fn damage_order(&self) -> (Vec<CardIdx>, Vec<CardIdx>) {
        let (mut atts, mut perms) = (self.attackers(), self.battlefield.clone());
        if self.db.ab.also_blocks {
            let ap = self.turn.active;
            atts.sort_by_key(|&a| (self.damage_chooser(a) != ap, self.has_kw(a, Kw::Trample)));
            perms.sort_by_key(|&c| self.objs[c.i()].blocking.is_some() && self.damage_chooser(c) != ap);
        }
        (atts, perms)
    }

    /// The amounts attacking creature `att` (with trample) may assign to the
    /// `j`-th creature blocking it, `left` of its damage being unassigned, on a
    /// table where several attackers can share a blocker: those some legal way
    /// to go on has (CR 702.19b, 510.1e). Trample's rest goes past the blockers
    /// only if each was assigned lethal damage, counting what its assigner's
    /// other creatures assign, those still to come too; so an earlier trampler's
    /// rest can commit a later one's damage. The amounts are a range (a division
    /// with a rest is one without, the rest given to a blocker).
    pub(crate) fn trample_amounts(&self, att: CardIdx, j: usize, left: u64, first: bool) -> (u64, u64) {
        // (`check_table` refuses its sources; any other way is refused here.)
        assert!(!self.attackers().into_iter().any(|a| self.has_kw(a, Kw::Deathtouch)), "deathtouch where a creature can block several (alpha_e.rs)");
        let blockers = self.damage_recipients(att);
        let chooser = self.damage_chooser(att);
        let (order, _) = self.damage_order();
        let at = order.iter().position(|&x| x == att).expect("an attacking creature");
        // The blockers an earlier trampler's rest needs assigned lethal damage.
        let mut owed: Vec<CardIdx> = Vec::new();
        for &a in order[..at].iter().filter(|&&a| self.damage_chooser(a) == chooser && self.objs[a.i()].blocked) {
            let bs = self.damage_recipients(a);
            let past = |t: &Target| !matches!(t, Target::Obj(r) if bs.contains(&r.idx));
            if self.combat_dmg.iter().any(|x| x.0 == a && past(&x.1)) {
                for b in bs {
                    if !owed.contains(&b) {
                        owed.push(b);
                    }
                }
            }
        }
        // What later attackers of the same chooser can still assign.
        let later: Vec<(Wide, Vec<CardIdx>)> = order[at + 1..]
            .iter()
            .filter(|&&a| self.damage_chooser(a) == chooser && self.deals_damage_now(a, first))
            .map(|&a| (self.combat_damage_amount(a).max(0), self.damage_recipients(a)))
            .collect();
        let need = |b: CardIdx| -> Wide {
            let to = Target::Obj(self.obj_ref(b));
            let given: Wide = self.combat_dmg.iter().filter(|x| x.1 == to).map(|x| x.2 as Wide).sum();
            (self.toughness(b) - self.objs[b.i()].damage as Wide - given).max(0)
        };
        let rest = &blockers[j + 1..];
        // What can reach the blockers of `who`, and what they need: the `j`-th
        // gets `n`, those after it share `mine` of `att`'s damage.
        let sent = |who: &[CardIdx], n: Wide, mine: Wide| -> (Wide, Wide) {
            let demand: Vec<Wide> = who.iter().map(|&b| if b == blockers[j] { (need(b) - n).max(0) } else { need(b) }).collect();
            let reach = |bs: &[CardIdx]| (0..who.len()).filter(|&k| bs.contains(&who[k])).collect::<Vec<_>>();
            let mut supply = vec![(mine, reach(rest))];
            supply.extend(later.iter().map(|(p, bs)| (*p, reach(bs))));
            (flow(&supply, &demand), demand.iter().sum())
        };
        let reaches = |who: &[CardIdx], n: Wide, mine: Wide| {
            let (f, d) = sent(who, n, mine);
            f == d
        };
        let all: Vec<CardIdx> = owed.iter().copied().chain(blockers.iter().copied().filter(|b| !owed.contains(b))).collect();
        let left = left as Wide;
        let ok = |n: Wide| {
            let mine = left - n;
            // All of it to the blockers; or some of it past them.
            (mine == 0 || !rest.is_empty()) && reaches(&owed, n, mine) || mine > 0 && reaches(&all, n, mine - 1)
        };
        let hi = if rest.is_empty() || ok(left) {
            left
        } else {
            // (What the later blockers must get from `att`.)
            let others: Vec<CardIdx> = owed.iter().copied().filter(|&b| b != blockers[j]).collect();
            let (f, d) = sent(&others, 0, 0);
            left - (d - f)
        };
        assert!(hi >= 0 && ok(hi), "{}: no legal way to assign its damage", self.name(att));
        let (mut lo, mut top) = (0, hi);
        while lo < top {
            let mid = lo + (top - lo) / 2;
            if ok(mid) {
                top = mid;
            } else {
                lo = mid + 1;
            }
        }
        (lo as u64, hi as u64)
    }

    // ---- encoding ---------------------------------------------------------------------------

    /// The creature lane E's pending decision asks about (an attacker's band or
    /// label, a creature's pile, the creature that may block), if it is one of
    /// those.
    pub(crate) fn asked_about(&self) -> Option<CardIdx> {
        self.pending.as_ref()?;
        match self.agenda.last()? {
            Task::AlphaE(AeTask::Bands { next }) => self.attackers().get(*next as usize).copied(),
            Task::AlphaE(AeTask::Piles { i, .. }) => self.pile_creatures().get(*i as usize).copied(),
            Task::Run(f) => match self.db.ability(f.ability).program.get(f.pc as usize)? {
                crate::program::Op::Ext(crate::program::Ext::AlphaE(op)) => match op {
                    AE::DivideLeftRight => self.without_flying(opp(self.turn.active)).get(f.i as usize).copied(),
                    AE::LabelAttackers => self.attackers_of(f.controller).get(f.i as usize).copied(),
                    AE::MayBlock { tgt } => self.battlefield_target(f, *tgt),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        }
    }

    /// What option `c` of lane E's pending decision means, in words.
    pub(crate) fn describe_asked(&self, c: Choice) -> Option<String> {
        let who = self.name(self.asked_about()?).to_string();
        let frame = matches!(self.agenda.last(), Some(Task::Run(_)));
        let bands = matches!(self.agenda.last(), Some(Task::AlphaE(AeTask::Bands { .. })));
        Some(match c {
            Choice::Card(a) if bands => format!("{who} attacks in a band with {}", self.name(a)),
            Choice::Pass if bands => format!("{who} joins no earlier attacker's band"),
            Choice::Card(a) => format!("{who} blocks {}", self.name(a)),
            Choice::Pass => format!("{who} blocks nothing"),
            Choice::Number(k) if frame => format!("{who}: {}", if k == 0 { "left" } else { "right" }),
            Choice::Number(0) => format!("{who} goes into no more piles"),
            Choice::Number(k) => format!("{who} goes into pile {k}"),
            _ => return None,
        })
    }

    // ---- instructions -------------------------------------------------------------------------

    fn without_flying(&self, p: PlayerId) -> Vec<CardIdx> {
        self.creatures_of(p).filter(|&c| !self.has_kw(c, Kw::Flying)).collect()
    }

    fn attackers_of(&self, p: PlayerId) -> Vec<CardIdx> {
        self.attackers().into_iter().filter(|&a| self.objs[a.i()].controller == p).collect()
    }

    /// The legal target of requirement `tgt`, on the battlefield.
    fn battlefield_target(&self, f: &Frame, tgt: u8) -> Option<CardIdx> {
        self.targets_of(f, tgt).into_iter().find_map(|t| match t {
            Target::Obj(r) if self.live(r) && self.objs[r.idx.i()].zone == Zone::Battlefield => Some(r.idx),
            _ => None,
        })
    }

    /// Did `c` attack this turn (it was declared as an attacker, CR 508.1)?
    fn attacked_this_turn(&self, c: CardIdx) -> bool {
        let r = self.obj_ref(c);
        self.players.iter().any(|p| p.attacked_with.contains(&r))
    }

    /// Has the active player controlled `c` continuously since the beginning of
    /// the turn?
    pub(crate) fn held_since_turn_began(&self, c: CardIdx) -> bool {
        self.objs[c.i()].controller == self.turn.active && self.objs[c.i()].control_since < self.turn.number
    }

    /// Ask `p` for left (0) or right (1), for the frame's op.
    fn ask_side(&mut self, f: &Frame, p: PlayerId) -> Flow {
        let opts = (0..2).map(|k| Opt { action: act::NUMBER + k, choice: Choice::Number(k as u8) }).collect();
        self.ask(Task::Run(f.clone()), p, DecisionKind::ChooseMode, opts);
        Flow::Suspend
    }

    pub(crate) fn exec_alpha_e(&mut self, f: &mut Frame, op: &AE) -> Flow {
        match op {
            AE::BlocksEachAttacker { tgt } => {
                if let Some(c) = self.battlefield_target(f, *tgt) {
                    let r = self.obj_ref(c);
                    self.count_fact(FactKind::BlocksAll, Some(r), 0);
                    self.note(|g| format!("{} can block any number of creatures and blocks each attacker if able", g.name(c)));
                }
                Flow::Next
            }
            AE::PilesForBlocks => {
                if !self.piles_for_blocks() {
                    self.facts.push(Fact { kind: FactKind::PilesForBlocks, a: None, b: None, slot: 0, n: 1 });
                }
                self.note(|_| "piles instead of a declaration of blockers this turn".to_string());
                Flow::Next
            }
            AE::LeaveCombat { tgt } => {
                let Some(c) = self.battlefield_target(f, *tgt) else { return Flow::Next };
                let r = self.obj_ref(c);
                let freed: Vec<CardIdx> = self
                    .blocked_by(c)
                    .into_iter()
                    .filter(|&a| {
                        let ar = self.obj_ref(a);
                        self.objs[a.i()].attacking && self.fact_holds(FactKind::BlockedBy, ar, Some(r))
                    })
                    .collect();
                self.leave_combat(c);
                self.note(|g| format!("{} is removed from combat", g.name(c)));
                for a in freed {
                    self.objs[a.i()].blocked = false;
                    self.note(|g| format!("{} becomes unblocked", g.name(a)));
                }
                Flow::Next
            }
            AE::MayBlock { tgt } => {
                let Some(b) = self.battlefield_target(f, *tgt) else { return Flow::Next };
                match self.answer.take() {
                    Some(Choice::Pass) => Flow::Next,
                    Some(Choice::Card(a)) => {
                        // CR 702.22h: its band becomes blocked by it too.
                        let blocked = self.band(a);
                        for &x in &blocked {
                            self.add_block(b, x);
                            self.objs[x.i()].blocked = true;
                            self.note_blocked_by(x, b);
                            self.note(|g| format!("{} blocks {}", g.name(b), g.name(x)));
                        }
                        self.note_fought(b);
                        self.blocks_happened(&blocked.into_iter().map(|x| (b, x)).collect::<Vec<_>>());
                        Flow::Next
                    }
                    Some(other) => unreachable!("block answer {other:?}"),
                    None => {
                        let p = f.controller;
                        let mut opts = vec![Opt { action: act::PASS, choice: Choice::Pass }];
                        for a in self.attackers() {
                            opts.push(Opt { action: self.perm_action(p, a), choice: Choice::Card(a) });
                        }
                        if opts.len() == 1 {
                            return Flow::Next;
                        }
                        self.ask(Task::Run(f.clone()), p, DecisionKind::ChoosePermanent, opts);
                        Flow::Suspend
                    }
                }
            }
            AE::DivideLeftRight => {
                let dp = opp(self.turn.active);
                let cs = self.without_flying(dp);
                match self.answer.take() {
                    Some(Choice::Number(k)) => {
                        let c = cs[f.i as usize];
                        let r = self.obj_ref(c);
                        self.set_fact(FactKind::SidePile, r, None, k, f.x as u32);
                        self.note(|g| format!("{} is in the {} pile", g.name(c), if k == 0 { "left" } else { "right" }));
                        f.i += 1;
                    }
                    Some(other) => unreachable!("pile answer {other:?}"),
                    // (The division's number: its piles and labels are told
                    // from another's by it.)
                    None => {
                        let side = |x: &&Fact| matches!(x.kind, FactKind::SidePile | FactKind::SideLabel);
                        f.x = 1 + self.facts.iter().filter(side).map(|x| x.n as i64).max().unwrap_or(0);
                    }
                }
                if f.i as usize >= cs.len() {
                    return Flow::Next;
                }
                self.ask_side(f, dp)
            }
            AE::LabelAttackers => {
                let cs = self.attackers_of(f.controller);
                if let Some(ch) = self.answer.take() {
                    let Choice::Number(k) = ch else { unreachable!("label answer {ch:?}") };
                    let c = cs[f.i as usize];
                    let r = self.obj_ref(c);
                    self.set_fact(FactKind::SideLabel, r, None, k, f.x as u32);
                    self.note(|g| format!("{} is labelled {}", g.name(c), if k == 0 { "left" } else { "right" }));
                    f.i += 1;
                }
                if f.i as usize >= cs.len() {
                    return Flow::Next;
                }
                let p = f.controller;
                self.ask_side(f, p)
            }
            AE::DestroyEventObjUnlessAttacked => {
                if let Some(r) = f.ev.obj {
                    if self.live(r) && self.objs[r.idx.i()].zone == Zone::Battlefield && !self.attacked_this_turn(r.idx) {
                        self.destroy(r.idx);
                    }
                }
                Flow::Next
            }
            AE::ActivePlayersCreaturesAttack => {
                use crate::db::Filter as F;
                // (A copy's controller may be the active player.)
                let yours = f.controller == self.turn.active;
                let filter = F::And(Box::new(F::Type(types::CREATURE)), Box::new(F::Controller(yours)));
                self.add_effect(crate::layers::Affected::Group(filter), Mod::MustAttack, crate::layers::Until::EndOfTurn, f.controller);
                self.note(|g| format!("creatures P{} controls attack this turn if able", g.turn.active));
                Flow::Next
            }
            AE::DelayAboutActivePlayer { k } => {
                let ev = crate::triggers::EvCtx { player: Some(self.turn.active), ..Default::default() };
                self.add_delayed(f, *k, crate::db::DelayedWhen::NextEndStep, ev);
                Flow::Next
            }
            AE::DestroyEventPlayersUnlessAttacked { except } => {
                let Some(p) = f.ev.player else { return Flow::Next };
                let all: Vec<CardIdx> = self
                    .creatures_of(p)
                    .filter(|&c| !self.has_subtype(c, *except) && self.held_since_turn_began(c) && !self.attacked_this_turn(c))
                    .collect();
                self.destroy_together(&all);
                Flow::Next
            }
        }
    }
}

/// On a table where creatures can block several, or piles replace blocks, what
/// these rules don't cover is refused loudly, never read wrongly.
pub(crate) fn check_table(defs: &[crate::db::CardDef], ab: &crate::alpha_b::AbDb, ae: &AeDb) {
    if ab.also_blocks {
        for d in defs {
            // (`trample_amounts`: lethal damage of a source with deathtouch is
            // 1, 702.2c, and a planeswalker attacked may block too.)
            assert!(!has_or_gives(d, Kw::Deathtouch), "{}: deathtouch on a table where a creature can block several (alpha_e.rs)", d.name);
            assert!(!d.is(types::PLANESWALKER), "{}: a planeswalker on a table where a creature can block several (alpha_e.rs)", d.name);
        }
    }
    if ae.piles {
        for d in defs {
            assert!(!d.attached_max_one_blocker, "{}: \"can't be blocked by more than one creature\" with piles (alpha_e.rs)", d.name);
        }
    }
}
