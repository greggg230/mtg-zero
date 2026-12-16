"""A colour-pair specialist's self-play (docs/ENGINE.md 288): the run setting `league_pool_colors` ("WG", "!WG"; '' =
off) draws the pools of the LEARNER's seat of every league game (zero-core docs/az.md 14) until the deck evaluator's own
best build has exactly those main colours, and plays it. The league opponent keeps its own pool and the spec's normal
deck choice, floors included.

zero-core's `league_specs` hook (its docs/az.md 14.8) asks `league_spec` for the spec of the games whose learner sits in
`seat`: the phase's spec with the engine's `sealed.deck_choice.pool_colors` at that seat. With `selfplay_league` 1 and a
frozen opponent (`selfplay_league_fixed`) the network trains on that pair's decks alone, against the whole field. The
setting without a league would do nothing, so it is refused (`check`, asked through `rolling.selfplay_spec`).

Kept light (no torch / numpy): `json` only.
"""
import json

SETTINGS = {'league_pool_colors': ''}


def pool_colors_spec(spec, colors, seat):
    """`spec` (JSON) with seat `seat`'s pools drawn for `colors` (the engine checks them); the other seat's as given."""
    sp = json.loads(spec)
    dc = (sp.get('sealed') or {}).get('deck_choice')
    if not isinstance(dc, dict) or dc.get('by') != 'evaluator':
        raise ValueError('pools drawn for their colours need a sealed spec whose decks an evaluator chooses '
                         '("deck_choice": {"by": "evaluator", ...}; docs/ENGINE.md 288)')
    per = list(dc.get('pool_colors') or [None, None])
    per[seat] = colors
    dc['pool_colors'] = per
    return json.dumps(sp)


def check(cfg):
    """Refuses `league_pool_colors` in a run whose every game would ignore it (no league)."""
    if cfg.get('league_pool_colors') and not float(cfg.get('selfplay_league') or 0) > 0:
        raise ValueError('league_pool_colors is the learner\'s seat\'s of league games: it needs selfplay_league > 0 '
                         '(docs/ENGINE.md 288)')


def league_spec(R, spec, seat):
    """zero-core's `league_specs` hook (module docs): None without the setting."""
    c = R.cfg.get('league_pool_colors') or ''
    return pool_colors_spec(spec, c, seat) if c else None
