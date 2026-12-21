//! Sealed deck play (DESIGN.md 9, milestone S2; ENGINE.md 101): the Edge of Eternities Play
//! Booster collations (`collation.rs`, a bit-identical port of `mtgz.sealed.collation`), the
//! randomised deck builder (`builder.rs`) and the `mtg` spec's `"sealed"` key: each game
//! generates (or is given) a pool per player, builds both decks and plays best-of-one on the EoE
//! card table (`CardDb::eoe`), reproducibly from the game seed.
//!
//! ```json
//! {"sealed": {"set": "eoe", "collation": "arena", "boosters": 6,
//!             "builder": {"lands": [16, 18], "splash": 0.3, ...},
//!             "p0": {"pool": ["card", ...]},
//!             "p1": {"deck": ["card", ...], "sideboard": ["card", ...]}}}
//! ```
//!
//! `set`: `"eoe"` (the only set). `collation`: `"arena"` or `"paper"`, required when a seat's pool
//! is generated (as the reference, no default). `boosters`: per pool (6). `builder`: the builder's
//! settings (`builder::Settings`; every key optional). `p0` / `p1` (optional): a seat's given pool
//! (built by the builder every game, from the game seed) or a given deck and sideboard (played as
//! they are: a 17lands human build, `mtgz.sealed.yardstick`); a seat without one gets a generated
//! pool. Decklists stay open (best-of-one, `GameSpec::hidden_decks` false); ENGINE.md 101.5 lists
//! what hidden decklists need from here.
//!
//! A given deck may carry `"order": "given"` (ENGINE.md 104): its library before the setup shuffle
//! (CR 103.3) is the list in the order given, not sorted by definition (`"sorted"`, the default).
//! The shuffle is uniform either way, so a game's distribution is unchanged; what changes is which
//! card a position of the shuffled library holds for a given seed: two decks of one size laid out
//! slot by slot get the same permutation of their slots from the same seed (the paired deck
//! comparison's common random numbers, `mtgz.sealed.compare`). Without the key nothing changes.
//!
//! `best_share` p (ENGINE.md 107.1, the mixed field; default 0): per game and per built seat (a
//! generated or given pool), with probability p the deck is the builder's best guess
//! (`builder::best_guess`: every random choice at its most likely value, no randomness), else the
//! randomised build as before; the draw is a generator of its own from the game's (pools') seed and
//! the seat ([`best_seat`]), so the pools and the randomised builds are the same draws with or
//! without the key. The hidden decklists' sealed prior samples the same mixture (ENGINE.md 107.1).
//! Without the key (or at 0) nothing changes.
//!
//! `deck_choice` (ENGINE.md 107.2): `{"k": 32, "explore": 0.1}` - each built seat (a generated or
//! given pool) has K candidate builds of its pool ([`SealedSpec::candidates`]: candidate 0 the best
//! guess, 1..K the randomised builder from generators of their own); with probability `explore` (a
//! generator of its own, [`explore_pick`]) it plays candidate 1 + a uniform of the K - 1 randomised
//! ones, else it **chooses** among the K in a pre-game decision (`DecisionKind::ChooseDeck`, the
//! match's: `MtgAz::new`, `matches.rs`), hidden from the opponent. Needs hidden decklists. Without
//! the key nothing changes.
//!
//! The deck choice **by an evaluator** (ENGINE.md 112): `{"k": 32, "explore": 0.1, "by": "evaluator", "evaluator":
//! "<path>.json" (or its content address "sha256:<hex>", ENGINE.md 279), "evaluator_sha": "<sha256>", "temperature": 0}` - a choosing seat scores its own pool's K
//! candidates with the deck evaluator's export (`mtgz.sealed.evaluator`'s `Evaluator.export`: linear, set or pair -
//! a pair against its stored field; [`scorer`], read from the file; `evaluator_sha` optional, a file with other
//! contents an error) and plays the best (the first on a tie), or with `temperature` t > 0 one drawn with
//! probability proportional to exp((score - best) / t) from a generator of its own ([`choice_rng`]). No decision:
//! the deck is chosen when the game is made, from the seat's own pool alone. `"seats": [0]` (either deck choice):
//! only these built seats choose (or explore); the others play the spec's seat (`best_share`'s mixed field).
//! Without `by` (or `"by": "value"`) the value choice of before.
//!
//! The **colour floor** (ENGINE.md 282, by an evaluator only): `"pair_floor": f` - a choosing seat that does not
//! explore is, with probability f (a generator of its own, [`pair_pick`]), a **pair seat**: one of the distinct main
//! colour sets of its K candidates (`Build::colors`, sorted by mask) drawn uniformly, and the evaluator's best candidate
//! *of that colour set* played (`how.mode` `"pair"`, [`Mode::Pair`]). So the network keeps playing sensible builds of
//! every colour pair its pools support, whatever the evaluator thinks of them. Shares of the built seats: explore e,
//! pair (1 - e) f, chosen (1 - e)(1 - f). Without the key (or at 0) nothing changes (no draw, the spec's JSON as before).
//!
//! The **card floor** (ENGINE.md 285, by an evaluator only): `"card_floor": {"share": g, "target": 0.1, "counts":
//! {"<card>": [in decks, pool copies], ...}}` - a choosing seat that neither explores nor is a pair seat is, with
//! probability g (a generator of its own, [`card_pick`]), a **card seat**: a target card drawn from its pool's distinct
//! cards with probability proportional to [`CardFloor::weight`] (the card's coverage deficit max(0, target -
//! coverage), the coverage the run's own self-play measured: `counts`; every card alike without counts; a pool with no
//! card under the target makes no card seat), and the evaluator's best candidate *holding that card* played - among its K
//! candidates that hold it and [`FORCED_BUILDS`] builds with the card forced in (`builder::build_forced`, candidates
//! K.., [`forced_rng`]); `how.mode` `"card"` ([`Mode::Card`]), `how.card` the target. So the network keeps playing the
//! cards its own deck choice leaves out. Shares of the built seats: explore e, pair (1 - e) f, card (1 - e)(1 - f) g,
//! chosen (1 - e)(1 - f)(1 - g). Without the key (or at share 0) nothing changes.
//!
//! **Pools of a colour pair** (ENGINE.md 288, by an evaluator at temperature 0 only): `"pool_colors": ["WG", null]` -
//! per seat a main colour set (letters), `"!WG"` every other one, or null. A seat with one draws generated pools until the
//! evaluator's own pick among the pool's K candidates has exactly those main colours (a splash is allowed), and plays
//! that pick (`how.mode` `"chosen"`): the decks are the pair's natural ones, never a build forced on a pool. Draw t's pool
//! and candidates are those of the seed [`draw_seed`]`(seed, p, t)`, draw 0 the game's own, so a game replays from its
//! seed and a first pool that fits is the game without the key. The seat never explores and is never a pair or card
//! seat. The other seat's pool, deck and draws are its own as without the key; no player is told of the key, and the
//! hidden decklists' prior stays the field's. [`MAX_POOL_DRAWS`] pools without one is an error. Without the key nothing
//! changes.
//!
//! **Balanced colour pairs** (ENGINE.md 295, by an evaluator only): `"pair_balance": {"max_pools": 1000}` (or `true`:
//! [`PAIR_BALANCE_MAX_POOLS`]) - a choosing seat whose first pool's pick ([`DeckChoiceSpec::pick`]) is the plain choice
//! (it neither explores nor is a card seat) is a **balanced seat**: a target pair is drawn uniformly from the ten
//! two-colour pairs ([`PAIRS`], a generator of its own: [`balance_pair`]), then pools are dealt - draw t's pool and
//! candidates those of [`draw_seed`]`(seed, p, t)`, draw 0 the game's own - until the evaluator's own pick among a pool's
//! K candidates has exactly those main colours (a splash is not a main colour), and that pick is played (`how.mode`
//! `"balanced"`, [`Mode::Balanced`]; `how.balance` the pair, the pools dealt after the first and whether it was capped).
//! So every pair is played about equally often, each deck the evaluator's own pick of its pool, never a build forced on
//! it. `max_pools` pools without one: the first pool's own pick, marked capped. Refused with a colour floor
//! (`pair_floor` > 0) or `pool_colors`. Without the key nothing changes (no draw, the spec's JSON as before).
pub mod builder;
pub mod collation;
pub mod scorer;
pub mod stated;

use std::sync::Arc;

use serde_json::{json, Value};

use crate::db::{types, CardDb};
use crate::ids::DefId;
use crate::rng::{split64, Rng};

use super::constructed::MAX_DECK;
use super::decks::DECK_SIZE;
use super::matches::Seat;
use builder::{Build, Settings};
use collation::{Collation, Options};

/// Where a seat's deck comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SeatSource {
    /// A pool generated from the game seed (the spec's collation), built by the builder.
    Generated,
    /// A given pool (nonbasic cards, sorted), built by the builder every game.
    Pool(Vec<DefId>),
    /// A given deck and sideboard (sorted), played as they are; `ordered` (`"order": "given"`): the
    /// deck in its given order instead, the library's order before the setup shuffle (module docs).
    Build { deck: Vec<DefId>, sideboard: Vec<DefId>, ordered: bool },
}

/// The `mtg` spec's `"sealed"` object (module docs).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SealedSpec {
    pub collation: Option<Collation>,
    pub boosters: usize,
    pub builder: Settings,
    pub seats: [SeatSource; 2],
    /// The mixed field (ENGINE.md 107.1, `"best_share"`, default 0): per game and seat (a built seat:
    /// a generated or given pool), the deck is the builder's best guess (`builder::best_guess`) with
    /// this probability, else the randomised build; drawn from the game's seed ([`best_seat`]).
    pub best_share: super::Share,
    /// The deck choice (ENGINE.md 107.2, `"deck_choice"`; None: none).
    pub deck_choice: Option<DeckChoiceSpec>,
}

/// The sealed spec's `"deck_choice"` (ENGINE.md 107.2): K candidate builds per built seat and the
/// share of seats that play a random one instead of choosing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeckChoiceSpec {
    /// Candidates per seat, 2..=32 (`"k"`, default 32; the choice's actions are `NUMBER` + j).
    pub k: u8,
    /// The share of built seats that play a uniformly drawn randomised candidate (1..K) without a
    /// choice (`"explore"`, default 0.1; the field's builder-random decks).
    pub explore: super::Share,
    /// Who chooses (`"by"`; ENGINE.md 112): the network's value in a pre-game decision (107.2), or an evaluator.
    pub by: ChoiceBy,
    /// The built seats that choose (`"seats"`, default both): another seat plays the spec's seat.
    pub seats: [bool; 2],
    /// The colour floor (`"pair_floor"`, ENGINE.md 282; default 0, by an evaluator only): the share of the choosing
    /// seats that do not explore which play the evaluator's best candidate of a uniformly drawn main colour set.
    pub pair_floor: super::Share,
    /// The card floor (`"card_floor"`, ENGINE.md 285; None: off, by an evaluator only; module docs).
    pub card_floor: Option<CardFloor>,
    /// The main colours each seat's pool is drawn for (`"pool_colors"`, ENGINE.md 288; None: any, module docs).
    pub pool_colors: [Option<PoolColors>; 2],
    /// Balanced colour pairs (`"pair_balance"`, ENGINE.md 295; None: off, by an evaluator only; module docs): the most
    /// pools a balanced seat deals.
    pub pair_balance: Option<u32>,
}

/// The default cap of `"pair_balance"` (ENGINE.md 295): the pools a balanced seat deals at most before it plays its first
/// pool's own pick (capped).
pub const PAIR_BALANCE_MAX_POOLS: u32 = 1000;

/// The ten two-colour pairs (main colour masks, ascending): a balanced seat's targets (ENGINE.md 295).
pub const PAIRS: [u8; 10] = [0b00011, 0b00101, 0b00110, 0b01001, 0b01010, 0b01100, 0b10001, 0b10010, 0b10100, 0b11000];

/// A balanced seat's target pair (ENGINE.md 295) in the game whose pools come from `seed`: one of [`PAIRS`], uniformly,
/// from a generator of its own.
pub fn balance_pair(seed: u64, p: u8) -> u8 {
    let mut r = Rng::new(split64(seed ^ 0xBA1A_9CE0_0000 ^ ((p as u64) << 40)));
    PAIRS[r.below(PAIRS.len() as u32) as usize]
}

/// How a balanced seat's pool was dealt (ENGINE.md 295): the target pair, the pools dealt after the first, and whether
/// none of `max_pools` pools fitted (the seat then plays its first pool's own pick; `redraws` = `max_pools` - 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Balance {
    pub pair: u8,
    pub redraws: u32,
    pub capped: bool,
}

/// A choosing seat's deal (ENGINE.md 107.2, 288, 295): the K candidates of the pool it plays, the pool's seed, the pool,
/// how it picks among them, and - a balanced seat - how the pool was dealt.
#[derive(Clone, Debug)]
pub struct SeatDraw {
    pub builds: Vec<Build>,
    pub pool_seed: Option<u64>,
    pub pool: Vec<DefId>,
    pub pick: SeatPick,
    pub balance: Option<Balance>,
}

/// The main colours a seat's pool is drawn for (`"pool_colors"`, ENGINE.md 288): the evaluator's pick among the pool's
/// candidates has exactly the colours `mask` (`"WG"`), or any others (`not`, `"!WG"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PoolColors {
    pub mask: u8,
    pub not: bool,
}

impl PoolColors {
    /// `"WG"` (any order) or `"!WG"`: one or two of WUBRG, the main colours a deck of the builder can have.
    pub fn parse(s: &str) -> Result<PoolColors, String> {
        let (not, l) = match s.strip_prefix('!') {
            Some(r) => (true, r),
            None => (false, s),
        };
        let mut mask = 0u8;
        for c in l.chars() {
            let i = "WUBRG".find(c).ok_or_else(|| format!("{s:?}: the colours are letters of WUBRG"))?;
            if mask & (1 << i) != 0 {
                return Err(format!("{s:?}: a colour twice"));
            }
            mask |= 1 << i;
        }
        if !(1..=2).contains(&mask.count_ones()) {
            return Err(format!("{s:?}: one or two main colours (the builder's decks; a splash is not a main colour)"));
        }
        Ok(PoolColors { mask, not })
    }

    pub fn text(&self) -> String {
        format!("{}{}", if self.not { "!" } else { "" }, builder::letters(self.mask))
    }

    /// Whether a deck of these main colours is one the seat's pool is drawn for.
    pub fn fits(&self, colors: u8) -> bool {
        (colors == self.mask) != self.not
    }
}

/// The most pools a seat with `"pool_colors"` draws for one game (ENGINE.md 288): past it the game is an error. With the
/// rarest pair an evaluator has picked (UR, 0.3% of the pools) a chance of e^-54 per game; a colour set it never picks
/// is a mistake that must not play on.
pub const MAX_POOL_DRAWS: u32 = 20_000;

/// The seed whose pool and candidates are seat `p`'s draw `t` (`"pool_colors"`, ENGINE.md 288) in the game whose pools
/// come from `seed`: the game's own for draw 0.
pub fn draw_seed(seed: u64, p: u8, t: u32) -> u64 {
    if t == 0 {
        return seed;
    }
    split64(seed ^ 0x9001_C010_0000_0000 ^ ((p as u64) << 40) ^ t as u64)
}

/// The card floor (ENGINE.md 285): the share of the choosing seats that neither explore nor are pair seats which play
/// the evaluator's best deck holding a target card, the coverage counts the target is drawn by, and the target coverage.
#[derive(Clone, Debug)]
pub struct CardFloor {
    /// `"share"`: a probability > 0 (0 parses as no card floor).
    pub share: super::Share,
    /// `"target"` (default [`CARD_FLOOR_TARGET`], 0 < target <= 1): the coverage the floor lifts cards towards; a
    /// card's weight is its deficit max(0, target - coverage).
    pub target: f64,
    /// `"counts"`: per card, (the card, its pool copies the decks played, its pool copies), sorted by card - what the
    /// run's own self-play measured (`mtgz.sealed.cardfloor`); a card the counts lack has coverage 0 (never played).
    /// No counts at all: every card weighs the same (a run's start, before its own games are counted).
    pub counts: Vec<(DefId, u32, u32)>,
}

impl PartialEq for CardFloor {
    fn eq(&self, o: &Self) -> bool {
        self.share == o.share && self.target.to_bits() == o.target.to_bits() && self.counts == o.counts
    }
}
impl Eq for CardFloor {}

/// The card floor's default target coverage (ENGINE.md 285.2).
pub const CARD_FLOOR_TARGET: f64 = 0.1;

/// The builds with the target card forced in that a card seat adds to its K candidates (ENGINE.md 285).
pub const FORCED_BUILDS: u8 = 8;

impl CardFloor {
    /// The spec's `"card_floor"` object (module docs); share 0: None (off). Every card a card of the set (by name).
    pub fn parse(v: &Value) -> Result<Option<CardFloor>, String> {
        let o = v.as_object().ok_or("mtg spec: sealed.deck_choice.card_floor must be an object {\"share\": g, \"counts\": {...}}")?;
        let mut share = None;
        let mut target = CARD_FLOOR_TARGET;
        let mut counts = Vec::new();
        for (k, x) in o {
            match k.as_str() {
                "share" => {
                    share = Some(x.as_f64().filter(|p| (0.0..=1.0).contains(p)).ok_or("mtg spec: sealed.deck_choice.card_floor.share must be a probability (0..=1)")?)
                }
                "target" => {
                    target = x
                        .as_f64()
                        .filter(|e| e.is_finite() && *e > 0.0 && *e <= 1.0)
                        .ok_or("mtg spec: sealed.deck_choice.card_floor.target must be a number in (0, 1]")?
                }
                "counts" => {
                    let m = x.as_object().ok_or("mtg spec: sealed.deck_choice.card_floor.counts must be an object {\"<card>\": [in decks, pool copies]}")?;
                    for (name, c) in m {
                        let id = card_id(db(), name).map_err(|e| format!("mtg spec: sealed.deck_choice.card_floor.counts: {e}"))?;
                        let pair = c.as_array().filter(|a| a.len() == 2).and_then(|a| Some((a[0].as_u64()?, a[1].as_u64()?)));
                        match pair {
                            Some((m, n)) if m <= n && n <= u32::MAX as u64 => counts.push((id, m as u32, n as u32)),
                            _ => return Err(format!("mtg spec: sealed.deck_choice.card_floor.counts[{name:?}] must be [in decks, pool copies], 0 <= in decks <= copies")),
                        }
                    }
                }
                other => return Err(format!("mtg spec: unknown sealed.deck_choice.card_floor key {other:?} (share, target, counts)")),
            }
        }
        let share = share.ok_or("mtg spec: sealed.deck_choice.card_floor needs \"share\"")?;
        counts.sort_unstable();
        if let Some(w) = counts.windows(2).find(|w| w[0].0 == w[1].0) {
            return Err(format!("mtg spec: sealed.deck_choice.card_floor.counts names {} twice", db().def(w[0].0).name));
        }
        Ok((share > 0.0).then_some(CardFloor { share: super::Share(share), target, counts }))
    }

    /// The object as JSON (what `parse` reads back to an equal floor; the counts by name).
    pub fn to_json(&self) -> Value {
        let db = db();
        let counts: serde_json::Map<String, Value> = self.counts.iter().map(|&(id, m, n)| (db.def(id).name.clone(), json!([m, n]))).collect();
        json!({"share": self.share.0, "target": self.target, "counts": counts})
    }

    /// A card's coverage: the share of its pool copies the decks played, in decks / pool copies (0 without copies or
    /// counts: never seen played).
    pub fn coverage(&self, id: DefId) -> f64 {
        match self.counts.binary_search_by_key(&id, |x| x.0) {
            Ok(i) if self.counts[i].2 > 0 => self.counts[i].1 as f64 / self.counts[i].2 as f64,
            _ => 0.0,
        }
    }

    /// A card's weight in the target draw: its coverage deficit max(0, target - coverage); 1 for every card without
    /// counts (ENGINE.md 285.2: the draw sends each card a share of the card seats proportional to its missing decks).
    pub fn weight(&self, id: DefId) -> f64 {
        if self.counts.is_empty() {
            return 1.0;
        }
        (self.target - self.coverage(id)).max(0.0)
    }
}

/// How a choosing seat of a deck choice by an evaluator picks its deck (ENGINE.md 107.2, 112, 282).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeatPick {
    /// Candidate j (1..K), uniformly: the explore pick.
    Explore(u8),
    /// The evaluator's best candidate whose main colours are this mask (the colour floor, ENGINE.md 282).
    Pair(u8),
    /// The evaluator's best candidate holding this card, its K candidates' and the forced builds' (the card floor,
    /// ENGINE.md 285).
    Card(DefId),
    /// The evaluator's best candidate.
    Choose,
}

/// Who makes a seat's deck choice (ENGINE.md 112).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChoiceBy {
    /// The network's value of the game started with each candidate: the pre-game decision (ENGINE.md 107.2).
    Value,
    /// The exported deck evaluator, when the game is made (module docs).
    Evaluator(EvalChoice),
}

/// The deck choice by an evaluator: the scorer and the temperature.
#[derive(Clone, Debug)]
pub struct EvalChoice {
    pub scorer: Arc<scorer::Scorer>,
    /// 0: the best candidate; t > 0: one drawn with probability proportional to exp((score - best) / t).
    pub temperature: f64,
}

// (The spec is `Eq`: an evaluator by its file and contents, the temperature by its bits.)
impl PartialEq for EvalChoice {
    fn eq(&self, o: &Self) -> bool {
        self.scorer.path == o.scorer.path && self.scorer.sha256 == o.scorer.sha256 && self.temperature.to_bits() == o.temperature.to_bits()
    }
}
impl Eq for EvalChoice {}

impl EvalChoice {
    /// The choice among `decks` (seat `p` of the game whose pools come from `seed`): (the candidate, every
    /// candidate's score). Argmax (the first on a tie) at temperature 0, else a softmax draw from [`choice_rng`].
    pub fn choose(&self, decks: &[&[DefId]], seed: u64, p: u8) -> Result<(u8, Vec<f64>), String> {
        let scores = decks.iter().map(|d| self.scorer.score(d)).collect::<Result<Vec<f64>, String>>()?;
        let j = pick_by_score(&scores, self.temperature, &mut choice_rng(seed, p));
        Ok((j as u8, scores))
    }

    /// [`choose`](Self::choose) among the candidates `j` with `keep(j)` only (the colour floor's pair seat,
    /// ENGINE.md 282): the same scores (every candidate's) and the same generator; the pick is over the kept ones,
    /// in candidate order (the first kept on a tie). At least one candidate must be kept.
    pub fn choose_among(&self, decks: &[&[DefId]], keep: impl Fn(usize) -> bool, seed: u64, p: u8) -> Result<(u8, Vec<f64>), String> {
        let scores = decks.iter().map(|d| self.scorer.score(d)).collect::<Result<Vec<f64>, String>>()?;
        let idx: Vec<usize> = (0..scores.len()).filter(|&j| keep(j)).collect();
        if idx.is_empty() {
            return Err("the deck choice: no candidate of the drawn colours".into());
        }
        let sub: Vec<f64> = idx.iter().map(|&j| scores[j]).collect();
        let j = idx[pick_by_score(&sub, self.temperature, &mut choice_rng(seed, p))];
        Ok((j as u8, scores))
    }

    /// The card floor's pick (ENGINE.md 285): [`choose_among`](Self::choose_among) the decks holding `card` - of the
    /// first `k` (the seat's candidates) those that hold it, and every deck after them (the forced builds).
    pub fn choose_card(&self, decks: &[&[DefId]], k: usize, card: DefId, seed: u64, p: u8) -> Result<(u8, Vec<f64>), String> {
        self.choose_among(decks, |j| j >= k || decks[j].contains(&card), seed, p)
    }
}

/// The best of `scores` (the first on a tie) at temperature 0 (no draw), else index i drawn with probability
/// proportional to exp((s_i - best) / t) by `rng` (one draw).
pub fn pick_by_score(scores: &[f64], t: f64, rng: &mut Rng) -> usize {
    let best = scores.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if t <= 0.0 {
        return scores.iter().position(|&s| s == best).expect("a candidate");
    }
    let w: Vec<f64> = scores.iter().map(|&s| ((s - best) / t).exp()).collect();
    let total: f64 = w.iter().sum();
    let mut u = (rng.next_u64() >> 11) as f64 / (1u64 << 53) as f64 * total;
    for (i, x) in w.iter().enumerate() {
        if u < *x {
            return i;
        }
        u -= x;
    }
    w.len() - 1
}

/// The generator of seat `p`'s evaluator choice at a temperature (ENGINE.md 112) in the game whose pools come from
/// `seed`: its own, so the pools, the candidates and the explore draw are the same with or without it.
pub fn choice_rng(seed: u64, p: u8) -> Rng {
    Rng::new(split64(seed ^ 0x0C40_05E5_0000 ^ ((p as u64) << 40)))
}

/// The largest K of a deck choice (`act::NUMBER_N`: its actions are `NUMBER` + j).
pub const MAX_CANDIDATES: u8 = crate::decision::act::NUMBER_N as u8;

/// Whether seat `p` of the game whose pools come from `seed` plays a random candidate instead of
/// choosing (ENGINE.md 107.2): Some(j), j in 1..k (a uniform of the randomised candidates), with
/// probability `explore`, from a generator of its own; else None (it chooses). No draw at 0.
pub fn explore_pick(seed: u64, p: u8, explore: f64, k: u8) -> Option<u8> {
    if explore <= 0.0 {
        return None;
    }
    let mut r = Rng::new(split64(seed ^ 0xE7B1_0EE5_0000 ^ ((p as u64) << 40)));
    let u = (r.next_u64() >> 11) as f64 / (1u64 << 53) as f64;
    (u < explore).then(|| 1 + r.below(k as u32 - 1) as u8)
}

/// The colour floor's draw (ENGINE.md 282) for seat `p` of the game whose pools come from `seed`, among its
/// candidates' main colours `colors` (candidate order): with probability `floor` (a generator of its own) one of the
/// distinct masks of `colors`, sorted ascending, drawn uniformly by the same generator; else None. No draw at 0.
pub fn pair_pick(seed: u64, p: u8, floor: f64, colors: &[u8]) -> Option<u8> {
    if floor <= 0.0 {
        return None;
    }
    let mut r = Rng::new(split64(seed ^ 0xC010_F100_0000 ^ ((p as u64) << 40)));
    let u = (r.next_u64() >> 11) as f64 / (1u64 << 53) as f64;
    if u >= floor {
        return None;
    }
    let mut masks = colors.to_vec();
    masks.sort_unstable();
    masks.dedup();
    assert!(!masks.is_empty(), "the colour floor: no candidates");
    Some(masks[r.below(masks.len() as u32) as usize])
}

/// The card floor's draw (ENGINE.md 285) for seat `p` of the game whose pools come from `seed`, its pool `pool`: with
/// probability `floor.share` (a generator of its own) one of the pool's distinct cards, sorted, drawn with probability
/// proportional to [`CardFloor::weight`] by the same generator; else - or when no card of the pool weighs anything (none
/// under the target) - None.
pub fn card_pick(seed: u64, p: u8, floor: &CardFloor, pool: &[DefId]) -> Option<DefId> {
    let mut r = Rng::new(split64(seed ^ 0xCA2D_F100_0000 ^ ((p as u64) << 40)));
    let u = (r.next_u64() >> 11) as f64 / (1u64 << 53) as f64;
    if u >= floor.share.0 {
        return None;
    }
    let mut cards = pool.to_vec();
    cards.sort_unstable();
    cards.dedup();
    let w: Vec<f64> = cards.iter().map(|&c| floor.weight(c)).collect();
    super::decks::pick(&mut r, &w).map(|i| cards[i])
}

/// Forced build i's builder generator (the card floor, ENGINE.md 285) of seat `p` in the game whose pools come from `seed`.
pub fn forced_rng(seed: u64, p: u8, i: u8) -> Rng {
    Rng::new(split64(seed ^ 0xF0CE_DB11_D000 ^ ((p as u64) << 40) ^ ((i as u64) << 48)))
}

/// Candidate j's builder generator (j >= 1) of seat `p` in the game whose pools come from `seed`.
pub fn candidate_rng(seed: u64, p: u8, j: u8) -> Rng {
    Rng::new(split64(seed ^ 0xDEC5_C401_CE00 ^ ((p as u64) << 40) ^ ((j as u64) << 48)))
}

/// How a seat's deck was built (ENGINE.md 107.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The randomised builder (`builder::build`): the exploratory builds.
    Explore,
    /// The builder's best guess (`builder::best_guess`).
    Best,
    /// A given deck, played as given.
    Given,
    /// Chosen among the candidates by the deck choice (ENGINE.md 107.2).
    Chosen,
    /// The evaluator's best candidate of a drawn main colour set (the colour floor, ENGINE.md 282).
    Pair,
    /// The evaluator's best candidate holding a drawn target card (the card floor, ENGINE.md 285).
    Card,
    /// The evaluator's best candidate of a pool dealt until that pick has a drawn colour pair (ENGINE.md 295).
    Balanced,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::Explore => "explore",
            Mode::Best => "best",
            Mode::Given => "given",
            Mode::Chosen => "chosen",
            Mode::Pair => "pair",
            Mode::Card => "card",
            Mode::Balanced => "balanced",
        }
    }
}

/// How a seat's deck was made in one game (for reports and the Python helpers).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeatInfo {
    /// The pool's seed (a generated pool), else None.
    pub pool_seed: Option<u64>,
    /// The pool (nonbasic cards, sorted).
    pub pool: Vec<DefId>,
    /// The builder's build (a generated or given pool), else None (a given deck).
    pub build: Option<Build>,
    /// Which builder made the deck.
    pub mode: Mode,
}

/// Does seat `p` of the game whose pools and builds come from `seed` play the best guess, with the
/// mixed field's share `share` (ENGINE.md 107.1)? A uniform draw of a generator of its own (seeded by
/// `seed` and `p`, never the pool's or the build's), below `share`; no draw at 0.
pub fn best_seat(seed: u64, p: u8, share: f64) -> bool {
    share > 0.0 && {
        let mut r = Rng::new(split64(seed ^ 0xBE57_6E55_0000 ^ ((p as u64) << 40)));
        ((r.next_u64() >> 11) as f64 / (1u64 << 53) as f64) < share
    }
}

/// The card table of sealed play.
pub fn db() -> &'static CardDb {
    CardDb::eoe()
}

/// A card name of the EoE table as a card definition: an unknown name or an unsupported card fails
/// loudly (with the blockers), as does a token.
pub fn card_id(db: &CardDb, name: &str) -> Result<DefId, String> {
    let id = db.expect_id(name)?;
    if db.def(id).token {
        return Err(format!("{name} is a token"));
    }
    Ok(id)
}

/// Card names as definitions (sorted), every one mapped or an error naming the first that isn't.
pub fn card_ids<S: AsRef<str>>(db: &CardDb, names: &[S]) -> Result<Vec<DefId>, String> {
    let mut v = names.iter().map(|n| card_id(db, n.as_ref())).collect::<Result<Vec<DefId>, String>>()?;
    v.sort_unstable();
    Ok(v)
}

/// Seat `p`'s pool seed in a game with seed `seed`.
pub fn pool_seed(seed: u64, p: u8) -> u64 {
    split64(seed ^ 0x5EA1_ED00_9001 ^ ((p as u64) << 40))
}

/// Seat `p`'s builder generator in a game with seed `seed`.
pub fn build_rng(seed: u64, p: u8) -> Rng {
    Rng::new(split64(seed ^ 0xB011_DDEC_0000 ^ ((p as u64) << 40)))
}

/// The seed that stands for evaluation pair `i` of the evaluation set `eval_seed` (its pools and
/// builds are a game's with this seed).
pub fn eval_game_seed(eval_seed: u64, i: u32) -> u64 {
    split64(eval_seed.wrapping_mul(0x2545_F491_4F6C_DD1D) ^ (0x5EA1_E7A1_0000 + i as u64))
}

/// The nonbasic cards of a generated pool as definitions, or the first that has none.
pub fn generated_pool(db: &CardDb, collation: Collation, boosters: usize, seed: u64) -> Result<Vec<DefId>, String> {
    let p = collation::generate(seed, collation, Options { boosters, ..Options::default() })?;
    card_ids(db, &p.cards()).map_err(|e| format!("sealed pool ({} seed {seed}): {e}", collation.name()))
}

fn names(db: &CardDb, ids: &[DefId]) -> Value {
    Value::Array(ids.iter().map(|&id| Value::String(db.def(id).name.clone())).collect())
}

impl SealedSpec {
    /// Why a game of this spec depends on the platform's libm, else None (zero-farm PROTOCOL.md 11.4, zero-core
    /// docs/az.md 62, docs/ENGINE.md 197): a seat built from a pool (generated or given) is built by `builder`, whose
    /// weights are `f64::powf` and `exp` (and a deck choice by an evaluator scores and draws with `exp`), so another
    /// platform's C runtime can build another deck from the same seed - its records then fail the replay's deck check
    /// (`record_setup`). Given decks are played as they are.
    pub fn libm_replay(&self) -> Option<String> {
        let built: Vec<usize> = (0..2).filter(|&p| !matches!(self.seats[p], SeatSource::Build { .. })).collect();
        (!built.is_empty()).then(|| {
            format!(
                "sealed: seat(s) {built:?} built from a pool by the sealed deck builder (f64 powf / exp: engine::az::sealed::builder{})",
                if self.deck_choice.is_some() { "; the deck choice" } else { "" }
            )
        })
    }

    /// Parse the spec's `"sealed"` object (module docs).
    pub fn parse(v: &Value) -> Result<SealedSpec, String> {
        let db = db();
        let o = v.as_object().ok_or("mtg spec: sealed must be a JSON object")?;
        let mut s = SealedSpec {
            collation: None,
            boosters: collation::BOOSTERS,
            builder: Settings::default(),
            seats: [SeatSource::Generated, SeatSource::Generated],
            best_share: super::Share(0.0),
            deck_choice: None,
        };
        let mut set = None;
        for (k, x) in o {
            match k.as_str() {
                "set" => set = Some(x.as_str().ok_or("mtg spec: sealed.set must be a string")?),
                "collation" => s.collation = Some(Collation::parse(x.as_str().unwrap_or("")).map_err(|e| format!("mtg spec: sealed.{e}"))?),
                "boosters" => {
                    let n = x.as_u64().filter(|n| (1..=12).contains(n)).ok_or("mtg spec: sealed.boosters must be 1..=12")?;
                    s.boosters = n as usize;
                }
                "builder" => s.builder = Settings::parse(x).map_err(|e| format!("mtg spec: {e}"))?,
                "best_share" => {
                    let p = x.as_f64().filter(|p| (0.0..=1.0).contains(p)).ok_or("mtg spec: sealed.best_share must be a probability (0..=1)")?;
                    s.best_share = super::Share(p);
                }
                "deck_choice" => s.deck_choice = Some(DeckChoiceSpec::parse(x)?),
                "p0" | "p1" => {
                    let p = (k == "p1") as usize;
                    s.seats[p] = Self::parse_seat(db, k, x)?;
                }
                other => return Err(format!("mtg spec: unknown sealed key {other:?}")),
            }
        }
        match set {
            Some("eoe") => {}
            Some(x) => return Err(format!("mtg spec: sealed.set {x:?}: the only set is \"eoe\"")),
            None => return Err("mtg spec: sealed.set is required (\"eoe\")".into()),
        }
        if s.collation.is_none() && s.seats.iter().any(|x| *x == SeatSource::Generated) {
            return Err("mtg spec: sealed.collation (\"arena\" or \"paper\") is required for a generated pool".into());
        }
        if let Some(p) = s.deck_choice.as_ref().and_then(|c| (0..2).find(|&p| c.pool_colors[p].is_some() && s.seats[p] != SeatSource::Generated)) {
            return Err(format!("mtg spec: sealed.deck_choice.pool_colors: seat {p}'s pool is given (sealed.p{p}), not drawn (ENGINE.md 288)"));
        }
        if let Some(p) = s.deck_choice.as_ref().and_then(|c| (0..2).find(|&p| c.pair_balance.is_some() && c.seats[p] && matches!(s.seats[p], SeatSource::Pool(_)))) {
            return Err(format!("mtg spec: sealed.deck_choice.pair_balance: seat {p}'s pool is given (sealed.p{p}), not dealt (ENGINE.md 295)"));
        }
        Ok(s)
    }

    fn parse_seat(db: &CardDb, k: &str, x: &Value) -> Result<SeatSource, String> {
        let o = x.as_object().ok_or_else(|| format!("mtg spec: sealed.{k} must be an object"))?;
        // `sorted`: by definition (every list but an ordered deck), else in the given order
        let ids = |key: &str, sorted: bool| -> Result<Vec<DefId>, String> {
            let a = o.get(key).and_then(|v| v.as_array()).ok_or_else(|| format!("mtg spec: sealed.{k}.{key} must be a list of card names"))?;
            let names: Vec<&str> = a.iter().map(|n| n.as_str().ok_or("mtg spec: card names are strings")).collect::<Result<_, _>>()?;
            let v = if sorted { card_ids(db, &names) } else { names.iter().map(|n| card_id(db, n)).collect() };
            v.map_err(|e| format!("mtg spec: sealed.{k}.{key}: {e}"))
        };
        let list = |key: &str| ids(key, true);
        for key in o.keys() {
            if !["pool", "deck", "sideboard", "order"].contains(&key.as_str()) {
                return Err(format!("mtg spec: unknown sealed.{k} key {key:?}"));
            }
        }
        // ENGINE.md 104: a given deck's order (module docs)
        let ordered = match o.get("order") {
            None => false,
            Some(x) => match x.as_str() {
                Some("given") => true,
                Some("sorted") => false,
                _ => return Err(format!("mtg spec: sealed.{k}.order must be \"given\" or \"sorted\", not {x}")),
            },
        };
        let basics = super::pools::basic_ids(db);
        if o.contains_key("pool") {
            if o.contains_key("deck") || o.contains_key("sideboard") {
                return Err(format!("mtg spec: sealed.{k}: a pool or a deck and sideboard, not both"));
            }
            if o.contains_key("order") {
                return Err(format!("mtg spec: sealed.{k}.order is a given deck's (a pool's deck is the builder's)"));
            }
            let pool = list("pool")?;
            if let Some(&b) = pool.iter().find(|d| basics.contains(d)) {
                return Err(format!("mtg spec: sealed.{k}.pool holds a basic land ({}): basics are free, not pool cards", db.def(b).name));
            }
            return Ok(SeatSource::Pool(pool));
        }
        let deck = ids("deck", !ordered)?;
        let sideboard = if o.contains_key("sideboard") { list("sideboard")? } else { Vec::new() };
        if let Some(&b) = sideboard.iter().find(|d| basics.contains(d)) {
            return Err(format!("mtg spec: sealed.{k}.sideboard holds a basic land ({}): basics are free, not pool cards", db.def(b).name));
        }
        // CR 100.2b: a limited deck has at least 40 cards (a given build is played as it was
        // built; the builder's decks are exactly 40).
        if deck.len() < DECK_SIZE || deck.len() > MAX_DECK {
            return Err(format!("mtg spec: sealed.{k}.deck has {} cards (40..={MAX_DECK})", deck.len()));
        }
        Ok(SeatSource::Build { deck, sideboard, ordered })
    }

    /// The spec as JSON (what `parse` reads back to an equal spec; given cards by name).
    pub fn to_json(&self) -> Value {
        let db = db();
        let mut o = json!({"set": "eoe", "boosters": self.boosters, "builder": self.builder.to_json()});
        if let Some(c) = self.collation {
            o["collation"] = json!(c.name());
        }
        if self.best_share.0 > 0.0 {
            o["best_share"] = json!(self.best_share.0);
        }
        if let Some(c) = &self.deck_choice {
            o["deck_choice"] = c.to_json();
        }
        for (p, s) in self.seats.iter().enumerate() {
            let v = match s {
                SeatSource::Generated => continue,
                SeatSource::Pool(pool) => json!({"pool": names(db, pool)}),
                SeatSource::Build { deck, sideboard, ordered: false } => json!({"deck": names(db, deck), "sideboard": names(db, sideboard)}),
                SeatSource::Build { deck, sideboard, ordered: true } => {
                    json!({"deck": names(db, deck), "sideboard": names(db, sideboard), "order": "given"})
                }
            };
            o[format!("p{p}")] = v;
        }
        o
    }

    /// Seat `p`'s deck in the game with seed `seed` (module docs), and how it was made.
    pub fn seat(&self, seed: u64, p: u8) -> Result<(Seat, SeatInfo), String> {
        let db = db();
        let (pool, pool_seed) = match &self.seats[p as usize] {
            SeatSource::Build { deck, sideboard, .. } => {
                let basics = super::pools::basic_ids(db);
                let mut pool: Vec<DefId> = deck.iter().copied().filter(|d| !basics.contains(d)).chain(sideboard.iter().copied()).collect();
                pool.sort_unstable();
                let seat = Seat { deck: deck.clone(), sideboard: sideboard.clone(), first_picks: Vec::new(), elsewhere: Vec::new() };
                return Ok((seat, SeatInfo { pool_seed: None, pool, build: None, mode: Mode::Given }));
            }
            SeatSource::Pool(pool) => (pool.clone(), None),
            SeatSource::Generated => {
                let ps = pool_seed(seed, p);
                let c = self.collation.expect("parse: a collation for a generated pool");
                (generated_pool(db, c, self.boosters, ps).map_err(|e| format!("player {p}: {e}"))?, Some(ps))
            }
        };
        // ENGINE.md 107.1: the mixed field's best guess, or the randomised build (its generator untouched)
        let (b, mode) = if best_seat(seed, p, self.best_share.0) {
            (builder::best_guess(db, &pool, &self.builder), Mode::Best)
        } else {
            (builder::build(db, &pool, &self.builder, &mut build_rng(seed, p)), Mode::Explore)
        };
        let seat = Seat { deck: b.deck.clone(), sideboard: b.sideboard.clone(), first_picks: Vec::new(), elsewhere: Vec::new() };
        Ok((seat, SeatInfo { pool_seed, pool, build: Some(b), mode }))
    }

    /// Seat `p`'s pool in the game whose pools come from `seed` and its seed (a generated one), or
    /// None for a given deck.
    pub fn pool_of(&self, seed: u64, p: u8) -> Result<Option<(Vec<DefId>, Option<u64>)>, String> {
        Ok(match &self.seats[p as usize] {
            SeatSource::Build { .. } => None,
            SeatSource::Pool(pool) => Some((pool.clone(), None)),
            SeatSource::Generated => {
                let ps = pool_seed(seed, p);
                let c = self.collation.expect("parse: a collation for a generated pool");
                Some((generated_pool(db(), c, self.boosters, ps).map_err(|e| format!("player {p}: {e}"))?, Some(ps)))
            }
        })
    }

    /// Seat `p`'s K candidate builds (ENGINE.md 107.2) in the game whose pools come from `seed`: 0 the
    /// builder's best guess, j >= 1 the randomised builder from `candidate_rng(seed, p, j)` (copies
    /// possible); None for a given deck or without a deck choice. With the pool's seed.
    pub fn candidates(&self, seed: u64, p: u8) -> Result<Option<(Vec<Build>, Option<u64>)>, String> {
        Ok(self.candidates_of_pool(seed, p)?.map(|(v, ps, _)| (v, ps)))
    }

    /// [`candidates`](Self::candidates) and the seat's pool (nonbasic cards, sorted). A seat with `"pool_colors"`
    /// (ENGINE.md 288): those of its first drawn pool whose evaluator's pick has the colours ([`pool_draw`](Self::pool_draw)).
    #[allow(clippy::type_complexity)]
    pub fn candidates_of_pool(&self, seed: u64, p: u8) -> Result<Option<(Vec<Build>, Option<u64>, Vec<DefId>)>, String> {
        Ok(self.seat_draw(seed, p)?.map(|d| (d.builds, d.pool_seed, d.pool)))
    }

    /// Choosing seat `p`'s deal in the game whose pools come from `seed` (None for a seat without candidates): its pool
    /// ([`pool_draw`](Self::pool_draw)) and the pick there ([`DeckChoiceSpec::pick`]); with `"pair_balance"` (ENGINE.md
    /// 295) a seat whose pick is the plain choice deals pools of [`draw_seed`]`(seed, p, t)`, t = 0, 1, ..., until the
    /// evaluator's pick has its target pair ([`balance_pair`]) and plays that pool, or after `max_pools` its first.
    pub fn seat_draw(&self, seed: u64, p: u8) -> Result<Option<SeatDraw>, String> {
        let Some((_, builds, pool_seed, pool)) = self.pool_draw(seed, p)? else { return Ok(None) };
        let c = self.deck_choice.as_ref().expect("candidates come from a deck choice");
        let colors: Vec<u8> = builds.iter().map(|b| b.colors).collect();
        let pick = c.pick(seed, p, &colors, &pool);
        let first = SeatDraw { builds, pool_seed, pool, pick, balance: None };
        let (Some(max_pools), Some(e), SeatPick::Choose) = (c.pair_balance, c.evaluator(), pick) else { return Ok(Some(first)) };
        let pair = balance_pair(seed, p);
        for t in 0..max_pools {
            // (exact: a pool none of whose candidates has the pair cannot have a pick of it - their colours are their
            // builds' first draws - so it is not built)
            let drawn = if t == 0 {
                None
            } else {
                let s = draw_seed(seed, p, t);
                let (pool, ps) = self.pool_of(s, p)?.expect("a dealt pool");
                if !self.colors_of(s, p, c.k, &pool).contains(&pair) {
                    continue;
                }
                Some((self.builds_of(s, p, c.k, &pool), ps, pool))
            };
            let builds = match &drawn {
                Some((v, _, _)) => v,
                None => &first.builds,
            };
            if !builds.iter().any(|b| b.colors == pair) {
                continue;
            }
            let decks: Vec<&[DefId]> = builds.iter().map(|b| &b.deck[..]).collect();
            let (j, _) = e.choose(&decks, seed, p)?;
            if builds[j as usize].colors == pair {
                let balance = Some(Balance { pair, redraws: t, capped: false });
                return Ok(Some(match drawn {
                    Some((builds, pool_seed, pool)) => SeatDraw { builds, pool_seed, pool, pick, balance },
                    None => SeatDraw { balance, ..first },
                }));
            }
        }
        Ok(Some(SeatDraw { balance: Some(Balance { pair, redraws: max_pools - 1, capped: true }), ..first }))
    }

    /// [`candidates_of_pool`](Self::candidates_of_pool) with the draw that gave them: 0, the seat's first pool, unless
    /// it draws for colours (`"pool_colors"`, ENGINE.md 288): pools of [`draw_seed`]`(seed, p, t)`, t = 0, 1, ..., until
    /// the evaluator's pick among the K candidates has them; [`MAX_POOL_DRAWS`] pools without one: an error.
    #[allow(clippy::type_complexity)]
    pub fn pool_draw(&self, seed: u64, p: u8) -> Result<Option<(u32, Vec<Build>, Option<u64>, Vec<DefId>)>, String> {
        let want = self.deck_choice.as_ref().and_then(|c| Some((c.pool_colors[p as usize]?, c.evaluator()?)));
        let Some((want, e)) = want else {
            return Ok(self.draw_candidates(seed, p)?.map(|(v, ps, pool)| (0, v, ps, pool)));
        };
        for t in 0..MAX_POOL_DRAWS {
            let Some((v, ps, pool)) = self.draw_candidates(draw_seed(seed, p, t), p)? else { return Ok(None) };
            let decks: Vec<&[DefId]> = v.iter().map(|b| &b.deck[..]).collect();
            let (j, _) = e.choose(&decks, seed, p)?;
            if want.fits(v[j as usize].colors) {
                return Ok(Some((t, v, ps, pool)));
            }
        }
        Err(format!(
            "sealed.deck_choice.pool_colors: player {p}: none of {MAX_POOL_DRAWS} pools has a best build of main colours {} by the evaluator {} (ENGINE.md 288)",
            want.text(), e.scorer.path
        ))
    }

    /// The K candidates of seat `p`'s one pool of `seed`, the pool's seed and the pool.
    #[allow(clippy::type_complexity)]
    fn draw_candidates(&self, seed: u64, p: u8) -> Result<Option<(Vec<Build>, Option<u64>, Vec<DefId>)>, String> {
        let Some(c) = self.deck_choice.as_ref().filter(|c| c.seats[p as usize]) else { return Ok(None) };
        let Some((pool, ps)) = self.pool_of(seed, p)? else { return Ok(None) };
        let v = self.builds_of(seed, p, c.k, &pool);
        Ok(Some((v, ps, pool)))
    }

    /// The K candidates of seat `p`'s `pool` (of the seed `seed`): 0 the best guess, j >= 1 the randomised builder from
    /// [`candidate_rng`]`(seed, p, j)`.
    fn builds_of(&self, seed: u64, p: u8, k: u8, pool: &[DefId]) -> Vec<Build> {
        let db = db();
        let mut v = Vec::with_capacity(k as usize);
        v.push(builder::best_guess(db, pool, &self.builder));
        for j in 1..k {
            v.push(builder::build(db, pool, &self.builder, &mut candidate_rng(seed, p, j)));
        }
        v
    }

    /// The main colours of the K candidates [`builds_of`](Self::builds_of) would build (candidate order), without
    /// building them: each build's first draws, by the same code (`builder::build_colors`).
    pub fn colors_of(&self, seed: u64, p: u8, k: u8, pool: &[DefId]) -> Vec<u8> {
        let db = db();
        let mut sc = builder::PoolScores::new(db, pool);
        let mut v = Vec::with_capacity(k as usize);
        v.push(builder::best_guess_colors(db, &mut sc, &self.builder));
        for j in 1..k {
            v.push(builder::build_colors(db, &mut sc, &self.builder, &mut candidate_rng(seed, p, j)));
        }
        v
    }

    /// A card seat's forced builds (the card floor, ENGINE.md 285): [`FORCED_BUILDS`] builds of seat `p`'s `pool` with
    /// `card` forced in (`builder::build_forced`, build i from [`forced_rng`]`(seed, p, i)`): its candidates K, K + 1, ...
    pub fn forced_candidates(&self, seed: u64, p: u8, pool: &[DefId], card: DefId) -> Vec<Build> {
        (0..FORCED_BUILDS).map(|i| builder::build_forced(db(), pool, &self.builder, card, &mut forced_rng(seed, p, i))).collect()
    }

    /// Both seats of the game with seed `seed`.
    pub fn seats(&self, seed: u64) -> Result<[Seat; 2], String> {
        Ok([self.seat(seed, 0)?.0, self.seat(seed, 1)?.0])
    }
}

impl DeckChoiceSpec {
    /// The spec's `"deck_choice"` object: `k` (2..=32, default 32), `explore` (a probability, default
    /// 0.1), `by` (`"value"`, the default, or `"evaluator"` with `evaluator` a file of the exported evaluator,
    /// `evaluator_sha` its sha256 if pinned and `temperature` >= 0, default 0), `seats` (the choosing seats, default
    /// both); an unknown key is an error, as is a key of the evaluator's without it.
    pub fn parse(v: &Value) -> Result<DeckChoiceSpec, String> {
        let o = v.as_object().ok_or("mtg spec: sealed.deck_choice must be an object {\"k\": 32, \"explore\": 0.1}")?;
        let mut c = DeckChoiceSpec {
            k: MAX_CANDIDATES,
            explore: super::Share(0.1),
            by: ChoiceBy::Value,
            seats: [true, true],
            pair_floor: super::Share(0.0),
            card_floor: None,
            pool_colors: [None, None],
            pair_balance: None,
        };
        let mut by = None;
        let (mut path, mut sha, mut temperature) = (None, None, None);
        for (k, x) in o {
            match k.as_str() {
                "k" => {
                    c.k = x
                        .as_u64()
                        .filter(|n| (2..=MAX_CANDIDATES as u64).contains(n))
                        .ok_or_else(|| format!("mtg spec: sealed.deck_choice.k must be 2..={MAX_CANDIDATES}"))? as u8
                }
                "explore" => {
                    let p = x.as_f64().filter(|p| (0.0..=1.0).contains(p)).ok_or("mtg spec: sealed.deck_choice.explore must be a probability (0..=1)")?;
                    c.explore = super::Share(p);
                }
                "by" => by = Some(x.as_str().filter(|b| ["value", "evaluator"].contains(b)).ok_or("mtg spec: sealed.deck_choice.by must be \"value\" or \"evaluator\"")?),
                "evaluator" => path = Some(x.as_str().filter(|p| !p.is_empty()).ok_or("mtg spec: sealed.deck_choice.evaluator must be a file's path or its content address sha256:<hex> (ENGINE.md 279)")?),
                "evaluator_sha" => {
                    let h = x.as_str().and_then(scorer::parse_hex32).ok_or("mtg spec: sealed.deck_choice.evaluator_sha must be a sha256 (64 hex digits)")?;
                    sha = Some(h);
                }
                "temperature" => {
                    temperature = Some(x.as_f64().filter(|t| t.is_finite() && *t >= 0.0).ok_or("mtg spec: sealed.deck_choice.temperature must be a number >= 0")?)
                }
                "pair_floor" => {
                    let p = x.as_f64().filter(|p| (0.0..=1.0).contains(p)).ok_or("mtg spec: sealed.deck_choice.pair_floor must be a probability (0..=1)")?;
                    c.pair_floor = super::Share(p);
                }
                "card_floor" => c.card_floor = CardFloor::parse(x)?,
                "pair_balance" => {
                    const MSG: &str = "mtg spec: sealed.deck_choice.pair_balance must be true, false or {\"max_pools\": n} (n >= 1; ENGINE.md 295)";
                    c.pair_balance = match x {
                        Value::Bool(b) => b.then_some(PAIR_BALANCE_MAX_POOLS),
                        Value::Object(o) => {
                            if let Some(k) = o.keys().find(|k| *k != "max_pools") {
                                return Err(format!("mtg spec: unknown sealed.deck_choice.pair_balance key {k:?} (max_pools)"));
                            }
                            match o.get("max_pools") {
                                None => Some(PAIR_BALANCE_MAX_POOLS),
                                Some(n) => Some(n.as_u64().filter(|n| (1..=u32::MAX as u64).contains(n)).ok_or(MSG)? as u32),
                            }
                        }
                        _ => return Err(MSG.into()),
                    };
                }
                "pool_colors" => {
                    let a = x.as_array().filter(|a| a.len() == 2).ok_or("mtg spec: sealed.deck_choice.pool_colors must be a list of two: per seat colours (\"WG\", \"!WG\") or null")?;
                    for (p, e) in a.iter().enumerate() {
                        c.pool_colors[p] = match e {
                            Value::Null => None,
                            Value::String(s) => Some(PoolColors::parse(s).map_err(|e| format!("mtg spec: sealed.deck_choice.pool_colors: {e}"))?),
                            other => return Err(format!("mtg spec: sealed.deck_choice.pool_colors: {other} is not colours (\"WG\", \"!WG\") or null")),
                        };
                    }
                }
                "seats" => {
                    let a = x.as_array().filter(|a| !a.is_empty()).ok_or("mtg spec: sealed.deck_choice.seats must be a list of seats (0, 1)")?;
                    c.seats = [false, false];
                    for s in a {
                        match s.as_u64() {
                            Some(p @ (0 | 1)) if !c.seats[p as usize] => c.seats[p as usize] = true,
                            _ => return Err(format!("mtg spec: sealed.deck_choice.seats {x}: seats 0 and 1, each once")),
                        }
                    }
                }
                other => return Err(format!("mtg spec: unknown sealed.deck_choice key {other:?} (k, explore, by, evaluator, evaluator_sha, temperature, seats, pair_floor, card_floor, pool_colors, pair_balance)")),
            }
        }
        if by == Some("evaluator") {
            let path = path.ok_or("mtg spec: sealed.deck_choice by \"evaluator\" needs \"evaluator\": the exported evaluator's file (ENGINE.md 112)")?;
            let s = scorer::load(path, db()).map_err(|e| format!("mtg spec: sealed.deck_choice: {e}"))?;
            if let Some(h) = sha.filter(|h| *h != s.sha256) {
                return Err(format!("mtg spec: sealed.deck_choice: {path} has sha256 {}, not the spec's {}", s.sha_hex(), scorer::hex(&h)));
            }
            // every card a pool can hold, and the basics, must be in its table (a candidate is never unscorable)
            use super::hidden_decks::DeckPrior;
            let support = super::hidden_decks::SealedPrior::new(Collation::Arena, collation::BOOSTERS, Settings::default());
            if let Some(&d) = support.support().iter().find(|&&d| !s.has(d)) {
                return Err(format!("mtg spec: sealed.deck_choice: {path}: its card table lacks {} (a card of the set's pools)", db().def(d).name));
            }
            c.by = ChoiceBy::Evaluator(EvalChoice { scorer: s, temperature: temperature.unwrap_or(0.0) });
        } else if c.pair_floor.0 > 0.0 {
            return Err("mtg spec: sealed.deck_choice.pair_floor is the deck choice by an evaluator's (\"by\": \"evaluator\", ENGINE.md 282)".into());
        } else if c.pool_colors != [None, None] {
            return Err("mtg spec: sealed.deck_choice.pool_colors is the deck choice by an evaluator's (\"by\": \"evaluator\", ENGINE.md 288)".into());
        } else if c.card_floor.is_some() {
            return Err("mtg spec: sealed.deck_choice.card_floor is the deck choice by an evaluator's (\"by\": \"evaluator\", ENGINE.md 285)".into());
        } else if c.pair_balance.is_some() {
            return Err("mtg spec: sealed.deck_choice.pair_balance is the deck choice by an evaluator's (\"by\": \"evaluator\", ENGINE.md 295)".into());
        } else if path.is_some() || sha.is_some() || temperature.is_some() {
            return Err("mtg spec: sealed.deck_choice: evaluator, evaluator_sha and temperature are the deck choice by an evaluator's (\"by\": \"evaluator\")".into());
        }
        if c.pool_colors != [None, None] && c.evaluator().is_some_and(|e| e.temperature > 0.0) {
            return Err("mtg spec: sealed.deck_choice.pool_colors needs temperature 0: the pool's colours are the evaluator's best candidate's (ENGINE.md 288)".into());
        }
        if c.pair_balance.is_some() && c.pair_floor.0 > 0.0 {
            return Err("mtg spec: sealed.deck_choice.pair_balance replaces the colour floor: pair_floor must be 0 with it (ENGINE.md 295)".into());
        }
        if c.pair_balance.is_some() && c.pool_colors != [None, None] {
            return Err("mtg spec: sealed.deck_choice.pair_balance and pool_colors both deal a seat's pools: one or the other (ENGINE.md 295)".into());
        }
        if let Some(p) = (0..2).find(|&p| c.pool_colors[p].is_some() && !c.seats[p]) {
            return Err(format!("mtg spec: sealed.deck_choice.pool_colors: seat {p} does not choose its deck (seats)"));
        }
        Ok(c)
    }

    /// The object as JSON (what `parse` reads back to an equal spec): the value choice's keys as before (`seats`
    /// only when not both); by an evaluator its file, its sha256 and the temperature.
    pub fn to_json(&self) -> Value {
        let mut o = json!({"k": self.k, "explore": self.explore.0});
        if let ChoiceBy::Evaluator(e) = &self.by {
            o["by"] = json!("evaluator");
            o["evaluator"] = json!(e.scorer.path);
            o["evaluator_sha"] = json!(e.scorer.sha_hex());
            o["temperature"] = json!(e.temperature);
        }
        if self.seats != [true, true] {
            o["seats"] = json!((0..2).filter(|&p| self.seats[p]).collect::<Vec<_>>());
        }
        if self.pair_floor.0 > 0.0 {
            o["pair_floor"] = json!(self.pair_floor.0);
        }
        if let Some(f) = &self.card_floor {
            o["card_floor"] = f.to_json();
        }
        if self.pool_colors != [None, None] {
            o["pool_colors"] = json!(self.pool_colors.map(|c| c.map(|c| c.text())));
        }
        if let Some(n) = self.pair_balance {
            o["pair_balance"] = json!({"max_pools": n});
        }
        o
    }

    /// How choosing seat `p` of the game whose pools come from `seed` picks its deck, its candidates' main colours
    /// `colors` (candidate order) and its pool `pool`: the explore pick (107.2), else - by an evaluator with a colour
    /// floor - a pair seat's colours ([`pair_pick`], ENGINE.md 282), else - with a card floor - a card seat's target
    /// ([`card_pick`], ENGINE.md 285), else the choice. Each draw has its own generator and comes after the ones before
    /// it, so the explore and pair seats are the same with or without a card floor.
    /// A seat whose pools are drawn for their colours (`pool_colors`, ENGINE.md 288) always plays the choice.
    pub fn pick(&self, seed: u64, p: u8, colors: &[u8], pool: &[DefId]) -> SeatPick {
        if self.pool_colors[p as usize].is_some() {
            return SeatPick::Choose;
        }
        if let Some(j) = explore_pick(seed, p, self.explore.0, self.k) {
            return SeatPick::Explore(j);
        }
        if self.evaluator().is_none() {
            return SeatPick::Choose;
        }
        if let Some(m) = pair_pick(seed, p, self.pair_floor.0, colors) {
            return SeatPick::Pair(m);
        }
        match self.card_floor.as_ref().and_then(|f| card_pick(seed, p, f, pool)) {
            Some(c) => SeatPick::Card(c),
            None => SeatPick::Choose,
        }
    }

    /// The deck choice by an evaluator, if this is one.
    pub fn evaluator(&self) -> Option<&EvalChoice> {
        match &self.by {
            ChoiceBy::Evaluator(e) => Some(e),
            ChoiceBy::Value => None,
        }
    }
}

/// A build as JSON (names; colours as letters).
pub fn build_json(db: &CardDb, b: &Build) -> Value {
    json!({
        "deck": names(db, &b.deck), "sideboard": names(db, &b.sideboard),
        "colors": builder::letters(b.colors), "splash": builder::letters(b.splash),
        "lands": b.lands, "splash_spells": b.splash_spells, "tilt": b.tilt_milli as f64 / 1000.0,
        "spells": b.deck.iter().filter(|&&id| !db.def(id).is(types::LAND)).count(),
    })
}

/// Seat `p` of a game as JSON (`sealed_seats` in Python).
pub fn seat_json(db: &CardDb, seat: &Seat, info: &SeatInfo) -> Value {
    let mut v = json!({
        "deck": names(db, &seat.deck), "sideboard": names(db, &seat.sideboard), "pool": names(db, &info.pool),
        "pool_seed": info.pool_seed, "mode": info.mode.name(),
    });
    if let Some(b) = &info.build {
        v["build"] = build_json(db, b);
    }
    v
}

/// A generated pool as JSON: each booster's [slot, name] pairs, the promo, the nonbasic cards
/// (the Python binding's `sealed_pool`; the reference comparison, `tests/test_sealed_rust.py`).
pub fn pool_json(seed: u64, collation: &str, boosters: usize, prerelease_promo: bool, paradox_haze: bool) -> Result<String, String> {
    let c = Collation::parse(collation)?;
    let p = collation::generate(seed, c, Options { boosters, prerelease_promo, paradox_haze })?;
    let b: Vec<Vec<[&str; 2]>> = p.boosters.iter().map(|b| b.iter().map(|&(s, n)| [s.name(), n]).collect()).collect();
    Ok(json!({"seed": seed, "collation": c.name(), "boosters": b, "promo": p.promo, "cards": p.cards()}).to_string())
}

/// The builder on a pool of names with a seed and settings (JSON object or empty), as JSON (the
/// Python binding's `sealed_build`).
pub fn build_names_json(pool: &[String], seed: u64, settings: &str) -> Result<String, String> {
    let db = db();
    let s = if settings.trim().is_empty() { Settings::default() } else {
        Settings::parse(&serde_json::from_str::<Value>(settings).map_err(|e| format!("sealed builder: {e}"))?)?
    };
    let ids = card_ids(db, pool)?;
    let b = builder::build(db, &ids, &s, &mut Rng::new(seed));
    Ok(build_json(db, &b).to_string())
}

/// A deck-choice spec's candidates of a game (ENGINE.md 107.2) as JSON (the Python binding's
/// `sealed_candidates`): per seat `{"pool_seed", "explore": j or null, "candidates": [build JSON, ...]}`
/// (null for a given deck).
pub fn candidates_json(spec: &str, seed: u64) -> Result<String, String> {
    let sp = super::MtgSpec::parse(spec)?;
    let s = sp.sealed.as_deref().ok_or("sealed_candidates: not a sealed spec")?;
    let c = s.deck_choice.as_ref().ok_or("sealed_candidates: not a deck-choice spec (sealed.deck_choice)")?;
    let seed = sp.sealed_seed(seed);
    let db = db();
    let mut out = Vec::new();
    for p in 0..2u8 {
        out.push(match s.seat_draw(seed, p)? {
            None => Value::Null,
            Some(SeatDraw { builds: mut v, pool_seed: ps, pool, pick, balance }) => {
                let colors: Vec<u8> = v.iter().map(|b| b.colors).collect();
                let k = v.len();
                // (ENGINE.md 285: a card seat's forced builds are its candidates K..)
                if let SeatPick::Card(card) = pick {
                    v.extend(s.forced_candidates(seed, p, &pool, card));
                }
                let explore = match pick {
                    SeatPick::Explore(j) => Some(j),
                    _ => None,
                };
                let mut x = json!({
                    "pool_seed": ps, "explore": explore,
                    "candidates": v.iter().map(|b| build_json(db, b)).collect::<Vec<_>>(),
                });
                // (ENGINE.md 112: the evaluator's scores of every candidate, and its choice unless the seat explores;
                // ENGINE.md 282: with a colour floor, "pair" - a pair seat's main colours (its choice among them), else null;
                // ENGINE.md 285: with a card floor, "card" - a card seat's target (its choice among the decks holding it,
                // the forced builds included: "forced" of them after the K candidates), else null)
                if let Some(e) = c.evaluator() {
                    let decks: Vec<&[DefId]> = v.iter().map(|b| &b.deck[..]).collect();
                    let (j, scores) = match pick {
                        SeatPick::Pair(m) => e.choose_among(&decks, |j| colors[j] == m, seed, p)?,
                        SeatPick::Card(card) => e.choose_card(&decks, k, card, seed, p)?,
                        _ => e.choose(&decks, seed, p)?,
                    };
                    x["scores"] = json!(scores);
                    x["chosen"] = if explore.is_none() { json!(j) } else { Value::Null };
                    x["evaluator_sha"] = json!(e.scorer.sha_hex());
                    if c.pair_floor.0 > 0.0 {
                        x["pair"] = match pick {
                            SeatPick::Pair(m) => json!(builder::letters(m)),
                            _ => Value::Null,
                        };
                    }
                    if c.card_floor.is_some() {
                        x["card"] = match pick {
                            SeatPick::Card(card) => json!(db.def(card).name),
                            _ => Value::Null,
                        };
                        x["forced"] = json!(v.len() - k);
                    }
                    // (ENGINE.md 295: with balanced pairs, "balanced" - a balanced seat's pair, the pools dealt after the
                    // first and whether it was capped (its "candidates" and "pool_seed" those of the pool it plays), else null)
                    if c.pair_balance.is_some() {
                        x["balanced"] = match balance {
                            Some(b) => json!({"pair": builder::letters(b.pair), "redraws": b.redraws, "capped": b.capped}),
                            None => Value::Null,
                        };
                    }
                }
                x
            }
        });
    }
    Ok(Value::Array(out).to_string())
}

/// The scores of decks (a JSON list of lists of card names) by the exported evaluator at `path` (ENGINE.md 112;
/// the Python binding's `sealed_scores`, the check against the torch model), as JSON.
pub fn scores_json(path: &str, decks: &str) -> Result<String, String> {
    let db = db();
    let s = scorer::load(path, db)?;
    let decks: Vec<Vec<String>> = serde_json::from_str(decks).map_err(|e| format!("sealed_scores: decks: {e}"))?;
    let mut out = Vec::with_capacity(decks.len());
    for d in &decks {
        let ids = d.iter().map(|n| db.expect_id(n)).collect::<Result<Vec<DefId>, String>>()?;
        out.push(s.score(&ids)?);
    }
    Ok(json!(out).to_string())
}

/// What the engine reads of the exported evaluator at `path` (the binding's `sealed_scorer_info`), as JSON.
pub fn scorer_info_json(path: &str) -> Result<String, String> {
    let s = scorer::load(path, db())?;
    let base = |b: scorer::Base| match b {
        scorer::Base::Linear => json!({"kind": "linear"}),
        scorer::Base::Set { d, k, hidden } => json!({"kind": "set", "d": d, "k": k, "hidden": hidden}),
    };
    let model = match s.kind {
        scorer::Kind::Linear => base(scorer::Base::Linear),
        scorer::Kind::Set { d, k, hidden } => base(scorer::Base::Set { d, k, hidden }),
        scorer::Kind::Pair { base: b, dim } => json!({"kind": "pair", "base": base(b), "dim": dim}),
    };
    Ok(json!({"path": s.path, "sha256": s.sha_hex(), "kind": model["kind"], "model": model, "members": s.members(), "cards": s.cards(),
              "field_decks": s.field_decks()}).to_string())
}

/// The seats of an `mtg` spec's game (a sealed spec) as JSON (the Python binding's
/// `sealed_seats`).
pub fn seats_json(spec: &str, seed: u64) -> Result<String, String> {
    let sp = super::MtgSpec::parse(spec)?;
    let s = sp.sealed.as_deref().ok_or("sealed_seats: not a sealed spec")?;
    let seed = sp.sealed_seed(seed);
    let db = db();
    let mut out = Vec::new();
    for p in 0..2 {
        let (seat, info) = s.seat(seed, p)?;
        out.push(seat_json(db, &seat, &info));
    }
    Ok(Value::Array(out).to_string())
}

/// Each name's definition in the EoE table, or why it has none (`{"name": id | "error"}`; the
/// 17lands yardstick's mapping, `mtgz.sealed.yardstick`).
pub fn lookup_json(names: &[String]) -> String {
    let db = db();
    let m: serde_json::Map<String, Value> =
        names.iter().map(|n| (n.clone(), match card_id(db, n) { Ok(id) => json!(id), Err(e) => json!(e) })).collect();
    Value::Object(m).to_string()
}

/// A shared spec (cheap clones of `MtgSpec`).
pub type Shared = Arc<SealedSpec>;
