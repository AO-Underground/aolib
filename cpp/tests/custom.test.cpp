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
