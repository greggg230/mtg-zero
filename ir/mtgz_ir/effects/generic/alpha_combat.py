"""Rules of Limited Edition Alpha's cards that rewrite combat (pool
``alpha``, lane e; docs/ENGINE.md 290.5): when a spell or ability may be
used within combat, requirements on one creature or on a player's creatures,
piles, and removal from combat. Descriptions only: the rules are the
engine's (``engine/src/alpha_e.rs``). Each is named after what the Oracle
text does; the cards that print it are named in the docstrings.

(Banding itself is a keyword, ``keyword_vocab.KeywordKind.BANDING``.)"""

from __future__ import annotations

from dataclasses import dataclass

from mtgz_ir.effects.base import Effect
from mtgz_ir.effects.conditions import Condition
from mtgz_ir.effects.object_predicates import ObjectPredicate

_RETIRED = "a description only: the rules are mtg-zero's engine (docs/ENGINE.md 290.5)"

# The parts of a turn "only during ..." names (CR 506.8), by the words the
# Oracle text uses for them.
COMBAT_WINDOWS: dict[str, str] = {
    "combat_before_blockers": "during combat before blockers are declared",
    "your_declare_attackers_step": "during your declare attackers step",
    "declare_blockers_step": "during the declare blockers step",
    "opponents_turn_before_attackers": "during an opponent's turn, before attackers are declared",
}


@dataclass(frozen=True)
class CastOnlyDuring:
    """"Cast this spell only <window>." (Blaze of Glory, Camouflage, False
    Orders, Siren's Call; CR 506.8): a rule of the card itself."""

    window: str

    def describe(self) -> str:
        return f"Cast this spell only {COMBAT_WINDOWS[self.window]}."


@dataclass(frozen=True)
class DuringCombatWindow(Condition):
    """"Activate only <window>." (Nettling Imp; CR 506.8, 602.5b)."""

    window: str

    def matches(self, state, viewer_id, chosen_targets=None):  # pragma: no cover
        raise NotImplementedError(_RETIRED)


@dataclass(frozen=True)
class ControlledByDefendingPlayer(ObjectPredicate):
    """"<creature> defending player controls" (Blaze of Glory, False Orders;
    CR 506.2, 802.2a): the active player's opponent, whoever casts the
    spell."""

    def test(self, obj, state):  # pragma: no cover
        raise NotImplementedError(_RETIRED)


@dataclass(frozen=True)
class ControlledByActivePlayerSinceTurnBegan(ObjectPredicate):
    """"<creature> the active player has controlled continuously since the
    beginning of the turn" (Nettling Imp)."""

    def test(self, obj, state):  # pragma: no cover
        raise NotImplementedError(_RETIRED)


@dataclass(frozen=True)
class _EngineEffect(Effect):
    def resolve(self, *args, **kwargs):  # pragma: no cover
        raise NotImplementedError(_RETIRED)


@dataclass(frozen=True)
class TargetBlocksEachAttackerThisTurn(_EngineEffect):
    """"Target <creature> can block any number of creatures this turn. It
    blocks each attacking creature this turn if able." (Blaze of Glory; CR
    509.1b-c)."""

    targets: tuple = ()

    def requires_target(self) -> bool:
        return True

    def describe(self) -> str:
        return (
            "target creature defending player controls can block any number of "
            "creatures this turn. It blocks each attacking creature this turn if able"
        )


@dataclass(frozen=True)
class DefendersDividePilesInsteadOfBlocking(_EngineEffect):
    """"This turn, instead of declaring blockers, each defending player
    chooses any number of creatures they control and divides them into a
    number of piles equal to the number of attacking creatures for whom that
    player is the defending player. ... Assign each pile to a different one
    of those attacking creatures at random. Each creature in a pile that can
    block the creature that pile is assigned to does so." (Camouflage; CR
    509.1, 700.3)."""

    def describe(self) -> str:
        return (
            "this turn, instead of declaring blockers, each defending player divides "
            "creatures into piles assigned to attacking creatures at random"
        )


@dataclass(frozen=True)
class RemoveTargetFromCombatMayReblock(_EngineEffect):
    """"Remove target <creature> from combat. Creatures it was blocking that
    had become blocked by only that creature this combat become unblocked.
    You may have it block an attacking creature of your choice." (False
    Orders; CR 506.4, 509.1h)."""

    targets: tuple = ()

    def requires_target(self) -> bool:
        return True

    def describe(self) -> str:
        return (
            "remove target creature defending player controls from combat. Creatures it "
            "was blocking that had become blocked by only that creature this combat "
            "become unblocked. You may have it block an attacking creature of your choice"
        )


@dataclass(frozen=True)
class DefendersDivideCreaturesIntoLabelledPiles(_EngineEffect):
    """"each defending player divides all creatures without flying they
    control into a "left" pile and a "right" pile. Then, for each attacking
    creature you control, choose "left" or "right." That creature can't be
    blocked this combat except by creatures with flying and creatures in a
    pile with the chosen label." (Raging River; CR 700.3, 509.1b)."""

    def describe(self) -> str:
        return (
            'each defending player divides all creatures without flying they control into '
            'a "left" pile and a "right" pile. Then, for each attacking creature you '
            'control, choose "left" or "right." That creature can\'t be blocked this '
            "combat except by creatures with flying and creatures in a pile with the "
            "chosen label"
        )


@dataclass(frozen=True)
class TargetAttacksThisTurnOrIsDestroyed(_EngineEffect):
    """"Choose target <creature>. That creature attacks this turn if able.
    Destroy it at the beginning of the next end step if it didn't attack this
    turn." (Nettling Imp; CR 508.1d, 603.7)."""

    targets: tuple = ()

    def requires_target(self) -> bool:
        return True

    def describe(self) -> str:
        return (
            "target creature attacks this turn if able. Destroy it at the beginning of "
            "the next end step if it didn't attack this turn"
        )


@dataclass(frozen=True)
class ActivePlayersCreaturesAttackOrAreDestroyed(_EngineEffect):
    """"Creatures the active player controls attack this turn if able. At the
    beginning of the next end step, destroy all non-<subtype> creatures that
    player controls that didn't attack this turn. Ignore this effect for each
    creature the player didn't control continuously since the beginning of the
    turn." (Siren's Call; CR 508.1d, 603.7)."""

    except_subtype: str = "Wall"

    def describe(self) -> str:
        return (
            "creatures the active player controls attack this turn if able. At the "
            f"beginning of the next end step, destroy all non-{self.except_subtype} "
            "creatures that player controls that didn't attack this turn"
        )


__all__ = [
    "COMBAT_WINDOWS",
    "ActivePlayersCreaturesAttackOrAreDestroyed",
    "CastOnlyDuring",
    "ControlledByActivePlayerSinceTurnBegan",
    "ControlledByDefendingPlayer",
    "DefendersDivideCreaturesIntoLabelledPiles",
    "DefendersDividePilesInsteadOfBlocking",
    "DuringCombatWindow",
    "RemoveTargetFromCombatMayReblock",
    "TargetAttacksThisTurnOrIsDestroyed",
    "TargetBlocksEachAttackerThisTurn",
]
