"""zero.games (game types of `mtgz._engine`, seats, external players, the driver wrapper) for
MTG Zero. MTG has no external player: its yardsticks are the built-in Rust bots `heuristic` and
`random` (engine/src/az/bots.rs).

Seats (one per player of a game), as strings in run settings:
  * 'nn' / an `NNSeat` dict  - a network seat (search settings, evaluator key)
  * 'random', 'heuristic'    - the built-in Rust bots
"""
from zero.games import *  # noqa: F401,F403
from zero.games import EXTERNALS, LeafBatch, MAX_SEATS, engine, external, register_external  # noqa: F401

def history_segments(name):
    """The tail segments of game `name`'s game history (docs/ENGINE.md 285; none in an older layout)."""
    import mtgz.az as P
    lay = {'mtg': P.LAYOUT_V9, 'mtg_eoe': P.LAYOUT_EOE7}.get(name)
    return [i for i, s in enumerate(lay['segments']) if s['name'].startswith('history')] if lay else []


def _widths(name):
    import mtgz.az as P
    return [s['width'] for s in {'mtg': P.LAYOUT_V9, 'mtg_eoe': P.LAYOUT_EOE7}[name]['segments']]


def row(g, viewer, history=True):
    """`viewer`'s whole row of game `g` as one flat float64 array (docs/ENGINE.md 125): the head (`encode_row`'s, layout
    v7; a game without tail segments: `encode`), each tail token's segment, slot and floats, then the pointer
    overrides of its options. Equal rows, equal arrays: the hidden-information checks compare worlds by it (`encode`
    refuses a row with a tail token: zero-core R1). `history=False` leaves the game history's tokens out (a described
    position has no past: `mtgz.az.build`, docs/ENGINE.md 285)."""
    import numpy as np
    try:
        x, t = g.encode_row(viewer)
    except AttributeError:
        return np.asarray(g.encode(viewer), np.float64)
    parts = [np.asarray(x, np.float64), [-1e9]]
    seg, slot, val = np.asarray(t['t_seg']), np.asarray(t['t_slot']), np.asarray(t['t_val'], np.float64)
    if not history:
        hs = history_segments(g.name)
        if hs:
            w = np.asarray(_widths(g.name))[seg]
            at = np.concatenate([[0], np.cumsum(w)])
            keep = ~np.isin(seg, hs)
            val = np.concatenate([val[at[i]:at[i + 1]] for i in np.flatnonzero(keep)] or [np.zeros(0)])
            seg, slot = seg[keep], slot[keep]
    parts += [seg.astype(np.float64), slot.astype(np.float64), val, [-2e9]]
    if g.to_move is not None and g.to_move == viewer:
        o, k = g.option_overrides(viewer)
        parts += [np.asarray(o, np.float64), np.asarray(k, np.float64)]
    return np.concatenate([np.asarray(p, np.float64) for p in parts])
