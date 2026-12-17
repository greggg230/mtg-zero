"""Limited Edition Alpha's cards of lane D (docs/ENGINE.md 290.4): their
printings, and the recognizers of ``cards/parser/alpha_d.py`` on other wordings
of the same shapes (and on lines they must not read)."""

from __future__ import annotations

import pytest

from mtgz_ir.cards import ir
from mtgz_ir.cards.parser.alpha_d import _activated_line, _board_line, _effect, _trigger_line, build_alpha_d_printing
from mtgz_ir.effects.combinators import ModalChooseOne, Sequence
from mtgz_ir.effects.formulas import ResolvingX
from mtgz_ir.effects.generic import alpha_d as ad
from mtgz_ir.effects.generic.alpha_c import TargetPlayerGainsLife
from mtgz_ir.effects.generic.alpha_creatures import DuringYourUpkeep
from mtgz_ir.effects.generic.roto_walkers import LoseTheGame
from mtgz_ir.effects.predicates import YOU, Controlled, Event, IsSelf

LANE_D = (
    "Circle of Protection: Blue", "Circle of Protection: Green", "Circle of Protection: Red",
    "Circle of Protection: White", "Conservator", "Forcefield", "Guardian Angel", "Healing Salve", "Island Sanctuary",
    "Jade Monolith", "Lich", "Personal Incarnation", "Reverse Damage", "Rock Hydra", "Samite Healer",
    "Veteran Bodyguard",
)


@pytest.fixture(scope="module")
def alpha():
    return ir.pool_printings("alpha")


def test_the_16_cards_are_claimed(alpha):
    assert len(LANE_D) == 16
    assert set(LANE_D) <= set(alpha)


def only(xs):
    (x,) = xs
    return x


@pytest.mark.parametrize("name,color", [("Blue", "U"), ("Green", "G"), ("Red", "R"), ("White", "W")])
def test_the_circles(alpha, name, color):
    a = only(alpha[f"Circle of Protection: {name}"].activated_abilities)
    assert a.cost.mana_str == "{1}" and not a.cost.tap_self
    assert a.effect == ad.PreventNextTimeChosenSourceDamagesYou(color=color, gain_life=False)


def test_prevention_abilities(alpha):
    assert only(alpha["Conservator"].activated_abilities).effect == ad.PreventNextDamageThisTurn(2, "you")
    assert only(alpha["Samite Healer"].activated_abilities).effect == ad.PreventNextDamageThisTurn(1, "any_target")
    assert only(alpha["Forcefield"].activated_abilities).effect == ad.PreventAllButFromChosenUnblockedCreature(1)
    assert only(alpha["Jade Monolith"].activated_abilities).effect == ad.RedirectNextTimeChosenSourceDamagesTargetToYou()
    assert alpha["Reverse Damage"].spell_effect == ad.PreventNextTimeChosenSourceDamagesYou(None, True)


def test_prevention_spells(alpha):
    assert alpha["Healing Salve"].spell_effect == ModalChooseOne(
        modes=(TargetPlayerGainsLife(amount=3), ad.PreventNextDamageThisTurn(3, "any_target")), or_both=False
    )
    assert alpha["Guardian Angel"].spell_effect == Sequence(
        effects=(
            ad.PreventNextDamageThisTurn(ResolvingX(), "any_target"),
            ad.MayPayForMorePreventionThisTurn("{1}", 1),
        )
    )


def test_the_creatures(alpha):
    hydra = alpha["Rock Hydra"]
    assert (hydra.power, hydra.toughness, hydra.enters_with_counters_from_x) == (0, 0, "x")
    assert hydra.board_rules == (ad.RemoveCounterToPreventEachDamage("+1/+1"),)
    shield, grow = hydra.activated_abilities
    assert shield.effect == ad.PreventNextDamageThisTurn(1, "self") and shield.activate_only_if is None
    assert grow.activate_only_if == DuringYourUpkeep()
    inc = alpha["Personal Incarnation"]
    a = only(inc.activated_abilities)
    assert (a.cost.mana_str, a.effect, a.activate_only_if) == (
        "{0}", ad.RedirectNextDamageFromSelfToOwner(1), ad.OnlyOwnerMayActivate()
    )
    t = only(inc.triggered_abilities)
    assert (t.event, t.effect, t.predicate) == (Event.DIES, ad.SourcesOwnerLosesHalfLifeRoundedUp(), IsSelf())
    assert alpha["Veteran Bodyguard"].board_rules == (ad.RedirectUnblockedCreaturesDamageToSelf(True),)


def test_lich_and_island_sanctuary(alpha):
    lich = alpha["Lich"]
    assert lich.board_rules == (
        ad.LoseLifeEqualToLifeTotalAsEnters(), ad.DontLoseForNoLife(), ad.DrawInsteadOfGainingLife()
    )
    hurt, gone = lich.triggered_abilities
    assert (hurt.event, hurt.predicate) == (Event.PLAYER_DEALT_DAMAGE, Controlled(YOU))
    assert hurt.effect == ad.SacrificeThatManyNontokenPermanentsOrLose()
    assert (gone.event, gone.predicate, gone.effect) == (Event.DIES, IsSelf(), LoseTheGame())
    assert alpha["Island Sanctuary"].board_rules == (ad.MaySkipDrawStepDrawForNoAttacks(("flying", "islandwalk")),)


def test_other_wordings():
    assert _effect("Prevent the next 4 damage that would be dealt to this creature this turn.", "") == (
        ad.PreventNextDamageThisTurn(4, "self")
    )
    assert _effect(
        "The next time an unblocked creature of your choice would deal combat damage to you this turn, prevent all "
        "but 2 of that damage.", "",
    ) == ad.PreventAllButFromChosenUnblockedCreature(2)
    assert _board_line(
        "All damage that would be dealt to you by unblocked creatures is dealt to this creature instead."
    ) == ad.RedirectUnblockedCreaturesDamageToSelf(False)
    assert _board_line(
        "If you would draw a card during your draw step, instead you may skip that draw. If you do, until your next "
        "turn, you can't be attacked except by creatures with flying."
    ) == ad.MaySkipDrawStepDrawForNoAttacks(("flying",))


@pytest.mark.parametrize(
    "line",
    [
        "Prevent the next 4 damage that would be dealt to target creature this turn.",
        "Prevent all damage that would be dealt to you this turn.",
        "The next time a source would deal damage to you this turn, prevent that damage.",
        "The next time an artifact source of your choice would deal damage to you this turn, prevent that damage.",
        "The next time a source of your choice would deal damage to you this turn, prevent that damage. Draw a card.",
        "The next 1 damage that would be dealt to this creature this turn is dealt to target player instead.",
        # "That permanent or player" is a target's.
        "Prevent the next X damage that would be dealt to you this turn. Until end of turn, you may pay {1} any time "
        "you could cast an instant. If you do, prevent the next 1 damage that would be dealt to that permanent or "
        "player this turn.",
    ],
)
def test_effects_left_unread(line):
    assert _effect(line, "") is None


@pytest.mark.parametrize(
    "line",
    [
        "If you would gain life, draw a card instead.",
        "If an opponent would gain life, draw that many cards instead.",
        "As this enchantment enters, you lose 5 life.",
        "For each 1 damage that would be dealt to this creature, remove a +1/+1 counter from it and prevent that 1 damage.",
        "All damage that would be dealt to you by creatures is dealt to this creature instead.",
    ],
)
def test_board_lines_left_unread(line):
    assert _board_line(line) is None


def test_triggers_and_activations_left_unread():
    # "That many" and "its owner" name parts of their own events.
    assert _trigger_line("When this creature dies, sacrifice that many nontoken permanents. If you can't, you lose the game.") is None
    assert _trigger_line("Whenever you're dealt damage, its owner loses half their life, rounded up.") is None
    assert _trigger_line("Whenever an opponent is dealt damage, you lose the game.") is None
    assert _activated_line("{1}: Prevent all damage that would be dealt to you this turn.") is None


def test_a_card_with_one_unread_line_is_left_unclaimed():
    card = {
        "name": "Test Circle", "layout": "normal", "type_line": "Enchantment", "mana_cost": "{1}{W}",
        "oracle_text": "{1}: The next time a red source of your choice would deal damage to you this turn, prevent "
        "that damage.",
    }
    assert build_alpha_d_printing(card) is not None
    assert build_alpha_d_printing({**card, "oracle_text": card["oracle_text"] + "\nFrobnicate."}) is None
    assert build_alpha_d_printing({**card, "type_line": "Enchantment — Aura"}) is None
    assert build_alpha_d_printing({**card, "type_line": "Legendary Enchantment"}) is None
