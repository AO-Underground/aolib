#pragma once

#include <string>
#include <utility>
#include <vector>

#include "aolib/error.hpp"

namespace aolib {

// Escape the chat-format metacharacters on encode.
std::string escape_fanta(const std::string& s);

// Invert escape_fanta on decode.
std::string unescape_fanta(const std::string& s);

// Encode a boolean as "1"/"0".
std::string bool_to_wire(bool b);

// Decode a "1"/"0" token to a boolean (lenient: anything else is false).
bool wire_to_bool(const std::string& s);

// Strict scalar decoders, mirroring the TS walker: present-but-malformed
// tokens throw an Error naming the field.
int parse_wire_int(const std::string& token, const std::string& name);
bool parse_wire_bool(const std::string& token, const std::string& name);

// True when s is an optional-sign decimal integer.
bool is_wire_int(const std::string& s);

// Parse an integer token; false when it is not a decimal integer or does not fit an int.
bool try_parse_wire_int(const std::string& token, int& value);

// Parse an integer token; any text that is no int that fits reads as `unknown`.
int wire_int_or(const std::string& token, int unknown);

// A number that names no enumerator reads as `unknown`; a token that is no number still throws.
template <class E, class FromWire>
E wire_enum_or(const std::string& token, const std::string& name, FromWire from_wire, E unknown) {
    int n = 0;
    if (!try_parse_wire_int(token, n)) {
        if (!is_wire_int(token)) parse_wire_int(token, name);  // throws
        return unknown;
    }
    try {
        return from_wire(n);
    } catch (const Error&) {
        return unknown;
    }
}

// Split at the first `sep`; `found` tells whether there was one.
std::pair<std::string, std::string> split_first(const std::string& s, char sep, bool& found);

// Split an object slot into at most n subfields on '&'. Escaped ampersands
// survive as "<and>" and are not separators.
std::vector<std::string> split_amp(const std::string& s, int n);

// Split a string into at most n fields on the given separator character.
std::vector<std::string> split_on(const std::string& s, char sep, int n);

// Join already-encoded subfields with '&'.
std::string join_amp(const std::vector<std::string>& parts);

// Split a slot carrying an optional "^order" suffix into base + suffix.
std::pair<std::string, std::string> split_caret(const std::string& s);

}  // namespace aolib
