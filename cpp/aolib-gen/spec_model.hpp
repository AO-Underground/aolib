// The spec as the generators read it: the shared half of aolib-gen.

#pragma once

#include <nlohmann/json.hpp>

#include <filesystem>
#include <map>
#include <set>
#include <string>
#include <vector>

namespace fs = std::filesystem;
using ordered_json = nlohmann::ordered_json;

namespace gen {

std::string read_file(const fs::path& p);
void write_file(const fs::path& p, const std::string& content);
std::string capitalize_first(const std::string& s);
std::string pascal_case(const std::string& s);
std::string snake_case(const std::string& s);
std::string json_type(const ordered_json& s);
std::string ref_basename(const ordered_json& s);
std::string cpp_string_literal(const std::string& s);

struct EnumInfo {
    std::string name;
    std::vector<std::string> values;
    std::vector<int> wire_ints;
    std::string description;
    bool open = false;  // x-known-values: any text is valid, the values are only the known ones
};

struct TypeInfo {
    std::string name;
    ordered_json schema;
    std::string description;
    std::vector<int> wire_bits;
};

struct PropInfo {
    std::string key;
    ordered_json schema;
    bool optional = false;  // neither required nor defaulted: absent stays absent
};

struct PacketInfo {
    std::string name;
    std::string header;
    std::string x_receiver;
    std::string x_fanta_codec;
    bool x_json_only = false;
    std::string description;
    std::vector<PropInfo> props;  // ordered, excluding $header
    std::set<std::string> required;
    ordered_json schema;  // the whole packet schema, for the keywords the walker does not split out
};

struct Model {
    std::map<std::string, EnumInfo> enums;   // keyed by "Name.schema.json"
    std::map<std::string, TypeInfo> types;   // keyed by "Name.schema.json"
    std::vector<PacketInfo> packets;         // sorted by name
};

bool has_default(const ordered_json& s);
bool has_const(const ordered_json& s);

std::vector<std::string> list_schema_files(const fs::path& dir);
Model load_model(const fs::path& meta);
const EnumInfo* enum_for(const ordered_json& s, const Model& m);
const TypeInfo* type_for(const ordered_json& s, const Model& m);

}  // namespace gen
