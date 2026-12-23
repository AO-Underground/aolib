#include "spec_model.hpp"

#include <algorithm>
#include <cctype>
#include <fstream>
#include <iostream>
#include <set>
#include <sstream>

namespace gen {

std::string read_file(const fs::path& p) {
    std::ifstream in(p, std::ios::binary);
    if (!in) throw std::runtime_error("cannot read " + p.string());
    std::ostringstream ss;
    ss << in.rdbuf();
    return ss.str();
}

void write_file(const fs::path& p, const std::string& content) {
    std::ofstream out(p, std::ios::binary);
    if (!out) throw std::runtime_error("cannot write " + p.string());
    out << content;
    std::cout << "wrote " << p.string() << "\n";
}

std::string capitalize_first(const std::string& s) {
    if (s.empty()) return s;
    std::string r = s;
    r[0] = static_cast<char>(std::toupper(static_cast<unsigned char>(r[0])));
    return r;
}

// "char_data" -> "CharData".
std::string pascal_case(const std::string& s) {
    std::string out;
    bool up = true;
    for (char c : s) {
        if (c == '_') { up = true; continue; }
        out += up ? static_cast<char>(std::toupper(static_cast<unsigned char>(c))) : c;
        up = false;
    }
    return out;
}

// "DeskModifier" -> "desk_modifier".
std::string snake_case(const std::string& s) {
    std::string out;
    for (std::size_t i = 0; i < s.size(); ++i) {
        char c = s[i];
        if (std::isupper(static_cast<unsigned char>(c))) {
            if (i != 0 && !out.empty() && out.back() != '_') out += '_';
            out += static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
        } else {
            out += c;
        }
    }
    return out;
}

std::string json_type(const ordered_json& s) {
    if (s.contains("type")) {
        if (s["type"].is_string()) return s["type"].get<std::string>();
        if (s["type"].is_array() && !s["type"].empty() && s["type"][0].is_string()) {
            return s["type"][0].get<std::string>();
        }
    }
    return "";
}

std::string ref_basename(const ordered_json& s) {
    std::string ref = s.value("$ref", "");
    if (ref.empty()) return "";
    std::size_t pos = ref.find_last_of('/');
    std::string base = pos == std::string::npos ? ref : ref.substr(pos + 1);
    const std::string suffix = ".schema.json";
    if (base.size() > suffix.size() &&
        base.compare(base.size() - suffix.size(), suffix.size(), suffix) == 0) {
        base.resize(base.size() - suffix.size());
    }
    return base;
}

std::string cpp_string_literal(const std::string& s) {
    std::string out = "\"";
    for (char c : s) {
        switch (c) {
            case '\\': out += "\\\\"; break;
            case '"': out += "\\\""; break;
            case '\n': out += "\\n"; break;
            case '\r': out += "\\r"; break;
            case '\t': out += "\\t"; break;
            default: out += c; break;
        }
    }
    out += "\"";
    return out;
}

bool has_default(const ordered_json& s) { return s.contains("default"); }
bool has_const(const ordered_json& s) { return s.contains("const"); }

std::vector<std::string> list_schema_files(const fs::path& dir) {
    std::vector<std::string> names;
    if (!fs::exists(dir)) return names;
    const std::string suffix = ".schema.json";
    for (const auto& e : fs::directory_iterator(dir)) {
        if (!e.is_regular_file()) continue;
        std::string fname = e.path().filename().string();
        if (fname.size() > suffix.size() &&
            fname.compare(fname.size() - suffix.size(), suffix.size(), suffix) == 0) {
            names.push_back(fname.substr(0, fname.size() - suffix.size()));
        }
    }
    std::sort(names.begin(), names.end());
    return names;
}

Model load_model(const fs::path& meta) {
    Model m;

    fs::path types_dir = meta / "types";
    for (const auto& name : list_schema_files(types_dir)) {
        ordered_json s = ordered_json::parse(read_file(types_dir / (name + ".schema.json")));
        std::string desc = s.value("description", "");
        const char* values_key = s.contains("x-known-values") ? "x-known-values" : "enum";
        if (s.contains(values_key) && s[values_key].is_array()) {
            EnumInfo e;
            e.name = name;
            e.open = values_key == std::string("x-known-values");
            for (const auto& v : s[values_key]) e.values.push_back(v.get<std::string>());
            if (s.contains("x-wire-ints") && s["x-wire-ints"].is_array()) {
                for (const auto& v : s["x-wire-ints"]) e.wire_ints.push_back(v.get<int>());
            }
            e.description = desc;
            m.enums[name + ".schema.json"] = e;
        } else {
            TypeInfo t;
            t.name = name;
            t.schema = s;
            t.description = desc;
            if (s.contains("x-wire-bits") && s["x-wire-bits"].is_array()) {
                for (const auto& v : s["x-wire-bits"]) t.wire_bits.push_back(v.get<int>());
            }
            m.types[name + ".schema.json"] = t;
        }
    }

    fs::path pkts = meta / "packets" / "schemas";
    for (const auto& name : list_schema_files(pkts)) {
        ordered_json s = ordered_json::parse(read_file(pkts / (name + ".schema.json")));
        PacketInfo p;
        p.name = name;
        p.x_receiver = s.value("x-receiver", "");
        p.x_fanta_codec = s.value("x-fanta-codec", "");
        p.x_json_only = s.value("x-json-only", false);
        p.description = s.value("description", "");
        std::set<std::string> required;
        if (s.contains("required")) required = s["required"].get<std::set<std::string>>();
        p.required = required;
        p.schema = s;
        if (s.contains("properties") && s["properties"].is_object()) {
            for (auto it = s["properties"].begin(); it != s["properties"].end(); ++it) {
                if (it.key() == "$header") {
                    if (it.value().contains("const")) p.header = it.value()["const"].get<std::string>();
                    continue;
                }
                bool optional = !required.count(it.key()) && !has_default(it.value()) && !has_const(it.value());
                p.props.push_back(PropInfo{it.key(), it.value(), optional});
            }
        }
        m.packets.push_back(p);
    }
    std::sort(m.packets.begin(), m.packets.end(),
              [](const PacketInfo& a, const PacketInfo& b) { return a.name < b.name; });
    return m;
}

// ---------------------------------------------------------------------------
// Type resolution
// ---------------------------------------------------------------------------

const EnumInfo* enum_for(const ordered_json& s, const Model& m) {
    std::string key = ref_basename(s) + ".schema.json";
    auto it = m.enums.find(key);
    return it == m.enums.end() ? nullptr : &it->second;
}

const TypeInfo* type_for(const ordered_json& s, const Model& m) {
    std::string key = ref_basename(s) + ".schema.json";
    auto it = m.types.find(key);
    return it == m.types.end() ? nullptr : &it->second;
}

}  // namespace gen
