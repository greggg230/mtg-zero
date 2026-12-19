//! The zero-core game `mtg_eoe` (ENGINE.md 105): Edge of Eternities sealed, the `mtg` game on the
//! EoE card table under a name of its own. Its network reads the EoE identity space
//! (`identity::Space::Eoe`: the set's cards and tokens in set order), not the cube's, so it is a
//! separate game for zero-core: the game package gives it its own token layout (named `eoe`,
//! `mtgz/az/layout_eoe.json`) and the encoding guard refuses a cube or Delver network (game
//! `mtg`) on its encodings and an EoE network on `mtg`'s. Everything else is `MtgAz`'s: the
//! rules, the match, the encoding (the same v6 floats, the identities read from the EoE table),
//! the auxiliary targets, the bots.
//!
//! Its spec is an `mtg` spec with the `"sealed"` key (ENGINE.md 101.3): a spec on another card
//! table is refused, as `mtg` refuses a sealed spec (`MtgSpec::check_game`).
//!
//! **Layouts** (ENGINE.md 286): `mtg_eoe` is the EoE layout 7, layout 6's head plus the game history's three
//! tail-only gated segments (`history_encode`); `mtg_eoe_v6` is layout 6, the game `mtg_eoe` was before (zero-core's
//! game alias: what names `mtg_eoe` without a `game_layout` is `mtg_eoe_v6`). A layout 6 network widens onto layout 7
//! bit for bit (`tools/fork_run.py <checkpoint> <new run> --game mtg_eoe`). One type, `MtgEoeAzL<H>`: `H` the history.
//!
//! With the game log on (`game_log::set`, ENGINE.md 107.1) each live game carries its record: a
//! search's worlds drop it (`determinize`, `determinize_with`), the live game writes it at the step
//! that ends it. Nothing else of the game reads it.
use std::sync::Arc;

use zero_search::game::{Belief, Bot, SearchGame, MAX_SEATS};
use zero_search::rng::Rng;
use zero_search::tail::{TailBuf, TailSeg};

use super::{game_log, tail_encode, MtgAz, MtgSpec};

/// The game `mtg_eoe`: the EoE layout 7 (ENGINE.md 286).
pub type MtgEoeAz = MtgEoeAzL<true>;
/// The game `mtg_eoe_v6`: layout 6, `mtg_eoe` before the history (ENGINE.md 286).
pub type MtgEoeV6Az = MtgEoeAzL<false>;

/// The name of the EoE layout 7's game, and of layout 6's.
pub const NAME: &str = "mtg_eoe";
pub const NAME_V6: &str = "mtg_eoe_v6";

/// An `mtg` game on the EoE table, as the zero-core game `mtg_eoe`; with the game log on, the live
/// game's record (ENGINE.md 107.1) and whether this is the live game (a game `new_game` made: its clones
/// are not, ENGINE.md 107.3 - only the live game writes its trace and its line).
pub struct MtgEoeAzL<const H: bool>(pub MtgAz, Option<Arc<game_log::Record>>, bool);

impl<const H: bool> Clone for MtgEoeAzL<H> {
    /// A clone carries the record (a world drops it, marking its seat's search) but is never the live game.
    fn clone(&self) -> Self {
        Self(self.0.clone(), self.1.clone(), false)
    }
}

impl<const H: bool> MtgEoeAzL<H> {
    /// Does this game carry a game-log record (a live game while the log is on, ENGINE.md 107.1)?
    pub fn logging(&self) -> bool {
        self.1.is_some()
    }

    /// A world of the game: the record dropped, `viewer`'s search marked.
    fn world(&mut self, viewer: usize) {
        if let Some(r) = self.1.take() {
            r.searched(viewer);
        }
    }
}

/// One of `MtgAz`'s bots playing `mtg_eoe` (the same game underneath).
struct EoeBot(Box<dyn Bot<MtgAz>>);

impl<const H: bool> Bot<MtgEoeAzL<H>> for EoeBot {
    fn choose(&mut self, g: &MtgEoeAzL<H>, legal: &[u16]) -> u16 {
        self.0.choose(&g.0, legal)
    }
}

impl<const H: bool> SearchGame for MtgEoeAzL<H> {
    type Spec = MtgSpec;
    const NAME: &'static str = if H { NAME } else { NAME_V6 };
    const NUM_ACTIONS: usize = <MtgAz as SearchGame>::NUM_ACTIONS;
    // (Layout v6: the EoE table's mana can't fill layout v7's block,
    // ENGINE.md 124.2.)
    const NUM_FEATURES: usize = super::encode::NUM_FEATURES_V6;
    const MIN_PLAYERS: usize = <MtgAz as SearchGame>::MIN_PLAYERS;
    const MAX_PLAYERS: usize = <MtgAz as SearchGame>::MAX_PLAYERS;
    const ROOT_VIEW_ONLY: bool = <MtgAz as SearchGame>::ROOT_VIEW_ONLY; // (docs/ENGINE.md 293)
    const AUX: &'static [(&'static str, usize)] = <MtgAz as SearchGame>::AUX;
    // (The EoE layout 7: the history's tail segments, ENGINE.md 286; layout 6 has none.)
    const TAILS: &'static [TailSeg] = if H { &tail_encode::TAILS_EOE7 } else { &[] };
    // (the history's prefix segments, zero-core docs/az.md 88: history_links, history, history_items, history_relations)
    const PREFIX_SEGS: &'static [u16] = if H { &[super::encode::EOE_HISTORY, super::encode::EOE_HISTORY + 1, super::encode::EOE_HISTORY + 2, super::encode::EOE_HISTORY + 3] } else { &[] };
    const MAX_ROW_TOKENS: usize = if H { tail_encode::MAX_ROW_TOKENS_HISTORY } else { usize::MAX };
    const HEAD_TOKENS: usize = if H { tail_encode::HEAD_TOKENS } else { 0 };

    fn parse_spec(json: &str) -> Result<MtgSpec, String> {
        let s = MtgSpec::parse(json)?;
        s.check_game(Self::NAME)?;
        // Layout v6 (this game's) can't encode `super::needs_layout_v7`'s cards (a pool's mana of a
        // chosen creature type: Cavern of Souls, ENGINE.md 124.2; a card name chosen as a permanent
        // enters: Disruptor Flute, ENGINE.md 123; layout v7, the `mtg` game, does: 125): a table holding
        // any is refused (the EoE table holds none).
        let db = s.db();
        if let Some(e) = (0..db.num_cards()).find_map(|d| super::needs_layout_v7(db.def(d as crate::ids::DefId))) {
            return Err(format!("mtg_eoe spec: its card table: {e}; mtg_eoe is layout v6"));
        }
        Ok(s)
    }

    fn new_game(spec: &MtgSpec, players: usize, seed: u64) -> Result<Self, String> {
        let g = <MtgAz as SearchGame>::new_game(spec, players, seed)?;
        // (the record of the game log, ENGINE.md 107.1: None while it is off; the match seed as `new_game`'s)
        Ok(Self(g, game_log::Record::start(spec, spec.seed.unwrap_or(seed)), true))
    }

    fn num_players(&self) -> usize {
        self.0.num_players()
    }

    fn to_move(&self) -> Option<usize> {
        self.0.to_move()
    }

    fn aborted(&self) -> bool {
        self.0.aborted()
    }

    fn legal_actions(&self, out: &mut Vec<u16>) {
        self.0.legal_actions(out)
    }

    fn step(&mut self, a: u16, chance: &mut Vec<u64>) -> Result<(), String> {
        // (the game log, ENGINE.md 107.1, 107.3: the live game's trace of every step, its line at the step that ends it)
        let live = self.1.as_ref().filter(|_| self.2).cloned();
        let before = live.as_ref().map(|r| r.before(&self.0, a));
        let k0 = chance.len();
        self.0.step(a, chance)?;
        if let (Some(r), Some(b)) = (live, before) {
            r.after(&self.0, a, b, &chance[k0..]);
            if self.0.to_move().is_none() || self.0.aborted() {
                r.finish(&self.0);
                self.1 = None;
            }
        }
        Ok(())
    }

    fn force_chance(&mut self, forced: &[u64]) {
        self.0.force_chance(forced)
    }

    fn result(&self) -> [f32; MAX_SEATS] {
        self.0.result()
    }

    fn margin(&self, seat: usize) -> f32 {
        self.0.margin(seat)
    }

    fn score(&self, seat: usize) -> f32 {
        self.0.score(seat)
    }

    fn determinize(&mut self, viewer: usize, rng: &mut Rng) {
        self.world(viewer);
        self.0.determinize(viewer, rng)
    }

    /// Layout 6: `MtgAz`'s; the EoE layout 7: the head of `encode_row` (zero-core R1: a loud failure on a row with
    /// tail tokens).
    fn encode(&self, viewer: usize, out: &mut [f32]) {
        if H {
            let mut t = TailBuf::new(&tail_encode::TAILS_EOE7);
            self.0.encode_row_eoe7(viewer, out, &mut t);
            assert!(t.is_empty(), "a head-only encoding of an EoE layout 7 row with {} tail tokens (use encode_row; zero-core R1, ENGINE.md 286)", t.len());
        } else {
            self.0.encode(viewer, out)
        }
    }

    fn encode_row(&self, viewer: usize, head: &mut [f32], tail: &mut TailBuf) {
        if H {
            self.0.encode_row_eoe7(viewer, head, tail);
        } else {
            self.0.encode(viewer, head)
        }
    }

    fn rounds(&self) -> u32 {
        self.0.rounds()
    }

    fn minor_decision(&self) -> bool {
        self.0.minor_decision()
    }

    fn export_state(&self) -> String {
        self.0.export_state()
    }

    fn active_seat(&self) -> Option<usize> {
        self.0.active_seat()
    }

    fn record_setup(&self) -> String {
        self.0.record_setup()
    }

    /// The pending decision's class, `MtgAz`'s (`1 + DecisionKind`, ENGINE.md 149; the mulligan's keep / mulligan
    /// decision 2): read by zero-core's kind branches and `value_q_tags` (ENGINE.md 291). EoE has no `ANSWERS`, so its
    /// search trees never read it (`tree::tag_of` is 0): forwarding it changes no search.
    fn decision_tag(&self) -> u16 {
        self.0.decision_tag()
    }

    /// `MtgAz`'s `branch_alt_ok` (ENGINE.md 233): which options are real alternatives for a one-deviation branch (not
    /// a second copy of the same card, not a mana detail).
    fn branch_alt_ok(&self, played: u16, alt: u16) -> bool {
        self.0.branch_alt_ok(played, alt)
    }

    fn libm_replay(spec: &MtgSpec) -> Option<String> {
        spec.libm_replay()
    }

    fn bot_names() -> &'static [&'static str] {
        <MtgAz as SearchGame>::bot_names()
    }

    fn make_bot(spec: &MtgSpec, name: &str, seed: u64) -> Option<Box<dyn Bot<Self>>> {
        <MtgAz as SearchGame>::make_bot(spec, name, seed).map(|b| Box::new(EoeBot(b)) as Box<dyn Bot<Self>>)
    }

    fn aux_target(&self, viewer: usize, out: &mut [f32]) {
        self.0.aux_target(viewer, out)
    }

    fn determinize_with(&mut self, viewer: usize, rng: &mut Rng, belief: &Belief) {
        self.world(viewer);
        self.0.determinize_with(viewer, rng, belief)
    }

    fn value_choice(&self) -> bool {
        self.0.value_choice()
    }

    fn teacher_policy(&self, legal: &[u16], out: &mut Vec<f32>) -> bool {
        self.0.teacher_policy(legal, out)
    }
}
