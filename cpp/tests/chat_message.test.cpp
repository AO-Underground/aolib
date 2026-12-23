#include "doctest/doctest.h"

#include <any>
#include <memory>
#include <string>

#include "aolib/aolib.hpp"

namespace {

// An MS to the client with 15 fields, then whatever `tail` adds; the shout slot is `shout`.
std::string chat_frame(const std::string& shout, const std::string& tail = "") {
    return "MS#1##Phoenix#normal#Hi#def##0#2#0#" + shout + "#0#0#0#0#" + tail + "%";
}

aolib::MSToClient decode_ms(const std::string& wire, aolib::WireMode mode = aolib::WireMode::fanta) {
    auto outgoing = std::any_cast<std::shared_ptr<aolib::Outgoing>>(aolib::decode_to_client(wire, mode));
    auto packet = std::dynamic_pointer_cast<aolib::MSToClient>(outgoing);
    REQUIRE(packet);
    return *packet;
}

}  // namespace

TEST_CASE("a custom shout carries its name after an ampersand") {
    auto ms = decode_ms(chat_frame("4&holdit"));
    CHECK(ms.shout_modifier == aolib::ShoutModifier::custom);
    REQUIRE(ms.custom_shout.has_value());
    CHECK(*ms.custom_shout == "holdit");
    CHECK(aolib::encode(ms, aolib::WireMode::fanta).find("#2#0#4&holdit#0#") != std::string::npos);

    CHECK(decode_ms(chat_frame("4<and>holdit")).custom_shout == "holdit");
    CHECK_FALSE(decode_ms(chat_frame("4")).custom_shout.has_value());
}

TEST_CASE("blip name and slide are optional and come last") {
    auto none = decode_ms(chat_frame("0"));
    CHECK_FALSE(none.blip_name.has_value());
    CHECK_FALSE(none.slide.has_value());

    auto slide_only = none;
    slide_only.slide = true;
    auto back = decode_ms(aolib::encode(slide_only, aolib::WireMode::fanta));
    CHECK(back.slide == true);
    REQUIRE(back.blip_name.has_value());
    CHECK(back.blip_name->empty());
    CHECK(aolib::encode(none, aolib::WireMode::json).find("blip_name") == std::string::npos);
}

TEST_CASE("an MS to the client with fewer than 15 fields is refused") {
    CHECK_THROWS_AS(aolib::decode_to_client("MS#1##Phoenix#normal#Hi#def##0#2#0#0#0#0#%", aolib::WireMode::fanta), aolib::Error);
    CHECK_THROWS_AS(aolib::decode_to_client("MS#%", aolib::WireMode::fanta), aolib::Error);
    CHECK_NOTHROW(aolib::decode_to_client(chat_frame("0"), aolib::WireMode::fanta));
}

TEST_CASE("an unknown number in an enum field reads as AO2-Client treats it") {
    auto ms = decode_ms("MS#9##Phoenix#normal#Hi#def##9#2#0#8#0#7#0#12#Nick#-1###0&0#0&0#-4#0#0#0####0#||#%");
    CHECK(ms.desk_modifier == aolib::DeskModifier::shown);
    CHECK(ms.emote_modifier == aolib::EmoteModifier::no_preanim);
    CHECK(ms.shout_modifier == aolib::ShoutModifier::none);
    CHECK(ms.flip == aolib::Flip::none);
    CHECK(ms.text_color == aolib::TextColor::white);
    CHECK(ms.paired_flip == aolib::Flip::none);

    // Text that is no number, and any other packet, stay strict.
    CHECK_THROWS_AS(aolib::decode_to_client("MS#x##Phoenix#normal#Hi#def##0#2#0#0#0#0#0#0#%", aolib::WireMode::fanta), aolib::Error);
    CHECK_THROWS_AS(aolib::decode_to_client("HP#9#5#%", aolib::WireMode::fanta), aolib::Error);
}

TEST_CASE("a number that does not fit an int is an Error") {
    CHECK_THROWS_AS(aolib::decode_to_client("HP#1#99999999999999999999#%", aolib::WireMode::fanta), aolib::Error);
    CHECK_THROWS_AS(aolib::decode_to_client("SI#99999999999999999999#1#1#%", aolib::WireMode::fanta), aolib::Error);
    CHECK_THROWS_AS(aolib::decode_to_client("MS#1##Phoenix#normal#Hi#def##0#99999999999999999999#0#0#0#0#0#0#%", aolib::WireMode::fanta), aolib::Error);
    // An unknown enum number that is too big still reads as unknown.
    CHECK(decode_ms(chat_frame("99999999999999999999")).shout_modifier == aolib::ShoutModifier::none);
}
