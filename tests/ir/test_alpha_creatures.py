"""Limited Edition Alpha's creatures, lords, regeneration and type-changing
enchantments (lane b; docs/ENGINE.md 290.2): what the parser reads from each
printing, pinned as the IR past the card's type line (fields at their default
left out)."""

from __future__ import annotations

import dataclasses

import pytest

from mtgz_ir.cards import ir


def short(x) -> str:
    """``x`` without the fields at their default and without labels."""
    if dataclasses.is_dataclass(x) and not isinstance(x, type):
        out = []
        for f in dataclasses.fields(x):
            v = getattr(x, f.name)
            if f.name == "label":
                continue
            d = f.default
            if d is dataclasses.MISSING and f.default_factory is not dataclasses.MISSING:
                d = f.default_factory()
            if d is dataclasses.MISSING or v != d:
                out.append(f"{f.name}={short(v)}")
        return type(x).__name__ + "(" + ", ".join(out) + ")"
    if isinstance(x, (tuple, list)):
        return "[" + ", ".join(map(short, x)) + "]"
    if isinstance(x, frozenset):
        return "{" + ", ".join(sorted(map(repr, x))) + "}"
    return repr(x) if not hasattr(x, "value") else str(x)


FRONT = ("name", "mana_cost_str", "mana_cost", "type_line", "supertypes", "card_types", "subtypes")

CARDS = {
    'Bad Moon': (
        "board_rules=[PermanentsGet(permanent_filter=ObjectAnd(left=IsCreature(), right=HasColor(color='B')),"
        ' power_bonus=1, toughness_bonus=1)]'
    ),
    'Castle': (
        'board_rules=[PermanentsGet(permanent_filter=ObjectAnd(left=ObjectAnd(left=IsCreature(), '
        'right=ObjectNot(inner=IsTapped())), right=ControlledByYou()), toughness_bonus=2)]'
    ),
    'Crusade': (
        "board_rules=[PermanentsGet(permanent_filter=ObjectAnd(left=IsCreature(), right=HasColor(color='W')),"
        ' power_bonus=1, toughness_bonus=1)]'
    ),
    'Orcish Oriflamme': (
        'board_rules=[PermanentsGet(permanent_filter=ObjectAnd(left=ObjectAnd(left=IsCreature(), '
        'right=IsAttacking()), right=ControlledByYou()), power_bonus=1)]'
    ),
    'Goblin King': (
        "power=2, toughness=2, board_rules=[PermanentsGet(permanent_filter=HasSubtype(name='Goblin'), "
        "other=True, power_bonus=1, toughness_bonus=1, keywords={'mountainwalk'})]"
    ),
    'Lord of Atlantis': (
        "power=2, toughness=2, board_rules=[PermanentsGet(permanent_filter=HasSubtype(name='Merfolk'), "
        "other=True, power_bonus=1, toughness_bonus=1, keywords={'islandwalk'})]"
    ),
    'Zombie Master': (
        'power=2, toughness=3, board_rules=[PermanentsGet(permanent_filter=ObjectAnd(left=IsCreature(), '
        "right=HasSubtype(name='Zombie')), other=True, keywords={'swampwalk'}), "
        "PermanentsHaveActivatedAbility(permanent_filter=HasSubtype(name='Zombie'), ability=ActivatedAbility("
        "cost=ActivationCost(mana=ManaCost(colored=[['B', 1]]), mana_str='{B}'), effect=RegenerateSource()), "
        'other=True)]'
    ),
    'Gauntlet of Might': (
        "board_rules=[PermanentsGet(permanent_filter=ObjectAnd(left=IsCreature(), right=HasColor(color='R')),"
        " power_bonus=1, toughness_bonus=1), LandOfTypeTappedForManaAddsMana(land_type='Mountain', mana='R')]"
    ),
    'Living Lands': (
        "board_rules=[LandsOfTypeAreCreatures(land_type='Forest', power=1, toughness=1)]"
    ),
    'Kormus Bell': (
        "board_rules=[LandsOfTypeAreCreatures(land_type='Swamp', power=1, toughness=1, color='B')]"
    ),
    'Conversion': (
        "triggered_abilities=[TriggeredAbility(effect=PayManaOrElse(cost='{W}{W}', otherwise=SacrificeSelf("
        ')), event=Event.BEGINNING_OF_UPKEEP, predicate=Controlled())], board_rules=[LandsOfTypeAreType('
        "land_type='Mountain', becomes='Plains')]"
    ),
    'Keldon Warlord': (
        'power=0, toughness=0, dynamic_pt_formula=PermanentCountPT(permanent_filter=ObjectAnd('
        "left=IsCreature(), right=ObjectNot(inner=HasSubtype(name='Wall'))))"
    ),
    'Nightmare': (
        "power=0, toughness=0, keywords={'flying'}, dynamic_pt_formula=PermanentCountPT("
        "permanent_filter=HasSubtype(name='Swamp'))"
    ),
    'Plague Rats': (
        'power=0, toughness=0, dynamic_pt_formula=PermanentCountPT(permanent_filter=ObjectAnd('
        "left=IsCreature(), right=HasName(name='Plague Rats')), you_control=False)"
    ),
    "Gaea's Liege": (
        'power=0, toughness=0, activated_abilities=[ActivatedAbility(cost=ActivationCost(tap_self=True), '
        "effect=TargetLandBecomesBasicTypeWhileSourceRemains(land_type='Forest', targets=[TargetSpec("
        'filter=IsLand())]))], dynamic_pt_formula=PermanentCountByAttackingPT(permanent_filter=HasSubtype('
        "name='Forest'))"
    ),
    'Drudge Skeletons': (
        'power=1, toughness=1, activated_abilities=[ActivatedAbility(cost=ActivationCost(mana=ManaCost('
        "colored=[['B', 1]]), mana_str='{B}'), effect=RegenerateSource())]"
    ),
    'Living Wall': (
        "power=0, toughness=6, keywords={'defender'}, activated_abilities=[ActivatedAbility("
        "cost=ActivationCost(mana=ManaCost(generic=1), mana_str='{1}'), effect=RegenerateSource())]"
    ),
    'Uthden Troll': (
        'power=2, toughness=2, activated_abilities=[ActivatedAbility(cost=ActivationCost(mana=ManaCost('
        "colored=[['R', 1]]), mana_str='{R}'), effect=RegenerateSource())]"
    ),
    'Wall of Bone': (
        "power=1, toughness=4, keywords={'defender'}, activated_abilities=[ActivatedAbility("
        "cost=ActivationCost(mana=ManaCost(colored=[['B', 1]]), mana_str='{B}'), effect=RegenerateSource())]"
    ),
    'Wall of Brambles': (
        "power=2, toughness=3, keywords={'defender'}, activated_abilities=[ActivatedAbility("
        "cost=ActivationCost(mana=ManaCost(colored=[['G', 1]]), mana_str='{G}'), effect=RegenerateSource())]"
    ),
    "Will-o'-the-Wisp": (
        "power=0, toughness=1, keywords={'flying'}, activated_abilities=[ActivatedAbility("
        "cost=ActivationCost(mana=ManaCost(colored=[['B', 1]]), mana_str='{B}'), effect=RegenerateSource())]"
    ),
    'Sedge Troll': (
        'power=2, toughness=2, static_abilities=[StaticAbility(scope=StaticScope(kind=self), power_bonus=1, '
        "toughness_bonus=1, condition=ControlPermanent(filter=HasSubtype(name='Swamp')))], "
        "activated_abilities=[ActivatedAbility(cost=ActivationCost(mana=ManaCost(colored=[['B', 1]]), "
        "mana_str='{B}'), effect=RegenerateSource())]"
    ),
    'Death Ward': (
        'spell_effect=RegenerateTargetCreature()'
    ),
    'Juggernaut': (
        'power=5, toughness=3, static_abilities=[StaticAbility(scope=StaticScope(kind=self), '
        "must_attack_each_combat=True)], cant_be_blocked_by=HasSubtype(name='Wall')"
    ),
    'Ironclaw Orcs': (
        'power=2, toughness=2, board_rules=[CantBlockMatching(attacker_filter=ObjectAnd(left=IsCreature(), '
        'right=HasPowerAtLeast(n=2)))]'
    ),
    'Pirate Ship': (
        'power=4, toughness=3, activated_abilities=[ActivatedAbility(cost=ActivationCost(tap_self=True), '
        'effect=DealDamageAnyTarget(amount=1, targets=[TargetSpec(filter=OneOf(filters=[IsCreature(), '
        'IsPlaneswalker(), IsBattle(), IsPlayer()]))]))], board_rules=[CantAttackUnlessDefenderControls('
        "permanent_filter=HasSubtype(name='Island')), StateTrigger(condition=YouControlNone("
        "permanent_filter=HasSubtype(name='Island')), ability=TriggeredAbility(effect=SacrificeSelf()))]"
    ),
    'Sea Serpent': (
        'power=5, toughness=5, board_rules=[CantAttackUnlessDefenderControls(permanent_filter=HasSubtype('
        "name='Island')), StateTrigger(condition=YouControlNone(permanent_filter=HasSubtype(name='Island')), "
        'ability=TriggeredAbility(effect=SacrificeSelf()))]'
    ),
    'Sengir Vampire': (
        "power=4, toughness=4, keywords={'flying'}, triggered_abilities=[TriggeredAbility("
        'effect=PutPlusOneCounterOnSelf(), event=Event.DIES, predicate=And(left=Subject(slot=None, '
        'inner=IsCreature()), right=DealtDamageBySourceThisTurn()))]'
    ),
    'Cockatrice': (
        "power=2, toughness=4, keywords={'flying'}, triggered_abilities=[TriggeredAbility("
        'effect=DestroyThatCreatureAtEndOfCombat(), event=Event.BLOCKS, predicate=SourceInCombatWith('
        "other_filter=ObjectAnd(left=IsCreature(), right=ObjectNot(inner=HasSubtype(name='Wall')))))]"
    ),
    'Thicket Basilisk': (
        'power=2, toughness=4, triggered_abilities=[TriggeredAbility(effect=DestroyThatCreatureAtEndOfCombat('
        '), event=Event.BLOCKS, predicate=SourceInCombatWith(other_filter=ObjectAnd(left=IsCreature(), '
        "right=ObjectNot(inner=HasSubtype(name='Wall')))))]"
    ),
    'Clockwork Beast': (
        'power=0, toughness=4, triggered_abilities=[TriggeredAbility(effect=RemoveCountersFromSource('
        "kind='+1/+0'), event=Event.END_OF_COMBAT, predicate=SourceFoughtThisCombat())], "
        "enters_with_named_counters=[['+1/+0', 7]], activated_abilities=[ActivatedAbility("
        "cost=ActivationCost(mana=ManaCost(x_pips=1), mana_str='{X}', tap_self=True), "
        "effect=PutUpToXCountersWithCap(kind='+1/+0', cap=7), activate_only_if=DuringYourUpkeep())]"
    ),
    'Hypnotic Specter': (
        "power=2, toughness=2, keywords={'flying'}, triggered_abilities=[TriggeredAbility("
        'effect=BindEventPlayer(inner=TargetPlayerDiscardsAtRandom()), event=Event.DEALS_DAMAGE_TO_PLAYER, '
        'predicate=And(left=IsSelf(subject=source), right=Controlled(by=_Controller.OPPONENT, '
        'subject=player)))]'
    ),
    'Dragon Whelp': (
        "power=2, toughness=3, keywords={'flying'}, activated_abilities=[ActivatedAbility("
        "cost=ActivationCost(mana=ManaCost(colored=[['R', 1]]), mana_str='{R}'), effect=Sequence(effects=["
        'PumpSelfUntilEOT(power_bonus=1), SacrificeSelfAtNextEndStepIfActivatedAtLeast(times=4)]))]'
    ),
    'Stone Giant': (
        'power=3, toughness=4, activated_abilities=[ActivatedAbility(cost=ActivationCost(tap_self=True), '
        "effect=TargetGainsKeywordThenDestroyAtNextEndStep(keyword='flying', targets=[TargetSpec("
        'filter=ObjectAnd(left=ObjectAnd(left=IsCreature(), right=ControlledByYou()), '
        'right=ToughnessLessThanSourcePower()))]))]'
    ),
    'Two-Headed Giant of Foriys': (
        "power=4, toughness=4, keywords={'trample'}, board_rules=[CanBlockAdditional()]"
    ),
    'Lord of the Pit': (
        "power=7, toughness=7, keywords={'flying', 'trample'}, triggered_abilities=[TriggeredAbility("
        'effect=SacrificeAnotherCreatureOrElse(otherwise=SourceDealsDamageToController(amount=7)), '
        'event=Event.BEGINNING_OF_UPKEEP, predicate=Controlled())]'
    ),
    'Force of Nature': (
        "power=8, toughness=8, keywords={'trample'}, triggered_abilities=[TriggeredAbility("
        "effect=PayManaOrElse(cost='{G}{G}{G}{G}', otherwise=SourceDealsDamageToController(amount=8)), "
        'event=Event.BEGINNING_OF_UPKEEP, predicate=Controlled())]'
    ),
    'Phantasmal Forces': (
        "power=4, toughness=1, keywords={'flying'}, triggered_abilities=[TriggeredAbility("
        "effect=PayManaOrElse(cost='{U}', otherwise=SacrificeSelf()), event=Event.BEGINNING_OF_UPKEEP, "
        'predicate=Controlled())]'
    ),
    'Demonic Hordes': (
        "power=5, toughness=5, triggered_abilities=[TriggeredAbility(effect=PayManaOrElse(cost='{B}{B}{B}', "
        'otherwise=TapSelfAndSacrificeLandOfOpponentsChoice()), event=Event.BEGINNING_OF_UPKEEP, '
        'predicate=Controlled())], activated_abilities=[ActivatedAbility(cost=ActivationCost(tap_self=True), '
        'effect=DestroyTargetLand(targets=[TargetSpec(filter=IsLand())]))]'
    ),
    'Scavenging Ghoul': (
        'power=2, toughness=2, triggered_abilities=[TriggeredAbility('
        "effect=PutNamedCounterPerCreatureDiedThisTurn(kind='corpse'), event=Event.BEGINNING_OF_END_STEP, "
        'predicate=Always())], activated_abilities=[ActivatedAbility(cost=ActivationCost('
        "remove_named_counter_from_self='corpse'), effect=RegenerateSource())]"
    ),
    'Nether Shadow': (
        "power=1, toughness=1, keywords={'haste'}, triggered_abilities=[TriggeredAbility(effect=MayDo("
        "inner=ReturnThisCardFromGraveyardToBattlefield(), prompt='Put this card onto the battlefield?'), "
        'event=Event.BEGINNING_OF_UPKEEP, predicate=And(left=Controlled(), '
        'right=SourceHasCardsAboveInGraveyard(count=3)), functions_in_graveyard=True)], has_graveyard_triggers=True'
    ),
    'Jade Statue': (
        "activated_abilities=[ActivatedAbility(cost=ActivationCost(mana=ManaCost(generic=2), mana_str='{2}'),"
        " effect=SourceBecomesCreatureUntilEndOfCombat(power=3, toughness=6, creature_type='Golem'), "
        'activate_only_if=DuringCombat())]'
    ),
    'Righteousness': (
        'spell_effect=Pump(power_bonus=7, toughness_bonus=7, targets=[TargetSpec(filter=ObjectAnd('
        'left=IsCreature(), right=IsBlocking()))])'
    ),
    'Orcish Artillery': (
        'power=1, toughness=3, activated_abilities=[ActivatedAbility(cost=ActivationCost(tap_self=True), '
        'effect=DealDamageToAnyTargetAndYou(amount=2, to_you=3, targets=[TargetSpec(filter=OneOf(filters=['
        'IsCreature(), IsPlaneswalker(), IsBattle(), IsPlayer()]))]))]'
    ),
    'The Hive': (
        "activated_abilities=[ActivatedAbility(cost=ActivationCost(mana=ManaCost(generic=5), mana_str='{5}', "
        "tap_self=True), effect=CreateToken(token_printing=CardPrinting(name='Wasp', mana_cost_str='', "
        "mana_cost=ManaCost(), type_line='Token Artifact Creature — Insect', supertypes=['Token'], "
        "card_types=['Artifact', 'Creature'], subtypes=['Insect'], power=1, toughness=1, "
        "keywords={'flying'})))]"
    ),
}


@pytest.fixture(scope="module")
def alpha():
    return ir.pool_printings("alpha")


@pytest.mark.parametrize("name", sorted(CARDS))
def test_printing(alpha, name):
    c = alpha[name]
    blank = {f: getattr(c, f) for f in FRONT}
    got = short(c)[len("CardPrinting("):-1]
    head = ", ".join(f"{k}={short(v)}" for k, v in blank.items())
    assert got.startswith(head)
    assert got[len(head):].removeprefix(", ") == CARDS[name]


def test_the_lane_has_45_cards():
    assert len(CARDS) == 45
