"""The card floor's coverage counts (docs/ENGINE.md 285): how often each card's pool copies make the deck in a run's own
self-play, which the card floor (`sealed.deck_choice.card_floor`) draws its card seats' targets by.

A card seat (the engine: `engine/src/az/sealed/mod.rs` `card_pick`) draws a target card from its pool's distinct cards
with probability proportional to its coverage deficit max(0, target - coverage), coverage = in decks / pool copies, from
the spec's `"counts": {"<card>": [in decks, pool copies], ...}` (no counts: every card alike). Those counts are measured here, from the run's own games only -
pure self-play (DESIGN.md 0): no human or 17lands data, nothing about the set but what our decks did, so the same code
serves any set.

* **The counts** (`counts_of`): over the self-play games (never evaluation games) of a window of iterations, every
  built seat (any mode: what the network practises), its pool regenerated from the seat's `pool_seed` and the spec
  line's collation (`mtgz.sealed.engine.pool`, the engine's own generator), per card: its pool copies (n) and how many
  of them the seat's deck played (min(deck copies, n)). A seat without a pool seed (a given pool or deck) is skipped
  and counted.
* **The versions** (`<run>/card_floor/v<iter>.json`, `iter`: the window's last iteration): written by the deck
  evaluator's rolling retrain (`mtgz.sealed.rolling.retrain`, the newest `evaluator_coverage_window` iterations of its
  snapshot) when the run's spec has a card floor, and by `python -m mtgz.sealed.cardfloor table RUN --iter B` (a first
  version from the run's games, before a run adopts the floor). `rolling.selfplay_spec` writes the newest version's
  counts into every self-play spec (`with_counts`): the counts travel inside the spec (a few KB of names and integers),
  so the farm, the game log's spec line and every replay hold them - no asset, no file to find. Without a version the
  spec's own counts (none: every card weighs the same until the first version).
"""
import argparse
import json
import os
import re
import shutil
import tempfile
import time
from collections import Counter

DIR = 'card_floor'
VERSION_RE = re.compile(r'^v(\d{4,})\.json$')
FORMAT = 'mtgz-card-floor-counts'


def cdir(run):
    return os.path.join(run, DIR)


def versions(run):
    """The run's coverage versions [(iter, path)], oldest first."""
    out = []
    d = cdir(run)
    if os.path.isdir(d):
        for name in os.listdir(d):
            m = VERSION_RE.match(name)
            if m:
                out.append((int(m.group(1)), os.path.join(d, name).replace(os.sep, '/')))
    return sorted(out)


def floor_of(spec):
    """The spec's card floor (its dict) when on (a deck choice by an evaluator, share > 0), else None."""
    from .rolling import deck_choice_of
    dc = deck_choice_of(spec)
    cf = (dc or {}).get('card_floor')
    return cf if isinstance(cf, dict) and float(cf.get('share', 0) or 0) > 0 else None


def with_counts(spec, counts):
    """`spec` (JSON text) with its card floor's counts `counts` ({card: [in decks, copies]}), as JSON text."""
    sp = json.loads(spec)
    dc = sp['sealed']['deck_choice']
    dc['card_floor'] = dict(dc['card_floor'], counts={k: [int(v[0]), int(v[1])] for k, v in sorted(counts.items())})
    return json.dumps(sp)


def seat_counts(seat, pool_cards):
    """(card -> pool copies, card -> copies the deck played) of one seat: `pool_cards` its pool's names (copies
    repeated), the seat's `deck` the log's {name: copies}."""
    n = Counter(pool_cards)
    deck = seat['deck']
    return n, {c: min(int(deck.get(c, 0)), k) for c, k in n.items()}


def counts_of(games, specs, pool_of=None):
    """({card: [in decks, pool copies]}, info) over the self-play game lines `games` (their spec lines in `specs`),
    every built seat (module docs). `pool_of(seed, collation, boosters)` -> the pool's names (default: the engine's)."""
    if pool_of is None:
        from . import engine as SE

        def pool_of(seed, collation, boosters):
            return SE.pool(int(seed), collation=collation, boosters=boosters)['cards']
    made, copies = Counter(), Counter()
    info = {'games': 0, 'seats': 0, 'skipped_seats': 0, 'modes': Counter()}
    for g in games:
        sp = specs[g['spec']]
        if g.get('eval') is not None or sp.get('decks') == 'eval':
            continue
        sl = sp['sealed']
        info['games'] += 1
        for seat in g['seats']:
            if seat.get('pool_seed') is None or not sl.get('collation'):
                info['skipped_seats'] += 1
                continue
            pool = pool_of(seat['pool_seed'], sl['collation'], int(sl.get('boosters', 6)))
            n, m = seat_counts(seat, pool)
            copies.update(n)
            made.update(m)
            info['seats'] += 1
            info['modes'][seat.get('mode')] += 1
    info['modes'] = dict(info['modes'])
    return {c: [made[c], copies[c]] for c in sorted(copies)}, info


def window_games(d, lo, hi):
    """(specs, the game lines of iterations lo..hi) of a directory of game logs `d` (a run, or a retrain's snapshot:
    a record file's games by its name `records-iter_NNNN.jsonl`, a log's by their time against `d`'s metrics)."""
    from . import games as GL
    times = GL.iteration_times(d)
    specs, out = {}, []
    rec = re.compile(r'^records-iter_(\d+)\.jsonl$')
    for f in GL.files(d):
        m = rec.match(os.path.basename(f))
        fit = int(m.group(1)) if m else None
        if fit is not None and not lo <= fit <= hi:
            continue
        with open(f, encoding='utf-8', newline='') as fh:
            for n, line in enumerate(fh, 1):
                if not line.endswith('\n'):
                    break
                g = GL.parse_line(line, specs, f, n)
                if g is None:
                    continue
                it = fit if fit is not None else GL.game_iteration(g, times)
                if it is not None and lo <= it <= hi:
                    out.append(g)
    return specs, out


def publish(run, b, counts, window, info):
    """Write the version `<run>/card_floor/v<b>.json` atomically -> its path."""
    os.makedirs(cdir(run), exist_ok=True)
    dst = os.path.join(cdir(run), f'v{b:04d}.json')
    body = {'format': FORMAT, 'version': 1, 'iter': b, 'window': list(window), 'info': info, 'counts': counts,
            'time': time.time()}
    tmp = dst + f'.{os.getpid()}.tmp'
    with open(tmp, 'w', encoding='utf-8', newline='') as f:
        json.dump(body, f, indent=0, sort_keys=True)
    os.replace(tmp, dst)
    with open(os.path.join(cdir(run), 'index.jsonl'), 'a', encoding='utf-8') as f:
        f.write(json.dumps({'version': f'v{b:04d}', 'iter': b, 'window': list(window), 'cards': len(counts),
                            'seats': info.get('seats'), 'games': info.get('games'), 'time': time.time()}) + '\n')
    return dst.replace(os.sep, '/')


def load(path):
    """A version's counts ({card: [in decks, copies]})."""
    with open(path, encoding='utf-8') as f:
        v = json.load(f)
    if v.get('format') != FORMAT:
        raise ValueError(f'{path}: not a card floor counts file ({v.get("format")!r})')
    return v['counts']


def coverage(m, n):
    """The engine's coverage of a card (CardFloor::coverage): m / n (0 without copies)."""
    return m / n if n else 0.0


def summary(counts):
    """The counts' coverage spread: the median, how many cards under 5% / 10%, and those never played."""
    rates = sorted(m / n for m, n in counts.values() if n)
    never = sorted(c for c, (m, n) in counts.items() if n and m == 0)
    med = rates[len(rates) // 2] if rates else None
    return {'cards': len(rates), 'median': med, 'under_5': sum(r < 0.05 for r in rates),
            'under_10': sum(r < 0.10 for r in rates), 'never': never}


def table(run, b, window, threads=4, log=print):
    """A version of the run's iterations b - window + 1..b from its own games (the retrain's snapshot: the game log and
    the game records, mtgz.sealed.records; the replay cache shared with the retrain) -> its path. For a run about to
    adopt the floor (no retrain has written one): run it while the run is stopped (it writes the replay cache)."""
    from . import rolling as RO
    lo = b - int(window) + 1
    tmp = tempfile.mkdtemp(prefix='cardfloor-')
    try:
        info = {}
        RO.snapshot(run, lo, b, tmp, jobs=max(1, int(threads)), cache=RO.replay_cache(run), info=info, log=log)
        specs, games = window_games(tmp, lo, b)
        counts, ci = counts_of(games, specs)
        ci['data'] = {k: info.get(k) for k in ('source', 'games_records', 'games_log', 'excluded_games')}
        path = publish(run, b, counts, (lo, b), ci)
        log(f'# card floor counts {path}: {ci["seats"]} seats of {ci["games"]} games, iterations {lo}-{b}; '
            f'{json.dumps(summary(counts))}')
        return path
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    sub = ap.add_subparsers(dest='cmd', required=True)
    t = sub.add_parser('table', help="a version of the run's coverage counts from its own games")
    t.add_argument('run')
    t.add_argument('--iter', type=int, required=True, help="the window's last iteration (the version's name)")
    t.add_argument('--window', type=int, default=12)
    t.add_argument('--threads', type=int, default=4)
    s = sub.add_parser('summary', help="a counts file's coverage spread")
    s.add_argument('path')
    a = ap.parse_args(argv)
    if a.cmd == 'table':
        table(a.run, a.iter, a.window, a.threads)
    else:
        print(json.dumps(summary(load(a.path)), indent=1))


if __name__ == '__main__':
    main()
