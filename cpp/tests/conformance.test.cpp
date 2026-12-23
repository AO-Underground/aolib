#include "doctest/doctest.h"

#include <fstream>
#include <sstream>
#include <string>

#include <nlohmann/json.hpp>

#include "aolib/aolib.hpp"

namespace {

std::string read_file(const std::string& path) {
    std::ifstream in(path, std::ios::binary);
    if (!in) return "";
    std::ostringstream ss;
    ss << in.rdbuf();
    return ss.str();
}

nlohmann::ordered_json load_vectors(const std::string& file = "vectors.json") {
    for (const char* dir : {"../../conformance/", "../conformance/", "conformance/"}) {
        std::string raw = read_file(dir + file);
        if (!raw.empty()) return nlohmann::ordered_json::parse(raw);
    }
    return nlohmann::ordered_json::array();
}

void check_round_trips(const nlohmann::ordered_json& vectors) {
    REQUIRE(!vectors.empty());

    for (const auto& v : vectors) {
        std::string header = v["header"].get<std::string>();
        std::string receiver = v["receiver"].get<std::string>();
        std::string json = v["json"].dump();  // ordered_json preserves the spec's key order
        CAPTURE(header);

        auto decode = [&](const std::string& raw, aolib::WireMode m) {
            return receiver == "server" ? aolib::decode_to_server(raw, m) : aolib::decode_to_client(raw, m);
        };

        // A JSON-only packet has "fanta": null; it must not encode as FantaCode.
        if (v["fanta"].is_null()) {
            std::any from_json = decode(json, aolib::WireMode::json);
            CHECK(aolib::encode_decoded(from_json, aolib::WireMode::json) == json);
            CHECK_THROWS_AS(aolib::encode_decoded(from_json, aolib::WireMode::fanta), aolib::Error);
            continue;
        }
        std::string fanta = v["fanta"].get<std::string>();

        std::any from_fanta = decode(fanta, aolib::WireMode::fanta);
        std::any from_json = decode(json, aolib::WireMode::json);

        CHECK(aolib::encode_decoded(from_fanta, aolib::WireMode::fanta) == fanta);
        CHECK(aolib::encode_decoded(from_json, aolib::WireMode::json) == json);
        // Cross-wire: both decodes yield the same packet.
        CHECK(aolib::encode_decoded(from_fanta, aolib::WireMode::json) == json);
        CHECK(aolib::encode_decoded(from_json, aolib::WireMode::fanta) == fanta);
    }
}

}  // namespace

TEST_CASE("conformance vectors decode and re-encode byte-identically") {
    check_round_trips(load_vectors());
}

// Spec rules only the Go and C++ bindings implement so far.
TEST_CASE("extended conformance vectors decode and re-encode byte-identically") {
    check_round_trips(load_vectors("extended.json"));
}

// Malformed packets real servers send: the fanta form must decode like the JSON form.
TEST_CASE("lenient vectors decode like their JSON form") {
    // lenient-extended.json holds the rules only Go, C++ and Qt implement so far.
    nlohmann::ordered_json vectors = load_vectors("lenient.json");
    REQUIRE(!vectors.empty());
    for (const auto& v : load_vectors("lenient-extended.json")) vectors.push_back(v);

    for (const auto& v : vectors) {
        std::string id = v["id"].get<std::string>();
        std::string receiver = v["receiver"].get<std::string>();
        std::string json = v["json"].dump();
        CAPTURE(id);
        auto decode = [&](const std::string& raw, aolib::WireMode m) {
            return receiver == "server" ? aolib::decode_to_server(raw, m) : aolib::decode_to_client(raw, m);
        };
        std::any from_fanta = decode(v["fanta"].get<std::string>(), aolib::WireMode::fanta);
        std::any from_json = decode(json, aolib::WireMode::json);
        CHECK(aolib::encode_decoded(from_fanta, aolib::WireMode::json) == aolib::encode_decoded(from_json, aolib::WireMode::json));
    }
}
