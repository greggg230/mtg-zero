"""Every MTG game is root-view-only (docs/ENGINE.md 293; zero-core docs/az.md 93): a 'mover' search of any of them is
refused loudly, naming the setting, at every entry point - zero-core's driver (self-play, Elo evaluations, h2h and
compare tools, the publishers' recorders, play servers, the farm's Python remote workers: all build `Driver`), the
bindings' tree (analysis tools: position lab, blunder search, gumbel / root-view studies), the Python driver, a run's
start (a recorded config that says or implies 'mover' -> exit 78, the config untouched), a fork (unless --root-view),
and the native farm worker (tests/test_worker_farm.py::test_the_worker_refuses_a_mover_job). The migration tool moves
a recorded run on purpose, logged in the run."""
import json
import os
import random
import subprocess
import sys
import types

import pytest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)
import mtgz.az as AZ  # noqa: E402
from zero import games as G, runctl  # noqa: E402
from zero import run as R  # noqa: E402

REFUSED = "leaf_value_view 'mover' refused"
GAMES = AZ.MTG_GAMES + AZ.EOE_GAMES
SPECS = {'mtg': AZ.SPEC, 'mtg_v8': AZ.SPEC, 'mtg_v7': AZ.SPEC, 'mtg_eoe': AZ.SPEC_EOE, 'mtg_eoe_v6': AZ.SPEC_EOE}


def test_every_mtg_game_declares_itself_root_view_only():
    assert set(GAMES) == {'mtg', 'mtg_v8', 'mtg_v7', 'mtg_eoe', 'mtg_eoe_v6'}
    for g in GAMES:
        assert G.info(g)['root_view_only'] is True, g
    # the co-training draft is not a game of play (its runs keep their own settings, ENGINE.md 293)
    assert G.info('team_draft')['root_view_only'] is False


@pytest.mark.parametrize('game', GAMES)
def test_the_driver_refuses_a_mover_seat(game):
    """Self-play and evaluation seats, also one 'mover' seat beside a root one (an evaluation match); root seats
    build."""
    for selfplay in (True, False):
        mover = G.nn_seat('m', 4, selfplay=selfplay)
        root = G.nn_seat('m', 4, selfplay=selfplay, leaf_value_view='root')
        for table in ([[mover, mover]], [[root, mover]]):
            with pytest.raises(Exception, match=REFUSED):
                G.Driver(game, table, spec=SPECS[game], concurrency=1, threads=1, seed=1)
        G.Driver(game, [[root, root]], spec=SPECS[game], concurrency=1, threads=1, seed=1)


@pytest.mark.parametrize('game', GAMES)
def test_the_bindings_tree_refuses_a_mover_walk(game):
    g = G.engine().Game(game, SPECS[game], 2, 7)
    t = g.search_tree(True, 3)
    with pytest.raises(Exception, match=REFUSED):
        t.simulate(g, 1.0, 0)
    with pytest.raises(Exception, match=REFUSED):
        t.simulate(g, 1.0, 0, root_view=False, rows=True)


def test_the_python_driver_refuses_a_mover_seat():
    from zero.play import NNSeat, Slot
    with pytest.raises(ValueError, match=REFUSED):
        Slot(0, 'mtg_eoe', AZ.SPEC_EOE, [NNSeat('m', 4), 'random'], random.Random(1))


def _eoe_cfg(**kw):
    ns = type('A', (), {k: None for k in R.DEFAULTS})()
    return dict(R.resolve_config(ns, {'preset': 'eoe-smoke'}), **kw)


def test_an_evaluation_seat_of_a_mover_run_is_refused():
    """Run.play_match / zero.h2h / the publishers seat a checkpoint with its run's eval settings (Run.nn_seat): an EoE
    run that recorded 'mover' (eoe1..eoe4, eoe-rg, eoe-gw, eoe3-mctl / -mull) is refused, not switched."""
    cfg = _eoe_cfg(eval_leaf_value_view='mover')
    seat = R.Run.nn_seat(types.SimpleNamespace(cfg=cfg), 'm', 4)
    with pytest.raises(Exception, match=REFUSED):
        G.Driver('mtg_eoe', [[seat, seat]], spec=AZ.SPEC_EOE, concurrency=1, threads=1, seed=1)
    seat = R.Run.nn_seat(types.SimpleNamespace(cfg=dict(cfg, eval_leaf_value_view='root')), 'm', 4)
    G.Driver('mtg_eoe', [[seat, seat]], spec=AZ.SPEC_EOE, concurrency=1, threads=1, seed=1)


def test_a_new_run_is_root_and_a_recorded_mover_run_refuses_to_start(tmp_path):
    new = _eoe_cfg()
    assert (new['selfplay_leaf_value_view'], new['eval_leaf_value_view']) == ('root', 'root')
    assert R.root_view_refusal(new) is None
    # a recorded EoE config: 'mover' written, or the keys missing (the value its run played with)
    rec = dict(new, selfplay_leaf_value_view='mover', eval_leaf_value_view='mover', selfplay_view_samples=0.0)
    old = {k: v for k, v in rec.items() if k not in R.ROOT_VIEW_KEYS}
    for saved in (rec, old):
        run = tmp_path / f'r{len(saved)}'
        run.mkdir()
        (run / 'config.json').write_text(json.dumps(saved))
        p = subprocess.run([sys.executable, '-m', 'mtgz.az.run', '--run', str(run)], cwd=ROOT, capture_output=True,
                           text=True, encoding='utf-8', timeout=600, env=dict(os.environ, CUDA_VISIBLE_DEVICES='-1'))
        assert p.returncode == runctl.EXIT_REFUSED, p.stdout[-2000:] + p.stderr[-2000:]
        assert REFUSED in p.stderr and 'root_view_migrate.py' in p.stderr
        assert json.loads((run / 'config.json').read_text()) == saved
        assert runctl.read_state(str(run), 'run')['state'] == 'refused'
    # a flag given now cannot ask for 'mover' either
    assert REFUSED in R.root_view_refusal(_eoe_cfg(selfplay_leaf_value_view='mover'))


def test_fork_and_migration_tools(tmp_path):
    from zero.tools import fork_run as FR
    rec = _eoe_cfg(selfplay_leaf_value_view='mover', eval_leaf_value_view='mover', selfplay_view_samples=0.0)
    with pytest.raises(SystemExit, match=REFUSED):
        FR.fork_root_view(rec, {})
    over, change = FR.fork_root_view(rec, {}, root_view=True)
    assert over == FR.ROOT_VIEW_SETTINGS and change['old']['selfplay_leaf_value_view'] == 'mover'
    # tools/root_view_migrate.py <run>: this repo's script, the pinned core's tool
    run = tmp_path / 'eoe-old'
    run.mkdir()
    (run / 'config.json').write_text(json.dumps(rec))
    p = subprocess.run([sys.executable, 'tools/root_view_migrate.py', str(run)], cwd=ROOT, capture_output=True,
                       text=True, encoding='utf-8', timeout=300)
    assert p.returncode == 0, p.stderr
    got = json.loads((run / 'config.json').read_text())
    assert (got['selfplay_leaf_value_view'], got['eval_leaf_value_view'], got['selfplay_view_samples']) == ('root', 'root', 0.5)
    assert R.root_view_refusal(dict(got)) is None
    assert 'ROOT VIEW MIGRATION' in (run / 'log.txt').read_text(encoding='utf-8')
    assert (run / 'root_view_migrations.jsonl').exists()
