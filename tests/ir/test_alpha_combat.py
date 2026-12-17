"""The alpha pool's combat rewriters (mtg-zero, docs/ENGINE.md 290.5): banding
as a keyword, the parts of a turn a spell or an ability is restricted to, and
the effects of ``cards/parser/alpha_combat.py``; a line nobody reads leaves
the card unclaimed."""

from __future__ import annotations

import pytest

from mtgz_ir.cards import ir
from mtgz_ir.cards.parser.alpha_combat import build_alpha_combat_printing, combat_window, parse_alpha_combat_effect
from mtgz_ir.effects import object_predicates as op
from mtgz_ir.effects.generic import alpha_combat as ac
from mtgz_ir.effects.predicates import Event

LANE_E = (
    "Benalish Hero", "Mesa Pegasus", "Timber Wolves", "Helm of Chatzuk", "Blaze of Glory", "Camouflage",
    "False Orders", "Raging River", "Nettling Imp", "Siren's Call",
)


@pytest.fixture(scope="module")
def alpha():
    return ir.pool_printings("alpha")


def card(text: str, type_line: str = "Instant", **kw) -> dict:
    return {"name": "Test Card", "mana_cost": "{W}", "type_line": type_line, "oracle_text": text, **kw}


def test_all_are_claimed(alpha):
    assert len(LANE_E) == 10 and set(LANE_E) <= set(alpha)


@pytest.mark.parametrize("name, keywords", [
    ("Benalish Hero", {"banding"}), ("Timber Wolves", {"banding"}), ("Mesa Pegasus", {"flying", "banding"}),
])
def test_banding_is_a_keyword(alpha, name, keywords):
    assert alpha[name].keywords == frozenset(keywords)


def test_helm_of_chatzuk_grants_banding(alpha):
    (a,) = alpha["Helm of Chatzuk"].activated_abilities
    assert "banding" in repr(a.effect)


@pytest.mark.parametrize("name, window, effect", [
    ("Blaze of Glory", "combat_before_blockers", ac.TargetBlocksEachAttackerThisTurn),
    ("Camouflage", "your_declare_attackers_step", ac.DefendersDividePilesInsteadOfBlocking),
    ("False Orders", "declare_blockers_step", ac.RemoveTargetFromCombatMayReblock),
    ("Siren's Call", "opponents_turn_before_attackers", ac.ActivePlayersCreaturesAttackOrAreDestroyed),
])
def test_the_instants(alpha, name, window, effect):
    p = alpha[name]
    assert p.board_rules == (ac.CastOnlyDuring(window=window),)
    assert type(p.spell_effect) is effect


def test_the_targets(alpha):
    for name in ("Blaze of Glory", "False Orders"):
        (t,) = alpha[name].spell_effect.targets
        assert t.filter == op.IsCreature() & ac.ControlledByDefendingPlayer()
        assert (t.count_min, t.count_max) == (1, 1)


def test_sirens_call_spares_the_printed_subtype(alpha):
    assert alpha["Siren's Call"].spell_effect.except_subtype == "Wall"


def test_raging_river_triggers_on_your_attack(alpha):
    (t,) = alpha["Raging River"].triggered_abilities
    assert t.event == Event.YOU_ATTACK
    assert t.effect == ac.DefendersDivideCreaturesIntoLabelledPiles()


def test_nettling_imp(alpha):
    (a,) = alpha["Nettling Imp"].activated_abilities
    assert type(a.effect) is ac.TargetAttacksThisTurnOrIsDestroyed
    (t,) = a.effect.targets
    assert t.filter == op.IsCreature() & ~op.HasSubtype("Wall") & ac.ControlledByActivePlayerSinceTurnBegan()
    assert "opponents_turn_before_attackers" in repr(a)


def test_windows():
    assert combat_window("during combat before blockers are declared") == "combat_before_blockers"
    assert combat_window("during combat after blockers are declared") is None
    assert {combat_window(w) for w in ac.COMBAT_WINDOWS.values()} == set(ac.COMBAT_WINDOWS)


BLAZE = (
    "Target creature defending player controls can block any number of creatures this turn. "
    "It blocks each attacking creature this turn if able."
)


@pytest.mark.parametrize("text", [
    "Cast this spell only during combat after blockers are declared.\n" + BLAZE,
    "Cast this spell only during combat before blockers are declared.\n" + BLAZE + "\nDraw a card.",
    "Cast this spell only during combat before blockers are declared.",
    BLAZE.replace("blocks each", "may block each"),
])
def test_an_unread_line_leaves_the_card_unclaimed(text):
    assert build_alpha_combat_printing(card(text)) is None


def test_the_shapes_it_takes():
    assert build_alpha_combat_printing(card(BLAZE)) is not None
    assert build_alpha_combat_printing(card(BLAZE, "Sorcery")) is None
    assert build_alpha_combat_printing(card("Whenever one or more creatures you control attack, draw a card.", "Enchantment")) is None


def test_other_phrases_are_not_read():
    for phrase in (
        "target creature can block any number of creatures this turn",
        "remove target creature from combat",
        "choose target creature. That creature attacks this turn if able",
    ):
        assert parse_alpha_combat_effect(phrase) is None
