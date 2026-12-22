#include "doctest/doctest.h"

#include <filesystem>
#include <fstream>
#include <map>
#include <set>
#include <string>

#include <nlohmann/json.hpp>

#include "aolib/aolib.hpp"
#include "aolib/registry_gen.hpp"

namespace fs = std::filesystem;

namespace {

std::set<std::string> reg_keys(const std::map<std::string, aolib::FantaDecoder>& m) {
    std::set<std::string> out;
    for (const auto& [k, v] : m) out.insert(k);
    return out;
}

std::set<std::string> json_keys(const std::map<std::string, aolib::JsonDecoder>& m) {
    std::set<std::string> out;
    for (const auto& [k, v] : m) out.insert(k);
    return out;
}

}  // namespace

TEST_CASE("dispatch registries cover the spec exactly") {
    std::set<std::string> want_c2s, want_s2c, json_only;
    for (const char* dir : {"../../spec/packets/schemas", "../spec/packets/schemas", "spec/packets/schemas"}) {
        if (fs::exists(dir)) {
            for (const auto& e : fs::directory_iterator(dir)) {
                if (e.path().extension() != ".json") continue;
                std::ifstream in(e.path());
                nlohmann::json s;
                in >> s;
                std::string h = s["properties"]["$header"]["const"];
                std::string r = s.value("x-receiver", "");
                if (s.value("x-json-only", false)) json_only.insert(h);
                if (r == "server") want_c2s.insert(h);
                else if (r == "client") want_s2c.insert(h);
            }
            break;
        }
    }
    REQUIRE(!want_c2s.empty());

    // A JSON-only packet has no FantaCode decoder: its header is unknown there.
    std::set<std::string> fanta_c2s = want_c2s, fanta_s2c = want_s2c;
    for (const auto& h : json_only) { fanta_c2s.erase(h); fanta_s2c.erase(h); }
    CHECK(reg_keys(aolib::c2s_decoders) == fanta_c2s);
    CHECK(reg_keys(aolib::s2c_decoders) == fanta_s2c);
    CHECK(json_keys(aolib::c2s_json) == want_c2s);
    CHECK(json_keys(aolib::s2c_json) == want_s2c);
}

TEST_CASE("every New packet constructor is registered") {
    // packet_constructors is keyed by schema name (e.g. MSToClient).
    CHECK(aolib::packet_constructors.count("MSToClient") == 1);
    CHECK(aolib::packet_constructors.count("HI") == 1);
    CHECK(aolib::packet_constructors.count("ARUP") == 1);
}

TEST_CASE("a JSON-only packet is unknown in FantaCode and not a custom header") {
    std::any pkt = aolib::decode_to_client("GP#g#%", aolib::WireMode::fanta);
    CHECK(pkt.type() == typeid(aolib::Packet));
    CHECK_THROWS_AS(aolib::register_packet("GP", aolib::PacketOptions{}), aolib::Error);
}
