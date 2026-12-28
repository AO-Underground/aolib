import json
from pathlib import Path

import pytest

from aolib.decode import decode
from aolib.encode import encode
from aolib.errors import AolibError
from aolib.wire import c2s_schemas, s2c_schemas

CONFORMANCE = Path(__file__).resolve().parent.parent.parent / "conformance"


def _load_vectors(*names):
    vectors = []
    for name in names:
        part = json.loads((CONFORMANCE / name).read_text(encoding="utf-8"))
        assert part, f"{name} has no vectors"
        vectors += part
    return vectors


def test_conformance_vectors() -> None:
    for v in _load_vectors("vectors.json", "extended.json"):
        header = v["header"]
        receiver = v["receiver"]
        fanta = v["fanta"]
        json_str = json.dumps(v["json"], separators=(",", ":"), ensure_ascii=False)
        schema = c2s_schemas[header] if receiver == "server" else s2c_schemas[header]

        from_json = decode(schema, json_str)
        if fanta is None:  # x-json-only
            assert encode(schema, from_json, "json") == json_str, f"{v['id']}: json mismatch"
            with pytest.raises(AolibError):
                encode(schema, from_json, "fanta")
            continue
        from_fanta = decode(schema, fanta)
        assert from_json == from_fanta, (
            f"{v['id']}: wire forms decode to different packets\n"
            f"  json:  {from_json!r}\n  fanta: {from_fanta!r}"
        )

        assert encode(schema, from_fanta, "fanta") == fanta, f"{v['id']}: fanta mismatch"
        assert encode(schema, from_json, "json") == json_str, f"{v['id']}: json mismatch"
        # Cross-wire: both decodes yield the same packet.
        assert encode(schema, from_fanta, "json") == json_str, f"{v['id']}: cross-wire json"
        assert encode(schema, from_json, "fanta") == fanta, f"{v['id']}: cross-wire fanta"


def test_lenient_decoding() -> None:
    """Malformed packets real servers send: the fanta form must decode like the JSON form."""
    for v in _load_vectors("lenient.json", "lenient-extended.json"):
        schema = c2s_schemas[v["header"]] if v["receiver"] == "server" else s2c_schemas[v["header"]]
        json_str = json.dumps(v["json"], separators=(",", ":"), ensure_ascii=False)
        assert decode(schema, v["fanta"]) == decode(schema, json_str), v["id"]
