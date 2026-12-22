#include "doctest/doctest.h"

#include <string>
#include <vector>

#include "aolib/aolib.hpp"

TEST_CASE("schema custom packet encodes to JSON in schema field order") {
    aolib::PacketOptions opts;
    opts.schema = nlohmann::ordered_json::parse(R"({
        "type": "object",
        "properties": {
            "state": {"type": "integer"},
            "name": {"type": "string"}
        },
        "required": ["state", "name"]
    })");
    aolib::register_packet("CUSTOM_TEST", opts);

    std::vector<std::string> sent;
    aolib::SessionConfig cfg;
    cfg.send = [&](const std::string& w) { sent.push_back(w); };
    aolib::ServerSession session(cfg);
    session.set_json_mode(true);
    session.send_custom("CUSTOM_TEST", {{"name", "Phoenix"}, {"state", 1}});

    REQUIRE(sent.size() == 1);
    CHECK(sent[0] == "{\"$header\":\"CUSTOM_TEST\",\"state\":1,\"name\":\"Phoenix\"}");

    auto back = aolib::decode_custom("CUSTOM_TEST", sent[0]);
    REQUIRE(back.has_value());
    CHECK((*back)["state"] == 1);
    CHECK((*back)["name"] == "Phoenix");
}

TEST_CASE("schema custom packet fills schema defaults on the JSON wire") {
    aolib::PacketOptions opts;
    opts.schema = nlohmann::ordered_json::parse(R"({
        "type": "object",
        "properties": {
            "authority": {"type": "integer"},
            "link": {"type": "string", "default": ""}
        },
        "required": ["authority"]
    })");
    aolib::register_packet("CUSTOM_DEFAULTS", opts);

    std::vector<std::string> sent;
    aolib::SessionConfig cfg;
    cfg.send = [&](const std::string& w) { sent.push_back(w); };
    aolib::ClientSession session(cfg);
    session.set_json_mode(true);
    session.send_custom("CUSTOM_DEFAULTS", {{"authority", 1}});

    REQUIRE(sent.size() == 1);
    CHECK(sent[0] == "{\"$header\":\"CUSTOM_DEFAULTS\",\"authority\":1,\"link\":\"\"}");
}

TEST_CASE("schema custom packet packs an array with x-fanta-separator into one slot") {
    aolib::PacketOptions opts;
    opts.schema = nlohmann::ordered_json::parse(R"({
        "type": "object",
        "properties": {
            "tags": {"type": "array", "items": {"type": "string"}, "x-fanta-separator": "*"},
            "name": {"type": "string"}
        },
        "required": ["tags", "name"]
    })");
    aolib::register_packet("CUSTOM_LIST", opts);

    nlohmann::json payload = {{"tags", {"a#1", "b"}}, {"name", "x"}};
    std::string wire = aolib::encode_custom("CUSTOM_LIST", payload, aolib::WireMode::fanta);
    CHECK(wire == "CUSTOM_LIST#a<num>1*b#x#%");

    auto back = aolib::decode_custom("CUSTOM_LIST", wire);
    REQUIRE(back.has_value());
    CHECK((*back)["tags"] == payload["tags"]);
    CHECK((*back)["name"] == "x");

    auto empty = aolib::decode_custom("CUSTOM_LIST", "CUSTOM_LIST##x#%");
    REQUIRE(empty.has_value());
    CHECK((*empty)["tags"].empty());
}
