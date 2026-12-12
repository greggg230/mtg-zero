"""The card floor (docs/ENGINE.md 285): the card seats through the bindings (the candidates' 'card' and forced builds,
the evaluator's best deck holding the target), the game log (mode 'card', the target named) and `--check`, the
evaluation spec, the deck evaluator's modes, and the run's side - the coverage counts (`mtgz.sealed.cardfloor`), the
retrain publishing them and `selfplay_spec` writing the newest into the self-play spec."""
import json
import os

from mtgz import _engine as E
from mtgz.az import games as G
from mtgz.az import run
from mtgz.az.infer import drive
from mtgz.sealed import cardfloor as CF
from mtgz.sealed import engine as SE
from mtgz.sealed import evaluator as EV
from mtgz.sealed import games as GL
from mtgz.sealed import rolling as RO

FIXTURES = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), 'engine', 'tests', 'data')
JS = os.path.join(FIXTURES, 'scorer_set.json').replace(os.sep, '/')


def choice_spec(k=6, explore=0.25, **dc):
    return json.dumps({'sealed': {'set': 'eoe', 'collation': 'paper', 'best_share': 0.5,
                                  'deck_choice': dict({'k': k, 'explore': explore, 'by': 'evaluator', 'evaluator': JS}, **dc)},
                       'max_turns': 20})


COUNTS = {'Cerebral Download': [0, 200], 'Mana Confluence': [100, 100]}


def test_the_card_seats_through_the_bindings():
    ref = EV.ReferenceScorer(JS)
    on, off = choice_spec(pair_floor=0.2, card_floor={'share': 0.6, 'counts': COUNTS}), choice_spec(pair_floor=0.2)
    n_card = n_forced = 0
    for seed in range(24):
        for x, y in zip(SE.candidates(on, seed), SE.candidates(off, seed)):
            assert x['explore'] == y['explore'] and x['pair'] == y['pair'] and 'card' not in y
            k = len(y['candidates'])
            if x['card']:
                n_card += 1
                assert x['forced'] == len(x['candidates']) - k == 8
                assert x['candidates'][:k] == y['candidates']
                assert all(x['card'] in c['deck'] for c in x['candidates'][k:]), 'every forced build holds the target'
                s = ref.score([c['deck'] for c in x['candidates']])
                idx = [j for j, c in enumerate(x['candidates']) if j >= k or x['card'] in c['deck']]
                assert x['chosen'] == max(idx, key=lambda j: (s[j], -j))
                n_forced += x['chosen'] >= k
            else:
                assert x['forced'] == 0 and x['candidates'] == y['candidates']
                if x['explore'] is None and not x['pair']:
                    assert x['chosen'] == y['chosen']
    assert n_card > 8 and n_forced > 0


def test_the_card_floor_in_the_game_log_and_its_check(tmp_path):
    spec = choice_spec(pair_floor=0.2, card_floor={'share': 0.7, 'counts': COUNTS})
    bot = G.seat_dict('heuristic')
    E.game_log(str(tmp_path / 'games' / 'games-1.jsonl'))
    try:
        drv = G.Driver('mtg_eoe', [[bot, bot]] * 8, spec=spec, concurrency=4, seed=3, threads=2, record=False)
        drive(drv, {})
        drv.take_results()
    finally:
        E.game_log(None)
    specs, games = GL.load(str(tmp_path))
    cf = next(iter(specs.values()))['sealed']['deck_choice']['card_floor']
    assert cf['share'] == 0.7 and cf['counts'] == COUNTS and cf['eps'] == 0.05
    seats = [s for g in games for s in g['seats']]
    cards = [s for s in seats if s['mode'] == 'card']
    assert cards and all(s['card'] in s['deck'] and s.get('evaluator') for s in cards)
    assert all('card' not in s for s in seats if s['mode'] != 'card')
    assert all(m in EV.MODES for m in (s['mode'] for s in seats))
    assert EV.MODES.index('card') == 5 and EV.MODES[:5] == ('best', 'explore', 'chosen', 'given', 'pair')
    assert GL.check(specs, games)['mismatch'] == []
    # a card seat logged as chosen, or with another target, is found
    g = json.loads(json.dumps(next(g for g in games if any(s['mode'] == 'card' for s in g['seats']))))
    p = [s['mode'] for s in g['seats']].index('card')
    bad = json.loads(json.dumps(g))
    bad['seats'][p]['mode'] = 'chosen'
    assert any(m[3] == 'mode' for m in GL.check(specs, [bad])['mismatch'])
    bad = json.loads(json.dumps(g))
    bad['seats'][p]['card'] = 'Lotus Field'
    assert any(m[3] == 'card' for m in GL.check(specs, [bad])['mismatch'])
    # the coverage counts of these games: every built seat, pools regenerated, decks within the pools
    counts, info = CF.counts_of(games, specs)
    assert info['seats'] == 2 * len(games) and info['skipped_seats'] == 0 and info['modes'].get('card')
    assert all(0 <= m <= n for m, n in counts.values())
    for g in games:
        for s in g['seats']:
            pool = SE.pool(s['pool_seed'], collation='paper')['cards']
            n, m = CF.seat_counts(s, pool)
            assert sum(m.values()) == sum(v for c, v in s['deck'].items() if c in n), 'every nonbasic deck card is a pool copy'


def test_the_evaluation_spec_drops_the_card_floor():
    from mtgz.az import evaldecks
    from zero import package
    on, off = choice_spec(pair_floor=0.3, card_floor={'share': 0.15, 'counts': COUNTS}), choice_spec()
    ev = json.loads(evaldecks.eval_spec(on))
    assert 'card_floor' not in ev['sealed']['deck_choice'] and 'pair_floor' not in ev['sealed']['deck_choice']
    assert evaldecks.eval_spec(on) == evaldecks.eval_spec(off)
    assert package.active().eval_spec_of('mtg_eoe', on) == evaldecks.eval_spec(off)


def test_the_counts_and_the_engines_weight():
    # the same coverage the engine uses (CardFloor::coverage), and with_counts writes the counts into the spec
    assert CF.coverage(0, 0) == 0.5 and CF.coverage(3, 100) == 3.5 / 101
    spec = choice_spec(card_floor={'share': 0.2})
    s = json.loads(CF.with_counts(spec, {'Lotus Field': (1, 4), 'Cerebral Download': [0, 9]}))
    cf = s['sealed']['deck_choice']['card_floor']
    assert cf == {'share': 0.2, 'counts': {'Cerebral Download': [0, 9], 'Lotus Field': [1, 4]}}
    SE.candidates(json.dumps(s), 1)                           # the engine reads it
    assert CF.floor_of(spec) == {'share': 0.2} and CF.floor_of(choice_spec()) is None
    assert CF.floor_of(choice_spec(card_floor={'share': 0})) is None
    summ = CF.summary({'A': [0, 10], 'B': [1, 10], 'C': [5, 10], 'D': [0, 0]})
    assert summ == {'cards': 3, 'median': 0.1, 'under_5': 1, 'under_10': 1, 'never': ['A']}


class FakeRun:
    def __init__(self, run, cfg):
        self.run, self.cfg, self.lines = str(run), cfg, []

    def log(self, msg):
        self.lines.append(msg)


def test_selfplay_spec_writes_the_newest_counts(tmp_path, monkeypatch):
    spec = choice_spec(k=32, explore=0.1, pair_floor=0.3, card_floor={'share': 0.15})
    cfg = dict(run.DEFAULTS, game='mtg_eoe', spec=spec, evaluator_every=4, evaluator_window=40, evaluator_min_window=8,
               evaluator_val_iters=2, evaluator_coverage_window=12)
    R = FakeRun(tmp_path / 'r', cfg)
    os.makedirs(R.run)
    started = []

    class Proc:
        pid = 4242

        def __init__(self, cmd, **kw):
            started.append(cmd)

        def poll(self):
            return 0
    monkeypatch.setattr(RO.subprocess, 'Popen', Proc)
    s = json.loads(RO.selfplay_spec(R, 79))
    assert 'counts' not in s['sealed']['deck_choice']['card_floor'], 'no version yet: the spec\'s own (none)'
    assert any('every card the same' in x for x in R.lines)
    CF.publish(R.run, 80, {'Lotus Field': [3, 4]}, (69, 80), {'seats': 8, 'games': 4})
    s = json.loads(RO.selfplay_spec(R, 81))
    assert s['sealed']['deck_choice']['card_floor'] == {'share': 0.15, 'counts': {'Lotus Field': [3, 4]}}
    assert s['sealed']['deck_choice']['pair_floor'] == 0.3
    used = RO._rows(os.path.join(R.run, 'evaluators', 'used.jsonl'))
    assert used[-1]['card_floor'] == 'v0080.json' and used[0]['card_floor'] is None
    assert sum('coverage counts v0080.json' in x for x in R.lines) == 1
    RO.selfplay_spec(R, 82)
    assert sum('coverage counts v0080.json' in x for x in R.lines) == 1, 'said once per version'
    for it in range(83, 90):
        RO.selfplay_spec(R, it)
    assert started and started[0][started[0].index('--coverage-window') + 1] == '12'
    # without a card floor: no counts, no row key
    R2 = FakeRun(tmp_path / 'r2', dict(cfg, spec=choice_spec(k=32, explore=0.1)))
    os.makedirs(R2.run)
    s = json.loads(RO.selfplay_spec(R2, 79))
    assert 'card_floor' not in s['sealed']['deck_choice']
    assert 'card_floor' not in RO._rows(os.path.join(R2.run, 'evaluators', 'used.jsonl'))[-1]


def test_window_games_reads_records_by_name_and_logs_by_time(tmp_path):
    d = tmp_path / 'snap'
    (d / 'games').mkdir(parents=True)
    sp = {'v': 2, 'spec': 'aa', 'sealed': {'set': 'eoe', 'collation': 'arena'}, 'decks': 'random'}
    ev = {'v': 2, 'spec': 'bb', 'sealed': {'set': 'eoe', 'collation': 'arena'}, 'decks': 'eval'}
    seat = {'mode': 'chosen', 'pool_seed': 7, 'deck': {}}

    def game(t, spec='aa'):
        return {'v': 2, 'spec': spec, 'seed': 1, 'time': t, 'eval': None, 'seats': [seat, seat]}
    with open(d / 'metrics.jsonl', 'w') as f:
        for it, t in ((10, 100.0), (11, 200.0), (12, 300.0)):
            f.write(json.dumps({'iter': it, 'time': t}) + '\n')
    with open(d / 'games' / 'games-1.jsonl', 'w') as f:
        for x in (sp, ev, game(50.0), game(150.0), game(250.0), game(260.0, 'bb')):
            f.write(json.dumps(x) + '\n')
    for it in (10, 12):
        with open(d / 'games' / f'records-iter_{it:04d}.jsonl', 'w') as f:
            for x in (sp, game(999.0)):
                f.write(json.dumps(x) + '\n')
    specs, games = CF.window_games(str(d), 11, 12)
    # (a log game belongs to the first iteration whose metrics line is at or after it: 150 -> 11)
    assert sorted(g['time'] for g in games) == [150.0, 250.0, 260.0, 999.0]
    counts, info = CF.counts_of(games, specs, pool_of=lambda s, c, b: ['Lotus Field', 'Lotus Field', 'Cerebral Download'])
    assert info['games'] == 3 and info['seats'] == 6                    # (the evaluation game left out)
    assert counts == {'Cerebral Download': [0, 6], 'Lotus Field': [0, 12]}
