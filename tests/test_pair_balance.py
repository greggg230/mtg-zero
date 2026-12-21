"""Balanced colour pairs (docs/ENGINE.md 295): `sealed.deck_choice.pair_balance` through the bindings and the game log
(mode 'balanced' with the pair, redraws and capped, rebuilt by `games.check`), the readers of seat modes (the deck
evaluator's MODES, the card floor's coverage counts) and the evaluation spec."""
import json
import os

from mtgz import _engine as E
from mtgz.az import evaldecks as ED
from mtgz.az import games as G
from mtgz.az.infer import drive
from mtgz.sealed import cardfloor as CF
from mtgz.sealed import engine as SE
from mtgz.sealed import evaluator as EV
from mtgz.sealed import games as GL

FIXTURES = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), 'engine', 'tests', 'data')
JS = os.path.join(FIXTURES, 'scorer_set.json').replace(os.sep, '/')
PAIRS = {'WU', 'WB', 'UB', 'WR', 'UR', 'BR', 'WG', 'UG', 'BG', 'RG'}


def choice_spec(k=6, explore=0.25, **dc):
    return json.dumps({'sealed': {'set': 'eoe', 'collation': 'paper', 'best_share': 0.5,
                                  'deck_choice': dict({'k': k, 'explore': explore, 'by': 'evaluator', 'evaluator': JS}, **dc)},
                       'max_turns': 20})


def test_the_candidates_name_a_balanced_seats_deal():
    on, off = choice_spec(pair_balance={'max_pools': 300}), choice_spec()
    n = 0
    for seed in range(20):
        x, y = SE.candidates(on, seed), SE.candidates(off, seed)
        for p in (0, 1):
            assert 'balanced' not in y[p], 'no key without balanced pairs'
            assert x[p]['explore'] == y[p]['explore']
            b = x[p]['balanced']
            if x[p]['explore'] is not None:
                assert b is None
                continue
            n += 1
            assert b['pair'] in PAIRS and isinstance(b['redraws'], int) and isinstance(b['capped'], bool)
            if not b['capped']:
                assert x[p]['candidates'][x[p]['chosen']]['colors'] == b['pair']
            if b['redraws'] == 0 and not b['capped']:
                assert x[p]['pool_seed'] == y[p]['pool_seed'] and x[p]['chosen'] == y[p]['chosen']
    assert n > 15


def test_the_game_log_checks_balanced_seats(tmp_path):
    spec = choice_spec(pair_balance={'max_pools': 200}, card_floor={'share': 0.3})
    bot = G.seat_dict('heuristic')
    E.game_log(str(tmp_path / 'games' / 'games-1.jsonl'))
    try:
        drv = G.Driver('mtg_eoe', [[bot, bot]] * 10, spec=spec, concurrency=4, seed=3, threads=2, record=False)
        drive(drv, {})
        drv.take_results()
    finally:
        E.game_log(None)
    specs, games = GL.load(str(tmp_path))
    assert next(iter(specs.values()))['sealed']['deck_choice']['pair_balance'] == {'max_pools': 200}
    seats = [s for g in games for s in g['seats']]
    bal = [s for s in seats if s['mode'] == 'balanced']
    assert bal and all(s['pair'] in PAIRS and 'redraws' in s and 'capped' in s for s in bal)
    assert all('redraws' not in s for s in seats if s['mode'] != 'balanced')
    assert all(s['mode'] != 'chosen' for s in seats), 'every choosing seat is balanced'
    assert GL.check(specs, games)['mismatch'] == []
    # a logged seat whose deal differs is found
    g = next(g for g in games if any(s['mode'] == 'balanced' for s in g['seats']))
    p = next(p for p in (0, 1) if g['seats'][p]['mode'] == 'balanced')
    g['seats'][p]['redraws'] += 1
    assert (g['file'], g['seed'], p, 'balanced') in GL.check(specs, games)['mismatch']
    g['seats'][p]['redraws'] -= 1
    g['seats'][p]['mode'] = 'chosen'
    assert (g['file'], g['seed'], p, 'mode') in GL.check(specs, games)['mismatch']
    g['seats'][p]['mode'] = 'balanced'
    # the readers of seat modes: the evaluator's mode index, the card floor's coverage counts (every built seat)
    assert EV.MODES.index('balanced') == len(EV.MODES) - 1 and EV.MODES[:6] == ('best', 'explore', 'chosen', 'given', 'pair', 'card')
    counts, info = CF.counts_of(games, specs)
    assert info['modes'].get('balanced') == len(bal) and info['seats'] == len(seats)


def test_the_evaluation_spec_drops_the_key():
    on, off = choice_spec(pair_balance=True), choice_spec()
    assert json.loads(ED.eval_spec(on)) == json.loads(ED.eval_spec(off))
