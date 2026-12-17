"""Effects of Limited Edition Alpha's cards of lane F (the Laces, text and
colour changes, copies, a counter's land type, casting face down, controlling
a player while a spell resolves; pool ``alpha``, mtg-zero ``docs/ENGINE.md``
290.6) that no earlier class expressed. Each is named after what the Oracle
text does, never after a card; the cards that print it are named in the
docstrings.

The rules are the engine's (``engine/src/alpha_f.rs``): these classes are
descriptions only (the Python engine of mtg-bot is retired), so
``Effect.resolve`` refuses to run."""

from __future__ import annotations

from dataclasses import dataclass
from typing import TYPE_CHECKING

from mtgz_ir.effects.base import Effect

if TYPE_CHECKING:
    from mtgz_ir.effects.object_predicates import ObjectPredicate

_RETIRED = "a description only: the rules are mtg-zero's engine (docs/ENGINE.md 290.6)"


@dataclass(frozen=True)
class TargetSpellOrPermanentBecomesColor(Effect):
    """"Target spell or permanent becomes <color>." (the five Laces; CR
    105.3, 613.1e, 611.2c: no duration; on a permanent spell it goes on
    applying to the permanent, 400.7a)."""

    color: str = ""

    def resolve(self, state, controller_id, targets=()):
        raise NotImplementedError(_RETIRED)

    def describe(self) -> str:
        return f"target spell or permanent becomes {self.color}"


@dataclass(frozen=True)
class ChangeTextOfTargetSpellOrPermanent(Effect):
    """"Change the text of target spell or permanent by replacing all
    instances of one <word> with another." ``words``: ``"color"`` (one color
    word; Sleight of Mind) or ``"basic_land_type"`` (Magical Hack). The two
    words are chosen as it resolves, the second different from the first (CR
    612.2, 613.1c)."""

    words: str = ""

    def resolve(self, state, controller_id, targets=()):
        raise NotImplementedError(_RETIRED)

    def describe(self) -> str:
        return f"change one {self.words} word of target spell or permanent"


@dataclass(frozen=True)
class CopyTargetInstantOrSorcerySpellAsColor(Effect):
    """"Copy target instant or sorcery spell, except that the copy is <color>.
    You may choose new targets for the copy." (Fork; CR 707.10, 707.9b.)"""

    color: str = ""

    def resolve(self, state, controller_id, targets=()):
        raise NotImplementedError(_RETIRED)

    def describe(self) -> str:
        return f"copy target instant or sorcery spell, except the copy is {self.color}"


@dataclass(frozen=True)
class SourceMayBecomeCopyOfTargetKeepingColor(Effect):
    """"You may have this <permanent> become a copy of target <permanent>,
    except it doesn't copy that <permanent>'s color and it has this ability."
    (Vesuvan Doppelganger; CR 707.2, 707.9a, 707.9c.)"""

    target_filter: "ObjectPredicate | None" = None

    def resolve(self, state, controller_id, targets=()):
        raise NotImplementedError(_RETIRED)

    def describe(self) -> str:
        return "this may become a copy of target permanent, keeping its color and this ability"


@dataclass(frozen=True)
class PutCounterOnTargetLandItIsTypeWhileItHasIt(Effect):
    """"Put a <counter> counter on target non-<land type> land. That land is a
    <land type> for as long as it has a <counter> counter on it." (Cyclopean
    Tomb; CR 611.2b, 305.7.) ``excluded``: the target's "non-<type>"."""

    counter: str = ""
    land_type: str = ""
    excluded: str = ""

    def resolve(self, state, controller_id, targets=()):
        raise NotImplementedError(_RETIRED)

    def describe(self) -> str:
        return f"put a {self.counter} counter on target land; it's a {self.land_type} while it has one"


@dataclass(frozen=True)
class EachOfYourUpkeepsUnmarkALandOfThisPermanent(Effect):
    """"At the beginning of each of your upkeeps for the rest of the game,
    remove all <counter> counters from a land that a <counter> counter was put
    onto with this <permanent> but that a <counter> counter has not been
    removed from with this <permanent>." (Cyclopean Tomb: a delayed triggered
    ability, CR 603.7, whose land is chosen as it resolves, 608.2d.)"""

    counter: str = ""

    def resolve(self, state, controller_id, targets=()):
        raise NotImplementedError(_RETIRED)

    def describe(self) -> str:
        return f"each of your upkeeps, remove all {self.counter} counters from a land this marked"


@dataclass(frozen=True)
class MayCastCreatureCardForManaSpentOnXFaceDown(Effect):
    """"You may choose a creature card in your hand whose mana cost could be
    paid by some amount of, or all of, the mana you spent on {X}. If you do,
    you may cast that card face down as a <power>/<toughness> creature spell
    without paying its mana cost. If the creature that spell becomes as it
    resolves has not been turned face up and would assign or deal damage, be
    dealt damage, or become tapped, instead it's turned face up and assigns or
    deals damage, is dealt damage, or becomes tapped." (Illusionary Mask; CR
    708, 614.)"""

    power: int = 2
    toughness: int = 2

    def resolve(self, state, controller_id, targets=()):
        raise NotImplementedError(_RETIRED)

    def describe(self) -> str:
        return "you may cast a creature card from your hand face down for the mana spent on X"


@dataclass(frozen=True)
class ControlTargetOpponentWhileTheyPlayAChosenCard(Effect):
    """"Look at target opponent's hand and choose a card from it. You control
    that player until this spell finishes resolving. The player plays that card
    if able. While doing so, the player can activate mana abilities only if
    they're from lands that player controls and only if mana they produce is
    spent to activate other mana abilities of lands the player controls and/or
    to play that card. If the chosen card is cast as a spell, you control the
    player while that spell is resolving." (Word of Command; CR 722.)"""

    def resolve(self, state, controller_id, targets=()):
        raise NotImplementedError(_RETIRED)

    def describe(self) -> str:
        return "control target opponent while they play a card you choose from their hand"


__all__ = [
    "ChangeTextOfTargetSpellOrPermanent",
    "ControlTargetOpponentWhileTheyPlayAChosenCard",
    "CopyTargetInstantOrSorcerySpellAsColor",
    "EachOfYourUpkeepsUnmarkALandOfThisPermanent",
    "MayCastCreatureCardForManaSpentOnXFaceDown",
    "PutCounterOnTargetLandItIsTypeWhileItHasIt",
    "SourceMayBecomeCopyOfTargetKeepingColor",
    "TargetSpellOrPermanentBecomesColor",
]
