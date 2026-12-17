//! Blocking requirements (CR 509.1c): "all creatures able to block enchanted
//! creature do so" (Lure; ENGINE.md 290.1).
//!
//! A declaration of blockers is legal if it disobeys no restriction (509.1b)
//! and obeys as many requirements as any declaration that disobeys no
//! restriction. Each such ability on an attacker is one requirement per
//! creature that could block it, so a declaration obeys, per creature, as
//! many as the attacker it blocks has such abilities. Blockers are declared
//! one per decision (`Game::declare_blockers`): an option is offered iff some
//! way to declare the rest reaches the maximum, so every legal declaration,
//! and no other, can be made.

use crate::game::Game;
use crate::ids::CardIdx;
use std::collections::HashMap;

impl Game {
    /// How many "all creatures able to block this do so" apply to `a`.
    pub(crate) fn block_requirements(&self, a: CardIdx) -> u32 {
        if self.aa_seen & crate::alpha_a::SEEN_LURE == 0 {
            return 0;
        }
        self.attached_to(a).filter(|&x| self.abilities(x).aa.lure).count() as u32
    }

    /// The most requirements a declaration can obey that has the current
    /// blocks, `extra` (a blocker and whom it blocks) and any blocks by the
    /// creatures in `rest`, and disobeys no restriction; `None` if every one
    /// disobeys some. Blocking attacker `a` with `b` obeys as many as `a` has
    /// ("all creatures able to block this do so") and `b` has ("this blocks
    /// each attacking creature if able", ENGINE.md 290.5).
    ///
    /// The exact maximum: the blockers in turn, keeping for each count of
    /// blockers of the attackers with a restriction on that count (menace,
    /// "can't be blocked by more than one creature") the most requirements
    /// obeyed so far. An attacker without one takes any number, so a creature
    /// blocks the best of those. A creature that can block several (CR 509.1b;
    /// ENGINE.md 290.2) takes a set of them, as many as it has room for; so
    /// does the creature being asked, after `extra`.
    pub(crate) fn most_requirements(&self, extra: Option<(CardIdx, CardIdx)>, rest: &[CardIdx]) -> Option<u32> {
        let cands: Vec<CardIdx> = extra.map(|x| x.0).into_iter().chain(rest.iter().copied()).collect();
        let eager = cands.iter().any(|&b| self.blocks_each_attacker(b) > 0);
        let mut obeyed = 0;
        // (Attacker, its own requirements, the count from which any more are
        // the same.)
        let mut counted: Vec<(CardIdx, u32, usize, bool)> = Vec::new();
        let mut start: Vec<usize> = Vec::new();
        let mut free: Vec<(CardIdx, u32)> = Vec::new();
        for a in self.attackers() {
            let mut by = self.blockers_of(a);
            by.extend(extra.filter(|x| x.1 == a).map(|x| x.0));
            let n = by.len();
            let (min, one, w) = (self.min_blockers(a), self.max_one_blocker(a), self.block_requirements(a));
            obeyed += by.into_iter().map(|b| w + self.blocks_each_attacker(b)).sum::<u32>();
            let counts = w > 0 || eager;
            if n > 0 && n < min || counts && (min >= 2 || one) {
                // (Its blockers' number matters: up to `min`, or one.)
                counted.push((a, w, min, one));
                start.push(n.min(min));
            } else if counts {
                free.push((a, w));
            }
        }
        let mut best: HashMap<Vec<usize>, u32> = HashMap::from([(start, obeyed)]);
        for b in cands {
            let own = self.blocks_each_attacker(b);
            let has = self.blocked_by(b).len() + extra.is_some_and(|x| x.0 == b) as usize;
            let room = self.block_capacity(b).saturating_sub(has);
            if room == 0 {
                continue;
            }
            // (The best of the attackers without a restriction, first.)
            let mut alone: Vec<u32> = free.iter().filter(|&&(a, _)| self.can_add_block(b, a, extra)).map(|x| x.1 + own).collect();
            alone.sort_unstable_by(|x, y| y.cmp(x));
            let may: Vec<usize> = (0..counted.len()).filter(|&k| self.can_add_block(b, counted[k].0, extra)).collect();
            let mut next: HashMap<Vec<usize>, u32> = HashMap::with_capacity(best.len());
            // (Each set of at most `room` of the counted ones, the rest of its
            // room for the others: the state, the requirements obeyed, how
            // many it blocks, where in `may` to go on.)
            let mut todo: Vec<(Vec<usize>, u32, usize, usize)> = best.into_iter().map(|(at, v)| (at, v, 0, 0)).collect();
            while let Some((at, v, n, from)) = todo.pop() {
                for (i, &k) in may.iter().enumerate().skip(from) {
                    let (_, w, min, one) = counted[k];
                    if n == room || one && at[k] >= 1 {
                        continue;
                    }
                    let mut to = at.clone();
                    to[k] = (to[k] + 1).min(min);
                    todo.push((to, v + w + own, n + 1, i + 1));
                }
                let more: u32 = alone.iter().take(room - n).sum();
                let e = next.entry(at).or_insert(0);
                *e = (*e).max(v + more);
            }
            best = next;
        }
        best.into_iter().filter(|(at, _)| at.iter().zip(&counted).all(|(&n, c)| n == 0 || n >= c.2)).map(|x| x.1).max()
    }
}
