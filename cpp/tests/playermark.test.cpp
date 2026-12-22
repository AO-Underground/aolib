#include "doctest/doctest.h"
#include "aolib/aolib.hpp"

using aolib::add_player_mark;
using aolib::split_player_mark;

TEST_CASE("split_player_mark splits a marked FantaCode frame") {
    auto f = split_player_mark("@12#MC#song.opus#3#%");
    REQUIRE(f.player.has_value());
    CHECK(*f.player == 12);
    CHECK(f.packet == "MC#song.opus#3#%");
}

TEST_CASE("split_player_mark splits a marked JSON frame") {
    auto f = split_player_mark("@0#{\"$header\":\"MC\"}");
    REQUIRE(f.player.has_value());
    CHECK(*f.player == 0);
    CHECK(f.packet == "{\"$header\":\"MC\"}");
}

TEST_CASE("split_player_mark leaves unmarked and invalid frames unchanged") {
    for (const std::string& s : {"MC#song#3#%", "{\"$header\":\"MC\"}", "", "@-1#MC#%", "@#MC#%", "@12",
                                 "@12MC#%", "@99999999999999999999#MC#%", "@2147483648#MC#%", "@1a#MC#%"}) {
        CAPTURE(s);
        auto f = split_player_mark(s);
        CHECK_FALSE(f.player.has_value());
        CHECK(f.packet == s);
    }
}

TEST_CASE("split_player_mark accepts the largest int") {
    auto f = split_player_mark("@2147483647#MC#%");
    REQUIRE(f.player.has_value());
    CHECK(*f.player == 2147483647);
}

TEST_CASE("add_player_mark round-trips with split_player_mark") {
    for (const std::string& pkt : {"MC#song.opus#3#%", "{\"$header\":\"MC\"}"}) {
        auto f = split_player_mark(add_player_mark(7, pkt));
        REQUIRE(f.player.has_value());
        CHECK(*f.player == 7);
        CHECK(f.packet == pkt);
    }
    CHECK_THROWS_AS(add_player_mark(-1, "MC#%"), aolib::Error);
}
