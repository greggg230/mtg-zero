"""MTG's parts of the AlphaZero stack on top of zero-core: the engine module (`mtgz._engine`
registers the toy and `mtg`), the `mtg` game through the bindings (actions, encode, determinize,
force_chance, bots in the Rust driver), the run presets, and the evaluation deck set
(`mtgz.az.evaldecks`). The game-independent tests live in zero-core's tests/; the engine's in
engine/tests (cargo test)."""
import json

import numpy as np
import pytest

import mtgz.az
from mtgz.az import evaldecks
from mtgz.az import games as G
from mtgz.az import protocol, run
from mtgz.az.infer import UniformEvaluator, drive

SPEC = '{"max_turns": 60}'
MATCH = '{"max_turns": 60, "format": "bo3"}'


def nf():
    return G.info('mtg_v7')['num_features']


def test_engine_module_registers_the_games():
    from mtgz import _engine as E
    assert G.engine() is E and E.game_names() == ['toy', 'mtg_v7', 'team_draft', 'mtg_eoe_v6', 'mtg_eoe', 'mtg_v8', 'mtg']
    assert G.info('mtg')['num_features'] == 56384 and G.info('mtg')['num_actions'] == 1024   # layout v9: v7's head (ENGINE.md 286)
    assert G.info('mtg_v8')['num_features'] == 56384                                       # layout v8 (ENGINE.md 236)
    info = G.info('mtg_v7')
    assert info['num_actions'] == 1024 and info['num_features'] == 56384      # layout v7 (ENGINE.md 125)
    assert G.info('mtg_eoe')['num_features'] == 44212                        # mtg_eoe: layout 6's head + history (ENGINE.md 286)
    assert G.info('mtg_eoe_v6')['num_features'] == 44212                     # mtg_eoe_v6: layout v6 (ENGINE.md 100.5)
    assert info['min_players'] == info['max_players'] == 2
    assert info['bots'] == ['random', 'heuristic']


def test_game_through_the_bindings():
    E = G.engine()
    rng = np.random.default_rng(1)
    g = E.Game('mtg_v7', SPEC, 2, 7)
    steps = 0
    while not g.over:
        legal = g.legal()
        assert len(legal) >= 1 and list(legal) == sorted(set(legal)) and max(legal) < 1024
        p = g.to_move
        x = G.row(g, p)                                  # (the whole row: head, tail, overrides; ENGINE.md 125)
        assert np.asarray(g.encode_row(p)[0]).shape == (nf(),) and np.isfinite(x).all()
        if steps % 25 == 0:
            d = g.clone()
            d.determinize(p, 99)
            assert list(d.legal()) == list(legal)
            assert np.array_equal(G.row(d, p), x)          # no hidden information
        g.step(int(legal[rng.integers(len(legal))]))
        steps += 1
        assert steps < 20000
    r = g.result()
    assert abs(sum(r) - 1) < 1e-6 and g.rounds >= 1
    with pytest.raises(Exception):
        E.Game('mtg_v7', '{"bogus": 1}', 2, 1)
    with pytest.raises(Exception):
        E.Game('mtg_v7', SPEC, 3, 1)


def test_bots_in_the_rust_driver():
    """heuristic vs random through the driver (the evaluation path): the heuristic wins."""
    h, r = G.seat_dict('heuristic'), G.seat_dict('random')
    drv = G.Driver('mtg_v7', [[h, r], [r, h]] * 6, spec=SPEC, concurrency=12,
                   threads=2, seed=3, max_steps=20000)
    drive(drv, {})
    res = drv.take_results()
    assert len(res) == 12 and all(r['over'] for r in res)
    score = sum(r['result'][r['gid'] % 2] for r in res) / len(res)
    assert score > 0.7, score


def test_selfplay_records_samples():
    seat = G.nn_seat('m', 4, leaf_value_view='root', selfplay=True, sims_fast=2, p_full=0.5, temp_moves=10)
    drv = G.Driver('mtg_v7', [[seat, seat]] * 2, spec=SPEC, concurrency=2, threads=1, seed=5, record=True,
                   max_steps=20000)
    parts = []
    drive(drv, {'m': UniformEvaluator()}, on_batch=lambda lb: parts.append(drv.take_samples()))
    parts.append(drv.take_samples())
    s = protocol.concat_samples(parts)
    from zero.games import tail_widths
    protocol.validate_samples(s, nf(), tail_widths(G.info('mtg_v7')))
    assert len(s['x']) > 50
    res = drv.take_results()
    assert len(res) == 2 and all(r['over'] for r in res)


def test_match_through_the_bindings():
    """A best-of-three match (docs/ENGINE.md 36) through the bindings: sideboarding decisions
    between games, the match result, determinize keeping the decider's view; the heuristic beats
    random in matches through the driver."""
    E = G.engine()
    rng = np.random.default_rng(3)
    for seed in (1, 2):
        g = E.Game('mtg_v7', MATCH, 2, seed)
        steps = 0
        while not g.over:
            legal = g.legal()
            p = g.to_move
            x = G.row(g, p)
            if steps % 40 == 0:
                d = g.clone()
                d.determinize(p, 7)
                assert list(d.legal()) == list(legal) and np.array_equal(G.row(d, p), x)
            g.step(int(legal[rng.integers(len(legal))]))
            steps += 1
            assert steps < 60000
        r = g.result()
        assert abs(sum(r) - 1) < 1e-6 and r[0] in (0.0, 0.5, 1.0)
    h, r = G.seat_dict('heuristic'), G.seat_dict('random')
    drv = G.Driver('mtg_v7', [[h, r], [r, h]] * 3, spec=MATCH, concurrency=6, threads=2, seed=3, max_steps=60000)
    drive(drv, {})
    res = drv.take_results()
    assert len(res) == 6 and all(x['over'] for x in res)
    assert sum(x['result'][x['gid'] % 2] for x in res) / len(res) > 0.7


def test_presets_and_defaults():
    assert {'toy-smoke', 'toy-1', 'mtg-smoke', 'mtg-1', 'mtg-2', 'mtg-2-mlp', 'mtg-3', 'mtg-4'} <= set(run.PRESETS)
    c3 = run.resolve_config(run.parse(['--run', 'x', '--preset', 'mtg-3']), {})
    c4 = run.resolve_config(run.parse(['--run', 'x', '--preset', 'mtg-4']), {})
    assert json.loads(c4['spec'])['format'] == 'bo3' and json.loads(c4['eval_spec']) == dict(
        json.loads(c4['spec']), decks='eval')                           # evaluation and Elo: matches
    assert {k for k in c3 if c3[k] != c4[k]} == {'spec', 'eval_spec', 'max_steps', 'preset'}
    cfg = run.resolve_config(run.parse(['--run', 'x', '--preset', 'mtg-smoke']), {})
    assert cfg['game'] == 'mtg' and cfg['yardstick'] == 'heuristic'      # (layout v8: new runs, ENGINE.md 236)
    assert json.loads(cfg['spec'])['max_turns'] == 60
    assert cfg['eval_spec'] == ''                                      # the package's evaluation spec
    cfg = run.resolve_config(run.parse(['--run', 'x', '--preset', 'mtg-1']), {})
    assert cfg['game'] == 'mtg' and cfg['iters'] >= 4 and cfg['infer_device'] == 'cpu'
    a = run.resolve_config(run.parse(['--run', 'x', '--preset', 'mtg-2']), {})
    b = run.resolve_config(run.parse(['--run', 'x', '--preset', 'mtg-2-mlp']), {})
    assert (a['arch'], a['policy_target'], a['sims_minor']) == ('tokens', 'cq', 4) and b['arch'] == 'mlp'
    assert {k for k in a if a[k] != b[k]} == {'arch', 'hidden', 'preset'}      # the control differs only in the network


def test_eval_spec():
    assert json.loads(evaldecks.eval_spec('')) == {'decks': 'eval'}
    s = json.loads(evaldecks.eval_spec('{"max_turns": 50, "eval_decks": 4}'))
    assert s == {'max_turns': 50, 'eval_decks': 4, 'decks': 'eval'}
    lists = '{"decks": {"p0": ["Forest"], "p1": ["Island"]}}'
    assert json.loads(evaldecks.eval_spec(lists)) == json.loads(lists)
    # the engine accepts it and plays the fixed set: every game is one of eval_decks pairs
    E = G.engine()
    E.Game('mtg_v7', evaldecks.eval_spec(SPEC), 2, 1)


def test_evaluation_drivers_use_the_eval_decks():
    """The game package's evaluation spec (zero-core GamePackage.eval_specs: the evaluation deck
    set of the run's spec): drivers that record nothing (evaluation matches) get it, self-play
    drivers the run's spec; another game of the package (the toy) keeps its spec."""
    import mtgz.az as A
    from zero import package
    assert not hasattr(run.Run.driver, '_mtgz_eval_decks')            # no patch any more
    assert package.active().eval_spec_of('mtg_v7', A.SPEC) == A.EVAL_SPEC == evaldecks.eval_spec(A.SPEC)
    assert package.active().eval_spec_of('toy', '{}') == '{}'
    seen = []
    real = run.G.Driver

    def spy(game, seats, spec=None, **kw):
        seen.append((kw.get('record'), spec))

    class Fake:
        cfg = dict(run.DEFAULTS, game='mtg_v7', spec=SPEC)
    f = Fake()
    try:
        run.G.Driver = spy
        run.Run.driver(f, [['heuristic', 'random']], seed=1)
        run.Run.driver(f, [['heuristic', 'random']], seed=1, record=True)
        f.cfg['eval_spec'] = '{"max_turns": 9}'                        # a run's own setting wins
        run.Run.driver(f, [['heuristic', 'random']], seed=1)
    finally:
        run.G.Driver = real
    assert json.loads(seen[0][1])['decks'] == 'eval' and seen[0][0] is False
    assert seen[1] == (True, SPEC) and seen[2] == (False, '{"max_turns": 9}')


def test_layout_and_token_network_read_the_encoding():
    """layout_v7.json (encode::layout_json) through zero-core's token network: the identities the
    network decodes are the engine's cards, the pointer actions of the hand and permanent slots
    are their action ids, and a real leaf batch gets a valid answer."""
    import torch
    import mtgz.az as A
    from zero.infer import NetEvaluator
    from zero.net import make_net, tokens_layout
    info = G.info('mtg_v7')
    lay = tokens_layout(A.LAYOUT, info['num_features'], info['num_actions'])
    assert A.LAYOUT['features'] == info['num_features'] and lay['vocab'] == 1024 and A.LAYOUT['version'] == 7
    segs = {s['name']: s for s in lay['segments']}
    assert segs['list']['count'] == 64 and [b['count'] for b in lay['bags']] == [23]   # M8b, v6
    assert [g['name'] for g in lay['globals']] == ['globals', 'match', 'globals_v5', 'globals_v6', 'globals_v7']   # v7 (124.2)
    names = A.LAYOUT['cards']
    torch.manual_seed(0)
    m = make_net(info, 'mtg_v7', 'tokens', 32, 1, heads=2)
    E = G.engine()
    rng = np.random.default_rng(2)
    g = E.Game('mtg_v7', SPEC, 2, 11)
    seen = 0
    while not g.over and seen < 40:
        legal = list(g.legal())
        # (the row's head: `encode` refuses a row with tail tokens, zero-core R1 - effects and counters are tokens since
        # ENGINE.md 142.7)
        x = torch.from_numpy(np.asarray(g.encode_row(g.to_move)[0], np.float32))[None]
        with torch.no_grad():
            h, n, full = m.pack(x)
        segs = {s['name']: s for s in lay['segments']}
        hand = segs['hand']
        for s in range(hand['count']):
            o = hand['offset'] + s * hand['width']
            if x[0, o + hand['present']] > 0.5:
                ident = int(m._identity(x[0, o:o + hand['width']][None], hand['id'])[0])
                digits = (int(x[0, o:o + 16].argmax()), int(x[0, o + 16:o + 24].argmax()), int(x[0, o + 24:o + 32].argmax()))
                assert digits[0] * 64 + digits[1] * 8 + digits[2] == ident and names[ident]      # a card of the cube
                seen += 1
        # the slot of every legal HAND / MY_PERM / OPP_PERM id is a token
        start, pos = 1, {}
        for s in lay['segments']:
            pos[s['name']] = start
            start += s['count']
        tokens = set(full[0, :int(n[0])].tolist())
        for a in legal:
            for name, base, cnt in (('hand', 36, 16), ('my_permanents', 100, 32), ('opponent_permanents', 196, 32)):
                if base <= a < base + cnt:
                    assert pos[name] + a - base in tokens, (name, a)
        g.step(int(legal[rng.integers(len(legal))]))
    assert seen > 0
    seat = G.nn_seat('m', 4, leaf_value_view='root')
    drv = G.Driver('mtg_v7', [[seat, G.seat_dict('random')]] * 6, spec=SPEC, concurrency=6, threads=1, seed=4,
                   max_steps=20000)
    lb = drv.next_batch()
    pri, val, mar = NetEvaluator(m)(lb)
    protocol.validate_evaluation(lb, pri, val, mar)


@pytest.mark.parametrize('old_version, old_features', [(4, 33652), (5, 37620), (6, 44212)])
def test_an_older_token_network_widens_onto_layout_v7_exactly(tmp_path, old_version, old_features):
    """ENGINE.md 60.2, 100.5, 124.2: a token network of layout v4, v5 or v6 (layout_v4.json,
    layout_v5.json, layout_v6.json, as frozen), widened with zero-core's `net.widen` onto this
    build's layout v7, computes on any v7 input what it computed on the old part of it
    (`token_feature_map`: the v4, v5 or v6 encoding, tests/digest.rs DIGEST_ENCODING=v4 / v5 / v6);
    the same tokens. Real encodings of this build (cube and Delver mirror positions), their new
    floats then randomised (v7's block, the pool's mana of a chosen creature type, is zero in these
    games: no Cavern of Souls)."""
    import os
    import torch
    import mtgz.az as A
    from mtgz.az import decklists
    from zero.net import TokenNet, token_feature_map, tokens_layout, widen
    info = G.info('mtg_v7')
    with open(os.path.join(os.path.dirname(A.__file__), f'layout_v{old_version}.json'), encoding='utf-8') as f:
        lo = json.load(f)
    assert lo['version'] == old_version and lo['features'] == old_features
    torch.manual_seed(3)
    old = TokenNet(old_features, info['num_actions'], lo, d=32, layers=2, heads=2, ff=64, game='mtg_v7').eval()
    with torch.no_grad():
        for lin in (old.gen, old.ptr):
            lin.weight.normal_(0, 0.3)
            lin.bias.normal_(0, 0.3)
    new = widen(old, info['num_features'], info['num_actions'], layout=A.LAYOUT)
    assert new.n_tok == old.n_tok and new.config['layout']['bags'][0]['count'] == 23
    assert new.config['layout']['version'] == 7
    fmap = token_feature_map(old.config['layout'], old_features,
                             tokens_layout(A.LAYOUT, info['num_features'], info['num_actions']), info['num_features'])
    E = G.engine()
    rng = np.random.default_rng(60)
    xs = []
    for spec in (SPEC, decklists.mirror_spec(decklists.IZZET_DELVER, max_turns=60)):
        for seed in range(3):
            g = E.Game('mtg_v7', spec, 2, seed)
            k = 0
            while not g.over and k < 400:
                if k % 7 == 0:
                    for v in range(2):
                        xs.append(np.asarray(g.encode_row(v)[0]))    # (the head: what the old layout read)
                legal = g.legal()
                g.step(int(legal[rng.integers(len(legal))]))
                k += 1
    x5 = torch.from_numpy(np.stack(xs))
    x4 = x5[:, fmap]
    # (the rows' heads, with an empty tail and override set: what the old network reads; real rows with their tails
    # and overrides: test_a_widened_network_reads_v7_rows_within_rounding)
    from zero import rows as R
    B = x5.shape[0]
    nt = R.Tail.empty(B, R.layout_tails(new.config['layout']))
    pres = np.ones((B, 1 + len(new.present_index())), bool)
    kw = {'tail': nt.to_torch('cpu'), 'ov': R.ov_torch(R.resolve(nt, R.Overrides.empty(B), np.zeros(B + 1, np.int64),
                                                                 np.zeros(0, np.int64), new.config['layout'], present=pres), 'cpu')}
    newcols = torch.ones(x5.shape[1], dtype=torch.bool)
    newcols[fmap] = False
    assert int(newcols.sum()) == info['num_features'] - old_features
    assert old_version == 6 or (x5[:, newcols] != 0).any()      # new facts present (v7's own block: no Cavern here)
    n = torch.full((x5.shape[0],), 2)
    with torch.no_grad():
        p, q = old(x4, n), new(x5, n, **kw)
        noisy = x5.clone()
        noisy[:, newcols] = torch.rand(x5.shape[0], int(newcols.sum())) * 4 - 2
        r = new(noisy, n, **kw)
    for a, b, c in zip(p, q, r):
        assert torch.allclose(a, b, atol=1e-5) and torch.allclose(a, c, atol=1e-5)


@pytest.mark.parametrize('old_version, old_features', [(5, 37620), (6, 44212)])
def test_a_widened_network_reads_v7_rows_within_rounding(old_version, old_features):
    """ENGINE.md 125.7: a token network of layout v5 or v6 of the Delver line's width (128; the real
    checkpoint with MTGZ_WIDEN_CHECKPOINT=<a layout v5 / v6 .pt>, a random one otherwise), widened onto
    layout v7, answers real Delver-mirror rows of this build through the evaluator (CPU, the rows' tails
    and overrides): on rows without a tail token or override, and on rows whose only new tokens are in
    gated segments (gates exactly 0), its priors, value and margin are the old network's on the rows' old
    encodings within float32 rounding, |diff| <= 1e-5 (a slot made wider is one product over more
    columns: the new ones are exact zeros, but BLAS sums the old ones in another order); the head
    segments whose width did not change embed bit for bit. A real widen bug is far past the bound."""
    import os
    import torch
    import mtgz.az as A
    from mtgz.az import decklists
    from zero import rows as R
    from zero.infer import NetEvaluator
    from zero.net import TokenNet, load, token_feature_map, tokens_layout, widen
    info = G.info('mtg_v7')
    ck = os.environ.get('MTGZ_WIDEN_CHECKPOINT')
    old = load(ck, allow_mismatch=True)[0] if ck else None
    if old is None or old.config['features'] != old_features:
        with open(os.path.join(os.path.dirname(A.__file__), f'layout_v{old_version}.json'), encoding='utf-8') as f:
            lo = json.load(f)
        torch.manual_seed(5)
        old = TokenNet(old_features, info['num_actions'], lo, d=128, layers=2, heads=4, ff=256, game='mtg_v7').eval()
        with torch.no_grad():
            for lin in (old.gen, old.ptr):
                lin.weight.normal_(0, 0.3)
                lin.bias.normal_(0, 0.3)
    new = widen(old, info['num_features'], info['num_actions'], layout=A.LAYOUT)
    lay = tokens_layout(A.LAYOUT, info['num_features'], info['num_actions'])
    fmap = np.asarray(token_feature_map(old.config['layout'], old_features, lay, info['num_features']))
    old.config['game'] = None      # (it reads its own layout's rows, no tail: the v7 game's tail check is not for it)
    eo, en = NetEvaluator(old, graphs=False), NetEvaluator(new, graphs=False)
    widths = R.layout_tails(new.config['layout'])
    gated = {i for i, s in enumerate(new.config['layout']['segments']) if s.get('gate')}
    assert len(gated) == 14 and set(new.gates().values()) == {0.0}       # (ENGINE.md 125, 142.7, 142.8, 142.12: fourteen tail-only segments)
    E = G.engine()
    rng = np.random.default_rng(8)
    seen = {'plain': 0, 'gated': 0}
    worst = 0.0
    spec = decklists.mirror_spec(decklists.IZZET_DELVER, max_turns=60)
    for seed in range(2):
        g = E.Game('mtg_v7', spec, 2, seed)
        k = 0
        while not g.over and k < 300:
            legal = np.asarray(g.legal(), np.int64)
            if k % 3 == 0:
                for v in range(2):
                    x, t = g.encode_row(v)
                    o, tok = g.option_overrides(v) if v == g.to_move else (np.zeros(0, np.int32), np.zeros(0, np.int64))
                    segs = set(np.asarray(t['t_seg']).tolist()) | {R.unpack_tok(int(z))[0] for z in tok if z >= 0}
                    if not segs <= gated:
                        continue                  # (objects past the old caps: no old encoding holds them)
                    seen['gated' if len(t['t_seg']) or len(o) else 'plain'] += 1
                    x = np.asarray(x, np.float32)[None]
                    acts = legal if v == g.to_move else np.zeros(0, np.int64)
                    off = np.array([0, len(acts)], np.int64)
                    n = np.full(1, 2, np.int64)
                    tail = R.Tail(np.array([0, len(t['t_seg'])], np.int64), t['t_seg'], t['t_slot'], t['t_val'], widths)
                    ov = R.Overrides(np.array([0, len(o)], np.int64), o, tok)
                    a = eo.evaluate(x[:, fmap], n, off, acts)
                    b = en.evaluate(x, n, off, acts, None, tail, ov)
                    for u, w in zip(a[:3], b[:3]):
                        worst = max(worst, float(np.max(np.abs(np.asarray(u, np.float64) - np.asarray(w, np.float64)), initial=0.0)))
            g.step(int(legal[rng.integers(len(legal))]))
            k += 1
    print(f'widen v{old_version} -> v7: rows {seen}, worst |diff| {worst:.3g} (priors, value, margin)')
    assert seen['plain'] > 20 and seen['gated'] > 20, seen
    assert worst <= 1e-5, worst
    # the segments of the same width: bit for bit
    xs = torch.from_numpy(np.asarray(E.Game('mtg_v7', spec, 2, 3).encode_row(0)[0], np.float32))[None]
    with torch.no_grad():
        for (so, lo_), (sn, ln) in zip(zip(old.segs, old.seg_in), zip(new.segs, new.seg_in)):
            if so['count'] and so['width'] == sn['width']:
                a = lo_(xs[:, fmap][:, so['offset']:so['offset'] + so['count'] * so['width']].reshape(1, so['count'], -1))
                b = ln(xs[:, sn['offset']:sn['offset'] + sn['count'] * sn['width']].reshape(1, sn['count'], -1))
                assert torch.equal(a, b), so['name']


def _eval_one(ev, row, legal, to_move, v, tail_widths):
    """`ev`'s priors, value and margin on one row (eager, a batch of one; ENGINE.md 236)."""
    from zero import rows as R
    x, t, o, tok = row
    acts = legal if v == to_move else np.zeros(0, np.int64)
    off = np.array([0, len(acts)], np.int64)
    n = np.full(1, 2, np.int64)
    tail = R.Tail(np.array([0, len(t['t_seg'])], np.int64), t['t_seg'], t['t_slot'], t['t_val'], tail_widths)
    ov = R.Overrides(np.array([0, len(o)], np.int64), o, tok)
    return ev.evaluate(np.asarray(x, np.float32)[None], n, off, acts, None, tail, ov)


def test_a_v7_network_widened_onto_layout_v8_answers_bit_for_bit(tmp_path):
    """ENGINE.md 236: a layout v7 token network (the game `mtg`; random weights, its policy heads too) widened
    onto layout v8 (the game `mtg_v8` since layout v9, ENGINE.md 286: `zero.net.widen`, tools/fork_run.py's route) computes exactly what it
    computed. On the same states, played in lockstep in both games (the cube's random decks and the Delver
    mirror), eager on the CPU:
    * on every v7 row (the v7 network's input) the widened network's priors, value and margin are the v7
      network's bit for bit;
    * on the v8 rows: bit for bit on every row that holds no v8 token or override (the row is the v7 row); a row
      holding v8 tokens (payments, last known information; overrides into `pay_options`) weighs them exactly 0
      (gates 0) but its attention runs over more keys, so its answers are the v7 network's to float32 rounding
      (zero-core docs/az.md 43.8: "to float rounding otherwise"), |diff| <= 1e-6.
    v8's six segments are appended gated, their gates exactly 0; v7's head and segments map one to one. The v7
    run's config keeps working: the v7 network is the game `mtg`'s (the encoding guard takes it there) and refused
    by `mtg` until widened."""
    import torch
    import mtgz.az as A
    from mtgz.az import decklists
    from zero import rows as R
    from zero.infer import NetEvaluator
    from zero.net import EncodingMismatch, TokenNet, check_encoding, encoding_mismatch, save, load, widen
    info7, info8 = G.info('mtg_v7'), G.info('mtg_v8')
    torch.manual_seed(7)
    old = TokenNet(info7['num_features'], info7['num_actions'], A.LAYOUT, d=64, layers=2, heads=4, ff=128, game='mtg_v7').eval()
    with torch.no_grad():
        for lin in (old.gen, old.ptr):
            lin.weight.normal_(0, 0.3)
            lin.bias.normal_(0, 0.3)
    check_encoding(old.config, 'mtg_v7')
    with pytest.raises(EncodingMismatch):
        check_encoding(old.config, 'mtg_v8')
    new = widen(old, info8['num_features'], info8['num_actions'], layout=A.LAYOUT_V8)
    from zero import package
    package.set_game(new.config, 'mtg_v8')            # (fork_run's: the name with game_layout 8, ENGINE.md 236.9)
    assert new.config['layout']['version'] == 8 and encoding_mismatch(new.config, 'mtg_v8') is None
    g8 = new.gates()
    assert {k: g8[k] for k in ('payment', 'pay_options', 'lki', 'lki_spells', 'lki_relations', 'find_groups')} == dict.fromkeys(
        ('payment', 'pay_options', 'lki', 'lki_spells', 'lki_relations', 'find_groups'), 0.0)
    assert all(g8[k] == v for k, v in old.gates().items())
    p = str(tmp_path / 'v8.pt')
    save(new, p)
    load(p, game='mtg_v8')
    eo, en = NetEvaluator(old, graphs=False), NetEvaluator(new, graphs=False)
    w7, w8 = R.layout_tails(old.config['layout']), R.layout_tails(new.config['layout'])
    E = G.engine()
    rng = np.random.default_rng(232)
    seen = {'same row': 0, 'v8 tokens': 0, 'v8 overrides': 0}
    differ = []
    specs = [SPEC, decklists.mirror_spec(decklists.IZZET_DELVER, max_turns=60)]
    for si, spec in enumerate(specs):
        for seed in range(3):
            a, b = E.Game('mtg_v7', spec, 2, seed), E.Game('mtg_v8', spec, 2, seed)
            k = 0
            while not a.over and k < 400:
                legal = np.asarray(a.legal(), np.int64)
                assert legal.tolist() == list(b.legal())
                sample = k % 2 == 0 or a.to_move is not None and len(legal) > 1 and k % 5 == 0
                if sample:
                    for v in range(2):
                        x7, t7 = a.encode_row(v)
                        x8, t8 = b.encode_row(v)
                        none = (np.zeros(0, np.int32), np.zeros(0, np.int64))
                        o7, k7 = a.option_overrides(v) if v == a.to_move else none
                        o8, k8 = b.option_overrides(v) if v == b.to_move else none
                        new_tok = int(np.sum(np.asarray(t8['t_seg']) >= 25))
                        new_ov = sum(1 for z in k8 if z >= 0 and R.unpack_tok(int(z))[0] >= 25)
                        if new_tok == 0 and new_ov == 0:
                            seen['same row'] += 1
                        seen['v8 tokens'] += new_tok > 0
                        seen['v8 overrides'] += new_ov > 0
                        ra = _eval_one(eo, (x7, t7, o7, k7), legal, a.to_move, v, w7)
                        rb = _eval_one(en, (x8, t8, o8, k8), legal, b.to_move, v, w8)
                        rc = _eval_one(en, (x7, t7, o7, k7), legal, a.to_move, v, w8)
                        for name, u, w, z in zip(('priors', 'value', 'margin'), ra[:3], rb[:3], rc[:3]):
                            assert np.array_equal(np.asarray(u), np.asarray(z)), (si, seed, k, v, name, 'the v7 row')
                            if not np.array_equal(np.asarray(u), np.asarray(w)):
                                d = float(np.max(np.abs(np.asarray(u, np.float64) - np.asarray(w, np.float64)), initial=0.0))
                                differ.append((si, seed, k, v, name, new_tok, new_ov, d))
                x = int(legal[rng.integers(len(legal))])
                a.step(x)
                b.step(x)
                k += 1
    worst = max((x[-1] for x in differ), default=0.0)
    print(f'widen v7 -> v8: rows {seen}; v8 rows not bit for bit: {len(differ)} answers, all of rows with v8 tokens, '
          f'worst |diff| {worst:.3g}')
    assert seen['same row'] > 50 and seen['v8 tokens'] > 20 and seen['v8 overrides'] > 0, seen
    assert all(x[5] > 0 or x[6] > 0 for x in differ), [x for x in differ if not (x[5] or x[6])][:10]
    assert worst <= 1e-6, worst


def _eval_row(ev, model, row, legal, to_move, v):
    """`ev`'s priors, value and margin on one row (eager, a batch of one; ENGINE.md 286): its tail for a network with
    tail segments, its pointer overrides for one with option pointers."""
    from zero import rows as R
    x, t, o, tok = row
    acts = legal if v == to_move else np.zeros(0, np.int64)
    off = np.array([0, len(acts)], np.int64)
    n = np.full(1, 2, np.int64)
    tail = ov = None
    if getattr(model, 'tails', None):
        tail = R.Tail(np.array([0, len(t['t_seg'])], np.int64), np.asarray(t['t_seg'], np.uint16),
                      np.asarray(t['t_slot'], np.uint32), np.asarray(t['t_val'], np.float32),
                      R.layout_tails(model.config['layout']))
    else:
        assert len(t['t_seg']) == 0
    if getattr(model, 'option_pointers', False):
        ov = R.Overrides(np.array([0, len(o)], np.int64), o, tok)
    return ev.evaluate(np.asarray(x, np.float32)[None], n, off, acts, None, tail, ov)


@pytest.mark.parametrize('old_game, new_game', [('mtg_v8', 'mtg'), ('mtg_eoe_v6', 'mtg_eoe')])
def test_a_network_widened_onto_the_history_layout_answers_as_before(tmp_path, old_game, new_game):
    """ENGINE.md 286: a layout v8 token network (the game `mtg_v8`) widened onto layout v9 (`mtg`), and an EoE layout 6
    network (`mtg_eoe_v6`) widened onto the EoE layout 7 (`mtg_eoe`) - random weights, policy heads too; zero.net.widen,
    tools/fork_run.py's route - compute what they computed. On the same states played in lockstep in both games (the
    cube and the Delver mirror; EoE sealed), eager on the CPU:
    * on every old row the widened network's priors, value and margin are the old network's bit for bit;
    * on the new rows (every one holds history tokens: the game's first entries are the play/draw choice and the
      keeps) the history weighs exactly 0 (its memory reads' output maps 0, ENGINE.md 287.1) and the answers are the old network's to float32 rounding (zero-core
      docs/az.md 43.8; ENGINE.md 236.1), |diff| <= 1e-6.
    The history's three segments are appended gated at exactly 0; the old head and segments map one to one. The old
    network stays its game's (the encoding guard), refused by the new game until widened."""
    import torch
    import mtgz.az as A
    from mtgz.az import decklists
    from zero import package
    from zero.infer import NetEvaluator
    from zero.net import EncodingMismatch, TokenNet, check_encoding, encoding_mismatch, save, load, widen
    layouts = {'mtg_v8': A.LAYOUT_V8, 'mtg': A.LAYOUT_V9, 'mtg_eoe_v6': A.LAYOUT_EOE, 'mtg_eoe': A.LAYOUT_EOE7}
    io, inn = G.info(old_game), G.info(new_game)
    torch.manual_seed(284)
    old = TokenNet(io['num_features'], io['num_actions'], layouts[old_game], d=64, layers=2, heads=4, ff=128,
                   game=old_game).eval()
    with torch.no_grad():
        for lin in (old.gen, old.ptr):
            lin.weight.normal_(0, 0.3)
            lin.bias.normal_(0, 0.3)
    check_encoding(old.config, old_game)
    with pytest.raises(EncodingMismatch):
        check_encoding(old.config, new_game)
    new = widen(old, inn['num_features'], inn['num_actions'], layout=layouts[new_game])
    package.set_game(new.config, new_game)            # (fork_run's: the name with its game_layout, 9 or 7)
    assert new.config['game_layout'] == {'mtg': 9, 'mtg_eoe': 7}[new_game]
    assert encoding_mismatch(new.config, new_game) is None
    gates = new.gates()
    hist = ('history_links', 'history', 'history_items', 'history_relations')
    # (memory segments, ENGINE.md 287.1: no gate; each block's read of them starts at exactly 0)
    assert not set(hist) & set(gates)
    assert all(gates[k] == v for k, v in old.gates().items())
    assert all(float(xb.o.weight.abs().max()) == 0.0 for xb in new.xblocks)
    p = str(tmp_path / 'new.pt')
    save(new, p)
    load(p, game=new_game)
    eo, en = NetEvaluator(old, graphs=False), NetEvaluator(new, graphs=False)
    E = G.engine()
    rng = np.random.default_rng(284)
    specs = ([A.SPEC_EOE] if new_game == 'mtg_eoe'
             else [SPEC, decklists.mirror_spec(decklists.IZZET_DELVER, max_turns=60)])
    rows, hist_tokens, differ = 0, 0, []
    none = (np.zeros(0, np.int32), np.zeros(0, np.int64))
    hist_ids = [i for i, s in enumerate(new.config['layout']['segments']) if s['name'] in hist]
    assert len(hist_ids) == 4
    for si, spec in enumerate(specs):
        for seed in range(2):
            a, b = E.Game(old_game, spec, 2, seed), E.Game(new_game, spec, 2, seed)
            k = 0
            while not a.over and k < 300:
                legal = np.asarray(a.legal(), np.int64)
                assert legal.tolist() == list(b.legal())
                if k % 3 == 0:
                    for v in range(2):
                        xa, ta = a.encode_row(v)
                        xb, tb = b.encode_row(v)
                        mine = v == a.to_move and getattr(old, 'option_pointers', False)
                        oa = a.option_overrides(v) if mine else none
                        ob = b.option_overrides(v) if mine else none
                        rows += 1
                        hist_tokens += int(np.sum(np.isin(np.asarray(tb['t_seg']), hist_ids)))
                        ra = _eval_row(eo, old, (xa, ta, *oa), legal, a.to_move, v)
                        rb = _eval_row(en, new, (xb, tb, *ob), legal, b.to_move, v)
                        rc = _eval_row(en, new, (xa, ta, *oa), legal, a.to_move, v)
                        for name, u, w, z in zip(('priors', 'value', 'margin'), ra[:3], rb[:3], rc[:3]):
                            assert np.array_equal(np.asarray(u), np.asarray(z)), (si, seed, k, v, name, 'the old row')
                            d = float(np.max(np.abs(np.asarray(u, np.float64) - np.asarray(w, np.float64)), initial=0.0))
                            if d:
                                differ.append(d)
                x = int(legal[rng.integers(len(legal))])
                a.step(x)
                b.step(x)
                k += 1
    worst = max(differ, default=0.0)
    print(f'widen {old_game} -> {new_game}: {rows} rows, {hist_tokens} history tokens; answers not bit for bit '
          f'{len(differ)} of {3 * rows}, worst |diff| {worst:.3g}')
    assert rows > 100 and hist_tokens > 5 * rows, (rows, hist_tokens)
    assert worst <= 1e-6, worst


@pytest.mark.parametrize('old_version, old_features', [(4, 33652), (5, 37620), (6, 44212)])
def test_the_encoding_guard_refuses_an_older_network_and_takes_a_v7_one(tmp_path, old_version, old_features):
    """ENGINE.md 61, 100.5, 124.2: zero-core's encoding guard (`zero.net.check_encoding`, its
    docs/az.md 10.4) on this build (layout v7): a layout v4, v5 or v6 token network is refused
    wherever it is loaded - net.load, a run's evaluator, the replay recorder - naming both sides
    (33,652, 37,620 or 44,212 -> 56,384 features, layout v7); its fork_run widen is taken and
    written as a v7 network; a new network records layout version 7, and a v7 network recorded as
    another version is refused."""
    import os
    import torch
    import mtgz.az as A
    from mtgz.az import replays
    from zero.net import (EncodingMismatch, TokenNet, check_checkpoint, check_encoding, encoding_mismatch, load,
                          make_net, save, widen)
    info = G.info('mtg_v7')
    with open(os.path.join(os.path.dirname(A.__file__), f'layout_v{old_version}.json'), encoding='utf-8') as f:
        v4 = json.load(f)
    torch.manual_seed(4)
    old = TokenNet(old_features, info['num_actions'], v4, d=16, layers=1, heads=2, ff=32, game='mtg_v7').eval()
    p4 = str(tmp_path / 'old.pt')
    save(old, p4, {'iter': 3})
    with pytest.raises(EncodingMismatch) as e:
        load(p4)
    msg = str(e.value)
    assert f'features {old_features} -> 56384' in msg and f'token layout v{old_version} (11 segments' in msg
    assert 'token layout v7 (25' in msg       # (25 segments: ENGINE.md 142.7, 142.8, 142.12) and 'tools/fork_run.py' in msg
    R = run.Run(str(tmp_path / 'r'), run.resolve_config(run.parse(['--run', 'x', '--preset', 'mtg-smoke']), {}))
    with pytest.raises(EncodingMismatch):
        R.evaluator(p4)
    with pytest.raises(EncodingMismatch):
        replays.check_encoding(p4)
    # fork_run's route: widened, then a network of this build's encoding (recording layout v7)
    new = widen(old, info['num_features'], info['num_actions'], layout=A.LAYOUT)
    assert new.config['layout']['version'] == 7 and encoding_mismatch(new.config) is None
    p5 = str(tmp_path / 'v7.pt')
    save(new, p5)
    check_checkpoint(p5)
    replays.check_encoding(p5)
    load(p5, game='mtg_v7')
    m = make_net(info, 'mtg_v7', 'tokens', 16, 1, heads=2)
    assert m.config['layout']['version'] == 7 and encoding_mismatch(m.config) is None
    with pytest.raises(EncodingMismatch, match='token layout version 8 -> 7'):
        check_encoding(dict(m.config, layout=dict(m.config['layout'], version=8)))
    # a v7 network without a recorded version: judged by its structure
    assert encoding_mismatch(dict(m.config, layout={k: v for k, v in m.config['layout'].items() if k != 'version'})) is None
    # the draft network: its own game and layout (draft_v2)
    d = make_net(G.info('team_draft'), 'team_draft', 'tokens', 16, 1, heads=2)
    assert d.config['layout']['version'] == 2 and encoding_mismatch(d.config) is None
    with pytest.raises(EncodingMismatch, match="game 'team_draft' -> 'mtg_v7'"):
        check_encoding(d.config, 'mtg_v7')


def test_a_bigger_network_distilled_on_delver_shards_reads_layout_v7(tmp_path):
    """ENGINE.md 62: zero-core's distillation (tools/distill.py) on Delver mirror self-play shards of
    this build: a token network of another size trained on a small teacher's answers, held out on
    another shard; the student is a layout v7 network (version recorded, the encoding guard accepts
    it), its record in the checkpoint, and it moved toward its teacher."""
    import os
    import sys
    import torch
    from mtgz.az import decklists
    from zero.data import ShardWriter
    from zero.net import load, make_net, save
    info = G.info('mtg_v7')
    spec = decklists.mirror_spec(decklists.IZZET_DELVER, max_turns=60)
    from zero.data import shard_format
    meta = {'game': 'mtg_v7', 'features': info['num_features'], 'actions': info['num_actions'],
            **shard_format({'shard_sparse': 1}, info)}       # (layout v7: sparse v2 shards, R8)
    for name, seed in (('iter_0001', 3), ('iter_0002', 4)):
        seat = G.nn_seat('m', 4, leaf_value_view='root', selfplay=True, sims_fast=2, p_full=0.5, temp_moves=10)
        drv = G.Driver('mtg_v7', [[seat, seat]] * 2, spec=spec, concurrency=2, threads=1, seed=seed, record=True,
                       max_steps=20000)
        w = ShardWriter(str(tmp_path / 'data' / name), 'c00', rows=4096, meta=meta)
        drive(drv, {'m': UniformEvaluator()}, on_batch=lambda lb: w.add(drv.take_samples()))
        w.add(drv.take_samples())
        assert w.close()['samples'] > 50
    torch.manual_seed(0)
    t = make_net(info, 'mtg_v7', 'tokens', 32, 1, heads=2)
    with torch.no_grad():
        for lin in (t.gen, t.ptr):                  # a teacher with a policy (they start at zero)
            lin.weight.normal_(0, 0.3)
            lin.bias.normal_(0, 0.3)
    tp, out = str(tmp_path / 'teacher.pt'), str(tmp_path / 'student.pt')
    save(t, tp, {'iter': 3})
    sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), 'tools'))
    import distill
    assert distill.main([tp, out, '--data', str(tmp_path / 'data' / 'iter_0001'), '--heldout',
                         str(tmp_path / 'data' / 'iter_0002'), '--hidden', '48', '--blocks', '2', '--heads', '2',
                         '--steps', '40', '--batch', '64', '--lr', '2e-3', '--warmup', '5', '--eval-every', '0',
                         '--torch-threads', '1', '--normal-priority']) == 0
    s, extra = load(out, game='mtg_v7')
    assert (s.config['d'], s.config['layers'], s.config['layout']['version']) == (48, 2, 7)
    h = extra['distill']['heldout']
    assert [x['step'] for x in h] == [0, 40] and h[-1]['policy_kl'] < h[0]['policy_kl']
    assert extra['teacher_extra'] == {'iter': 3} and extra['distill']['student_net']['params'] == s.n_params()


def test_replays_leaf_view():
    """Recorded games search with root view whenever the run trains with it (ENGINE.md 67), even
    when its evaluation setting is still the default mover; otherwise with the run's own."""
    from mtgz.az import replays
    assert replays.leaf_view({'selfplay_leaf_value_view': 'root', 'eval_leaf_value_view': 'mover'}) == 'root'
    assert replays.leaf_view({'selfplay_leaf_value_view': 'root'}, selfplay=True) == 'root'
    assert replays.leaf_view({'eval_leaf_value_view': 'root'}) == 'root'
    assert replays.leaf_view({'selfplay_leaf_value_view': 'mover'}) == 'mover'
    assert replays.leaf_view({}) == 'mover'

def test_replays_root_search():
    """Recorded games search with the Gumbel root whenever the run trains with it (ENGINE.md 68), as
    with the leaf view; otherwise with the run's own; a Gumbel seat's minor decisions get the minor
    budget's schedule (zero-core docs/search.md 3.7)."""
    from mtgz.az import replays
    assert replays.root_search({'selfplay_root_search': 'gumbel', 'eval_root_search': 'puct'}) == 'gumbel'
    assert replays.root_search({'selfplay_root_search': 'gumbel'}, selfplay=True) == 'gumbel'
    assert replays.root_search({'eval_root_search': 'gumbel'}) == 'gumbel'
    assert replays.root_search({'eval_root_search': 'gumbel'}, selfplay=True) == 'puct'
    assert replays.root_search({}) == 'puct'


def test_a_belief_teacher_distils_into_a_student_with_its_head_on_delver_view_rows(tmp_path):
    """ENGINE.md 62.9: the main line's shape on Delver shards of this build - the belief target recorded
    (aux) and value-only rows (view samples 0.5) - and a teacher with the belief head (a random last
    layer: a head that predicts something); zero-core's distillation gives the student the head (the
    game's targets: the belief search's check passes), distils it and reports both kinds of row; the
    student's record and log carry the head and the value-only rows."""
    import os
    import sys
    import torch
    from mtgz.az import decklists
    from zero.data import ShardWriter
    from zero.net import check_belief_head, load, make_net, save
    info = G.info('mtg_v7')
    spec = decklists.mirror_spec(decklists.IZZET_DELVER, max_turns=60)
    from zero.data import shard_format
    meta = {'game': 'mtg_v7', 'features': info['num_features'], 'actions': info['num_actions'],
            **shard_format({'shard_sparse': 1}, info)}       # (layout v7: sparse v2 shards, R8)
    for name, seed in (('iter_0001', 3), ('iter_0002', 4)):
        seat = G.nn_seat('m', 4, leaf_value_view='root', selfplay=True, sims_fast=2, p_full=0.5, temp_moves=10, view_samples=0.5)
        drv = G.Driver('mtg_v7', [[seat, seat]] * 2, spec=spec, concurrency=2, threads=1, seed=seed, record=True,
                       max_steps=20000, aux=True)
        w = ShardWriter(str(tmp_path / 'data' / name), 'c00', rows=4096, meta=meta)
        drive(drv, {'m': UniformEvaluator()}, on_batch=lambda lb: w.add(drv.take_samples()))
        w.add(drv.take_samples())
        assert w.close()['samples'] > 50
    torch.manual_seed(0)
    belief = mtgz.az.PACKAGE.aux_of('mtg_v7')   # (the hand's and the deck's targets, docs/ENGINE.md 102.4)
    t = make_net(info, 'mtg_v7', 'tokens', 32, 1, heads=2, aux=belief)
    with torch.no_grad():
        for lin in (t.gen, t.ptr, t.aux_head[2]):
            lin.weight.normal_(0, 0.3)
            lin.bias.normal_(0, 0.3)
    tp, out = str(tmp_path / 'teacher.pt'), str(tmp_path / 'student.pt')
    save(t, tp, {'iter': 3})
    sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), 'tools'))
    import distill
    assert distill.main([tp, out, '--data', str(tmp_path / 'data' / 'iter_0001'), '--heldout',
                         str(tmp_path / 'data' / 'iter_0002'), '--hidden', '48', '--blocks', '2', '--heads', '2',
                         '--steps', '40', '--batch', '64', '--lr', '2e-3', '--warmup', '5', '--eval-every', '0',
                         '--torch-threads', '1', '--normal-priority']) == 0
    s, extra = load(out, game='mtg_v7')
    check_belief_head(s, 'mtg_v7')                        # what selfplay_ / eval_belief_tilt ask of a checkpoint
    assert s.config['aux'] == belief and s.config['layout']['version'] == 7
    h = extra['distill']['heldout']
    assert h[-1]['aux']['belief']['kl'] < h[0]['aux']['belief']['kl'] and h[-1]['policy_kl'] < h[0]['policy_kl']
    assert h[-1]['view']['rows'] > 0 and h[-1]['decision']['rows'] > 0
    start = json.loads(open(out + '.log.jsonl').readline())
    assert start['aux'] == belief and start['train_view_rows'] > 0 and start['train_aux_rows'] == start['train_rows']


def test_old_runs_stay_layout_v7_and_new_runs_are_layout_v8(tmp_path):
    """ENGINE.md 236.9: the game `mtg` is layout v8 - every preset's and the package's default, recorded with
    `game_layout` 8 - and `mtg_v7` layout v7, the compatibility game. Everything made before layout v8 names `mtg` WITHOUT
    a layout record, and zero-core's game alias (`mtgz.az.GAME_ALIASES`, zero-core docs/az.md 73) reads it as `mtg_v7`: a
    run directory whose config.json saves `"game": "mtg"` and whose checkpoint's config records `mtg` (an old run re-pinned
    onto this main, no fork, no file rewritten) resolves as `mtg_v7` - its saved settings win over the preset, and the
    preset's `mtg` never lends it a layout record - its game's layout is v7 and its checkpoint loads; loading that
    checkpoint as `mtg` is refused (the encoding guard), and so is moving the run by `--game-layout 8`. A new run of the same
    preset is `mtg` with `game_layout` 8, layout v8, and its networks record it. A tool loads a checkpoint as the game it
    records (`mtgz.az.layouts`) and refuses a second layout in one process. Since layout v9 (ENGINE.md 286) `mtg` is layout
    v9 (`game_layout` 9) and what recorded `mtg` with `game_layout` 8 reads as `mtg_v8` (the alias's revisions)."""
    import os
    import torch
    import mtgz.az as A
    from mtgz.az import layouts as L
    from zero import package
    from zero.net import EncodingMismatch, TokenNet, check_checkpoint, make_net, save
    assert A.PACKAGE.game == 'mtg' and L.GAME == 'mtg' and L.GAME_V7 == 'mtg_v7'
    assert A.PACKAGE.game_aliases == {'mtg': {'layout': 9, 'before': 'mtg_v7', 'revisions': {8: 'mtg_v8'}},
                                      'mtg_eoe': {'layout': 7, 'before': 'mtg_eoe_v6'}}
    mtg_presets = [p for p in A.PRESETS.values() if p.get('game') in L.GAMES]
    assert mtg_presets and all(p['game'] == 'mtg' and 'game_layout' not in p for p in mtg_presets)
    assert package.active().tokens_of('mtg_v7')['version'] == 7 and package.active().tokens_of('mtg_v8')['version'] == 8
    assert package.active().tokens_of('mtg')['version'] == 9
    assert len(G.info('mtg_v7')['tails']) == 21 and len(G.info('mtg_v8')['tails']) == 27 and len(G.info('mtg')['tails']) == 31
    info = G.info('mtg_v7')
    torch.manual_seed(1)
    old = TokenNet(info['num_features'], info['num_actions'], A.LAYOUT, d=16, layers=1, heads=2, ff=32, game='mtg_v7').eval()
    old.config['game'] = 'mtg'                       # (a checkpoint of before layout v8: the name, no layout record)
    run_dir = tmp_path / 'old-run'
    (run_dir / 'models').mkdir(parents=True)
    ck = str(run_dir / 'models' / 'iter_0003.pt')
    save(old, ck, {'iter': 3})
    assert torch.load(ck, weights_only=False)['config']['game'] == 'mtg'
    assert 'game_layout' not in torch.load(ck, weights_only=False)['config']
    with open(run_dir / 'config.json', 'w', encoding='utf-8') as f:
        json.dump(dict(A.PRESETS['delver-mirror'], game='mtg', preset='delver-mirror'), f)
    with open(run_dir / 'config.json', encoding='utf-8') as f:
        saved = json.load(f)
    assert 'game_layout' not in saved
    cfg = run.resolve_config(run.parse(['--run', str(run_dir)]), saved)
    assert (cfg['game'], cfg['game_layout']) == ('mtg_v7', None)
    assert package.active().tokens_of(cfg['game'])['version'] == 7
    # (the config as zero.run writes it back reads as the same game on every later start)
    again = run.resolve_config(run.parse(['--run', str(run_dir)]), json.loads(json.dumps(cfg)))
    assert (again['game'], again['game_layout']) == ('mtg_v7', None)
    assert run.resolve_config(run.parse(['--run', str(run_dir), '--game', 'mtg']), saved)['game'] == 'mtg_v7'
    check_checkpoint(ck, cfg['game'])
    with pytest.raises(EncodingMismatch):
        check_checkpoint(ck, 'mtg')
    moved = run.resolve_config(run.parse(['--run', str(run_dir), '--game-layout', '8']), saved)
    assert moved['game'] == 'mtg_v8'
    with pytest.raises(EncodingMismatch):
        check_checkpoint(ck, moved['game'])          # (a layout move is a fork, never a resume)
    new = run.resolve_config(run.parse(['--run', str(tmp_path / 'new-run'), '--preset', 'delver-mirror']), {})
    assert (new['game'], new['game_layout']) == ('mtg', 9) and package.active().tokens_of(new['game'])['version'] == 9
    net8 = make_net(G.info('mtg'), 'mtg', 'tokens', 16, 1, heads=2)
    assert (net8.config['game'], net8.config['game_layout']) == ('mtg', 9)
    ck8 = str(tmp_path / 'v8.pt')
    save(net8, ck8, {'iter': 0})
    assert L.checkpoint_game(ck8) == 'mtg'
    with pytest.raises(EncodingMismatch):
        check_checkpoint(ck8, 'mtg_v7')
    assert L.checkpoint_game(ck) == 'mtg_v7'
    m, _ = L.load(ck)
    assert L.model_game(m) == 'mtg_v7' and L.record_game({}) == 'mtg_v7' and L.record_game({'game': 'mtg'}) == 'mtg_v7'
    assert L.record_game({'game': 'mtg', 'game_layout': 8}) == 'mtg_v8' and L.record_game({'game': 'mtg_v7'}) == 'mtg_v7'
    assert L.record_game({'game': 'mtg', 'game_layout': 9}) == 'mtg' and L.record_game({'game': 'mtg_v8'}) == 'mtg_v8'
    assert L.stamp('mtg') == {'game': 'mtg', 'game_layout': 9} and L.stamp('mtg_v7') == {'game': 'mtg_v7'}
    with pytest.raises(package.GameAliasError):
        L.record_game({'game': 'mtg', 'game_layout': 10})
    L._USED = None
    try:
        L.use('mtg_v7')
        assert L.current() == 'mtg_v7'
        with pytest.raises(ValueError, match='cannot share'):
            L.use('mtg')
    finally:
        L._USED = None
    assert L.current() == 'mtg'
    with pytest.raises(ValueError, match='different games'):
        L.same_game('mtg_v7', 'mtg')
    assert os.path.exists(ck)
