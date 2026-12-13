"""The search smoke (docs/ENGINE.md 15): zero-core's Rust driver and search play the game `mtg`
with a uniform evaluator (no network, no GPU) and self-play seats as a run preset sets them
(determinized worlds, playout caps, minor decisions, records), over several driver seeds and
specs. Every game must end and nothing may panic. A gate before pinning an engine for a run:
self-play search reaches states that random play (tests/fuzz.rs) does not.

  python tools/search_smoke.py                                   # seeds 0-3 x specs random,eval,match
  python tools/search_smoke.py --seeds 0-15 --games 400 --threads 8 --sims 64 --preset mtg-3
  python tools/search_smoke.py --specs team_draft,team_draft_2v2 --seeds 0-1
  python tools/search_smoke.py --specs delver --preset delver-mirror   # the constructed Delver mirror
  python tools/search_smoke.py --specs delver_bo3 --preset delver-bo3-smoke   # its best-of-three
  python tools/search_smoke.py --specs eoe,eoe_eval --preset eoe-1     # EoE sealed (game mtg_eoe)

The constructed Delver mirror (docs/ENGINE.md 54): `delver` is the preset delver-mirror's spec (both
seats the pinned 60 of data/decks/izzet_delver_8016541.json, best-of-one, constructed play's card table).
`delver_bo3` is its best-of-three (docs/ENGINE.md 120): the presets delver-mirror-bo3's and delver-bo3-smoke's spec,
both seats the full 75 (its five sideboard cards outside the cube: ENGINE.md 122), sideboarding to exactly 60, the
later games' decks hidden (the search deals them from the constructed prior), each game its own episode (ENGINE.md 121;
129.2), post-sideboard games only (every match starts at the sideboarding before game 2, game 1's result drawn: ENGINE.md
130); `delver_bo3_g1` is the same with game 1 played.

EoE sealed (docs/ENGINE.md 101, 105): `eoe` is the preset eoe-1's spec (game `mtg_eoe`: two generated Arena pools per
game, each built by the randomised builder, best-of-one on the EoE card table), `eoe_eval` its fixed evaluation pairs.

The team draft (M6 part 3, docs/ENGINE.md 45): `team_draft` (4v4) and `team_draft_2v2` draft and
build `--events` events with the self-play seat of the co-training preset (team_draft-4v4: picks
64 / 16 simulations, deckbuilding 32 / 8) and a uniform evaluator through zero-core's driver,
which parks each event at its deferred terminal; the matches of every parked event (the `mtg`
specs of `mtgz.az.drafted`) are played by a second driver of heuristic seats, and the results
resolve the event (zero-core's co-training coordinator). Every event must resolve with a sane
outcome (a team result 1 / 0 / 0.5 that its match wins give, samples emitted) and every match
must end.

Each (seed, spec) runs in a process of its own: a search worker's panic can leave zero-core's
driver waiting for ever (ENGINE.md 15), so a configuration with no batch for --stall seconds, or
over --timeout in all, is reported as a hang, with the panic messages it printed. The engine is
this checkout's mtgz/_engine.pyd (bash tools/build_py.sh). Exit code 0 iff every configuration
finished cleanly.
"""
import argparse
import json
import os
import sys
import threading
import time
from concurrent.futures import ThreadPoolExecutor

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import proctree  # noqa: E402  (tools/proctree.py)

SPECS = {
    # the self-play spec of the runs (new random decks every game)
    'random': {'max_turns': 60, 'eval_decks': 16, 'eval_seed': 1},
    # the evaluation decks (16 fixed pairs)
    'eval': {'max_turns': 60, 'eval_decks': 16, 'eval_seed': 1, 'decks': 'eval'},
    # no mulligans, more lands (other openings)
    'nomull': {'max_turns': 60, 'mulligans': False, 'lands': [18, 20]},
    # best-of-three matches with sideboarding, decks from random pools (M8b, docs/ENGINE.md 36)
    'match': {'max_turns': 60, 'eval_decks': 16, 'eval_seed': 1, 'format': 'bo3'},
    # ... on the fixed evaluation pools
    'match_eval': {'max_turns': 60, 'eval_decks': 16, 'eval_seed': 1, 'format': 'bo3', 'decks': 'eval'},
    # ... each game its own episode (docs/ENGINE.md 121: zero-core chains the episodes of a match)
    'match_games': {'max_turns': 60, 'eval_decks': 16, 'eval_seed': 1, 'format': 'bo3', 'game_episodes': True},
}
# team draft events (M6 part 3): (players, the team_draft spec); their matches as a co-training run plays them
# the Legacy Izzet Delver mirror (docs/ENGINE.md 54): the preset delver-mirror's spec

def _lay():
    """mtgz.az.layouts (docs/ENGINE.md 236): the game - layout v8 `mtg` or v7 `mtg_v7` - of the checkpoints this tool loads
    (`load_used`), every game it plays and encodes (`current`: layout v8 until a checkpoint is loaded)."""
    from mtgz.az import layouts
    return layouts

def _mirror(deck):
    with open(os.path.join(ROOT, 'data', 'decks', deck + '.json'), encoding='utf-8') as f:
        main = [name for n, name in json.load(f)['main'] for _ in range(n)]
    return {'max_turns': 60, 'mulligans': True, 'constructed': True, 'decks': {'p0': main, 'p1': main}}


SPECS['delver'] = _mirror('izzet_delver_8016541')


# its best-of-three (docs/ENGINE.md 120): the presets' spec - the full 75, one episode per game (ENGINE.md 121, 129.2),
# post-sideboard games only (ENGINE.md 130: every match starts at the sideboarding before game 2); `delver_bo3_g1` the
# same matches with game 1 played
def _mirror_bo3(deck, start_game):
    # (mtgz/az/decklists.py loaded by its path: json only, without the package's registration)
    import importlib.util
    spec = importlib.util.spec_from_file_location('_decklists', os.path.join(ROOT, 'mtgz', 'az', 'decklists.py'))
    decklists = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(decklists)
    return json.loads(decklists.mirror_bo3_spec(deck, game_episodes=True, start_game=start_game))


SPECS['delver_bo3'] = _mirror_bo3('izzet_delver_8016541', 2)
SPECS['delver_bo3_g1'] = _mirror_bo3('izzet_delver_8016541', 1)
# Edge of Eternities sealed (docs/ENGINE.md 101, 105): the game `mtg_eoe` (`mtg` on the EoE card table, its own identity
# space), each game two generated Arena pools built by the randomised builder; `eoe_eval` its evaluation pairs
SPECS['eoe'] = {'sealed': {'set': 'eoe', 'collation': 'arena'}, 'max_turns': 60, 'eval_decks': 64, 'eval_seed': 1}
SPECS['eoe_eval'] = dict(SPECS['eoe'], decks='eval')
# the game of a spec that is not `mtg`'s
GAMES = {'eoe': 'mtg_eoe', 'eoe_eval': 'mtg_eoe'}
DRAFT_SPECS = {
    'team_draft': (8, {'build_sims_div': 2}),
    'team_draft_2v2': (4, {'build_sims_div': 2}),
}
DRAFT_PRESET = 'team_draft-4v4'
# the specs a run carries itself: `preset` = --preset's spec and game, `run` = the --run-config run's
OWN_SPECS = ('preset', 'run')


def one_draft(seed, spec, events, threads, conc, stall):
    """One team draft configuration (module docs) -> a result dict."""
    sys.path.insert(0, ROOT)
    import mtgz.az  # noqa: F401  (registers the game package)
    from mtgz.az import drafted
    from zero import games as G
    from zero.cotrain import BIG, Coordinator, run_pair
    from zero.infer import UniformEvaluator
    from zero.run import DEFAULTS, PRESETS
    players, dspec = DRAFT_SPECS[spec]
    c = dict(DEFAULTS, **PRESETS[DRAFT_PRESET])
    seat = G.nn_seat('m', c['sims'], c['c_puct'], True, c['alpha'], c['eps'], c['temp_moves'], c['sims_fast'],
                     c['p_full'], c['chance_k'], c['margin_w'], bool(c['redet']), c.get('policy_target', 'visits'),
                     c.get('cq_c_visit', 50.0), c.get('cq_c_scale', 1.0))
    pdrv = G.Driver('team_draft', [[seat] * players] * events, spec=json.dumps(dspec), concurrency=min(conc, events),
                    seed=seed, threads=threads, groups=c['groups'], record=True, max_steps=20_000)
    h = G.seat_dict('heuristic')
    rdrv = G.Driver(_lay().current(), [[h, h]], spec='{"format": "bo3"}', concurrency=64, seed=seed + 1, threads=threads,
                    groups=2, max_steps=60_000, rolling=True, queue_only=True)
    t0 = time.time()
    last = [time.time()]
    samples = [0]
    parked = [0]

    def watchdog():
        while True:
            time.sleep(1)
            if time.time() - last[0] > stall:
                print(f'HANG: no batch for {stall:.0f} s (a search worker panicked?)', file=sys.stderr, flush=True)
                os._exit(3)

    threading.Thread(target=watchdog, daemon=True).start()

    def on_primary(d):
        last[0] = time.time()
        s = d.take_samples()
        if s is not None:
            samples[0] += len(s['player'])
        parked[0] = max(parked[0], d.stats()['parked_bytes'])

    def on_resolver(d):
        last[0] = time.time()

    co = Coordinator(drafted.episodes, drafted.results)
    run_pair(co, pdrv, {'m': UniformEvaluator()}, rdrv, {}, on_primary=on_primary, on_resolver=on_resolver,
             resume=(BIG, 0))
    on_primary(pdrv)
    rows = pdrv.take_results()
    matches = co.take_rows()
    st = pdrv.stats()
    t, nm = players // 2, {8: 12, 4: 4}[players]
    bad = []
    for r in rows:
        res, sc = r['result'], r['scores']
        team = (round(res[0] * t, 6), round(res[1] * t, 6))
        want = (1.0, 0.0) if sc[0] > sc[1] else (0.0, 1.0) if sc[1] > sc[0] else (0.5, 0.5)
        if not r['over'] or abs(sum(res) - 1) > 1e-5 or team != want or sc[0] + sc[1] > nm or len(res) != players:
            bad.append(r)
    return {'seed': seed, 'spec': spec, 'games': len(rows), 'unfinished': len(bad) + pdrv.pending,
            'matches': len(matches), 'matches_unfinished': sum(1 for m in matches if not m['over']),
            'team_a_wins': sum(1 for r in rows if r['result'][0] > r['result'][1]),
            'draws': sum(1 for r in rows if r['result'][0] == r['result'][1]),
            'decisions': sum(r['decisions'] for r in rows), 'samples': samples[0], 'sims': st['sims'],
            'parked': st['deferred'], 'parked_mb_max': round(parked[0] / 1e6, 2),
            'seconds': round(time.time() - t0, 1)}


# the run's self-play seat settings a uniform evaluator cannot answer: the root belief (its tilts deal the hidden
# cards by the network's auxiliary head, which a uniform evaluator does not have); left out, and named in the output
UNIFORM_DROPS = ('selfplay_belief_tilt', 'selfplay_belief_tilts')


def smoke_config(preset, run_config=None):
    """The run settings the smoke plays: a run's config.json (--run-config) over zero-core's DEFAULTS, else the
    preset's (`import mtgz.az` first: the package's presets)."""
    from zero import package
    from zero.run import DEFAULTS, PRESETS
    if run_config:
        with open(run_config, encoding='utf-8') as f:
            saved = json.load(f)
        # (the run's game as the run resolves it: `mtg` without a layout record is `mtg_v7`, ENGINE.md 236.9)
        return package.set_game(dict(DEFAULTS, **saved), package.record_game(saved))
    c = dict(DEFAULTS, **PRESETS[preset])
    # (a preset's game is a first start's: the name's current layout, `mtg` = layout v8)
    return package.set_game(c, package.resolve_game(c['game'], package.active().layout_of(c['game'])))


def smoke_seat(c, sims):
    """The run's own self-play seat - zero.run.Run.nn_seat, so every seat setting a run passes (the move rule, the
    completed-Q target and transforms, the value choice, eval_cache, resignation, the root search, the minor
    decisions' sims, ...; the smoke built only eleven of them before, docs/ENGINE.md 143) - at the smoke's `sims`
    (sims_fast = sims // 4), without UNIFORM_DROPS -> (seat, the dropped settings that were on)."""
    import types

    from zero.run import Run
    c = dict(c, sims=sims, sims_fast=max(1, sims // 4))
    dropped = [k for k in UNIFORM_DROPS if c.get(k)]
    c.update(selfplay_belief_tilt=0.0, selfplay_belief_tilts={})
    return Run.nn_seat(types.SimpleNamespace(cfg=c), 'm', sims, selfplay=True), dropped


def one(seed, spec, games, threads, sims, conc, preset, stall, run_config=None):
    """One configuration, in this process: -> a result dict (raises on a driver error; exits
    with code 3 when no batch comes for `stall` seconds). The spec `preset` / `run` is the preset's / the
    --run-config run's own spec and game."""
    sys.path.insert(0, ROOT)
    import mtgz.az  # noqa: F401  (registers the game package)
    from zero import games as G
    from zero.infer import UniformEvaluator, drive
    c = smoke_config(preset, run_config)
    seat, dropped = smoke_seat(c, sims)
    if spec in OWN_SPECS:
        spec_obj, game = json.loads(c['spec'] or '{}'), c['game']
    else:
        spec_obj, game = SPECS[spec], GAMES.get(spec, _lay().GAME)
    # (a match is up to three games: three times the step cap)
    steps = c['max_steps'] * (3 if spec_obj.get('format') == 'bo3' else 1)
    drv = G.Driver(game, [[seat, seat]] * games, spec=json.dumps(spec_obj), concurrency=conc,
                   seed=seed, threads=threads, groups=c['groups'], record=True, max_steps=steps)
    # (the uniform evaluator reads no tail token: the batches leave them out rather than make the history's tokens
    # dense on this thread - zero-core docs/search.md 2.23, docs/ENGINE.md 287.16)
    drv.set_batch_tails(False)
    t0 = time.time()
    last = [time.time()]

    def watchdog():
        # With a uniform evaluator a batch comes every few milliseconds: a minute without one is
        # the driver waiting for a group whose worker died (ENGINE.md 15), not a slow search.
        while True:
            time.sleep(1)
            if time.time() - last[0] > stall:
                print(f'HANG: no batch for {stall:.0f} s (a search worker panicked?)', file=sys.stderr, flush=True)
                os._exit(3)

    threading.Thread(target=watchdog, daemon=True).start()

    def on_batch(lb):
        last[0] = time.time()
        drv.take_samples()

    drive(drv, {'m': UniformEvaluator()}, on_batch=on_batch)
    res = drv.take_results()
    st = drv.stats()
    out = {'seed': seed, 'spec': spec, 'games': len(res), 'unfinished': sum(1 for r in res if not r['over']),
           'decisions': sum(r['decisions'] for r in res), 'sims': st['sims'], 'seconds': round(time.time() - t0, 1),
           'dropped': dropped}
    eps = [e for r in res for e in r.get('episodes') or ()]
    if eps:
        out['episodes'] = len(eps)                 # (a chained spec, docs/ENGINE.md 121: the matches' games)
    return out


def parse_seeds(s):
    out = []
    for part in s.split(','):
        a, _, b = part.partition('-')
        out += list(range(int(a), int(b) + 1)) if b else [int(a)]
    return out


def run_configuration(spec, seed, a):
    """One (seed, spec) configuration, as its own subprocess (module docs: a search worker's panic
    can hang zero-core's driver, so each gets its own process to kill cleanly); -> (report lines,
    a `(seed, spec, what)` tuple if it failed else None). Pure function of its arguments (seeds are
    fixed), so running several at once (--jobs) changes nothing about any one configuration's
    result - only how many run at the same time."""
    cmd = [sys.executable, os.path.abspath(__file__), '--one', str(seed), spec, '--games', str(a.games),
           '--events', str(a.events),
           '--threads', str(a.threads), '--sims', str(a.sims), '--conc', str(a.conc), '--preset', a.preset,
           '--stall', str(a.stall)] + (['--run-config', a.run_config] if a.run_config else [])
    t = time.time()
    # (tools/proctree.py: the timeout bounds the configuration's process and anything it started - subprocess.run
    # killed the direct child only, then waited for whatever still held its pipes: docs/ENGINE.md 143)
    out, err, code = proctree.run(cmd, cwd=ROOT, env=dict(os.environ, RUST_BACKTRACE=os.environ.get('RUST_BACKTRACE', '1')),
                                  timeout=a.timeout, merge=False)
    lines = []
    bad = None
    line = next((x for x in out.splitlines() if x.startswith('RESULT ')), None)
    if code == 0 and line and spec in DRAFT_SPECS:
        r = json.loads(line[7:])
        ok = r['games'] == a.events and not r['unfinished'] and not r['matches_unfinished']
        lines.append(f'{"ok   " if ok else "BAD  "} seed {seed} {spec}: {r["games"]} events resolved ({r["unfinished"]} '
                      f'bad or pending; team A won {r["team_a_wins"]}, {r["draws"]} drawn), {r["matches"]} matches '
                      f'({r["matches_unfinished"]} unfinished), {r["decisions"]} draft decisions, {r["samples"]} samples, '
                      f'{r["sims"]} sims, {r["parked"]} parked, parked records max {r["parked_mb_max"]} MB, '
                      f'{r["seconds"]} s')
        if not ok:
            bad = (seed, spec, 'events missing, unresolved or insane, or matches unfinished')
    elif code == 0 and line:
        r = json.loads(line[7:])
        eps = f' ({r["episodes"]} episodes: their games)' if 'episodes' in r else ''
        lines.append(f'ok    seed {seed} {spec}: {r["games"]} games{eps} ({r["unfinished"]} unfinished), '
                      f'{r["decisions"]} decisions, {r["sims"]} sims, {r["seconds"]} s')
        if r.get('dropped'):
            lines.append(f'      (the seat without {", ".join(r["dropped"])}: a uniform evaluator has no auxiliary head)')
        if r['games'] != a.games or r['unfinished']:
            bad = (seed, spec, 'games missing or unfinished')
    else:
        what = {'timeout': 'HANG (timeout)', 3: 'HANG (stalled)'}.get(code, f'FAIL (exit {code})')
        err_lines = err.splitlines()
        # each panic's location and message (the next line), the driver's error
        panics = [x for i, x in enumerate(err_lines) if 'panicked at' in x or
                  (i and 'panicked at' in err_lines[i - 1]) or x.startswith(('RuntimeError', 'HANG'))]
        lines.append(f'{what} seed {seed} {spec} after {time.time() - t:.0f} s')
        for x in (panics or err_lines[-20:]):
            lines.append('    ' + x[:2000])
        bad = (seed, spec, what)
    return lines, bad


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    ap.add_argument('--seeds', default='0-3', help='driver seeds: 0-3 or 0,5,9')
    ap.add_argument('--specs', default='random,eval,match', help=f'comma-separated, of {sorted(SPECS)}')
    ap.add_argument('--games', type=int, default=400)
    ap.add_argument('--events', type=int, default=24, help='team draft events per configuration')
    ap.add_argument('--threads', type=int, default=8)
    ap.add_argument('--sims', type=int, default=64)
    ap.add_argument('--conc', type=int, default=256)
    ap.add_argument('--preset', default='mtg-3', help='the run preset whose self-play seat is used (zero.run.Run.nn_seat: '
                    'every seat setting of the preset; spec `preset` = its own spec and game)')
    ap.add_argument('--run-config', default=None, help="a run's config.json: its self-play seat instead of --preset's "
                    "(spec `run` = its own spec and game)")
    ap.add_argument('--timeout', type=float, default=1800, help='seconds per configuration before it counts as a hang')
    ap.add_argument('--stall', type=float, default=60, help='seconds without a batch before it counts as a hang')
    ap.add_argument('--jobs', type=int, default=1, help='run this many (seed, spec) configurations at once '
                     '(each is its own subprocess with its own fixed seed already, so the per-configuration '
                     'results are identical to --jobs 1 - only the wall time changes; report lines print in the '
                     'same seed/spec order regardless of which configuration actually finishes first)')
    ap.add_argument('--one', nargs=2, metavar=('SEED', 'SPEC'), help=argparse.SUPPRESS)
    a = ap.parse_args()
    if a.one:
        if a.one[1] in DRAFT_SPECS:
            r = one_draft(int(a.one[0]), a.one[1], a.events, a.threads, a.conc, a.stall)
        else:
            r = one(int(a.one[0]), a.one[1], a.games, a.threads, a.sims, a.conc, a.preset, a.stall, a.run_config)
        print('RESULT ' + json.dumps(r), flush=True)
        return 0
    t0 = time.time()
    jobs = []
    for spec in a.specs.split(','):
        if spec not in SPECS and spec not in DRAFT_SPECS and spec not in OWN_SPECS:
            sys.exit(f'unknown spec {spec!r} (have {sorted(SPECS) + sorted(DRAFT_SPECS) + list(OWN_SPECS)})')
        if spec == 'run' and not a.run_config:
            sys.exit('spec `run` is the --run-config run\'s own spec: give --run-config')
        for seed in parse_seeds(a.seeds):
            jobs.append((spec, seed))
    bad = []
    with ThreadPoolExecutor(max_workers=max(1, a.jobs)) as ex:
        futures = [ex.submit(run_configuration, spec, seed, a) for spec, seed in jobs]
        # printed (and collected) in submission order regardless of completion order: --jobs N's
        # output is identical to --jobs 1's, only the wall time differs.
        for fut in futures:
            lines, b = fut.result()
            for line in lines:
                print(line, flush=True)
            if b:
                bad.append(b)
    print(f'search smoke: {len(bad)} failed of {len(jobs)} '
          f'configurations, {time.time() - t0:.0f} s', flush=True)
    return 1 if bad else 0


if __name__ == '__main__':
    sys.exit(main())
