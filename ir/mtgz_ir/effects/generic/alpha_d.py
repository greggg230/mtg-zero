"""Effects and board rules of Limited Edition Alpha's cards of lane D (damage
prevention, redirection and other replacement effects; pool ``alpha``, mtg-zero
``docs/ENGINE.md`` 290.4). Each is named after what the Oracle text does, never
after a card; the cards that print it are named in the docstrings.

The rules are the engine's (``engine/src/alpha_d.rs``): these classes are
descriptions only, so ``Effect.resolve`` refuses to run."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Union

from mtgz_ir.effects.base import Effect
from mtgz_ir.effects.conditions import Condition
from mtgz_ir.effects.formulas import Formula

_RETIRED = "a description only: the rules are mtg-zero's engine (docs/ENGINE.md 290.4)"


class _EngineEffect(Effect):
    def resolve(self, state, controller_id, targets=()):  # pragma: no cover
        raise NotImplementedError(_RETIRED)


# ---------------------------------------------------------------------------
# One-shot effects that make a shield (CR 615.3, 615.7, 614.9)
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class PreventNextDamageThisTurn(_EngineEffect):
    """"Prevent the next ``amount`` damage that would be dealt to
    <``recipient``> this turn." (CR 615.7). ``recipient``: ``"you"``
    (Conservator), ``"self"`` (the ability's source, Rock Hydra) or
    ``"any_target"`` (Samite Healer, Healing Salve, Guardian Angel)."""

    amount: Union[int, Formula]
    recipient: str

    def describe(self) -> str:
        return "prevent the next N damage this turn"


@dataclass(frozen=True)
class MayPayForMorePreventionThisTurn(_EngineEffect):
    """"Until end of turn, you may pay ``cost`` any time you could cast an
    instant. If you do, prevent the next ``amount`` damage that would be dealt
    to that permanent or player this turn." (Guardian Angel; a special action,
    CR 116.2c.) "That" is the target of the same spell."""

    cost: str
    amount: int

    def describe(self) -> str:
        return f"until end of turn you may pay {self.cost} to prevent the next {self.amount} damage"


@dataclass(frozen=True)
class PreventNextTimeChosenSourceDamagesYou(_EngineEffect):
    """"The next time a [``color``] source of your choice would deal damage to
    you this turn, prevent that damage." (the Circles of Protection; CR 609.7,
    615.8.) ``gain_life``: "You gain life equal to the damage prevented this
    way." (Reverse Damage; CR 615.5.)"""

    color: str | None = None
    gain_life: bool = False

    def describe(self) -> str:
        return "prevent the next damage a source of your choice would deal to you"


@dataclass(frozen=True)
class PreventAllButFromChosenUnblockedCreature(_EngineEffect):
    """"The next time an unblocked creature of your choice would deal combat
    damage to you this turn, prevent all but ``left`` of that damage."
    (Forcefield.)"""

    left: int

    def describe(self) -> str:
        return f"prevent all but {self.left} of an unblocked creature's combat damage to you"


@dataclass(frozen=True)
class RedirectNextTimeChosenSourceDamagesTargetToYou(_EngineEffect):
    """"The next time a source of your choice would deal damage to target
    creature this turn, that source deals that damage to you instead." (Jade
    Monolith; CR 614.9.)"""

    def describe(self) -> str:
        return "a source's next damage to target creature is dealt to you instead"


@dataclass(frozen=True)
class RedirectNextDamageFromSelfToOwner(_EngineEffect):
    """"The next ``amount`` damage that would be dealt to this creature this
    turn is dealt to its owner instead." (Personal Incarnation; CR 614.9.)"""

    amount: int

    def describe(self) -> str:
        return f"the next {self.amount} damage to this creature is dealt to its owner instead"


# ---------------------------------------------------------------------------
# Other effects
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class SourcesOwnerLosesHalfLifeRoundedUp(_EngineEffect):
    """"Its owner loses half their life, rounded up." (Personal Incarnation:
    "it" is the ability's source.)"""

    def describe(self) -> str:
        return "its owner loses half their life, rounded up"


@dataclass(frozen=True)
class SacrificeThatManyNontokenPermanentsOrLose(_EngineEffect):
    """"Sacrifice that many nontoken permanents. If you can't, you lose the
    game." (Lich; "that many" is the triggering event's damage.)"""

    def describe(self) -> str:
        return "sacrifice that many nontoken permanents; if you can't, you lose the game"


@dataclass(frozen=True)
class OnlyOwnerMayActivate(Condition):
    """"Only this creature's owner may activate this ability." (Personal
    Incarnation; CR 602.2: an exception to "only an object's controller".)"""

    def matches(self, state, viewer_id, chosen_targets=None):  # pragma: no cover
        raise NotImplementedError(_RETIRED)


# ---------------------------------------------------------------------------
# Board rules (``CardPrinting.board_rules``): static abilities
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class RemoveCounterToPreventEachDamage:
    """"For each 1 damage that would be dealt to this creature, if it has a
    ``counter`` counter on it, remove a ``counter`` counter from it and prevent
    that 1 damage." (Rock Hydra.)"""

    counter: str

    def describe(self) -> str:
        return f"Each 1 damage to this creature removes a {self.counter} counter and is prevented."


@dataclass(frozen=True)
class RedirectUnblockedCreaturesDamageToSelf:
    """"As long as this creature is untapped, all damage that would be dealt to
    you by unblocked creatures is dealt to this creature instead." (Veteran
    Bodyguard; CR 614.9.)"""

    while_untapped: bool

    def describe(self) -> str:
        return "Damage unblocked creatures would deal to you is dealt to this creature instead."


@dataclass(frozen=True)
class LoseLifeEqualToLifeTotalAsEnters:
    """"As this <permanent> enters, you lose life equal to your life total."
    (Lich; CR 614.1c.)"""

    def describe(self) -> str:
        return "As this permanent enters, you lose life equal to your life total."


@dataclass(frozen=True)
class DontLoseForNoLife:
    """"You don't lose the game for having 0 or less life." (Lich; an
    exception to CR 704.5a.)"""

    def describe(self) -> str:
        return "You don't lose the game for having 0 or less life."


@dataclass(frozen=True)
class DrawInsteadOfGainingLife:
    """"If you would gain life, draw that many cards instead." (Lich; CR
    614.1a.)"""

    def describe(self) -> str:
        return "If you would gain life, draw that many cards instead."


@dataclass(frozen=True)
class MaySkipDrawStepDrawForNoAttacks:
    """"If you would draw a card during your draw step, instead you may skip
    that draw. If you do, until your next turn, you can't be attacked except by
    creatures with <``keywords``>." (Island Sanctuary; CR 614.10, 508.1c.) A
    creature with any of ``keywords`` may attack."""

    keywords: tuple[str, ...]

    def describe(self) -> str:
        return "You may skip a draw-step draw; if you do, you can't be attacked except by " + "/".join(self.keywords)


__all__ = [
    "DontLoseForNoLife",
    "DrawInsteadOfGainingLife",
    "LoseLifeEqualToLifeTotalAsEnters",
    "MayPayForMorePreventionThisTurn",
    "MaySkipDrawStepDrawForNoAttacks",
    "OnlyOwnerMayActivate",
    "PreventAllButFromChosenUnblockedCreature",
    "PreventNextDamageThisTurn",
    "PreventNextTimeChosenSourceDamagesYou",
    "RedirectNextDamageFromSelfToOwner",
    "RedirectNextTimeChosenSourceDamagesTargetToYou",
    "RedirectUnblockedCreaturesDamageToSelf",
    "RemoveCounterToPreventEachDamage",
    "SacrificeThatManyNontokenPermanentsOrLose",
    "SourcesOwnerLosesHalfLifeRoundedUp",
]
