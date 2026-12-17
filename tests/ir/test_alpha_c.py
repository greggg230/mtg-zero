"""Limited Edition Alpha's cards of lane C (docs/ENGINE.md 290.3): their
printings, and the recognizers of ``cards/parser/alpha_c.py`` on other wordings
of the same shapes (and on lines they must not read)."""

from __future__ import annotations

import pytest

from mtgz_ir.cards import ir
from mtgz_ir.cards.parser.alpha_c import _board_line, _effect, _event, _trigger_line, build_alpha_c_printing
from mtgz_ir.effects import GainLife, OptionalManaCostThenEffect, SacrificeSelf
from mtgz_ir.effects.formulas import ResolvingX
from mtgz_ir.effects.generic import alpha_c as ac
from mtgz_ir.effects.generic.legacy_spells import PayManaOrElse
from mtgz_ir.effects.predicates import Controlled, Event
from mtgz_ir.roto_board_statics import CastOnlyBeforeStep, DoesntUntap, UntapLimit

LANE_C = (
    "Ankh of Mishra", "Berserk", "Black Vise", "Channel", "Copper Tablet", "Crystal Rod", "Deathgrip",
    "Dingus Egg", "Disintegrate", "Drain Life", "Drain Power", "Earthquake", "Fireball", "Flashfires", "Gloom",
    "Howling Mine", "Hurricane", "Iron Star", "Ivory Cup", "Karma", "Library of Leng", "Lifeforce", "Lifetap",
    "Mana Flare", "Mana Short", "Manabarbs", "Meekstone", "Natural Selection", "Nevinyrral's Disk", "Pestilence",
    "Power Sink", "Power Surge", "Psionic Blast", "Sacrifice", "Simulacrum", "Smoke", "Soul Net", "Spell Blast",
    "Stasis", "Stream of Life", "Sunglasses of Urza", "Terror", "Throne of Bone", "Tsunami", "Tunnel", "Twiddle",
    "Volcanic Eruption", "Winter Orb", "Wooden Sphere",
)


@pytest.fixture(scope="module")
def alpha():
    return ir.pool_printings("alpha")


def test_the_49_cards_are_claimed(alpha):
    assert len(LANE_C) == 49
    assert set(LANE_C) <= set(alpha)


@pytest.mark.parametrize("name,color", [("Crystal Rod", "U"), ("Iron Star", "R"), ("Ivory Cup", "W"), ("Throne of Bone", "B"), ("Wooden Sphere", "G")])
def test_the_five_color_artifacts(alpha, name, color):
    (t,) = alpha[name].triggered_abilities
    assert t.event == Event.IS_CAST and t.predicate.inner.color == color
    assert t.effect == OptionalManaCostThenEffect(cost_str="{1}", inner_effect=GainLife(amount=1))


def test_damage_triggers(alpha):
    def trig(n):
        (t,) = alpha[n].triggered_abilities
        return t

    assert trig("Copper Tablet").effect == ac.DealDamageToThatPlayer(amount=1)
    assert trig("Black Vise").effect == ac.DealDamageToThatPlayer(amount=ac.ThatPlayersCardsInHandMinus(n=4))
    assert trig("Black Vise").predicate == ac.IsChosenPlayer()
    assert alpha["Black Vise"].board_rules == (ac.ChooseOpponentAsEnters(),)
    assert trig("Power Surge").effect == ac.DealDamageToThatPlayer(amount=ac.ThatPlayersUntappedLandsAsTurnBegan())
    assert trig("Karma").effect.amount.predicate.name == "Swamp"
    assert (trig("Ankh of Mishra").event, trig("Dingus Egg").event) == (Event.ENTERS, Event.DIES)
    assert trig("Ankh of Mishra").effect == trig("Dingus Egg").effect == ac.DealDamageToItsController(amount=2)
    assert trig("Manabarbs").event == trig("Mana Flare").event == Event.TAPPED_FOR_MANA
    assert trig("Manabarbs").effect == ac.DealDamageToThatPlayer(amount=1)
    assert trig("Mana Flare").effect == ac.AddOneManaOfTypeProduced()


def test_untap_rules(alpha):
    (orb,), (smoke,), (meek,) = (alpha[n].board_rules for n in ("Winter Orb", "Smoke", "Meekstone"))
    assert isinstance(orb, UntapLimit) and orb.while_source_untapped and orb.limit == 1
    assert isinstance(smoke, UntapLimit) and not smoke.while_source_untapped and smoke.limit == 1
    assert isinstance(meek, DoesntUntap) and meek.permanent_filter.right.n == 3
    st = alpha["Stasis"]
    assert st.board_rules == (ac.PlayersSkipUntapSteps(),)
    (t,) = st.triggered_abilities
    assert t.effect == PayManaOrElse(cost="{U}", otherwise=SacrificeSelf()) and isinstance(t.predicate, Controlled)
    assert alpha["Berserk"].board_rules == (CastOnlyBeforeStep(step="combat_damage"),)


def test_x_spells(alpha):
    x = ResolvingX()
    assert alpha["Fireball"].board_rules == (ac.CostsMorePerTargetBeyondFirst(amount=1),)
    assert alpha["Fireball"].spell_effect == ac.DealDamageDividedEvenlyAmongAnyNumberOfTargets(amount=x)
    assert alpha["Drain Life"].board_rules == (ac.SpendOnlyColorOnX(color="B"),)
    assert alpha["Stream of Life"].spell_effect == ac.TargetPlayerGainsLife(amount=x)
    for n, flying in (("Earthquake", False), ("Hurricane", True)):
        e = alpha[n].spell_effect
        assert e.amount == x and (type(e.creature_filter.right).__name__ == "HasKeyword") == flying


def test_removal(alpha):
    assert alpha["Terror"].spell_effect.can_be_regenerated is False
    assert alpha["Tunnel"].spell_effect.target_filter.name == "Wall"
    assert alpha["Flashfires"].spell_effect.permanent_filter.name == "Plains"
    assert alpha["Tsunami"].spell_effect.permanent_filter.name == "Island"
    d = alpha["Nevinyrral's Disk"]
    assert d.enters_tapped and d.activated_abilities[0].cost.mana_str == "{1}" and d.activated_abilities[0].cost.tap_self


def test_taxes(alpha):
    g = alpha["Gloom"]
    ((f, n),) = g.spell_cost_increases
    assert (f.color, n) == ("W", 3)
    (r,) = g.board_rules
    assert r.amount == 3 and r.permanent_filter.right.color == "W"


def test_other_wordings_of_the_shapes():
    assert _board_line("Players can't untap more than two lands during their untap steps.", False)["board_rules"][0].limit == 2
    assert _board_line("You may spend blue mana as though it were green mana.", False) == {
        "board_rules": (ac.SpendManaAsThoughAnotherColor(spend="U", as_though="G"),)
    }
    t = _trigger_line("Whenever an artifact enters, this enchantment deals 3 damage to that artifact's controller.")
    assert t.event == Event.ENTERS and t.effect.amount == 3
    t = _trigger_line("At the beginning of each player's upkeep, this artifact deals damage to that player equal to the number of Islands they control.")
    assert t.effect.amount.predicate.name == "Island"
    t = _trigger_line("Whenever a creature you control dies, you may pay {1}. If you do, you gain 1 life.")
    assert type(t.predicate.inner.right).__name__ == "ControlledByYou"
    assert _effect("Target player gains 4 life.", "Some Card").amount == 4


def test_lines_the_grammar_must_not_read():
    for line in (
        "Whenever a player casts a blue spell, you may pay {1}. If you do, you gain 1 life and draw a card.",
        "At the beginning of each opponent's upkeep, this artifact deals 1 damage to that player.",
        "Whenever a land enters, that player adds one mana of any type that land produced.",
    ):
        assert _trigger_line(line) is None, line
    assert _event("Whenever a player casts a white or blue spell") is None
    assert _board_line("White spells you cast cost {3} more to cast.", False) is None
    card = {
        "name": "Test Card", "layout": "normal", "type_line": "Sorcery", "mana_cost": "{X}{R}",
        "oracle_text": "Test Card deals X damage to each creature without flying and each player.\nDraw a card.",
    }
    assert build_alpha_c_printing(card) is None
    card["oracle_text"] = card["oracle_text"].split("\n")[0]
    assert build_alpha_c_printing(card).spell_effect.amount == ResolvingX()
