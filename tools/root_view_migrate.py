"""python tools/root_view_migrate.py <run>: zero-core's zero.tools.root_view_migrate (docstring below) for MTG Zero
(this checkout's pinned core, third_party/zero-core): moves a recorded run of an MTG game that recorded 'mover' leaf
values to root view + value-only samples 0.5, logged in the run (docs/ENGINE.md 293; zero-core docs/az.md 93)."""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import mtgz.az  # noqa: E402,F401  (the pinned core on sys.path + MTG Zero's game package)
from zero.tools.root_view_migrate import *  # noqa: E402,F401,F403
from zero.tools.root_view_migrate import __doc__, main, migrate  # noqa: E402,F401

if __name__ == '__main__':
    main()
