import pytest

import aolib
from aolib.decode import decode
from aolib.encode import encode
from aolib.errors import AolibError
from aolib.wire import c2s_schemas, s2c_schemas

INT_MAX = 2**31 - 1
MIN_SLOTS = 15
CHAR_ID_SLOT = 8


def _ms_slots():
    return ["1", "", "Phoenix", "normal", "hi", "wit", "", "0", "2", "0", "0", "0", "0", "0", "0"]


def _frame(slots):
    return "MS#" + "#".join(slots) + "#%"


def test_ms_to_client_needs_its_minimum_of_slots() -> None:
    schema = s2c_schemas["MS"]
    assert len(_ms_slots()) == MIN_SLOTS
    assert decode(schema, _frame(_ms_slots()))["message"] == "hi"
    with pytest.raises(AolibError):
        decode(schema, _frame(_ms_slots()[:-1]))


@pytest.mark.parametrize("char_id", ["", "abc"])
def test_char_id_that_is_no_number_is_refused(char_id) -> None:
    slots = _ms_slots()
    slots[CHAR_ID_SLOT] = char_id
    with pytest.raises(AolibError):
        decode(s2c_schemas["MS"], _frame(slots))


def test_enum_slot_that_is_no_number_is_refused() -> None:
    with pytest.raises(AolibError):
        decode(s2c_schemas["MS"], _frame(["x"] + _ms_slots()[1:]))


def test_position_is_free_text() -> None:
    packet = {"side": "the #gallery"}
    for mode in ("fanta", "json"):
        assert decode(s2c_schemas["SP"], encode(s2c_schemas["SP"], packet, mode))["side"] == "the #gallery"


@pytest.mark.parametrize("wire, position", [("BN#gothic#%", None), ("BN#gothic##%", "")])
def test_absent_position_is_not_an_empty_one(wire, position) -> None:
    packet = decode(s2c_schemas["BN"], wire)
    assert packet.get("position") == position
    assert encode(s2c_schemas["BN"], packet, "fanta") == wire


def test_unset_optional_before_a_set_one_is_an_empty_slot() -> None:
    packet = {"character": "P", "emote": "n", "message": "hi", "side": "wit", "char_id": 0, "slide": True}
    assert encode(c2s_schemas["MS"], packet, "fanta").endswith("#||##1#%")


def test_custom_shout_needs_a_shout() -> None:
    packet = {"character": "P", "emote": "n", "message": "hi", "side": "wit", "char_id": 0, "custom_shout": "x"}
    assert "&x" not in encode(c2s_schemas["MS"], packet, "fanta")


def test_list_item_must_not_contain_the_separator() -> None:
    assert encode(s2c_schemas["SD"], {"positions": ["def", "pro"]}, "fanta") == "SD#def*pro#%"
    with pytest.raises(AolibError):
        encode(s2c_schemas["SD"], {"positions": ["a*b"]}, "fanta")


def test_json_only_packet_is_an_unknown_header_in_fantacode() -> None:
    header = "GP"
    schemas, make = (s2c_schemas, aolib.server) if header in s2c_schemas else (c2s_schemas, aolib.client)
    assert header in schemas
    unknown = []
    session = make(aolib.SessionConfig(send=lambda _: None, on_unknown_header=lambda h, _: unknown.append(h)))
    session.receive("GP#x#%")
    assert unknown == [header]


@pytest.mark.parametrize("packet", ["MC#song.opus#3#%", '{"$header":"MC"}'])
@pytest.mark.parametrize("player", [0, 12, INT_MAX])
def test_player_mark_round_trip(player, packet) -> None:
    marked = aolib.add_player_mark(player, packet)
    assert marked == f"@{player}#{packet}"
    assert aolib.split_player_mark(marked) == (player, packet)


@pytest.mark.parametrize(
    "frame",
    ["MC#x#%", "@-1#MC#x#%", "@+1#MC#x#%", "@#MC#x#%", "@12", f"@{INT_MAX + 1}#MC#x#%", "@1a#x#%", "", "@"],
)
def test_frame_without_a_valid_mark_is_unchanged(frame) -> None:
    assert aolib.split_player_mark(frame) == (None, frame)


def test_negative_player_cannot_be_marked() -> None:
    with pytest.raises(AolibError):
        aolib.add_player_mark(-1, "MC#%")
