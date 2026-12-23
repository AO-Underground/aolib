// The Qt binding's output of aolib-gen: the packet types in qt/include/ao2/packets.h and, in
// qt/src/generated/, the enum tables, the checks and the code that reads and writes each packet.
//
// The generated sources only call the small readers and writers of qt/src, so nothing here
// needs the schemas at run time: every rule of the spec is spelled out as C++.

#include "qt_gen.hpp"

#include <algorithm>
#include <cctype>
#include <set>
#include <stdexcept>
#include <string>
#include <vector>

using namespace gen;

namespace {

// ---------------------------------------------------------------------------
// Output text
// ---------------------------------------------------------------------------

constexpr int indentWidth = 4;
constexpr std::size_t commentWidth = 100;

class Code {
public:
    void line(const std::string& text = "") {
        if (!text.empty()) out_ += std::string(static_cast<std::size_t>(depth_ * indentWidth), ' ') + text;
        out_ += '\n';
    }
    // A function body starts on its own line, a type's or table's body on the line of its name.
    void open(const std::string& text) {
        line(text);
        line("{");
        ++depth_;
    }
    void openType(const std::string& text) {
        line(text + " {");
        ++depth_;
    }
    void close(const std::string& tail = "") {
        --depth_;
        line("}" + tail);
    }
    void indent() { ++depth_; }
    void dedent() { --depth_; }
    void comment(const std::string& text) {
        std::string row;
        std::size_t start = 0;
        while (start <= text.size()) {
            std::size_t end = text.find(' ', start);
            std::string word = text.substr(start, end == std::string::npos ? end : end - start);
            if (!row.empty() && row.size() + 1 + word.size() > commentWidth) {
                line("// " + row);
                row.clear();
            }
            row += row.empty() ? word : " " + word;
            if (end == std::string::npos) break;
            start = end + 1;
        }
        if (!row.empty()) line("// " + row);
    }
    const std::string& str() const { return out_; }

private:
    std::string out_;
    int depth_ = 0;
};

const char* const generatedNotice = "// AUTO-GENERATED from spec/ by aolib-gen. Do not edit.";

std::string literal(const std::string& s) { return cpp_string_literal(s); }
std::string latin1(const std::string& s) { return literal(s) + "_L1"; }

// ---------------------------------------------------------------------------
// What the spec says about each field
// ---------------------------------------------------------------------------

enum class Kind { String, Integer, Boolean, Enum, Flags, Object };

struct Field {
    std::string key;
    Kind kind = Kind::String;
    std::string type;  // C++ type of the value, or of one item for a list
    const EnumInfo* en = nullptr;
    std::string wire;  // name of the generated table that lays the object or flags out in a slot
    bool list = false;
    bool joined = false;  // a list in one slot
    char separator = '&';
    bool mixed = false;  // a list of numbers or strings, written by hand
    bool constant = false;
    std::string constantValue;
    bool required = false;
    bool optional = false;
    bool hasDefault = false;
    std::string init;  // the member's initial value, empty for the type's own
    std::string suffixOf;  // set on a field that rides on another field's slot
    std::string suffixKey;  // set on the field that carries it
    std::string suffixDefault;
    std::string baseDefault;
    std::string unknown;  // the enumerator an unknown wire number reads as, when the spec names one
    std::string lenient;  // the value a wire number or yes/no slot of any other text reads as
    std::string suffixLenient;
    char suffixSeparator = '^';
    bool suffixText = false;  // set on the field that carries a text suffix

    std::string member() const {
        if (optional) return "std::optional<" + type + ">";
        if (list) return type == "QString" ? "QStringList" : "QList<" + type + ">";
        return type;
    }
};

struct Object {
    std::string name;
    bool shared = false;  // a spec type; the others are items and inline objects of one packet
    std::string description;
    std::vector<Field> fields;
    bool flags = false;
    std::vector<int> bits;
    char separator = '&';
    bool acceptEscapedAmpersand = false;
    bool blankIsDefault = false;
    bool text = false;  // some packet with a FantaCode form holds it
    std::string wire;  // flags table or ObjectWire constant
};

struct Packet {
    const PacketInfo* info = nullptr;
    std::string name;
    bool textByHand = false;
    bool jsonByHand = false;
    std::vector<Field> fields;
};

const std::set<std::string> cppKeywords = {"class", "default", "delete", "new", "operator", "template",
                                           "this", "typename", "union", "namespace", "private", "public"};

std::string first_sentence(const std::string& text) {
    std::size_t end = text.find(". ");
    return end == std::string::npos ? text : text.substr(0, end + 1);
}

std::string lower_first(std::string s) {
    if (!s.empty()) s[0] = static_cast<char>(std::tolower(static_cast<unsigned char>(s[0])));
    return s;
}

class Spec {
public:
    explicit Spec(const Model& model) : model_(model) {
        for (const auto& [file, type] : model.types) add_shared(type);
        for (const PacketInfo& info : model.packets) packets_.push_back(make_packet(info));
        for (const Packet& packet : packets_) {
            if (packet.info->x_json_only || packet.textByHand) continue;
            for (const Field& f : packet.fields) mark_text(f);
        }
    }

    const Model& model() const { return model_; }
    const std::vector<Packet>& packets() const { return packets_; }
    const Object& object(const std::string& name) const { return objects_.at(name); }

    // Spec types first: items and inline objects may hold them.
    std::vector<const Object*> objects() const {
        std::vector<const Object*> list;
        for (const auto& [name, o] : objects_) list.push_back(&o);
        std::stable_sort(list.begin(), list.end(), [](const Object* a, const Object* b) { return a->shared > b->shared; });
        return list;
    }

    std::vector<const EnumInfo*> enums() const {
        std::vector<const EnumInfo*> list;
        for (const auto& [file, e] : model_.enums) list.push_back(&e);
        std::sort(list.begin(), list.end(), [](const EnumInfo* a, const EnumInfo* b) { return a->name < b->name; });
        return list;
    }

private:
    void add_shared(const TypeInfo& type) {
        Object o;
        o.name = type.name;
        o.shared = true;
        o.description = first_sentence(type.description);
        o.flags = !type.wire_bits.empty();
        o.bits = type.wire_bits;
        std::string sep = type.schema.value("x-fanta-separator", "&");
        o.separator = sep[0];
        o.acceptEscapedAmpersand = type.schema.value("x-fanta-unescape-amp", false);
        o.blankIsDefault = true;
        o.wire = lower_first(type.name) + (o.flags ? "Bits" : "Wire");
        o.fields = object_fields(type.name, type.schema);
        objects_[o.name] = o;
    }

    std::vector<Field> object_fields(const std::string& owner, const ordered_json& schema) {
        std::set<std::string> required;
        if (schema.contains("required")) required = schema["required"].get<std::set<std::string>>();
        std::vector<Field> fields;
        for (auto it = schema["properties"].begin(); it != schema["properties"].end(); ++it)
            fields.push_back(make_field(owner, it.key(), it.value(), required.count(it.key()) != 0));
        return fields;
    }

    void add_inline(const std::string& name, const ordered_json& schema) {
        if (objects_.count(name)) return;
        Object o;
        o.name = name;
        o.wire = lower_first(name) + "Wire";
        o.fields = object_fields(name, schema);
        objects_[name] = o;
    }

    Field make_field(const std::string& owner, const std::string& key, const ordered_json& s, bool required) {
        if (cppKeywords.count(key)) throw std::runtime_error("aolib-gen: field name " + key + " is a C++ keyword");
        Field f;
        f.key = key;
        f.required = required;
        f.hasDefault = has_default(s);
        if (has_const(s)) {
            f.constant = true;
            f.constantValue = s["const"].get<std::string>();
            return f;
        }
        f.optional = !required && !f.hasDefault;
        f.suffixOf = s.value("x-fanta-suffix-of", "");
        if (s.contains("x-fanta-unknown")) {
            if (s["x-fanta-unknown"].is_string()) f.unknown = s["x-fanta-unknown"].get<std::string>();
            else f.lenient = s["x-fanta-unknown"].dump();
        }
        f.suffixSeparator = s.value("x-fanta-suffix-separator", "^")[0];

        if (json_type(s) == "array") {
            f.list = true;
            if (s.contains("x-fanta-separator")) {
                f.joined = true;
                f.separator = s["x-fanta-separator"].get<std::string>()[0];
            }
            const ordered_json& items = s["items"];
            if (items.contains("type") && items["type"].is_array()) {
                f.mixed = true;
                f.type = "QString";
                return f;
            }
            describe(f, items, owner + pascal_case(key) + "Item");
            return f;
        }
        describe(f, s, owner + pascal_case(key));
        f.init = initial_value(f, s);
        return f;
    }

    void describe(Field& f, const ordered_json& s, const std::string& inlineName) {
        if (s.contains("$ref")) {
            if (const EnumInfo* e = enum_for(s, model_)) {
                f.en = e;
                f.kind = e->open ? Kind::String : Kind::Enum;
                f.type = e->open ? "QString" : e->name;
                return;
            }
            const Object& shared = objects_.at(type_for(s, model_)->name);
            f.kind = shared.flags ? Kind::Flags : Kind::Object;
            f.type = shared.name;
            f.wire = shared.wire;
            return;
        }
        std::string type = json_type(s);
        if (type == "object") {
            add_inline(inlineName, s);
            f.kind = Kind::Object;
            f.type = inlineName;
            f.wire = objects_.at(inlineName).wire;
        } else if (type == "number" || type == "integer") {
            f.kind = Kind::Integer;
            f.type = "int";
        } else if (type == "boolean") {
            f.kind = Kind::Boolean;
            f.type = "bool";
        } else if (type == "string") {
            f.kind = Kind::String;
            f.type = "QString";
        } else {
            throw std::runtime_error("aolib-gen: unsupported schema type for " + f.key);
        }
    }

    std::string initial_value(const Field& f, const ordered_json& s) const {
        if (f.optional) return "";
        switch (f.kind) {
            case Kind::Integer: return " = " + std::to_string(s.contains("default") ? s["default"].get<int>() : 0);
            case Kind::Boolean: return std::string(" = ") + (s.value("default", false) ? "true" : "false");
            case Kind::Enum: {
                std::string value = f.en->values.empty() ? "" : f.en->values[0];
                if (s.contains("default") && s["default"].is_string()) value = s["default"].get<std::string>();
                return " = " + f.en->name + "::" + value;
            }
            case Kind::String: {
                if (f.en) {
                    std::string value = f.en->values.empty() ? "" : f.en->values[0];
                    if (s.contains("default") && s["default"].is_string()) value = s["default"].get<std::string>();
                    bool known = std::find(f.en->values.begin(), f.en->values.end(), value) != f.en->values.end();
                    if (known) return " = QString(" + f.en->name + "::" + value + ")";
                    return " = QStringLiteral(" + literal(value) + ")";
                }
                std::string value = s.contains("default") && s["default"].is_string() ? s["default"].get<std::string>() : "";
                return value.empty() ? "" : " = QStringLiteral(" + literal(value) + ")";
            }
            default: return "";
        }
    }

    Packet make_packet(const PacketInfo& info) {
        Packet packet;
        packet.info = &info;
        packet.name = info.name;
        packet.textByHand = !info.x_fanta_codec.empty();
        for (const PropInfo& prop : info.props) {
            packet.fields.push_back(make_field(info.name, prop.key, prop.schema, info.required.count(prop.key) != 0));
            if (packet.fields.back().mixed) packet.jsonByHand = true;
        }
        for (Field& f : packet.fields) {
            if (f.suffixOf.empty()) continue;
            for (Field& base : packet.fields) {
                if (base.key != f.suffixOf) continue;
                base.suffixKey = f.key;
                base.suffixLenient = f.lenient.empty() ? "0" : f.lenient;
                base.suffixSeparator = f.suffixSeparator;
                base.suffixText = f.kind == Kind::String;
                base.suffixDefault = "0";
                base.baseDefault = "-1";
                if (base.suffixText && base.en)
                    base.baseDefault = base.init.substr(3);
            }
        }
        // Defaults of the pair, from the schema.
        for (const PropInfo& prop : info.props) {
            for (Field& f : packet.fields) {
                if (f.key == prop.key && !f.suffixKey.empty() && !f.suffixText && prop.schema.contains("default"))
                    f.baseDefault = std::to_string(prop.schema["default"].get<int>());
                if (f.key == prop.key && !f.suffixOf.empty() && prop.schema.contains("default")) {
                    for (Field& base : packet.fields)
                        if (base.key == f.suffixOf) base.suffixDefault = std::to_string(prop.schema["default"].get<int>());
                }
            }
        }
        return packet;
    }

    void mark_text(const Field& f) {
        if (f.kind != Kind::Object && f.kind != Kind::Flags) return;
        Object& o = objects_.at(f.type);
        if (o.text) return;
        o.text = true;
        for (const Field& inner : o.fields) mark_text(inner);
    }

    const Model& model_;
    std::map<std::string, Object> objects_;
    std::vector<Packet> packets_;
};

std::string receiver_variant(const std::string& receiver) {
    return receiver == "server" ? "PacketToServer" : "PacketToClient";
}

// ---------------------------------------------------------------------------
// packets.h
// ---------------------------------------------------------------------------

void emit_enum(Code& c, const EnumInfo& e) {
    if (e.open) {
        c.comment(first_sentence(e.description));
        c.line("namespace " + e.name + " {");
        for (const std::string& v : e.values)
            c.line("inline constexpr QLatin1StringView " + v + "{" + literal(v) + "};");
        c.line("} // namespace " + e.name);
        c.line();
        return;
    }
    c.comment(first_sentence(e.description));
    c.openType("enum class " + e.name);
    for (const std::string& v : e.values) c.line(v + ",");
    c.close(";");
    c.line("Q_ENUM_NS(" + e.name + ")");
    c.line();
}

void emit_struct(Code& c, const std::string& name, const std::string& description, const std::vector<Field>& fields,
                 bool extras) {
    if (!description.empty()) c.comment(description);
    c.openType("struct " + name);
    for (const Field& f : fields) {
        if (f.constant) continue;
        c.line(f.member() + " " + f.key + (f.list || f.optional ? "" : f.init) + ";");
    }
    if (extras) c.line("QJsonObject extras;");
    if (!fields.empty() || extras) c.line();
    c.line("bool operator==(const " + name + " &) const = default;");
    c.close(";");
    c.line();
}

std::string emit_packets_header(const Spec& spec) {
    Code c;
    c.line(generatedNotice);
    c.line("#pragma once");
    c.line();
    c.line("#include <QJsonObject>");
    c.line("#include <QLatin1StringView>");
    c.line("#include <QList>");
    c.line("#include <QString>");
    c.line("#include <QStringList>");
    c.line("#include <QtCore/qobjectdefs.h>");
    c.line();
    c.line("#include <optional>");
    c.line("#include <variant>");
    c.line();
    c.line("namespace ao2 {");
    c.line("Q_NAMESPACE");
    c.line();
    for (const EnumInfo* e : spec.enums()) emit_enum(c, *e);

    for (const Object* o : spec.objects()) emit_struct(c, o->name, o->description, o->fields, false);

    std::vector<std::string> toClient, toServer;
    for (const Packet& p : spec.packets()) {
        emit_struct(c, p.name, first_sentence(p.info->description), p.fields, true);
        (p.info->x_receiver == "server" ? toServer : toClient).push_back(p.name);
    }

    auto variant = [&](const std::string& alias, const std::string& comment, const std::vector<std::string>& names) {
        c.comment(comment);
        c.line("using " + alias + " = std::variant<");
        c.indent();
        for (std::size_t i = 0; i < names.size(); ++i) c.line(names[i] + (i + 1 < names.size() ? "," : ""));
        c.dedent();
        c.line(">;");
        c.line();
    };
    variant("PacketToClient", "Every packet a client can receive.", toClient);
    variant("PacketToServer", "Every packet a server can receive.", toServer);
    c.line("} // namespace ao2");
    return c.str();
}

// ---------------------------------------------------------------------------
// tables.h
// ---------------------------------------------------------------------------

std::string emit_tables(const Spec& spec) {
    Code c;
    c.line(generatedNotice);
    c.line("#pragma once");
    c.line();
    c.line("#include \"../packet_io.h\"");
    c.line();
    c.line("#include <array>");
    c.line();
    c.line("namespace ao2::detail {");
    c.line();
    for (const EnumInfo* e : spec.enums()) {
        if (e->open) continue;
        c.line("template<>");
        c.open("constexpr std::span<const EnumEntry<" + e->name + ">> enumEntries<" + e->name + ">()");
        c.openType("static constexpr EnumEntry<" + e->name + "> entries[] =");
        for (std::size_t i = 0; i < e->values.size(); ++i) {
            int wire = i < e->wire_ints.size() ? e->wire_ints[i] : 0;
            c.line("{" + e->name + "::" + e->values[i] + ", QLatin1StringView(" + literal(e->values[i]) + "), " +
                   std::to_string(wire) + "},");
        }
        c.close(";");
        c.line("return entries;");
        c.close();
        c.line();
    }
    for (const Object* o : spec.objects()) {
        if (o->flags) {
            c.openType("inline constexpr std::array<FlagBit<" + o->name + ">, " + std::to_string(o->fields.size()) + "> " + o->wire + " =");
            for (std::size_t i = 0; i < o->fields.size(); ++i)
                c.line("FlagBit<" + o->name + ">{&" + o->name + "::" + o->fields[i].key + ", " + std::to_string(o->bits[i]) + "},");
            c.close(";");
            c.line();
            continue;
        }
        c.line("inline constexpr ObjectWire " + o->wire + "{u'" + std::string(1, o->separator) + "', " +
               std::to_string(o->fields.size()) + ", " + (o->acceptEscapedAmpersand ? "true" : "false") + ", " +
               (o->blankIsDefault ? "true" : "false") + "};");
    }
    c.line();
    for (const Packet& p : spec.packets()) {
        c.line("template<>");
        c.line("inline constexpr QLatin1StringView packetHeader<" + p.name + ">{" + literal(p.info->header) + "};");
    }
    c.line();
    for (const Packet& p : spec.packets()) {
        if (!p.info->x_json_only) continue;
        c.line("template<>");
        c.line("inline constexpr bool jsonOnly<" + p.name + "> = true;");
    }
    c.line();
    for (const Packet& p : spec.packets()) {
        if (!p.info->schema.contains("x-fanta-min-slots")) continue;
        c.line("template<>");
        c.line("inline constexpr qsizetype minSlots<" + p.name + "> = " + std::to_string(p.info->schema["x-fanta-min-slots"].get<int>()) + ";");
    }
    c.line();
    c.line("} // namespace ao2::detail");
    return c.str();
}

// ---------------------------------------------------------------------------
// constraints.h: the checks that look at values, the same for every wire form
// ---------------------------------------------------------------------------

std::string value_literal(const Field& f, const ordered_json& value) {
    if (f.kind == Kind::Enum) return f.en->name + "::" + value.get<std::string>();
    return "QLatin1StringView(" + literal(value.get<std::string>()) + ")";
}

const Field& field_named(const Packet& p, const std::string& key) {
    for (const Field& f : p.fields)
        if (f.key == key) return f;
    throw std::runtime_error("aolib-gen: " + p.name + " has no field " + key);
}

// The `if` of a packet schema as a C++ condition over the packet.
std::string condition(const Packet& p, const ordered_json& schema, std::string& words) {
    std::string expr;
    for (auto it = schema["properties"].begin(); it != schema["properties"].end(); ++it) {
        if (!it.value().contains("const")) throw std::runtime_error("aolib-gen: unsupported if in " + p.name);
        const Field& f = field_named(p, it.key());
        if (!expr.empty()) expr += " && ";
        expr += "packet." + f.key + " == " + value_literal(f, it.value()["const"]);
        words += (words.empty() ? "" : " and ") + f.key + " is " + it.value()["const"].get<std::string>();
    }
    return expr;
}

void emit_property_rules(Code& c, const Packet& p, const ordered_json& schema, const std::string& guard,
                         const std::string& reason_suffix) {
    if (!schema.contains("properties")) return;
    for (auto it = schema["properties"].begin(); it != schema["properties"].end(); ++it) {
        const Field& f = field_named(p, it.key());
        const ordered_json& rule = it.value();
        std::string prefix = guard.empty() ? "" : guard + " && ";
        if (rule.contains("minLength")) {
            if (rule["minLength"].get<int>() != 1) throw std::runtime_error("aolib-gen: unsupported minLength in " + p.name);
            c.line("if (" + prefix + "packet." + f.key + ".isEmpty())");
            c.line("    status.failField(" + latin1(f.key) + ", u\"must not be empty" + reason_suffix + "\"_s);");
        }
        if (rule.contains("const")) {
            c.line("if (" + prefix + "packet." + f.key + " != " + value_literal(f, rule["const"]) + ")");
            c.line("    status.failField(" + latin1(f.key) + ", u\"must be " +
                   (rule["const"].get<std::string>().empty() ? "empty" : "'" + rule["const"].get<std::string>() + "'") +
                   reason_suffix + "\"_s);");
        }
    }
}

std::string emit_constraints(const Spec& spec) {
    Code c;
    c.line(generatedNotice);
    c.line("#pragma once");
    c.line();
    c.line("#include \"tables.h\"");
    c.line();
    c.line("namespace ao2::detail {");
    c.line();
    c.line("using namespace Qt::StringLiterals;");
    c.line();
    for (const Packet& p : spec.packets()) {
        const ordered_json& schema = p.info->schema;
        Code body;
        for (const Field& f : p.fields) {
            const ordered_json& s = p.info->schema["properties"][f.key];
            bool hasMin = s.contains("minimum"), hasMax = s.contains("maximum");
            if (!hasMin && !hasMax) continue;
            std::string test, range;
            if (hasMin) {
                test += "packet." + f.key + " < " + std::to_string(s["minimum"].get<int>());
                range = "at least " + std::to_string(s["minimum"].get<int>());
            }
            if (hasMax) {
                test += std::string(hasMin ? " || " : "") + "packet." + f.key + " > " + std::to_string(s["maximum"].get<int>());
                range = hasMin ? "from " + std::to_string(s["minimum"].get<int>()) + " to " + std::to_string(s["maximum"].get<int>())
                               : "at most " + std::to_string(s["maximum"].get<int>());
            }
            body.line("if (" + test + ")");
            body.line("    status.failField(" + latin1(f.key) + ", u\"must be " + range + "\"_s);");
        }
        if (schema.contains("if")) {
            std::string words;
            std::string cond = condition(p, schema["if"], words);
            if (schema.contains("then")) emit_property_rules(body, p, schema["then"], "(" + cond + ")", " when " + words);
            if (schema.contains("else")) emit_property_rules(body, p, schema["else"], "!(" + cond + ")", " unless " + words);
        }
        if (body.str().empty()) continue;
        c.open("inline void constrain(Status &status, const " + p.name + " &packet)");
        std::string text = body.str();
        std::size_t pos = 0;
        while (pos < text.size()) {
            std::size_t end = text.find('\n', pos);
            c.line(text.substr(pos, end - pos));
            pos = end + 1;
        }
        c.close();
        c.line();
    }
    c.line("} // namespace ao2::detail");
    return c.str();
}

// ---------------------------------------------------------------------------
// Reading and writing code for one field
// ---------------------------------------------------------------------------

std::string need_of(const Field& f) { return f.required ? "Need::Required" : "Need::Optional"; }

std::string text_read(const Field& f, const std::string& owner, bool topLevel) {
    std::string member = owner + "." + f.key;
    std::string name = latin1(f.key);
    if (f.constant) return "in.skip();";
    if (!f.suffixOf.empty()) return "";
    if (f.suffixText) {
        std::string unknown = f.unknown.empty() ? "" : ", " + f.type + "::" + f.unknown;
        return "in.enumWithText(" + member + ", " + owner + "." + f.suffixKey + ", u'" + std::string(1, f.suffixSeparator) + "', " +
               name + unknown + ");";
    }
    if (!f.suffixKey.empty() && !f.lenient.empty())
        return "in.numberWithSuffixOr(" + member + ", " + owner + "." + f.suffixKey + ", " + f.suffixDefault + ", " + f.lenient +
               ", " + f.suffixLenient + ");";
    if (!f.suffixKey.empty())
        return "in.numberWithSuffix(" + member + ", " + owner + "." + f.suffixKey + ", " + f.suffixDefault + ", " + name +
               ", " + latin1(f.suffixKey) + ");";
    if (f.mixed) throw std::runtime_error("aolib-gen: " + f.key + " needs a hand-written FantaCode reader");
    if (f.list) {
        if (f.joined) return "in.joined(" + member + ", u'" + std::string(1, f.separator) + "');";
        switch (f.kind) {
            case Kind::String: return "in.rest(" + member + ");";
            case Kind::Integer: return "in.rest(" + member + ", " + name + ");";
            case Kind::Enum: return "in.restEnums(" + member + ", " + name + ");";
            case Kind::Object: return "in.restObjects(" + member + ", " + f.wire + ", " + name + ");";
            default: throw std::runtime_error("aolib-gen: unsupported list " + f.key);
        }
    }
    switch (f.kind) {
        case Kind::String: return "in.string(" + member + ");";
        case Kind::Integer:
            if (!f.lenient.empty()) return "in.integerOr(" + member + ", " + f.lenient + ");";
            return std::string(topLevel && f.hasDefault ? "in.integerOrDefault(" : "in.integer(") + member + ", " + name + ");";
        case Kind::Boolean:
            if (!f.lenient.empty()) return "in.booleanOrFalse(" + member + ");";
            return "in.boolean(" + member + ", " + name + ");";
        case Kind::Enum:
            if (f.en->wire_ints.empty()) throw std::runtime_error("aolib-gen: " + f.en->name + " has no FantaCode integers");
            return "in.wireEnum(" + member + ", " + name + (f.unknown.empty() ? "" : ", " + f.type + "::" + f.unknown) + ");";
        case Kind::Flags: return "in.flags(" + member + ", " + f.wire + ", " + name + ");";
        case Kind::Object: return "in.object(" + member + ", " + f.wire + ", " + name + (f.lenient.empty() ? "" : ", true") + ");";
    }
    return "";
}

std::string text_write(const Field& f, const std::string& owner, const std::string& later) {
    std::string member = owner + "." + f.key;
    std::string name = latin1(f.key);
    if (f.constant) return "out.constant(" + latin1(f.constantValue) + ");";
    if (!f.suffixOf.empty()) return "";
    if (f.suffixText)
        return "out.enumWithText(" + member + ", " + owner + "." + f.suffixKey + ", u'" + std::string(1, f.suffixSeparator) + "', " +
               f.baseDefault + ");";
    if (!f.suffixKey.empty())
        return "out.numberWithSuffix(" + member + ", " + owner + "." + f.suffixKey + ", " + f.baseDefault + ", " + f.suffixDefault + ");";
    if (f.list) {
        if (f.joined) return "out.joined(" + member + ", u'" + std::string(1, f.separator) + "', " + name + ");";
        switch (f.kind) {
            case Kind::String:
            case Kind::Integer: return "out.rest(" + member + ");";
            case Kind::Enum: return "out.restEnums(" + member + ");";
            case Kind::Object: return "out.restObjects(" + member + ", " + f.wire + ", " + name + ");";
            default: throw std::runtime_error("aolib-gen: unsupported list " + f.key);
        }
    }
    switch (f.kind) {
        case Kind::String: return "out.string(" + member + (later.empty() ? "" : ", " + later) + ");";
        case Kind::Integer: return "out.integer(" + member + ");";
        case Kind::Boolean: return "out.boolean(" + member + ");";
        case Kind::Enum: return "out.wireEnum(" + member + ");";
        case Kind::Flags: return "out.flags(" + member + ", " + f.wire + ");";
        case Kind::Object: return "out.object(" + member + ", " + f.wire + ", " + name + ");";
    }
    return "";
}

std::string json_read(const Field& f, const std::string& owner) {
    std::string member = owner + "." + f.key;
    std::string key = latin1(f.key);
    if (f.constant) return "in.ignore(" + key + ");";
    if (f.mixed) throw std::runtime_error("aolib-gen: " + f.key + " needs a hand-written JSON reader");
    if (f.list) return "in.list(" + key + ", " + member + ", " + need_of(f) + ");";
    if (f.optional) return std::string(f.kind == Kind::Boolean ? "in.boolean(" : "in.string(") + key + ", " + member + ");";
    switch (f.kind) {
        case Kind::String: return "in.string(" + key + ", " + member + ", " + need_of(f) + ");";
        case Kind::Integer: return "in.integer(" + key + ", " + member + ", " + need_of(f) + ");";
        case Kind::Boolean: return "in.boolean(" + key + ", " + member + ", " + need_of(f) + ");";
        case Kind::Enum: return "in.enumeration(" + key + ", " + member + ", " + need_of(f) + ");";
        case Kind::Flags:
        case Kind::Object: return "in.object(" + key + ", " + member + ", " + need_of(f) + ");";
    }
    return "";
}

std::string json_write(const Field& f, const std::string& owner) {
    if (f.constant) return "out.constant(" + latin1(f.key) + ", " + latin1(f.constantValue) + ");";
    return "out.field(" + latin1(f.key) + ", " + owner + "." + f.key + ");";
}

// ---------------------------------------------------------------------------
// The four generated source files
// ---------------------------------------------------------------------------

enum class Format { ReadText, ReadJson, WriteText, WriteJson };

bool is_read(Format f) { return f == Format::ReadText || f == Format::ReadJson; }
bool is_text(Format f) { return f == Format::ReadText || f == Format::WriteText; }

// The parameter names are left out when the body does not use them.
std::string function_head(Format format, const std::string& type, bool usesStream, bool usesValue,
                          const std::string& owner) {
    std::string stream = usesStream ? (is_read(format) ? "in" : "out") : "";
    std::string value = usesValue ? owner : "";
    switch (format) {
        case Format::ReadText: return "static void readText(TextReader &" + stream + ", " + type + " &" + value + ")";
        case Format::ReadJson: return "static void readJson(JsonReader &" + stream + ", " + type + " &" + value + ")";
        case Format::WriteText: return "static void writeText(TextWriter &" + stream + ", const " + type + " &" + value + ")";
        case Format::WriteJson: return "static void writeJson(JsonWriter &" + stream + ", const " + type + " &" + value + ")";
    }
    return "";
}

std::vector<std::string> field_statements(Format format, const std::vector<Field>& fields, const std::string& owner, bool topLevel) {
    std::vector<std::string> statements;
    for (std::size_t i = 0; i < fields.size(); ++i) {
        const Field& f = fields[i];
        // An optional slot that is unset still has to be written when a later one is set.
        std::string later;
        if (f.optional && f.suffixOf.empty()) {
            for (std::size_t j = i + 1; j < fields.size(); ++j) {
                if (!fields[j].optional || !fields[j].suffixOf.empty()) continue;
                later += (later.empty() ? "" : " || ") + owner + "." + fields[j].key + ".has_value()";
            }
        }
        std::string statement;
        switch (format) {
            case Format::ReadText: statement = text_read(f, owner, topLevel); break;
            case Format::ReadJson: statement = json_read(f, owner); break;
            case Format::WriteText: statement = text_write(f, owner, later); break;
            case Format::WriteJson: statement = json_write(f, owner); break;
        }
        if (!statement.empty()) statements.push_back(statement);
    }
    return statements;
}

void emit_function(Code& c, Format format, const std::string& type, const std::vector<Field>& fields,
                   const std::string& owner, bool topLevel) {
    std::vector<std::string> statements = field_statements(format, fields, owner, topLevel);
    bool usesValue = std::any_of(statements.begin(), statements.end(),
                                 [&](const std::string& s) { return s.find(owner + ".") != std::string::npos; });
    c.open(function_head(format, type, !statements.empty(), usesValue, owner));
    for (const std::string& statement : statements) c.line(statement);
    c.close();
    c.line();
}

std::string emit_source(const Spec& spec, Format format) {
    Code c;
    c.line(generatedNotice);
    c.line("#include \"../dispatch.h\"");
    c.line("#include \"constraints.h\"");
    c.line("#include \"tables.h\"");
    c.line("#include \"../codecs.h\"");
    c.line();
    c.line("using namespace Qt::StringLiterals;");
    c.line();
    c.line("namespace ao2::detail {");
    c.line();

    std::vector<const Packet*> toClient, toServer;
    for (const Packet& p : spec.packets()) (p.info->x_receiver == "server" ? toServer : toClient).push_back(&p);

    for (const Object* o : spec.objects()) {
        if (is_text(format) && (!o->text || o->flags)) continue;
        emit_function(c, format, o->name, o->fields, "value", false);
    }

    for (const Packet& p : spec.packets()) {
        if (is_text(format) && (p.info->x_json_only || p.textByHand)) continue;
        if (!is_text(format) && p.jsonByHand) continue;
        emit_function(c, format, p.name, p.fields, "packet", true);
    }

    // The table from header to reader, per direction.
    for (const char* receiver : {"client", "server"}) {
        const auto& list = std::string(receiver) == "server" ? toServer : toClient;
        std::string variant = receiver_variant(receiver);
        std::vector<const Packet*> entries;
        for (const Packet* p : list) {
            if (is_text(format) && p->info->x_json_only) continue;
            entries.push_back(p);
        }
        std::sort(entries.begin(), entries.end(), [](const Packet* a, const Packet* b) { return a->info->header < b->info->header; });
        std::string entryType = (is_text(format) ? "TextEntry<" : "JsonEntry<") + variant + ">";
        if (is_read(format)) {
            std::string read = is_text(format) ? "readTextAs" : "readJsonAs";
            c.openType("static constexpr " + entryType + " " + receiver + "Packets[] =");
            for (const Packet* p : entries)
                c.line("{" + latin1(p->info->header) + ", &" + read + "<" + p->name + ", " + variant + ">},");
            c.close(";");
            c.line();
            std::string fn = is_text(format) ? "readText" : "readJson";
            std::string suffix = std::string(receiver) == "server" ? "ToServer" : "ToClient";
            std::string arg = is_text(format) ? "TextReader &in" : "const QJsonObject &object";
            c.open("std::optional<std::expected<" + variant + ", QString>> " + fn + suffix + "(QStringView header, " + arg + ")");
            c.line("return dispatch(" + std::string(receiver) + "Packets, header, " + (is_text(format) ? "in" : "object") + ");");
            c.close();
            c.line();
        } else {
            std::string write = is_text(format) ? "writeTextOf" : "writeJsonOf";
            std::string fn = is_text(format) ? "writeText" : "writeJson";
            c.open("std::expected<QString, WriteError> " + fn + "(const " + variant + " &packet)");
            c.line("return std::visit([](const auto &alternative) { return " + write + "(alternative); }, packet);");
            c.close();
            c.line();
        }
    }
    c.line("} // namespace ao2::detail");
    return c.str();
}

}  // namespace

void emit_qt(const Model& model, const std::filesystem::path& qt_dir) {
    Spec spec(model);
    std::filesystem::path include = qt_dir / "include" / "ao2";
    std::filesystem::path generated = qt_dir / "src" / "generated";
    std::filesystem::create_directories(include);
    std::filesystem::create_directories(generated);

    write_file(include / "packets.h", emit_packets_header(spec));
    write_file(generated / "tables.h", emit_tables(spec));
    write_file(generated / "constraints.h", emit_constraints(spec));
    write_file(generated / "read_text.cpp", emit_source(spec, Format::ReadText));
    write_file(generated / "read_json.cpp", emit_source(spec, Format::ReadJson));
    write_file(generated / "write_text.cpp", emit_source(spec, Format::WriteText));
    write_file(generated / "write_json.cpp", emit_source(spec, Format::WriteJson));
}
