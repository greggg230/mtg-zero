"""Which MTG layout a run, a checkpoint, a record or a farm job is (docs/ENGINE.md 236, 236.9, 284).

**Layout v9 and the EoE layout 7 (ENGINE.md 284, the game history).** The game `mtg` is layout v9 (`layout_v9.json`:
v8 plus the game history) from now on, and `mtg_v8` is layout v8: what names `mtg` with `game_layout` 8 (zero-core's
game alias `revisions`, docs/az.md 73.3) - every run, checkpoint and record made between layouts v8 and v9. The game
`mtg_eoe` is the EoE layout 7 (`layout_eoe7.json`: layout 6 plus the history), and `mtg_eoe_v6` is layout 6: what names
`mtg_eoe` without a `game_layout` (every EoE run before it). A run moves by `tools/fork_run.py <checkpoint> <new run>
--game mtg` (or `--game mtg_eoe`). The rest of this text is layout v8's change, which went the same way.

The game `mtg` was layout v8 (`layout_v8.json`) from 236: every preset, every new run, the game package's default
game, every tool that starts fresh. The game `mtg_v7` is layout v7 (`layout_v7.json`): the compatibility layout of every
run, checkpoint, farm run, campaign and record made before layout v8. Those all name `mtg` WITHOUT a layout record, and
zero-core's game alias (`mtgz.az.GAME_ALIASES` = {'mtg': {'layout': 8, 'before': 'mtg_v7'}}, zero-core docs/az.md 73)
reads every such name as `mtg_v7`; what is made from now on names `mtg` with `game_layout` 8. Inside a process every game
name is the resolved one, and a name is a layout - nothing changes layout under a run:

* **A run** plays its saved config's game: a run made before layout v8 saved `mtg` and no `game_layout`, so zero.run
  resolves it to `mtg_v7` and it resumes, re-pinned on a new main or not, as layout v7, byte for byte (its rows, its
  checkpoints, its shards, its farm jobs). A new run records `mtg` and `game_layout` 8 at its first start.
* **A checkpoint** records its game (its network config's `game`, and `game_layout` for layout v8): `load` loads it as
  that game (zero.net.load's default) and `model_game` names it, so a tool plays a network's games in that network's
  layout. Loading it as the other game is refused by zero-core's encoding guard (exit 78: "game 'mtg_v7' -> 'mtg'", the
  token layouts differ), never encoded in silence.
* **The farm**: a job carries its run's settings' game and `game_layout`; a worker built from now on plays `mtg` +
  `game_layout` 8 as layout v8 and `mtg` without one (or `mtg_v7`) as layout v7, and refuses a graph of another layout
  than its job's game. A worker of an earlier release refuses a job with `game_layout` 8 (by the run's declared setting
  classes: python_only) instead of playing layout v7 under the name.
* **A run moves** to layout v8 only by `tools/fork_run.py <its checkpoint> <new run> --game mtg` (zero-core's widen:
  v8's six segments gated at exactly 0).
"""
GAME = 'mtg'         # layout v9: the default, every new run and every tool that starts fresh (game_layout 9)
GAME_V8 = 'mtg_v8'   # layout v8: `mtg` with game_layout 8, the runs, checkpoints and records made before layout v9
GAME_V7 = 'mtg_v7'   # layout v7: the compatibility layout of the runs, checkpoints and records made before layout v8
GAMES = (GAME, GAME_V8, GAME_V7)
EOE_GAME = 'mtg_eoe'        # the EoE layout 7 (ENGINE.md 284, game_layout 7): every new EoE run
EOE_GAME_V6 = 'mtg_eoe_v6'  # layout 6: `mtg_eoe` without a game_layout, every EoE run made before the EoE layout 7
EOE_GAMES = (EOE_GAME, EOE_GAME_V6)


def checkpoint_game(path):
    """The game checkpoint `path` records (its network config's `game` with its `game_layout`, resolved)."""
    import torch
    from zero import package
    blob = torch.load(path, map_location='cpu', weights_only=False)
    cfg = blob.get('config') if isinstance(blob, dict) else None
    if not isinstance(cfg, dict) or not cfg.get('game'):
        raise ValueError(f'{path}: a checkpoint that records no game (docs/ENGINE.md 236: a layout is never guessed)')
    return package.record_game(cfg, str(path))


def checkpoint_eoe_game(path):
    """The EoE game checkpoint `path` records (`mtg_eoe` or `mtg_eoe_v6`, ENGINE.md 284): the game an EoE tool loads it
    as and plays its games in; another game is refused."""
    g = checkpoint_game(path)
    if g not in EOE_GAMES:
        raise ValueError(f'{path}: game {g!r}, not an EoE game {EOE_GAMES}')
    return g


def value_rows(model, rows):
    """Value-only rows for `model` (`NetEvaluator.evaluate`): `rows` [(head, tail)] - an engine game's `encode_row`
    pair, or a head alone (`encode`: no tail token) -> (x [B, F] float32, the evaluate keywords: the rows' tail for a
    network with tail segments - layout v9's, the EoE layout 7's history, ENGINE.md 284 - and no pointer overrides).
    A tail token for a network without tail segments is refused (zero-core R5)."""
    import numpy as np
    from zero.rows import Overrides, Tail
    heads = [r[0] if isinstance(r, tuple) else r for r in rows]
    tails = [r[1] if isinstance(r, tuple) else None for r in rows]
    x = np.stack([np.asarray(h, np.float32) for h in heads]) if heads else np.zeros((0, 0), np.float32)
    kw = {}
    n = [0 if t is None else len(t['t_seg']) for t in tails]
    if getattr(model, 'tails', None):
        w = {j: (wd, c, k) for k, (j, _n, wd, c) in enumerate(model.tail_segments())}
        cat = lambda key, dt: (np.concatenate([np.asarray(t[key], dt) for t in tails if t is not None])  # noqa: E731
                               if any(n) else np.zeros(0, dt))
        kw['tail'] = Tail(np.concatenate([[0], np.cumsum(n)]).astype(np.int64), cat('t_seg', np.uint16),
                          cat('t_slot', np.uint32), cat('t_val', np.float32), w)
    elif any(n):
        raise ValueError(f'value_rows: {sum(n)} tail tokens for a network without tail segments (zero-core R5)')
    if getattr(model, 'option_pointers', False):
        kw['ov'] = Overrides.empty(len(rows))
    return x, kw


def model_game(model):
    """The game a loaded network records (its config's, resolved by zero.net.build): the layout its games are played
    and encoded in."""
    g = (getattr(model, 'config', None) or {}).get('game')
    if not g:
        raise ValueError('a network that records no game (docs/ENGINE.md 236: a layout is never guessed)')
    return g


def load(path, device='cpu', **kw):
    """zero.net.load of checkpoint `path` as the game it records (layout v7 `mtg_v7`, v8 `mtg_v8`, v9 `mtg`; the EoE
    layouts 6 `mtg_eoe_v6` and 7 `mtg_eoe`): (model, extra)."""
    from zero.net import load as _load
    return _load(path, device, **kw)


def same_game(*games, where='the networks'):
    """The one game of several networks (a match, a pair): refused when they record different layouts."""
    gs = sorted(set(games))
    if len(gs) != 1:
        raise ValueError(f'{where} record different games {gs}: two layouts cannot play one match (docs/ENGINE.md '
                         f'236, 284; fork the older one onto the newer game with tools/fork_run.py)')
    return gs[0]


_USED = None


def use(game):
    """This process plays and encodes MTG games of `game` from now on (a tool, after loading a checkpoint: its layout);
    a second MTG layout in one process is refused (a v7 and a v8 network cannot share games). Returns `game`."""
    global _USED
    if game in GAMES:
        if _USED not in (None, game):
            raise ValueError(f'this process plays game {_USED!r} (a checkpoint loaded before), and now {game!r}: two '
                             f'layouts cannot share its games (docs/ENGINE.md 236, 284)')
        _USED = game
    return game


def current():
    """The MTG game this process plays: the one its checkpoints record (`use`, `load_used`), else layout v9's `mtg` (a
    tool that starts fresh)."""
    return _USED or GAME


def load_used(path, device='cpu', **kw):
    """`load` of checkpoint `path`, and `use` of the game it records: (model, extra)."""
    m, extra = load(path, device, **kw)
    use(model_game(m))
    return m, extra


def record_game(rec):
    """The game a game record or a stored spot names: its `game` with its `game_layout`, resolved (zero-core's game
    alias: one written before layout v8 names `mtg` and no layout record, or no game at all - layout v7's `mtg_v7`)."""
    from zero import package
    return package.record_game(rec or {}, default='mtg')


def stamp(game):
    """What a record written now names its game with: {'game': game} plus `game_layout` for layout v8 (zero-core's
    `layout_stamp`), so it reads back as the same game."""
    from zero import package
    return {'game': game, **package.layout_stamp(game)}
