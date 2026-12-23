#include "doctest/doctest.h"

#include <any>
#include <memory>
#include <string>

#include "aolib/aolib.hpp"

namespace {

template <typename T>
T decode_client(const std::string& wire, aolib::WireMode mode = aolib::WireMode::fanta) {
    auto outgoing = std::any_cast<std::shared_ptr<aolib::Outgoing>>(aolib::decode_to_client(wire, mode));
    auto packet = std::dynamic_pointer_cast<T>(outgoing);
    REQUIRE(packet);
    return *packet;
}

}  // namespace

TEST_CASE("BN keeps an absent position apart from an empty one") {
    auto absent = decode_client<aolib::BN>("BN#gothic#%");
    CHECK_FALSE(absent.position.has_value());
    CHECK(aolib::encode(absent, aolib::WireMode::fanta) == "BN#gothic#%");

    auto empty = decode_client<aolib::BN>("BN#gothic##%");
    REQUIRE(empty.position.has_value());
    CHECK(empty.position->empty());
    CHECK(aolib::encode(empty, aolib::WireMode::fanta) == "BN#gothic##%");
}

TEST_CASE("a position nobody defined keeps the whole chat message") {
    aolib::MSToClient ms;
    ms.character = "Phoenix";
    ms.emote = "normal";
    ms.message = "hi";
    ms.side = aolib::Side{"the #gallery"};
    ms.char_id = 1;
    for (auto mode : {aolib::WireMode::fanta, aolib::WireMode::json}) {
        auto back = decode_client<aolib::MSToClient>(aolib::encode(ms, mode), mode);
        CHECK(back.side == ms.side);
        CHECK(back.side.value == "the #gallery");
        CHECK(back.message == "hi");
    }
}

TEST_CASE("known positions compare equal to the free text of the same name") {
    CHECK(aolib::Side{"def"} == aolib::Side::def);
    CHECK(aolib::Side{"def"} != aolib::Side::pro);
    CHECK(aolib::is_full_view(aolib::Side{"wit"}));
    CHECK_FALSE(aolib::is_full_view(aolib::Side{"gallery"}));
}

TEST_CASE("a music packet without a loop field does not loop, as in AO2-Client") {
    auto mc = decode_client<aolib::MCToClient>("MC#track.mp3#3#%");
    CHECK_FALSE(mc.looping);
}

TEST_CASE("a client never receives evidence edits, the server answers with LE") {
    for (const char* wire : {"PE#a#b#c#%", "EE#0#a#b#c#%", "DE#0#%"}) {
        std::string unknown;
        auto cfg = aolib::SessionConfig{};
        cfg.on_unknown_header = [&](const std::string& header, const std::string&) { unknown = header; };
        aolib::ServerSession server(cfg);
        server.receive(wire);
        CHECK_FALSE(unknown.empty());
    }
}
