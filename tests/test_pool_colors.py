"""Pools drawn for a colour pair (docs/ENGINE.md 288): `sealed.deck_choice.pool_colors` through the bindings and the game
log, the evaluation spec, and a specialist run's side - the setting `league_pool_colors`, its `league_specs` hook for the
learner's seat and its refusals."""
import json
import os

import pytest

import mtgz.az as A
from mtgz import _engine as E
from mtgz.az import evaldecks as ED
from mtgz.az import games as G
from mtgz.az.infer import drive
from mtgz.sealed import engine as SE
from mtgz.sealed import games as GL
from mtgz.sealed import rolling as RO
from mtgz.sealed import specialist as SP

FIXTURES = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), 'engine', 'tests', 'data')
JS = os.path.join(FIXTURES, 'scorer_set.json').replace(os.sep, '/')


def choice_spec(k=6, explore=0.25, **dc):
    return json.dumps({'sealed': {'set': 'eoe', 'collation': 'paper', 'best_share': 0.5,
                                  'deck_choice': dict({'k': k, 'explore': explore, 'by': 'evaluator', 'evaluator': JS}, **dc)},
                       'max_turns': 20})


class FakeRun:
    def __init__(self, **cfg):
        self.cfg = cfg
        self.run = 'r'


def best_colours(spec, seed, p):
    c = SE.candidates(spec, seed)[p]
    return c['candidates'][c['chosen']]['colors']


def common_and_rare(n=60):
    """Two pairs the test evaluator picks: the most common and one that few pools give."""
    count = {}
    for seed in range(n):
        c = best_colours(choice_spec(explore=0.0), seed, 0)
        count[c] = count.get(c, 0) + 1
    two = sorted((k for k in count if len(k) == 2), key=lambda k: (count[k], k))
    return two[-1], two[0]


def test_a_seats_pool_is_drawn_for_its_colours_and_the_game_log_checks(tmp_path):
    for colours in common_and_rare():
        on, off = choice_spec(pair_floor=0.2, pool_colors=[None, colours]), choice_spec(pair_floor=0.2)
        for seed in range(12):
            x, y = SE.candidates(on, seed), SE.candidates(off, seed)
            assert x[0] == y[0], 'the other seat as without the key'
            assert x[1]['explore'] is None and not x[1].get('pair')
            assert x[1]['candidates'][x[1]['chosen']]['colors'] == colours
        bot = G.seat_dict('heuristic')
        E.game_log(str(tmp_path / colours / 'games' / 'games-1.jsonl'))
        try:
            drv = G.Driver('mtg_eoe', [[bot, bot]] * 8, spec=on, concurrency=4, seed=3, threads=2, record=False)
            drive(drv, {})
            drv.take_results()
        finally:
            E.game_log(None)
        specs, games = GL.load(str(tmp_path / colours))
        assert next(iter(specs.values()))['sealed']['deck_choice']['pool_colors'] == [None, colours]
        assert len(games) == 8 and all(g['seats'][1]['mode'] == 'chosen' for g in games)
        assert GL.check(specs, games)['mismatch'] == []


def test_the_evaluation_spec_drops_the_key():
    on, off = choice_spec(pool_colors=['WG', None]), choice_spec()
    assert json.loads(ED.eval_spec(on)) == json.loads(ED.eval_spec(off))


def test_the_learners_seat_of_the_league():
    spec = choice_spec(pair_floor=0.3)
    assert A.PACKAGE.settings['league_pool_colors'] == '' and A.SETTING_CLASSES['league_pool_colors'] == 'python_only'
    hook = A.PACKAGE.league_spec_fn('mtg_eoe')
    assert hook is SP.league_spec
    assert hook(FakeRun(), spec, 0) is None and hook(FakeRun(league_pool_colors=''), spec, 1) is None
    for seat in (0, 1):
        got = json.loads(hook(FakeRun(league_pool_colors='WG'), spec, seat))
        want = json.loads(spec)
        want['sealed']['deck_choice']['pool_colors'] = ['WG' if p == seat else None for p in (0, 1)]
        assert got == want
        SE.candidates(json.dumps(got), 1)                       # (the engine takes it)
    with pytest.raises(ValueError, match='evaluator'):
        hook(FakeRun(league_pool_colors='WG'), A.SPEC_EOE, 0)
    # without a league no game would read it: refused, not ignored
    with pytest.raises(ValueError, match='selfplay_league'):
        RO.selfplay_spec(FakeRun(spec=spec, evaluator_every=0, league_pool_colors='WG', selfplay_league=0.0), 1)
    assert RO.selfplay_spec(FakeRun(spec=spec, evaluator_every=0, league_pool_colors='WG', selfplay_league=1.0), 1) is None
