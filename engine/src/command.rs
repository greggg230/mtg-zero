//! Controlling another player for a limited duration (CR 724.2) while they
//! play a card an opponent chose ("Look at target opponent's hand and choose a
//! card from it. You control that player until ~ finishes resolving. The player
//! plays that card if able. ..."; ENGINE.md 290.6).
//!
//! * [`Control`]: `by` controls player `of` while stack item `item` resolves
//!   (CR 724.1a: the last one created wins, over a controlled turn too;
//!   `Game::controlled_by`). It ends with the resolution (`Task::ControlEnds`,
//!   under everything the resolution does).
//! * [`Play`]: the player is playing the chosen card under the effect's
//!   restriction (724.7): they activate mana abilities of lands they control
//!   only, and all the mana those abilities produce is spent on the card. The
//!   mana abilities are activated one at a time in the cast's 601.2g step
//!   (`Task::CastMana`, always asked then), and the cost is paid from the pool;
//!   castability counts exactly that (`Game::commanded_can_pay`).

use crate::db::{types, AbilitySlot, ManaProd};
use crate::decision::{act, Choice, DecisionKind, Opt};
use crate::flow::Task;
use crate::game::{Game, StackItem, StackKind};
use crate::ids::{opp, CardIdx, PlayerId, Zone};
use crate::mana::{ManaCost, Tag};
use crate::resolve::{Flow, Frame};

/// Player `by` controls player `of` while stack item `item` resolves.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Control {
    pub of: PlayerId,
    pub by: PlayerId,
    pub item: u32,
}

/// Player `p` is playing the card chosen for them.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Play {
    pub p: PlayerId,
    /// The mana in their pool the mana abilities they activated meanwhile
    /// produced, by type: it must be spent on the card (mana of triggered mana
    /// abilities need not be).
    pub owed: [u8; 6],
    /// Every mana ability is activated: the pool pays.
    pub paying: bool,
    /// What the mana ability being activated can make: all the mana added, and
    /// the type of the one mana the ability itself produces.
    pub making: Vec<([u8; 6], u8)>,
}

/// Limited Edition Alpha lane F's state (`Game::af`).
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct AfState {
    pub controls: Vec<Control>,
    pub play: Option<Play>,
}

/// A land's mana ability: its slot, and for each mana it can produce its type
/// with all the mana its activation adds (triggered mana abilities' too).
pub(crate) type LandMana = (AbilitySlot, Vec<(u8, [u8; 6])>);

impl Game {
    // ---- who controls whom (CR 724) ---------------------------------------

    /// The player controlling player `p` now, if another does (CR 724.1,
    /// 724.2): of several effects the one created last (724.1a; a turn's
    /// control began as the turn did).
    pub fn controlled_by(&self, p: PlayerId) -> Option<PlayerId> {
        if let Some(c) = self.af.controls.iter().rev().find(|c| c.of == p) {
            return Some(c.by).filter(|&q| q != p);
        }
        self.turn_controller.filter(|&q| p == self.turn.active && q != p)
    }

    /// Is some player controlled by another now?
    #[inline]
    pub(crate) fn any_control(&self) -> bool {
        self.turn_controller.is_some() || !self.af.controls.is_empty()
    }

    /// The stack item being resolved by an effect that gives control until it
    /// finishes: player `by` controls `of` from now on (CR 724.2).
    fn control_while_resolving(&mut self, of: PlayerId, by: PlayerId) {
        let item = self.stack.last().expect("the resolving spell").id;
        let at = self
            .agenda
            .iter()
            .rposition(|t| matches!(t, Task::FinishResolve { id } if *id == item))
            .expect("the resolution's last step");
        self.agenda.insert(at, Task::ControlEnds { item });
        self.af.controls.push(Control { of, by, item });
        self.note(|_| format!("P{by} controls P{of}"));
    }

    /// As spell or ability `item` begins to resolve: "you control the player
    /// while that spell is resolving", if it was cast that way.
    pub(crate) fn begin_controlled_resolution(&mut self, item: &StackItem) {
        let StackKind::Spell { card } = item.kind else { return };
        if self.facts.is_empty() || !self.fact_holds(crate::alpha_b::FactKind::Commanded, self.obj_ref(card), None) {
            return;
        }
        self.agenda.push(Task::ControlEnds { item: item.id });
        let of = item.controller;
        self.af.controls.push(Control { of, by: opp(of), item: item.id });
        self.note(|_| format!("P{} controls P{of}", opp(of)));
    }

    /// `Task::ControlEnds`: the item finished resolving.
    pub(crate) fn control_ends(&mut self, item: u32) {
        self.af.controls.retain(|c| c.item != item);
    }

    // ---- the instruction ----------------------------------------------------

    /// "Choose a card from [target opponent's hand]. You control that player
    /// until ~ finishes resolving. The player plays that card if able." The
    /// hand was just looked at.
    pub(crate) fn command_play(&mut self, f: &mut Frame, owner: PlayerId) -> Flow {
        let p = f.controller;
        if f.i == 1 {
            // The card was played, or couldn't be.
            self.af.play = None;
            let card = f.picked[0];
            if self.objs[card.i()].zone == Zone::Stack && self.stack.iter().any(|s| s.kind == StackKind::Spell { card } && s.controller == owner) {
                let r = self.obj_ref(card);
                self.note_fact(crate::alpha_b::FactKind::Commanded, r, None);
            }
            return Flow::Next;
        }
        match self.answer.take() {
            Some(Choice::Card(c)) => {
                self.note(|g| format!("P{p} chooses {}", g.name(c)));
                self.control_while_resolving(owner, p);
                f.i = 1;
                f.picked = vec![c];
                self.agenda.push(Task::Run(f.clone()));
                if self.def_of(c).is(types::LAND) {
                    // CR 305.2-3: one a turn, on their own turn only.
                    let drops = 1 + self.permanents_of(owner).map(|x| self.abilities(x).extra_lands as u32).sum::<u32>();
                    if self.turn.active == owner && (self.players[owner as usize].lands_played as u32) < drops {
                        self.play_land(owner, c, None);
                    }
                    return Flow::Suspend;
                }
                // CR 608.2g: its card type's timing is ignored.
                self.af.play = Some(Play { p: owner, owed: [0; 6], paying: false, making: Vec::new() });
                if self.may_cast_during_resolution(owner) && self.hand_castable(owner, c, true, &[], &mut None) {
                    self.begin_cast(owner, c);
                }
                Flow::Suspend
            }
            Some(other) => unreachable!("a hand card, not {other:?}"),
            None => {
                let hand = self.hand_sorted(owner);
                let mut opts = Vec::new();
                for (k, &c) in hand.iter().enumerate() {
                    if k > 0 && self.objs[hand[k - 1].i()].def == self.objs[c.i()].def {
                        continue;
                    }
                    debug_assert!(self.knows(p, c), "the chooser has seen the hand");
                    assert!((k as u16) < act::LIBRARY_N, "hand slot {k} out of range");
                    opts.push(Opt { action: act::LIBRARY + k as u16, choice: Choice::Card(c) });
                }
                if opts.is_empty() {
                    return Flow::Next;
                }
                self.ask(Task::Run(f.clone()), p, DecisionKind::ChooseDiscard, opts);
                Flow::Suspend
            }
        }
    }

    // ---- the mana (CR 601.2g-h, 724.7) ----------------------------------------

    /// Is `p` playing a card chosen for them, their mana restricted?
    #[inline]
    pub(crate) fn commanded(&self, p: PlayerId) -> bool {
        self.af.play.as_ref().is_some_and(|x| x.p == p)
    }

    /// The mana abilities of lands `p` controls they can activate now, with
    /// what each can make.
    pub(crate) fn commanded_lands(&self, p: PlayerId) -> Vec<(CardIdx, Vec<LandMana>)> {
        let locks = self.activation_locks();
        let mut out = Vec::new();
        for c in self.permanents_of(p) {
            if !self.is_type(c, types::LAND) {
                continue;
            }
            let d = self.abilities(c);
            let own = self.own_ability_slots(c);
            let granted = self.granted_activated(c);
            let all = d
                .activated
                .iter()
                .enumerate()
                .filter(|&(i, _)| d.latent == 0 || self.has_activated(c, i))
                .map(|(i, ad)| (i, ad))
                .chain(granted.iter().enumerate().map(|(j, g)| (own + j, self.db.def(g.def).activated_def(AbilitySlot::Activated(g.slot)))));
            let mut slots = Vec::new();
            for (i, ad) in all {
                let Some(m) = ad.mana().filter(|_| !ad.instant_only) else { continue };
                if !self.mana_ability_now(p, c, ad, &[], false, locks) {
                    continue;
                }
                slots.push((AbilitySlot::Activated(i as u8), self.land_yields(p, c, &m.prod)));
            }
            if !slots.is_empty() {
                out.push((c, slots));
            }
        }
        out
    }

    /// For each mana the "{T}: add <one mana>" ability `prod` of land `c` can
    /// produce: its type, and all the mana tapping the land for it adds.
    pub(crate) fn land_yields(&self, p: PlayerId, c: CardIdx, prod: &ManaProd) -> Vec<(u8, [u8; 6])> {
        let more = self.tap_additions(p, c);
        let flares = self.flares(Some(c), true);
        crate::pay::productions(self, p, prod, Some(c), false)
            .into_iter()
            .map(|v| {
                assert!(v.iter().sum::<u8>() == 1, "a land's ability that makes {v:?} (command::check)");
                let t = v.iter().position(|&n| n > 0).expect("one mana");
                let mut all = more;
                all[t] = all[t].saturating_add(1 + u8::try_from(flares).unwrap_or(u8::MAX));
                (t as u8, all)
            })
            .collect()
    }

    /// The mana ability of a land that is being activated (`mana_now_costs`)
    /// makes `prod` of what it can: the one mana it itself produced is owed.
    pub(crate) fn note_commanded_mana(&mut self, p: PlayerId, prod: &[u8; 6]) {
        if !self.commanded(p) {
            return;
        }
        let play = self.af.play.as_mut().expect("the play");
        if let Some(k) = play.making.iter().position(|x| x.0 == *prod) {
            let t = play.making[k].1 as usize;
            // (Saturating: the pool holds it, a u8 a type.)
            play.owed[t] = play.owed[t].saturating_add(1);
        }
        play.making.clear();
    }

    /// Can `p`, playing a card chosen for them, pay `cost` with the mana in
    /// their pool and that of mana abilities of lands they control, every mana
    /// such an ability produced spent on it (and that of the triggered mana
    /// abilities as they like), keeping `keep`'s life? Exact: each set of lands
    /// and types is tried; lands whose whole mana is of the type produced are
    /// plain units (whichever of their mana is spent, it is the land's own
    /// first, CR 106.4).
    pub(crate) fn commanded_can_pay(&self, p: PlayerId, cost: &ManaCost, keep: &crate::pay::Keep) -> bool {
        let play = self.af.play.as_ref().expect("the play");
        assert!(!cost.has_phyrexian(), "Phyrexian mana (command::check)");
        let life = self.players[p as usize].life.max(0) as u64;
        if keep.life as u64 > life {
            return false;
        }
        let cost = self.spend_as(p, cost);
        let total = cost.total();
        let pool = self.players[p as usize].pool.amt;
        let units = |v: &mut Vec<Tag>, t: usize, n: usize| v.extend(std::iter::repeat_n((1u8 << t) as Tag, n));
        let (mut must, mut may): (Vec<Tag>, Vec<Tag>) = (Vec::new(), Vec::new());
        for t in 0..6 {
            units(&mut must, t, play.owed[t] as usize);
            units(&mut may, t, (pool[t] - play.owed[t]) as usize);
        }
        // (Each land that matters: its productions, the same list once a land.)
        let mut lands: Vec<Vec<(u8, [u8; 6])>> = Vec::new();
        if !play.paying {
            if self.life_for_mana_now(p) {
                units(&mut may, crate::mana::C, (life - keep.life as u64).min(total) as usize);
            }
            for (_, slots) in self.commanded_lands(p) {
                let mut ys: Vec<(u8, [u8; 6])> = slots.into_iter().flat_map(|s| s.1).collect();
                ys.sort_unstable();
                ys.dedup();
                if ys.iter().all(|(_, v)| v.iter().sum::<u8>() == 1) {
                    may.push(ys.iter().fold(0u8, |m, y| m | 1 << y.0) as Tag);
                } else if let [(t, v)] = ys[..] {
                    if v.iter().sum::<u8>() == v[t as usize] {
                        units(&mut may, t as usize, v[t as usize] as usize);
                    } else {
                        lands.push(ys);
                    }
                } else {
                    lands.push(ys);
                }
            }
        }
        lands.sort_unstable();
        let allow = keep.allow.bits;
        // (Lands alike choose in order: each combination once.)
        fn go(lands: &[Vec<(u8, [u8; 6])>], from: usize, must: &mut Vec<Tag>, may: &mut Vec<Tag>, total: u64, pays: &dyn Fn(&[Tag], &[Tag]) -> bool) -> bool {
            if must.len() as u64 > total {
                return false;
            }
            let Some((ys, rest)) = lands.split_first() else { return pays(must, may) };
            let alike = rest.first() == Some(ys);
            for k in (from..=ys.len()).rev() {
                let (m, n) = (must.len(), may.len());
                if let Some((t, v)) = ys.get(k) {
                    must.push((1u8 << t) as Tag);
                    for (u, &x) in v.iter().enumerate() {
                        let x = x - (u == *t as usize) as u8;
                        may.extend(std::iter::repeat_n((1u8 << u) as Tag, x as usize));
                    }
                }
                let ok = go(rest, if alike { k } else { 0 }, must, may, total, pays);
                must.truncate(m);
                may.truncate(n);
                if ok {
                    return true;
                }
            }
            false
        }
        go(&lands, 0, &mut must, &mut may, total, &|must, may| crate::mana::payable_n(&cost, allow, &[], must, may))
    }

    /// No more mana than this can `p` spend on the card chosen for them.
    fn commanded_most(&self, p: PlayerId) -> u64 {
        let life = if self.life_for_mana_now(p) { self.players[p as usize].life.max(0) as u64 } else { 0 };
        let of = |ys: &[(u8, [u8; 6])]| ys.iter().map(|(_, v)| v.iter().map(|&n| n as u64).sum::<u64>()).max().unwrap_or(0);
        let lands: u64 = self.commanded_lands(p).iter().map(|(_, slots)| slots.iter().map(|s| of(&s.1)).max().unwrap_or(0)).sum();
        self.players[p as usize].pool.total() as u64 + lands + life
    }

    /// Is `cost`, or `cost` with the generic mana of some of `more` more
    /// targets ("costs {n} more for each target beyond the first"), payable?
    /// (More mana in the cost can make it payable: each land's own mana must
    /// be spent.)
    fn pays_with_targets(&self, card: CardIdx, item: &StackItem, more: u64) -> bool {
        let cost = self.total_mana(card, item);
        let each = self.def_of(card).ac.more_per_target as u64;
        let most = self.commanded_most(item.controller);
        (0..=more).take_while(|k| k * each <= most).any(|k| {
            let mut c = cost;
            c.generic += k * each;
            self.can_pay_spell(card, item, &c)
        })
    }

    /// How many more targets spell `card` may have besides those `item` has.
    fn targets_left(&self, card: CardIdx, item: &StackItem) -> u64 {
        if self.def_of(card).ac.more_per_target == 0 {
            return 0;
        }
        let ab = self.def_of(card).spell.as_ref().expect("its spell ability");
        let ctx = crate::cast::Ctx { controller: item.controller, source: Some(self.obj_ref(card)) };
        let chosen: Vec<crate::ids::Target> = item.targets.iter().map(|x| x.1).collect();
        let n: usize = ab.targets.iter().map(|tr| self.target_candidates(tr, &ctx, &chosen).len().min((tr.max as usize).saturating_sub(chosen.len()))).sum();
        // (The first costs nothing more.)
        (n as u64).saturating_sub(chosen.is_empty() as u64)
    }

    /// The values the player may announce for the {X} of spell `pos` of the
    /// stack: each with which the cost can be paid.
    pub(crate) fn commanded_x(&self, pos: usize) -> Vec<u64> {
        let item = &self.stack[pos];
        let StackKind::Spell { card } = item.kind else { unreachable!("a spell") };
        let most = self.commanded_most(item.controller).min(self.x_limit(card, item));
        let more = self.targets_left(card, item);
        (0..=most)
            .filter(|&x| {
                let mut tmp = item.clone();
                tmp.x = x as u32;
                self.pays_with_targets(card, &tmp, more)
            })
            .collect()
    }

    /// The legal choices `cands` for one more target of spell `pos`, and
    /// whether the player may stop choosing: the cost stays payable.
    pub(crate) fn commanded_targets(&self, pos: usize, req: u8, cands: &mut Vec<crate::ids::Target>) -> bool {
        let item = &self.stack[pos];
        let StackKind::Spell { card } = item.kind else { return true };
        if !self.commanded(item.controller) || self.def_of(card).ac.more_per_target == 0 {
            return true;
        }
        if let Some(&t) = cands.first() {
            // (Whichever it is: the number counts.)
            let mut tmp = item.clone();
            tmp.targets.push((req, t));
            if !self.pays_with_targets(card, &tmp, self.targets_left(card, &tmp)) {
                cands.clear();
            }
        }
        item.targets.is_empty() || self.can_pay_spell(card, item, &self.total_mana(card, item))
    }

    /// Castability's mana of a card chosen for `p` whose cost grows with its
    /// announcements ({X}, its number of targets): the generic mana they can
    /// add, each amount once.
    pub(crate) fn commanded_extras(&self, p: PlayerId, card: CardIdx) -> Vec<u64> {
        let def = self.def_of(card);
        let (x, each) = (def.x_pips as u64, def.ac.more_per_target as u64);
        if x == 0 && each == 0 {
            return vec![0];
        }
        let most = self.commanded_most(p);
        let more = if each > 0 {
            let item = StackItem::announced(u32::MAX, card, p, crate::game::CastFrom::Hand, Zone::Hand);
            self.targets_left(card, &item)
        } else {
            0
        };
        (0..=most)
            .filter(|&n| (0..=more).take_while(|k| k * each <= n).any(|k| if x == 0 { n == k * each } else { (n - k * each).is_multiple_of(x) }))
            .collect()
    }

    /// The pools paying `cost` from the pool alone can leave (CR 601.2h),
    /// every mana owed spent.
    pub(crate) fn commanded_rems(&self, p: PlayerId, cost: &ManaCost, allow: crate::db::Spend) -> Vec<[u8; 6]> {
        let owed = self.af.play.as_ref().expect("the play").owed;
        let pool = self.players[p as usize].pool.amt;
        let total = cost.total();
        let mut out = Vec::new();
        let mut go = vec![(0usize, [0u8; 6], 0u64)];
        while let Some((t, spent, n)) = go.pop() {
            if t == 6 {
                let chosen: Vec<Tag> = (0..6).flat_map(|u| std::iter::repeat_n((1u8 << u) as Tag, spent[u] as usize)).collect();
                if n == total && crate::mana::payable_n(cost, allow, &[], &chosen, &[]) {
                    out.push(std::array::from_fn(|u| pool[u] - spent[u]));
                }
                continue;
            }
            for k in owed[t]..=pool[t] {
                if n + k as u64 <= total {
                    let mut s = spent;
                    s[t] = k;
                    go.push((t + 1, s, n + k as u64));
                }
            }
        }
        out
    }

    /// The 601.2g step of a cast under the restriction (`Task::CastMana`): a
    /// mana ability of a land (its permanent, then which of them when it has
    /// several), "pay 1 life: {C}" if an effect allows it (no mana ability), or
    /// `PASS`: the pool pays. Every option leaves the cost payable
    /// (`Game::completing`, down to `commanded_can_pay`).
    pub(crate) fn commanded_mana(&mut self, id: u32, p: PlayerId, card: Option<CardIdx>, again: bool) {
        let pos = self.item_index(id).expect("the spell being cast");
        let StackKind::Spell { card: spell } = self.stack[pos].kind else { unreachable!("a spell") };
        let task = |card, again| Task::CastMana { id, card, again, after: 0, sac: None };
        let payable = |g: &Game| g.can_pay_spell(spell, &g.stack[pos], &g.total_mana(spell, &g.stack[pos]));
        let answer = self.answer.take();
        if answer.is_none() && card.is_none() {
            if !again && self.total_mana(spell, &self.stack[pos]).is_zero() {
                self.af.play.as_mut().expect("the play").paying = true;
                return;
            }
            if self.oracle {
                // (The payment search's leaf.)
                if !payable(self) {
                    self.oracle_dead = true;
                }
                return;
            }
        }
        let lands = self.commanded_lands(p);
        let slots_of = |c: CardIdx| -> Vec<AbilitySlot> { lands.iter().find(|(x, _)| *x == c).map(|(_, v)| v.iter().map(|s| s.0).collect()).unwrap_or_default() };
        match (answer, card) {
            (Some(Choice::Pass), _) => {
                self.af.play.as_mut().expect("the play").paying = true;
                if self.oracle && !payable(self) {
                    self.oracle_dead = true;
                }
            }
            (Some(Choice::Number(_)), None) => {
                self.lock_cast_cost(id);
                self.agenda.push(task(None, true));
                self.add_mana_for_life(p);
            }
            (Some(Choice::Number(k)), Some(c)) => {
                let slot = slots_of(c)[k as usize];
                self.cast_mana_run(id, p, c, slot, 0, None);
            }
            (Some(Choice::Card(c)), _) if slots_of(c).len() == 1 => {
                let slot = slots_of(c)[0];
                self.cast_mana_run(id, p, c, slot, 0, None);
            }
            (Some(Choice::Card(c)), _) | (None, Some(c)) => {
                let opts = (0..slots_of(c).len()).map(|k| Opt { action: act::NUMBER + k as u16, choice: Choice::Number(k as u8) }).collect();
                self.ask(task(Some(c), again), p, DecisionKind::ChooseMode, opts);
            }
            (Some(other), _) => unreachable!("CastMana answer {other:?}"),
            (None, None) => {
                let mut opts: Vec<Opt> = lands.iter().map(|&(c, _)| Opt { action: self.perm_action(p, c), choice: Choice::Card(c) }).collect();
                if self.life_for_mana_now(p) {
                    opts.push(Opt { action: act::NUMBER, choice: Choice::Number(0) });
                }
                opts.push(Opt { action: act::PASS, choice: Choice::Pass });
                let t = task(None, again);
                let opts = self.completing(&t, opts);
                assert!(!opts.is_empty(), "a commanded cast that can't be paid: {}\n{}", self.name(spell), self.log_lines().join("\n"));
                if opts.iter().all(|o| o.choice == Choice::Pass) {
                    self.af.play.as_mut().expect("the play").paying = true;
                    return;
                }
                self.ask_completed(t, p, DecisionKind::CastMana, opts);
            }
        }
    }
}

/// Refuses loudly, as the table is built, a table with the instruction and a
/// card whose casting or mana the restricted payment doesn't count
/// (`Game::commanded_can_pay`: the pool's mana, one mana a land tapped, costs
/// with at most one part beside the mana; ENGINE.md 290.6).
pub(crate) fn check(defs: &[crate::db::CardDef]) {
    let Some(by) = commander(defs) else { return };
    for d in defs {
        if let Some(why) = unsupported(d) {
            panic!("{} with {}: {why} while a player plays a card chosen for them is not built (ENGINE.md 290.6)", d.name, by.name);
        }
    }
}

/// The table's first card with the instruction.
pub(crate) fn commander(defs: &[crate::db::CardDef]) -> Option<&crate::db::CardDef> {
    defs.iter().find(|d| {
        crate::lower::graveyard_order::programs(d)
            .iter()
            .any(|ab| ab.program.iter().any(|o| matches!(o, crate::program::Op::Ext(crate::program::Ext::AlphaF(crate::alpha_f::AF::CommandPlay { .. })))))
    })
}

fn unsupported(d: &crate::db::CardDef) -> Option<&'static str> {
    use crate::db::Cost;
    for ad in d.activated.iter().chain(&d.hand_abilities) {
        let Some(m) = ad.mana() else { continue };
        if m.only != 0 || m.haste || m.uncounterable {
            return Some("mana with a restriction or a rider");
        }
        if d.is(types::LAND) {
            let tap = Cost { tap: true, ..Cost::default() };
            let one = match &m.prod {
                ManaProd::One(_) | ManaProd::Chosen => true,
                ManaProd::Fixed(v) => v.iter().sum::<u8>() == 1,
                ManaProd::OneOf(v) => v.iter().all(|v| v.iter().sum::<u8>() == 1),
                _ => false,
            };
            if ad.cost != tap || ad.x || !one || m.damage_to_you != 0 || m.sac_if_no.is_some() || m.opp_life != 0 {
                return Some("a land's mana ability other than \"{T}: add one mana\"");
            }
        }
    }
    if d.delve || d.improvise || d.converge || d.casting.convoke || d.casting.no_mana || d.casting.choose_creature_or_warped || d.x_life {
        return Some("a cost not paid with mana alone");
    }
    if !d.alt_costs.is_empty() || d.times_cost.is_some() || d.splice.is_some() || d.overload || d.bestow.is_some() || d.miracle.is_some() || d.casting.first_spell_free || !d.casting.hand_alt_grants.is_empty() {
        return Some("an alternative or repeated cost");
    }
    if d.discounts.iter().any(|x| matches!(x, crate::db::Discount::IfTargets(..))) {
        return Some("a cost that depends on the targets chosen");
    }
    if d.halves.is_some() || d.other_face().is_some() {
        return Some("a card with two faces");
    }
    if d.spell.as_ref().and_then(|ab| ab.modes.as_ref()).is_some_and(|m| m.escalate_discard || !m.costs.is_empty()) {
        return Some("a mode with a cost");
    }
    for c in &d.additional {
        let rest = Cost { mana: ManaCost::default(), life: 0, sacrifice: None, discard: 0, discard_filter: None, ..c.clone() };
        let parts = (c.life > 0) as u8 + c.sacrifice.is_some() as u8 + (c.discard > 0) as u8;
        if rest != Cost::default() || parts > 1 {
            return Some("an additional cost of several parts");
        }
    }
    None
}
