"""Effects, formulas and board rules of Limited Edition Alpha's cards of lane
C (artifacts, triggered and taxing enchantments, X spells and other spells;
pool ``alpha``, mtg-zero ``docs/ENGINE.md`` 290.3) that no earlier class
expressed. Each is named after what the Oracle text does, never after a card;
the cards that print it are named in the docstrings.

The rules are the engine's (``engine/src/alpha_c.rs``): these classes are
descriptions only (the Python engine of mtg-bot is retired), so
``Effect.resolve`` and ``Formula.value`` refuse to run."""

from __future__ import annotations

from dataclasses import dataclass
from typing import TYPE_CHECKING, Union

from mtgz_ir.effects.base import Effect
from mtgz_ir.effects.formulas import Formula
from mtgz_ir.effects.predicates import TriggerPredicate
from mtgz_ir.effects.state_predicates import StatePredicate

if TYPE_CHECKING:
    from mtgz_ir.effects.object_predicates import ObjectPredicate

_RETIRED = "a description only: the rules are mtg-zero's engine (docs/ENGINE.md 290.3)"


def _any_target() -> tuple:
    from mtgz_ir.effects.targets import TargetSpec, any_target_filter

    return (TargetSpec(any_target_filter()),)


# ---------------------------------------------------------------------------
# Formulas about the player of the triggered ability's event ("that player").
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class ThatPlayersCardsInHandMinus(Formula):
    """"The number of cards in their hand minus ``n``" (Black Vise), read as
    the ability resolves (CR 608.2h), never below 0 (107.1b)."""

    n: int = 0

    def value(self, state, controller_id):
        raise NotImplementedError(_RETIRED)


@dataclass(frozen=True)
class ThatPlayersPermanentsMatching(Formula):
    """"The number of <permanents> they control" (Karma: Swamps), read as the
    ability resolves (CR 608.2h)."""

    predicate: "ObjectPredicate"

    def value(self, state, controller_id):
        raise NotImplementedError(_RETIRED)


@dataclass(frozen=True)
class ThatPlayersUntappedLandsAsTurnBegan(Formula):
    """"The number of untapped lands they controlled at the beginning of this
    turn" (Power Surge): before that turn's untap step (CR 500.1, 502)."""

    def value(self, state, controller_id):
        raise NotImplementedError(_RETIRED)


# ---------------------------------------------------------------------------
# Trigger and state predicates.
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class IsChosenPlayer(TriggerPredicate):
    """The event's player is the player chosen as the source entered ("the
    chosen player's upkeep", Black Vise; CR 614.12, 607.2d)."""

    def matches(self, state, subjects, source):
        raise NotImplementedError(_RETIRED)


@dataclass(frozen=True)
class NoneOnTheBattlefield(StatePredicate):
    """"If no <permanents> are on the battlefield" (Pestilence: creatures)."""

    permanent_filter: "ObjectPredicate"

    def test(self, state, viewer_id):
        raise NotImplementedError(_RETIRED)


# ---------------------------------------------------------------------------
# Effects.
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class DealDamageToThatPlayer(Effect):
    """"This <permanent> deals ``amount`` damage to that player", the player
    of the triggered ability's event (Copper Tablet, Karma, Black Vise, Power
    Surge, Manabarbs)."""

    amount: Union[int, Formula] = 1

    def resolve(self, state, controller_id, targets=()):
        raise NotImplementedError(_RETIRED)

    def describe(self) -> str:
        return "this deals damage to that player"


@dataclass(frozen=True)
class DealDamageToItsController(Effect):
    """"This <permanent> deals ``amount`` damage to that <permanent>'s
    controller": the event's permanent's controller, or its last one if it
    left the battlefield (CR 608.2h; Ankh of Mishra, Dingus Egg)."""

    amount: int = 1

    def resolve(self, state, controller_id, targets=()):
        raise NotImplementedError(_RETIRED)

    def describe(self) -> str:
        return f"this deals {self.amount} damage to that permanent's controller"


@dataclass(frozen=True)
class ThatPlayerDraws(Effect):
    """"That player draws ``count`` additional card(s)" (Howling Mine)."""

    count: int = 1

    def resolve(self, state, controller_id, targets=()):
        raise NotImplementedError(_RETIRED)

    def describe(self) -> str:
        return f"that player draws {self.count} card(s)"


@dataclass(frozen=True)
class AddOneManaOfTypeProduced(Effect):
    """"That player adds one mana of any type that land produced" (Mana
    Flare): a triggered mana ability's (CR 605.1b, 605.4a); the player chooses
    one type among those the land's mana ability produced (106.1b)."""

    def resolve(self, state, controller_id, targets=()):
        raise NotImplementedError(_RETIRED)

    def describe(self) -> str:
        return "that player adds one mana of any type that land produced"


@dataclass(frozen=True)
class DealDamageToEachCreatureAndEachPlayer(Effect):
    """"<Source> deals ``amount`` damage to each <creature> and each player"
    (Pestilence, Earthquake, Hurricane): one damage event (CR 120.3)."""

    amount: Union[int, Formula]
    creature_filter: "ObjectPredicate"

    def resolve(self, state, controller_id, targets=()):
        raise NotImplementedError(_RETIRED)

    def describe(self) -> str:
        return "this deals damage to each matching creature and each player"


@dataclass(frozen=True)
class DealDamageDividedEvenlyAmongAnyNumberOfTargets(Effect):
    """"<Spell> deals ``amount`` damage divided evenly, rounded down, among
    any number of targets." (Fireball): no announced division (CR 601.2d): the
    share is computed as it resolves, among the targets still legal."""

    amount: Union[int, Formula]

    def resolve(self, state, controller_id, targets=()):
        raise NotImplementedError(_RETIRED)

    def describe(self) -> str:
        return "deals damage divided evenly, rounded down, among any number of targets"


@dataclass(frozen=True)
class DealDamageNoRegenerationExileIfDies(Effect):
    """"<Spell> deals ``amount`` damage to any target. If it's a creature, it
    can't be regenerated this turn, and if it would die this turn, exile it
    instead." (Disintegrate.)"""

    amount: Union[int, Formula]
    targets: tuple = ()

    def __post_init__(self) -> None:
        object.__setattr__(self, "targets", self.targets or _any_target())

    def resolve(self, state, controller_id, targets=()):
        raise NotImplementedError(_RETIRED)

    def describe(self) -> str:
        return "deals damage to any target; it can't be regenerated and is exiled if it would die this turn"


@dataclass(frozen=True)
class DealDamageGainLifeCappedByTarget(Effect):
    """"<Spell> deals ``amount`` damage to any target. You gain life equal to
    the damage dealt, but not more life than the player's life total before
    the damage was dealt, the planeswalker's loyalty before the damage was
    dealt, or the creature's toughness." (Drain Life.)"""

    amount: Union[int, Formula]
    targets: tuple = ()

    def __post_init__(self) -> None:
        object.__setattr__(self, "targets", self.targets or _any_target())

    def resolve(self, state, controller_id, targets=()):
        raise NotImplementedError(_RETIRED)

    def describe(self) -> str:
        return "deals damage to any target; you gain that much life, capped by what it had"


@dataclass(frozen=True)
class DealDamageAnyTargetAndYou(Effect):
    """"<Spell> deals ``amount`` damage to any target and ``to_you`` damage to
    you." (Psionic Blast, Orcish Artillery's ability): one damage event."""

    amount: int
    to_you: int
    targets: tuple = ()

    def __post_init__(self) -> None:
        object.__setattr__(self, "targets", self.targets or _any_target())

    def resolve(self, state, controller_id, targets=()):
        raise NotImplementedError(_RETIRED)

    def describe(self) -> str:
        return f"deals {self.amount} damage to any target and {self.to_you} damage to you"


@dataclass(frozen=True)
class TargetPlayerGainsLife(Effect):
    """"Target player gains ``amount`` life." (Stream of Life.)"""

    amount: Union[int, Formula]

    def resolve(self, state, controller_id, targets=()):
        raise NotImplementedError(_RETIRED)

    def describe(self) -> str:
        return "target player gains life"


@dataclass(frozen=True)
class CounterTargetSpellWithManaValueX(Effect):
    """"Counter target spell with mana value X." (Spell Blast): X is the
    resolving spell's, and a target's legality reads it (CR 601.2b-c,
    608.2b)."""

    def resolve(self, state, controller_id, targets=()):
        raise NotImplementedError(_RETIRED)

    def describe(self) -> str:
        return "counter target spell with mana value X"


@dataclass(frozen=True)
class CounterUnlessPaysXElseTapsLandsLosesMana(Effect):
    """"Counter target spell unless its controller pays {X}. If that player
    doesn't, they tap all lands with mana abilities they control and lose all
    unspent mana." (Power Sink.)"""

    def resolve(self, state, controller_id, targets=()):
        raise NotImplementedError(_RETIRED)

    def describe(self) -> str:
        return (
            "counter target spell unless its controller pays {X}; if they don't, they tap all "
            "lands with mana abilities they control and lose all unspent mana"
        )


@dataclass(frozen=True)
class TapTargetPlayersLandsAndEmptyManaPool(Effect):
    """"Tap all lands target player controls and that player loses all unspent
    mana." (Mana Short.)"""

    def resolve(self, state, controller_id, targets=()):
        raise NotImplementedError(_RETIRED)

    def describe(self) -> str:
        return "tap all lands target player controls; that player loses all unspent mana"


@dataclass(frozen=True)
class TargetPlayerActivatesLandsManaYouAddIt(Effect):
    """"Target player activates a mana ability of each land they control.
    Then that player loses all unspent mana and you add the mana lost this
    way." (Drain Power.)"""

    def resolve(self, state, controller_id, targets=()):
        raise NotImplementedError(_RETIRED)

    def describe(self) -> str:
        return (
            "target player activates a mana ability of each land they control, then loses all "
            "unspent mana; you add the mana lost this way"
        )


@dataclass(frozen=True)
class DestroyXTargetsThenDamagePerDestroyed(Effect):
    """"Destroy X target <permanents>. <Spell> deals damage to each creature
    and each player equal to the number of <permanents> put into a graveyard
    this way." (Volcanic Eruption: Mountains.)"""

    target_filter: "ObjectPredicate"

    def resolve(self, state, controller_id, targets=()):
        raise NotImplementedError(_RETIRED)

    def describe(self) -> str:
        return (
            "destroy X target permanents; deals damage to each creature and each player equal "
            "to the number put into a graveyard this way"
        )


@dataclass(frozen=True)
class ReorderTargetPlayersTopCardsMayShuffle(Effect):
    """"Look at the top ``count`` cards of target player's library, then put
    them back in any order. You may have that player shuffle." (Natural
    Selection.)"""

    count: int

    def resolve(self, state, controller_id, targets=()):
        raise NotImplementedError(_RETIRED)

    def describe(self) -> str:
        return f"look at the top {self.count} cards of target player's library, reorder them; you may have that player shuffle"


@dataclass(frozen=True)
class AddManaEqualToSacrificedManaValue(Effect):
    """"Add an amount of {``color``} equal to the sacrificed creature's mana
    value." (Sacrifice): the creature sacrificed to pay the spell's additional
    cost, as it last existed on the battlefield (CR 608.2h)."""

    color: str

    def resolve(self, state, controller_id, targets=()):
        raise NotImplementedError(_RETIRED)

    def describe(self) -> str:
        return f"add an amount of {{{self.color}}} equal to the sacrificed creature's mana value"


@dataclass(frozen=True)
class GainLifeAndDamageYourCreatureByDamageDealtToYouThisTurn(Effect):
    """"You gain life equal to the damage dealt to you this turn. <Spell>
    deals damage to target creature you control equal to the damage dealt to
    you this turn." (Simulacrum.)"""

    def resolve(self, state, controller_id, targets=()):
        raise NotImplementedError(_RETIRED)

    def describe(self) -> str:
        return (
            "you gain life equal to the damage dealt to you this turn; deals that much damage "
            "to target creature you control"
        )


# ---------------------------------------------------------------------------
# Board rules (``CardPrinting.board_rules``): static abilities of a permanent
# and rules of casting a spell.
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class PlayersSkipUntapSteps:
    """"Players skip their untap steps." (Stasis; CR 500.11, 614.10)."""

    def describe(self) -> str:
        return "Players skip their untap steps."


@dataclass(frozen=True)
class ChooseOpponentAsEnters:
    """"As this <permanent> enters, choose an opponent." (Black Vise; CR
    614.1c, 614.12.)"""

    def describe(self) -> str:
        return "As this permanent enters, choose an opponent."


@dataclass(frozen=True)
class ActivatedAbilitiesCostMore:
    """"Activated abilities of <permanents> cost {``amount``} more to
    activate." (Gloom: white enchantments; CR 602.2b, 601.2f.)"""

    permanent_filter: object
    amount: int
    label: str = "permanents"

    def describe(self) -> str:
        return f"Activated abilities of {self.label} cost {{{self.amount}}} more to activate."


@dataclass(frozen=True)
class SpendManaAsThoughAnotherColor:
    """"You may spend <``spend``> mana as though it were <``as_though``>
    mana." (Sunglasses of Urza: white as red; CR 609.4b.)"""

    spend: str
    as_though: str

    def describe(self) -> str:
        return f"You may spend {{{self.spend}}} as though it were {{{self.as_though}}}."


@dataclass(frozen=True)
class DiscardToTopOfLibraryInstead:
    """"If an effect causes you to discard a card, discard it, but you may
    put it on top of your library instead of into your graveyard." (Library of
    Leng; CR 614.1a, 701.9.)"""

    def describe(self) -> str:
        return (
            "If an effect causes you to discard a card, discard it, but you may put it on top "
            "of your library instead of into your graveyard."
        )


@dataclass(frozen=True)
class CostsMorePerTargetBeyondFirst:
    """"This spell costs {``amount``} more to cast for each target beyond the
    first." (Fireball; CR 601.2f: the targets are chosen before the total cost
    is determined.)"""

    amount: int

    def describe(self) -> str:
        return f"This spell costs {{{self.amount}}} more to cast for each target beyond the first."


@dataclass(frozen=True)
class SpendOnlyColorOnX:
    """"Spend only <``color``> mana on X." (Drain Life: black; CR 601.2h:
    what may pay the cost's {X} part.)"""

    color: str

    def describe(self) -> str:
        return f"Spend only {{{self.color}}} on X."


__all__ = [
    "ActivatedAbilitiesCostMore",
    "AddManaEqualToSacrificedManaValue",
    "AddOneManaOfTypeProduced",
    "ChooseOpponentAsEnters",
    "CostsMorePerTargetBeyondFirst",
    "CounterTargetSpellWithManaValueX",
    "CounterUnlessPaysXElseTapsLandsLosesMana",
    "DealDamageAnyTargetAndYou",
    "DealDamageDividedEvenlyAmongAnyNumberOfTargets",
    "DealDamageGainLifeCappedByTarget",
    "DealDamageNoRegenerationExileIfDies",
    "DealDamageToEachCreatureAndEachPlayer",
    "DealDamageToItsController",
    "DealDamageToThatPlayer",
    "DestroyXTargetsThenDamagePerDestroyed",
    "DiscardToTopOfLibraryInstead",
    "GainLifeAndDamageYourCreatureByDamageDealtToYouThisTurn",
    "IsChosenPlayer",
    "NoneOnTheBattlefield",
    "PlayersSkipUntapSteps",
    "ReorderTargetPlayersTopCardsMayShuffle",
    "SpendManaAsThoughAnotherColor",
    "SpendOnlyColorOnX",
    "TapTargetPlayersLandsAndEmptyManaPool",
    "TargetPlayerActivatesLandsManaYouAddIt",
    "TargetPlayerGainsLife",
    "ThatPlayerDraws",
    "ThatPlayersCardsInHandMinus",
    "ThatPlayersPermanentsMatching",
    "ThatPlayersUntappedLandsAsTurnBegan",
]
