"""The alpha pool's Auras (mtg-zero, docs/ENGINE.md 290.1): every card's
printing through the line-composed Aura grammar
(``cards/parser/alpha_auras.py``), the recognizers' parameters, and that a
line nobody reads leaves the card unclaimed."""

from __future__ import annotations

import pytest

from mtgz_ir.cards import ir
from mtgz_ir.cards.parser.alpha_auras import build_alpha_aura, enchanted_rule, parse_aura_effect
from mtgz_ir.effects.generic import alpha_auras as aa
from mtgz_ir.effects.object_predicates import HasSubtype
from mtgz_ir.effects.predicates import Event

LANE_A = (
    "Animate Artifact", "Animate Wall", "Aspect of Wolf", "Black Ward", "Blue Ward", "Green Ward", "Red Ward",
    "White Ward", "Blessing", "Burrowing", "Consecrate Land", "Control Magic", "Steal Artifact", "Creature Bond",
    "Cursed Land", "Earthbind", "Evil Presence", "Farmstead", "Fear", "Feedback", "Firebreathing", "Flight",
    "Holy Armor", "Holy Strength", "Instill Energy", "Invisibility", "Kudzu", "Lance", "Living Artifact", "Lure",
    "Paralyze", "Phantasmal Terrain", "Power Leak", "Psychic Venom", "Regeneration", "Unholy Strength", "Wanderlust",
    "Warp Artifact", "Weakness", "Web", "Wild Growth",
)


@pytest.fixture(scope="module")
def alpha():
    return ir.pool_printings("alpha")


def card(text: str, **kw) -> dict:
    return {"name": "Test Aura", "mana_cost": "{1}{W}", "type_line": "Enchantment — Aura", "oracle_text": text, **kw}


def test_all_are_claimed(alpha):
    assert len(LANE_A) == 41 and set(LANE_A) <= set(alpha)


@pytest.mark.parametrize("name, bonus", [
    ("Holy Strength", (1, 2, set())), ("Unholy Strength", (2, 1, set())), ("Weakness", (-2, -1, set())),
    ("Web", (0, 2, {"reach"})), ("Flight", (0, 0, {"flying"})), ("Lance", (0, 0, {"first strike"})),
    ("Burrowing", (0, 0, {"mountainwalk"})), ("Fear", (0, 0, {"fear"})), ("Holy Armor", (0, 2, set())),
    ("Consecrate Land", (0, 0, {"indestructible"})), ("Lure", (0, 0, set())),
])
def test_bonuses(alpha, name, bonus):
    p, t, kws = alpha[name].equipment_bonuses
    assert (p, t, set(kws)) == bonus


@pytest.mark.parametrize("name, kind", [
    ("Flight", "creature"), ("Steal Artifact", "artifact"), ("Evil Presence", "land"), ("Feedback", "enchantment"),
    ("Power Leak", "enchantment"), ("Animate Artifact", "artifact"), ("Wild Growth", "land"),
])
def test_what_they_enchant(alpha, name, kind):
    assert alpha[name].aura_enchant_type == kind and alpha[name].aura_enchant_subtype == ""


def test_animate_wall(alpha):
    w = alpha["Animate Wall"]
    assert (w.aura_enchant_type, w.aura_enchant_subtype) == ("subtype", "Wall")
    assert w.board_rules == (aa.EnchantedAttacksAsThoughNoDefender(),)


@pytest.mark.parametrize("color", ["White", "Blue", "Black", "Red", "Green"])
def test_wards(alpha, color):
    assert alpha[f"{color} Ward"].board_rules == (
        aa.EnchantedHasProtection(f"protection from {color.lower()}", keeps_this_aura=True),
    )


@pytest.mark.parametrize("name, rules", [
    ("Invisibility", (aa.EnchantedCantBeBlockedExceptBy(HasSubtype("Wall")),)),
    ("Lure", (aa.EnchantedMustBeBlockedByAllAble(),)),
    ("Consecrate Land", (aa.EnchantedCantBeEnchantedByOtherAuras(),)),
    ("Evil Presence", (aa.EnchantedLandIsType("Swamp"),)),
    ("Phantasmal Terrain", (aa.EnchantedLandIsType(""),)),
    ("Animate Artifact", (aa.EnchantedIsArtifactCreatureWithManaValuePT(),)),
    ("Aspect of Wolf", (aa.EnchantedGetsHalfCount(HasSubtype("Forest"), power_rounds_up=False, toughness_rounds_up=True),)),
    ("Wild Growth", (aa.EnchantedTappedForManaAdds("{G}"),)),
    ("Instill Energy", (aa.EnchantedAttacksAsThoughHaste(),)),
])
def test_rules(alpha, name, rules):
    assert alpha[name].board_rules == rules


def test_phantasmal_terrain_chooses(alpha):
    assert alpha["Phantasmal Terrain"].enters_choosing_basic_land_type
    assert not alpha["Evil Presence"].enters_choosing_basic_land_type


def test_control(alpha):
    assert alpha["Control Magic"].attached_grants_control and alpha["Steal Artifact"].attached_grants_control


@pytest.mark.parametrize("name, cost, effect", [
    ("Blessing", "{W}", aa.PumpEnchantedCreatureUEOT(1, 1)),
    ("Firebreathing", "{R}", aa.PumpEnchantedCreatureUEOT(1, 0)),
    ("Holy Armor", "{W}", aa.PumpEnchantedCreatureUEOT(0, 1)),
    ("Regeneration", "{G}", aa.RegenerateEnchantedCreature()),
    ("Instill Energy", "{0}", aa.UntapEnchantedPermanent()),
])
def test_activated(alpha, name, cost, effect):
    (a,) = alpha[name].activated_abilities
    assert (a.cost.mana_str, a.effect) == (cost, effect)
    limited = name == "Instill Energy"
    assert (a.activate_only_during_your_turn, a.activate_only_once_each_turn) == (limited, limited)


@pytest.mark.parametrize("name, event, predicate, effect", [
    ("Cursed Land", Event.BEGINNING_OF_UPKEEP, "EventPlayerControlsHost", aa.SourceDealsDamageToThatPlayer(1)),
    ("Feedback", Event.BEGINNING_OF_UPKEEP, "EventPlayerControlsHost", aa.SourceDealsDamageToThatPlayer(1)),
    ("Wanderlust", Event.BEGINNING_OF_UPKEEP, "EventPlayerControlsHost", aa.SourceDealsDamageToThatPlayer(1)),
    ("Warp Artifact", Event.BEGINNING_OF_UPKEEP, "EventPlayerControlsHost", aa.SourceDealsDamageToThatPlayer(1)),
    ("Power Leak", Event.BEGINNING_OF_UPKEEP, "EventPlayerControlsHost",
     aa.ThatPlayerMayPayAnyAmountToPreventSourceDamage(2)),
    ("Psychic Venom", Event.BECOMES_TAPPED, "IsHost", aa.SourceDealsDamageToThatPermanentsController(2)),
    ("Creature Bond", Event.DIES, "IsFormerHost", aa.SourceDealsToughnessDamageToDeadCreaturesController()),
])
def test_triggers(alpha, name, event, predicate, effect):
    (t,) = alpha[name].triggered_abilities
    assert (t.event, type(t.predicate).__name__, t.effect) == (event, predicate, effect)


def test_kudzu(alpha):
    (t,) = alpha["Kudzu"].triggered_abilities
    assert t.event == Event.BECOMES_TAPPED and type(t.predicate).__name__ == "IsHost"
    assert isinstance(t.effect, aa.DestroyThatPermanentThenItsControllerMayAttachSource)
    assert type(t.effect.host_filter).__name__ == "IsLand"


def test_paralyze(alpha):
    p = alpha["Paralyze"]
    enters, upkeep = p.triggered_abilities
    assert p.attached_prevents_untap
    assert (enters.event, type(enters.effect).__name__) == (Event.ENTERS, "TapEnchantedPermanent")
    assert upkeep.event == Event.BEGINNING_OF_UPKEEP and upkeep.predicate == aa.EventPlayerControlsHost()
    assert upkeep.effect == aa.ThatPlayerMayPayThen("{4}", aa.UntapEnchantedPermanent())


def test_living_artifact(alpha):
    dealt, upkeep = alpha["Living Artifact"].triggered_abilities
    assert dealt.event == Event.PLAYER_DEALT_DAMAGE and dealt.effect == aa.PutThatManyCountersOnSource("vitality")
    assert upkeep.effect.kind == "vitality" and upkeep.effect.inner_effect.amount == 1


def test_earthbind(alpha):
    (t,) = alpha["Earthbind"].triggered_abilities
    assert t.event == Event.ENTERS and t.predicate.right.inner.name == "flying"
    assert t.effect.effects == (
        aa.SourceDealsDamageToEnchantedCreature(2), aa.SourceGainsStaticAbility(aa.EnchantedLosesKeyword("flying")),
    )


def test_farmstead(alpha):
    (r,) = alpha["Farmstead"].board_rules
    assert isinstance(r, aa.EnchantedHasTriggeredAbility)
    assert r.ability.event == Event.BEGINNING_OF_UPKEEP
    assert r.ability.effect.cost_str == "{W}{W}" and r.ability.effect.inner_effect.amount == 1


# --- the recognizers' parameters ------------------------------------------


def test_parameters():
    assert enchanted_rule("Enchanted land is an Island.") == aa.EnchantedLandIsType("Island")
    assert enchanted_rule("Enchanted permanent has protection from red.") == aa.EnchantedHasProtection("protection from red")
    assert enchanted_rule("Enchanted creature loses first strike.") == aa.EnchantedLosesKeyword("first strike")
    assert enchanted_rule(
        "Whenever enchanted land is tapped for mana, its controller adds an additional {B}{B}."
    ) == aa.EnchantedTappedForManaAdds("{B}{B}")
    assert parse_aura_effect("untap enchanted artifact") == aa.UntapEnchantedPermanent()
    assert parse_aura_effect("enchanted creature gets -1/-0 until end of turn") == aa.PumpEnchantedCreatureUEOT(-1, 0)


@pytest.mark.parametrize("line", [
    "Enchanted land is a Desert.",
    "Enchanted creature has protection from artifacts.",
    "Enchanted creature loses all abilities.",
    "Enchanted creature gets +X/+Y, where X is half the number of Forests you control, rounded down, and Y is half "
    "the number of Islands you control, rounded up.",
    "Whenever enchanted land is tapped for mana, its controller adds an additional one mana of any color.",
    "Enchanted land has \"{T}: Add {G}.\"",
])
def test_not_read(line):
    assert enchanted_rule(line) is None


@pytest.mark.parametrize("text", [
    "Enchant creature\nEnchanted creature gets +1/+1 and has banding.",
    "Enchant creature\nEnchanted creature gets +1/+1.\nEnchanted creature smells of elderberries.",
    "Enchant player\nEnchanted player can't draw cards.",
    "Enchanted creature has flying.",
    "Enchant land\nEnchanted land is the chosen type.",
    "Enchant land\nAs this Aura enters, choose a basic land type.",
])
def test_unread_lines_leave_the_card_unclaimed(text):
    assert build_alpha_aura(card(text)) is None


def test_only_plain_auras():
    ok = "Enchant creature\nEnchanted creature has flying."
    assert build_alpha_aura(card(ok)) is not None
    assert build_alpha_aura(card(ok, type_line="Enchantment")) is None
    assert build_alpha_aura(card(ok, type_line="Legendary Enchantment — Aura")) is None
    assert build_alpha_aura(card(ok, type_line="Enchantment — Aura Curse")) is None
