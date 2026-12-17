"""Lane F of Limited Edition Alpha (docs/ENGINE.md 290.6): what the parser reads
of its cards, and the changed texts of the pool's cards (CR 612,
``cards/text_change.py``)."""

import pytest

from mtgz_ir.cards import text_change as tc
from mtgz_ir.cards.ir import changed_texts
from mtgz_ir.cards.parser.source import _load_scryfall_data, build_card_record
from mtgz_ir.effects.generic import alpha_f as nodes

CARDS = {c["name"]: c for c in _load_scryfall_data("alpha")}


def _built(name):
    built = build_card_record(CARDS[name])
    assert built is not None, name
    return built


@pytest.mark.parametrize("name, words", [("Magical Hack", "basic_land_type"), ("Sleight of Mind", "color")])
def test_the_text_changers_name_their_kind_of_word(name, words):
    assert _built(name).spell_effect == nodes.ChangeTextOfTargetSpellOrPermanent(words=words)


@pytest.mark.parametrize("name", [
    "Chaoslace", "Deathlace", "Lifelace", "Purelace", "Thoughtlace", "Magical Hack", "Sleight of Mind", "Copy Artifact",
    "Vesuvan Doppelganger", "Fork", "Cyclopean Tomb", "Illusionary Mask", "Word of Command",
])
def test_every_card_of_the_lane_is_read(name):
    built = _built(name)
    assert built.name == name and built.type_line == CARDS[name]["type_line"]


def _text(name, words):
    return tc.changed(CARDS[name], words)["oracle_text"]


@pytest.mark.parametrize("name, words, has, hasnt", [
    ("Crusade", {"white": "black"}, "Black creatures", "hite"),
    ("Terror", {"black": "white"}, "nonwhite", "nonblack"),
    ("Cyclopean Tomb", {"Swamp": "Island"}, "non-Island land. That land is an Island", "Swamp"),
    ("Bog Wraith", {"Swamp": "Forest"}, "Forestwalk", "wamp"),
    ("Conversion", {"Mountain": "Plains"}, "All Plains are Plains", "Mountain"),
    ("Gaea's Liege", {"Forest": "Plains"}, "Plains", "Forest"),
    ("Nightmare", {"Swamp": "Plains"}, "number of Plains you control", "Swamp"),
])
def test_the_words_of_a_text_change(name, words, has, hasnt):
    text = _text(name, words)
    assert has in text and hasnt not in text, text


def test_names_and_mana_symbols_are_no_words():
    # CR 612.2a; the ruling "you can't change proper nouns".
    for name in ("Black Knight", "White Ward", "Black Vise", "Island Sanctuary"):
        for words, changed in tc.variants(CARDS[name]):
            assert changed["name"] == name
            assert changed["oracle_text"].count(name) == tc.changed(CARDS[name], {})["oracle_text"].count(name), words
            assert changed["mana_cost"] == CARDS[name]["mana_cost"]
    assert tc.words_of(CARDS["Black Vise"]) == ((), ())
    assert "{B}" in _text("Frozen Shade", {"black": "red"})


def test_a_lands_types_and_its_mana_change_together():
    two = tc.changed(CARDS["Tundra"], {"Plains": "Swamp"})
    assert two["type_line"] == "Land — Swamp Island" and two["oracle_text"] == "({T}: Add {B} or {U}.)"
    one = build_card_record(tc.changed(CARDS["Tundra"], {"Plains": "Island"}))
    assert one.subtypes == ("Island",) and one.produces == frozenset("U")
    forest = build_card_record(tc.changed(CARDS["Forest"], {"Forest": "Island"}))
    assert forest.name == "Forest" and forest.subtypes == ("Island",) and forest.produces == frozenset("U")


def test_a_change_there_and_back_is_the_printed_text():
    """``changed`` is exact: for a word the text doesn't have, replacing a word by
    it and it by the word gives the printed card's abilities again."""
    n = 0
    for name, card in CARDS.items():
        base = build_card_record(card)
        colors, lands = tc.words_of(card)
        if base is None:
            continue
        for has, every in ((colors, tc.COLOR_WORDS), (lands, tc.LAND_WORDS)):
            for a in has:
                for b in every:
                    if b in has or b == "Plains":
                        # ("Plains" doesn't say whether it is one or several; the
                        # changes are never composed from a changed text.)
                        continue
                    there = tc.changed(card, {a: b})
                    assert build_card_record(there) != base, (name, a, b)
                    back = build_card_record(tc.changed(there, {b: a}))
                    assert back == base, (name, a, b)
                    n += 1
    assert n > 200, n


def test_every_changed_text_of_the_pool_is_read():
    """A text the parser doesn't claim has no printing: the engine then refuses
    both text changers (loud). None does today."""
    printings = {n: p for n, c in CARDS.items() if (p := build_card_record(c)) is not None}
    texts = changed_texts("alpha", printings)
    assert len(texts) > 500
    assert [(n, w) for n, w, p in texts if p is None] == []


def test_a_pool_without_a_text_changer_has_no_changed_texts():
    assert changed_texts("alpha", {"Crusade": _built("Crusade")}) == []
