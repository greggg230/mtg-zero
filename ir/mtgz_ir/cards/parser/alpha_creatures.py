"""Limited Edition Alpha's creatures, lords and type-changing enchantments
(pool ``alpha``, lane b; docs/ENGINE.md 290.2).

Three hooks, each tried after every earlier grammar so no claimed card of
another pool changes:

* :func:`alpha_board_line` -- whole lines (``roto_board._LINE_RECOGNIZERS``);
* :func:`parse_alpha_creature_effect` -- effect phrases
  (``roto_board.parse_roto_board_effect``);
* :func:`parse_alpha_dynamic_pt_line` -- characteristic-defining power and
  toughness (``roto_board.parse_roto_dynamic_pt_line``);

and the opt-in list of the enchantment builder
(:data:`ALPHA_CREATURE_ENCHANTMENTS`). The classes are
``effects.generic.alpha_creatures``."""

from __future__ import annotations

import re

ALPHA_CREATURE_ENCHANTMENTS: frozenset[str] = frozenset({
    "Bad Moon", "Castle", "Conversion", "Crusade", "Living Lands",
    "Orcish Oriflamme",
})

_COLORS = {"white": "W", "blue": "U", "black": "B", "red": "R", "green": "G"}
_COST = r"(?:\{(?:\d+|[WUBRGC])\})+"
_SELF = r"this (?:creature|enchantment|artifact|permanent)"
_NUMBERS = {"one": 1, "two": 2, "three": 3, "four": 4, "five": 5, "six": 6, "seven": 7}
# The basic land types (CR 205.3i) by printed singular and plural.
_LAND_TYPES = {}
for _t in ("Plains", "Island", "Swamp", "Mountain", "Forest"):
    _LAND_TYPES[_t] = _t
    _LAND_TYPES[_t if _t == "Plains" else _t + "s"] = _t


def _creatures(np: str):
    """The object filter of "[<color> | untapped | attacking] creatures
    [you control]", or ``None``."""
    from mtgz_ir.effects import object_predicates as op
    from mtgz_ir.effects.value_predicates import HasColor

    m = re.match(r"^(?:(?P<adj>[a-z]+) )?creatures(?P<you> you control)?$", np[0].lower() + np[1:])
    if m is None:
        return None
    f = op.IsCreature()
    adj = m.group("adj")
    if adj in _COLORS:
        f = f & HasColor(_COLORS[adj])
    elif adj == "untapped":
        f = f & ~op.IsTapped()
    elif adj == "attacking":
        f = f & op.IsAttacking()
    elif adj is not None:
        return None
    if m.group("you"):
        f = f & op.ControlledByYou()
    return f


_ANTHEM = re.compile(
    r"^(?P<np>(?:[A-Z][a-z]+ )?[Cc]reatures(?: you control)?) get "
    r"\+(?P<p>\d+)/\+(?P<t>\d+)\.$"
)
# "Other Goblins get ..." (a subtype alone, plural; Merfolk is its own
# plural), "Other Zombie creatures have ...".
_LORD = re.compile(
    r"^Other (?P<sub>[A-Z][a-z]+?)(?P<cr> creatures|s)? (?:get \+(?P<p>\d+)/\+(?P<t>\d+)"
    r"(?: and have (?P<kw>[a-z ]+))?|have (?P<only>[a-z ]+))\.$"
)
_LORD_ABILITY = re.compile(r'^Other (?P<sub>[A-Z][a-z]+)s have "(?P<ab>[^"]+)"$')
_LANDS_CREATURES = re.compile(
    r"^All (?P<land>[A-Z][a-z]+) are (?P<p>\d+)/(?P<t>\d+) (?:(?P<color>[a-z]+) )?"
    r"creatures that are still lands\.$"
)
_LANDS_TYPE = re.compile(r"^All (?P<land>[A-Z][a-z]+) are (?P<to>[A-Z][a-z]+)\.$")
_LAND_TAP_ADDS = re.compile(
    r"^Whenever an? (?P<land>[A-Z][a-z]+) is tapped for mana, its controller "
    r"adds an additional \{(?P<m>[WUBRGC])\}\.$"
)
_CANT_BLOCK_POWER = re.compile(
    r"^This creature can't block creatures with power (?P<n>\d+) or greater\.$"
)
_CANT_BE_BLOCKED_BY_SUBTYPE = re.compile(
    r"^This creature can't be blocked by (?P<sub>[A-Z][a-z]+)s\.$"
)
_CANT_ATTACK_UNLESS = re.compile(
    r"^This creature can't attack unless defending player controls an? "
    r"(?P<land>[A-Z][a-z]+)\.$"
)
_CONTROL_NONE = re.compile(r"^When you control no (?P<land>[A-Z][a-z]+), (?P<eff>.+)\.$")
_SELF_WHILE_CONTROL = re.compile(
    r"^This creature gets \+(?P<p>\d+)/\+(?P<t>\d+) as long as you control an? "
    r"(?P<land>[A-Z][a-z]+)\.$"
)
_ENTERS_COUNTERS = re.compile(
    r"^This creature enters with (?P<n>[a-z]+) (?P<kind>\+\d+/\+\d+) counters on it\.$"
)
_BLOCKS_OR_BLOCKED = re.compile(
    r"^Whenever this creature blocks or becomes blocked by a non-(?P<sub>[A-Z][a-z]+) "
    r"creature, (?P<eff>.+)\.$"
)
_DEALT_BY_SELF_DIES = re.compile(
    r"^Whenever a creature dealt damage by this creature this turn dies, (?P<eff>.+)\.$"
)
_DAMAGES_OPPONENT_RANDOM = re.compile(
    r"^Whenever this creature deals damage to an opponent, that player discards "
    r"a card at random\.$"
)
_END_OF_COMBAT_IF_FOUGHT = re.compile(
    r"^At end of combat, if this creature attacked or blocked this combat, "
    r"remove an? (?P<kind>\S+) counter from it\.$"
)
_GRAVEYARD_ORDER_UPKEEP = re.compile(
    r"^At the beginning of your upkeep, if this card is in your graveyard with "
    r"(?P<n>[a-z]+) or more creature cards above it, you may put this card onto "
    r"the battlefield\.$"
)


def _effect(phrase: str):
    from mtgz_ir.cards.parser.effects import _parse_effect

    return _parse_effect(phrase[0].lower() + phrase[1:])


def alpha_board_line(line: str):
    """A whole line of lane b's cards (its own name already "this
    <permanent>", reminder text stripped), or ``None``."""
    from mtgz_ir import roto_board_statics as rs
    from mtgz_ir.cards.parser.roto_board import BoardLine
    from mtgz_ir.effects import object_predicates as op
    from mtgz_ir.effects.base import StaticAbility, StaticScope, TriggeredAbility
    from mtgz_ir.effects.conditions import ControlPermanent
    from mtgz_ir.effects.generic import alpha_creatures as ac
    from mtgz_ir.effects.predicates import OPPONENT, YOU, Controlled, Event, IsSelf, Subject

    def rule(*r):
        return BoardLine(fields={"board_rules": tuple(r)})

    m = _ANTHEM.match(line)
    if m is not None:
        f = _creatures(m.group("np"))
        if f is None:
            return None
        return rule(ac.PermanentsGet(
            permanent_filter=f, power_bonus=int(m.group("p")),
            toughness_bonus=int(m.group("t")), label=m.group("np"),
        ))
    m = _LORD.match(line)
    if m is not None:
        f = op.HasSubtype(m.group("sub"))
        label = f"Other {m.group('sub')}{m.group('cr') or ''}"
        if m.group("cr") == " creatures":
            f = op.IsCreature() & f
        kw = _keywords(m.group("kw") or m.group("only"))
        if kw is None:
            return None
        return rule(ac.PermanentsGet(
            permanent_filter=f, other=True, power_bonus=int(m.group("p") or 0),
            toughness_bonus=int(m.group("t") or 0), keywords=kw, label=label,
        ))
    m = _LORD_ABILITY.match(line)
    if m is not None:
        from mtgz_ir.cards.parser.activated import _parse_activated_ability_line

        ability = _parse_activated_ability_line(m.group("ab"))
        if ability is None:
            return None
        return rule(ac.PermanentsHaveActivatedAbility(
            permanent_filter=op.HasSubtype(m.group("sub")), other=True,
            ability=ability, label=f"Other {m.group('sub')}s",
        ))
    m = _LANDS_CREATURES.match(line)
    if m is not None:
        land, color = _LAND_TYPES.get(m.group("land")), m.group("color")
        if land is None or (color is not None and color not in _COLORS):
            return None
        return rule(ac.LandsOfTypeAreCreatures(
            land_type=land, power=int(m.group("p")), toughness=int(m.group("t")),
            color=_COLORS.get(color),
        ))
    m = _LANDS_TYPE.match(line)
    if m is not None:
        land, to = _LAND_TYPES.get(m.group("land")), _LAND_TYPES.get(m.group("to"))
        if land is None or to is None:
            return None
        return rule(ac.LandsOfTypeAreType(land_type=land, becomes=to))
    m = _LAND_TAP_ADDS.match(line)
    if m is not None:
        land = _LAND_TYPES.get(m.group("land"))
        if land is None:
            return None
        return rule(ac.LandOfTypeTappedForManaAddsMana(land_type=land, mana=m.group("m")))
    m = _CANT_BLOCK_POWER.match(line)
    if m is not None:
        n = int(m.group("n"))
        return rule(ac.CantBlockMatching(
            attacker_filter=op.IsCreature() & op.HasPowerAtLeast(n),
            label=f"creatures with power {n} or greater",
        ))
    m = _CANT_BE_BLOCKED_BY_SUBTYPE.match(line)
    if m is not None:
        return BoardLine(fields={"cant_be_blocked_by": op.HasSubtype(m.group("sub"))})
    m = _CANT_ATTACK_UNLESS.match(line)
    if m is not None:
        land = _LAND_TYPES.get(m.group("land"))
        if land is None:
            return None
        return rule(ac.CantAttackUnlessDefenderControls(
            permanent_filter=op.HasSubtype(land), label=f"a {land} permanent",
        ))
    m = _CONTROL_NONE.match(line)
    if m is not None:
        land, effect = _LAND_TYPES.get(m.group("land")), _effect(m.group("eff"))
        if land is None or effect is None:
            return None
        return rule(rs.StateTrigger(
            condition=ac.YouControlNone(permanent_filter=op.HasSubtype(land), label=m.group("land")),
            ability=TriggeredAbility(effect=effect),
        ))
    m = _SELF_WHILE_CONTROL.match(line)
    if m is not None:
        land = _LAND_TYPES.get(m.group("land"))
        if land is None:
            return None
        return BoardLine(statics=(StaticAbility(
            scope=StaticScope.SELF, power_bonus=int(m.group("p")),
            toughness_bonus=int(m.group("t")),
            condition=ControlPermanent(op.HasSubtype(land)),
        ),))
    if line == "This creature attacks each combat if able.":
        return BoardLine(statics=(StaticAbility(
            scope=StaticScope.SELF, must_attack_each_combat=True,
        ),))
    if line == "This creature can block an additional creature each combat.":
        return rule(ac.CanBlockAdditional(count=1))
    m = _ENTERS_COUNTERS.match(line)
    if m is not None and m.group("n") in _NUMBERS:
        return BoardLine(fields={
            "enters_with_named_counters": ((m.group("kind"), _NUMBERS[m.group("n")]),),
        })
    m = _BLOCKS_OR_BLOCKED.match(line)
    if m is not None:
        if m.group("eff") != "destroy that creature at end of combat":
            return None
        return BoardLine(triggers=(TriggeredAbility(
            event=Event.BLOCKS,
            predicate=ac.SourceInCombatWith(
                other_filter=op.IsCreature() & ~op.HasSubtype(m.group("sub")),
            ),
            effect=ac.DestroyThatCreatureAtEndOfCombat(),
        ),))
    m = _DEALT_BY_SELF_DIES.match(line)
    if m is not None:
        effect = _effect(m.group("eff"))
        if effect is None:
            return None
        return BoardLine(triggers=(TriggeredAbility(
            event=Event.DIES,
            predicate=Subject(None, op.IsCreature()) & ac.DealtDamageBySourceThisTurn(),
            effect=effect,
        ),))
    if _DAMAGES_OPPONENT_RANDOM.match(line):
        from mtgz_ir.effects.generic.cube_creatures_ub import BindEventPlayer

        effect = _effect("target player discards a card at random")
        if effect is None:
            return None
        return BoardLine(triggers=(TriggeredAbility(
            event=Event.DEALS_DAMAGE_TO_PLAYER,
            predicate=IsSelf(subject="source") & Controlled(OPPONENT, subject="player"),
            effect=BindEventPlayer(inner=effect),
        ),))
    m = _END_OF_COMBAT_IF_FOUGHT.match(line)
    if m is not None:
        from mtgz_ir.effects.generic.roto_mana import RemoveCountersFromSource

        return BoardLine(triggers=(TriggeredAbility(
            event=Event.END_OF_COMBAT,
            predicate=ac.SourceFoughtThisCombat(),
            effect=RemoveCountersFromSource(kind=m.group("kind"), amount=1),
        ),))
    m = _GRAVEYARD_ORDER_UPKEEP.match(line)
    if m is not None and m.group("n") in _NUMBERS:
        from mtgz_ir.effects.combinators import MayDo
        from mtgz_ir.effects.generic.cube_creatures_rmc import (
            ReturnThisCardFromGraveyardToBattlefield,
        )

        return BoardLine(fields={"has_graveyard_triggers": True}, triggers=(TriggeredAbility(
            event=Event.BEGINNING_OF_UPKEEP,
            predicate=Controlled(YOU)
            & ac.SourceHasCardsAboveInGraveyard(count=_NUMBERS[m.group("n")]),
            effect=MayDo(
                inner=ReturnThisCardFromGraveyardToBattlefield(),
                prompt="Put this card onto the battlefield?",
            ),
            functions_in_graveyard=True,
        ),))
    return None


def _keywords(text: str | None):
    if text is None:
        return frozenset()
    from mtgz_ir.cards.parser.keywords import _parse_keyword_line

    kws = _parse_keyword_line(text.capitalize())
    if kws:
        return frozenset(kws)
    from mtgz_ir.keyword_vocab import parse_keyword

    try:
        parse_keyword(text)
    except ValueError:
        return None
    return frozenset({text})


# ---------------------------------------------------------------------------
# Characteristic-defining power / toughness
# ---------------------------------------------------------------------------

_PT_COUNT = re.compile(
    r"^(?P<who>.+?)'s power and toughness are each equal to the number of (?P<what>.+)\.$"
)
_PT_BY_ATTACKING = re.compile(
    r"^As long as (?P<who>.+?) isn't attacking, its power and toughness are each "
    r"equal to the number of (?P<a>[A-Z][a-z]+) you control\. As long as (?P=who) is "
    r"attacking, its power and toughness are each equal to the number of (?P=a) "
    r"defending player controls\.$"
)


def parse_alpha_dynamic_pt_line(line: str):
    """``dynamic_pt_formula`` of lane b's creatures, or ``None``."""
    from mtgz_ir.effects import object_predicates as op
    from mtgz_ir.effects.generic import alpha_creatures as ac

    m = _PT_BY_ATTACKING.match(line)
    if m is not None and m.group("a") in _LAND_TYPES:
        return ac.PermanentCountByAttackingPT(
            permanent_filter=op.HasSubtype(_LAND_TYPES[m.group("a")]),
        )
    m = _PT_COUNT.match(line)
    if m is None:
        return None
    what = m.group("what")
    n = re.match(r"^non-(?P<sub>[A-Z][a-z]+) creatures you control$", what)
    if n is not None:
        return ac.PermanentCountPT(
            permanent_filter=op.IsCreature() & ~op.HasSubtype(n.group("sub")),
        )
    n = re.match(r"^(?P<land>[A-Z][a-z]+) you control$", what)
    if n is not None and n.group("land") in _LAND_TYPES:
        return ac.PermanentCountPT(permanent_filter=op.HasSubtype(_LAND_TYPES[n.group("land")]))
    n = re.match(r"^creatures named (?P<name>.+) on the battlefield$", what)
    if n is not None:
        return ac.PermanentCountPT(
            permanent_filter=op.IsCreature() & ac.HasName(n.group("name")), you_control=False,
        )
    return None


# ---------------------------------------------------------------------------
# Effects
# ---------------------------------------------------------------------------

_SAC_UNLESS_PAY = re.compile(rf"^sacrifice {_SELF} unless you pay (?P<cost>{_COST})$")
_DAMAGE_YOU_UNLESS_PAY = re.compile(
    rf"^(?:{_SELF} )?deals (?P<n>\d+) damage to you unless you pay (?P<cost>{_COST})$"
)
_UNLESS_PAY_TAP_AND_SAC_LAND = re.compile(
    rf"^unless you pay (?P<cost>{_COST}), tap this creature and sacrifice a land "
    r"of an opponent's choice$"
)
_SAC_ANOTHER_OR = re.compile(
    rf"^sacrifice a creature other than this creature\. If you can't, {_SELF} "
    r"deals (?P<n>\d+) damage to you$"
)
_CORPSE = re.compile(
    r"^put an? (?P<kind>[a-z]+) counter on this creature for each creature that "
    r"died this turn$"
)
_UP_TO_X_CAPPED = re.compile(
    r"^put up to X (?P<kind>\+\d+/\+\d+) counters on this creature\. This ability "
    r"can't cause the total number of (?P=kind) counters on this creature to be "
    r"greater than (?P<cap>[a-z]+)$"
)
_PUMP_AND_COUNT = re.compile(
    r"^(?P<pump>this creature gets \+\d+/\+\d+ until end of turn)\. If this "
    r"ability has been activated (?P<n>[a-z]+) or more times this turn, sacrifice "
    r"this creature at the beginning of the next end step$"
)
_SMALLER_GAINS_THEN_DESTROY = re.compile(
    r"^target creature you control with toughness less than this creature's power "
    r"gains (?P<kw>[a-z ]+) until end of turn\. Destroy that creature at the "
    r"beginning of the next end step$"
)
_LAND_BECOMES = re.compile(
    r"^target land becomes an? (?P<land>[A-Z][a-z]+) until this creature leaves "
    r"the battlefield$"
)
_BECOMES_UNTIL_END_OF_COMBAT = re.compile(
    r"^this artifact becomes an? (?P<p>\d+)/(?P<t>\d+) (?P<sub>[A-Z][a-z]+) "
    r"artifact creature until end of combat$"
)
_DAMAGE_ANY_AND_YOU = re.compile(
    rf"^(?:{_SELF} )?deals (?P<n>\d+) damage to any target and (?P<m>\d+) damage to you$"
)
_NAMED_CREATURE_TOKEN = re.compile(
    r"^create a (?P<p>\d+)/(?P<t>\d+) colorless (?P<sub>[A-Z][a-z]+) artifact "
    r"creature token with (?P<kw>[a-z ]+) named (?P<name>[A-Z][a-z]+)$"
)


def parse_alpha_creature_effect(phrase: str):
    """The effect of a normalized phrase (``effects._parse_effect``'s form),
    or ``None``."""
    from mtgz_ir.cards.parser.effects import _parse_effect
    from mtgz_ir.effects import object_predicates as op
    from mtgz_ir.effects.combinators import Sequence
    from mtgz_ir.effects.generic import SacrificeSelf, SourceDealsDamageToController
    from mtgz_ir.effects.generic import alpha_creatures as ac
    from mtgz_ir.effects.generic.legacy_spells import PayManaOrElse
    from mtgz_ir.effects.targets import TargetSpec

    m = _SAC_UNLESS_PAY.match(phrase)
    if m is not None:
        return PayManaOrElse(cost=m.group("cost"), otherwise=SacrificeSelf())
    m = _DAMAGE_YOU_UNLESS_PAY.match(phrase)
    if m is not None:
        return PayManaOrElse(
            cost=m.group("cost"),
            otherwise=SourceDealsDamageToController(amount=int(m.group("n"))),
        )
    m = _UNLESS_PAY_TAP_AND_SAC_LAND.match(phrase)
    if m is not None:
        return PayManaOrElse(
            cost=m.group("cost"), otherwise=ac.TapSelfAndSacrificeLandOfOpponentsChoice(),
        )
    m = _SAC_ANOTHER_OR.match(phrase)
    if m is not None:
        return ac.SacrificeAnotherCreatureOrElse(
            otherwise=SourceDealsDamageToController(amount=int(m.group("n"))),
        )
    m = _CORPSE.match(phrase)
    if m is not None:
        return ac.PutNamedCounterPerCreatureDiedThisTurn(kind=m.group("kind"))
    m = _UP_TO_X_CAPPED.match(phrase)
    if m is not None and m.group("cap") in _NUMBERS:
        return ac.PutUpToXCountersWithCap(kind=m.group("kind"), cap=_NUMBERS[m.group("cap")])
    m = _PUMP_AND_COUNT.match(phrase)
    if m is not None and m.group("n") in _NUMBERS:
        pump = _parse_effect(m.group("pump"))
        if pump is None:
            return None
        return Sequence(effects=(
            pump, ac.SacrificeSelfAtNextEndStepIfActivatedAtLeast(times=_NUMBERS[m.group("n")]),
        ))
    m = _SMALLER_GAINS_THEN_DESTROY.match(phrase)
    if m is not None:
        f = op.IsCreature() & op.ControlledByYou() & ac.ToughnessLessThanSourcePower()
        return ac.TargetGainsKeywordThenDestroyAtNextEndStep(
            keyword=m.group("kw"), targets=(TargetSpec(f),),
        )
    m = _LAND_BECOMES.match(phrase)
    if m is not None and m.group("land") in _LAND_TYPES:
        return ac.TargetLandBecomesBasicTypeWhileSourceRemains(
            land_type=_LAND_TYPES[m.group("land")], targets=(TargetSpec(op.IsLand()),),
        )
    m = _BECOMES_UNTIL_END_OF_COMBAT.match(phrase)
    if m is not None:
        return ac.SourceBecomesCreatureUntilEndOfCombat(
            power=int(m.group("p")), toughness=int(m.group("t")), creature_type=m.group("sub"),
        )
    m = _DAMAGE_ANY_AND_YOU.match(phrase)
    if m is not None:
        base = _parse_effect(f"deals {m.group('n')} damage to any target")
        if base is None or not getattr(base, "targets", ()):
            return None
        from mtgz_ir.effects.generic.alpha_c import DealDamageAnyTargetAndYou

        return DealDamageAnyTargetAndYou(
            amount=int(m.group("n")), to_you=int(m.group("m")), targets=base.targets,
        )
    m = _NAMED_CREATURE_TOKEN.match(phrase)
    if m is not None:
        from mtgz_ir.cards.base import make_token_creature
        from mtgz_ir.effects.generic.tokens import CreateToken

        kws = _keywords(m.group("kw"))
        if kws is None:
            return None
        return CreateToken(token_printing=make_token_creature(
            m.group("name"), int(m.group("p")), int(m.group("t")),
            subtypes=(m.group("sub"),), keywords=kws, artifact=True,
        ))
    if phrase == "regenerate target creature":
        from mtgz_ir.effects.generic.destroy import RegenerateTargetCreature

        return RegenerateTargetCreature()
    if phrase == "regenerate this permanent":
        # The permanent with the (granted) ability: its source (CR 113.7).
        return _parse_effect("regenerate this creature")
    return None


__all__ = [
    "ALPHA_CREATURE_ENCHANTMENTS",
    "alpha_board_line",
    "parse_alpha_creature_effect",
    "parse_alpha_dynamic_pt_line",
]
