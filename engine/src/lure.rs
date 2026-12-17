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
    /// disobeys some. `lured`: the attackers with requirements, and how many.
    ///
    /// The exact maximum: the blockers in turn, keeping for each count of
    /// blockers of the attackers with a restriction on that count (menace,
    /// "can't be blocked by more than one creature") the most requirements
    /// obeyed so far. An attacker without one takes any number, so a creature
    /// blocks the best of those.
    pub(crate) fn most_requirements(&self, lured: &[(CardIdx, u32)], extra: Option<(CardIdx, CardIdx)>, rest: &[CardIdx]) -> Option<u32> {
        let needs = |a: CardIdx| lured.iter().find(|x| x.0 == a).map_or(0, |x| x.1);
        let mut obeyed = 0;
        // (Attacker, its requirements, the count from which any more are the
        // same.)
        let mut counted: Vec<(CardIdx, u32, usize, bool)> = Vec::new();
        let mut start: Vec<usize> = Vec::new();
        let mut free: Vec<(CardIdx, u32)> = Vec::new();
        for a in self.attackers() {
            let n = self.blockers_of(a).len() + extra.map_or(0, |(_, x)| (x == a) as usize);
            let (min, one, w) = (self.min_blockers(a), self.max_one_blocker(a), needs(a));
            obeyed += n as u32 * w;
            if n > 0 && n < min || w > 0 && (min >= 2 || one) {
                // (Its blockers' number matters: up to `min`, or one.)
                counted.push((a, w, min, one));
                start.push(n.min(min));
            } else if w > 0 {
                free.push((a, w));
            }
        }
        let mut best: HashMap<Vec<usize>, u32> = HashMap::from([(start, obeyed)]);
        for &b in rest {
            let alone = free.iter().filter(|&&(a, _)| self.can_block(b, a)).map(|x| x.1).max().unwrap_or(0);
            let may: Vec<usize> = (0..counted.len()).filter(|&k| self.can_block(b, counted[k].0)).collect();
            let mut next: HashMap<Vec<usize>, u32> = HashMap::with_capacity(best.len());
            for (at, v) in best {
                for &k in &may {
                    let (_, w, min, one) = counted[k];
                    if one && at[k] >= 1 {
                        continue;
                    }
                    let mut to = at.clone();
                    to[k] = (to[k] + 1).min(min);
                    let e = next.entry(to).or_insert(0);
                    *e = (*e).max(v + w);
                }
                let e = next.entry(at).or_insert(0);
                *e = (*e).max(v + alone);
            }
            best = next;
        }
        best.into_iter().filter(|(at, _)| at.iter().zip(&counted).all(|(&n, c)| n == 0 || n >= c.2)).map(|x| x.1).max()
    }
}
