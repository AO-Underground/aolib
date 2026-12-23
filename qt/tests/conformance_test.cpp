#include "ao2/codec.h"
#include "registry.h"
#include "vectors.h"

#include <QtTest>

using namespace ao2;
using namespace Qt::StringLiterals;

namespace {

// What a packet means, whatever wire form it came in: its JSON, or the reason it is refused.
template<class Packet>
QString jsonOf(const std::expected<Packet, ParseError> &packet)
{
    if (!packet)
        return u"refused: "_s + packet.error().reason;
    const auto frame = writePacket(*packet, WireFormat::Json);
    return frame ? *frame : u"unwritable: "_s + frame.error().reason;
}

template<class Packet>
QString textOf(const std::expected<Packet, ParseError> &packet)
{
    if (!packet)
        return u"refused: "_s + packet.error().reason;
    const auto frame = writePacket(*packet, WireFormat::Text);
    return frame ? *frame : u"unwritable: "_s + frame.error().reason;
}

auto readFor(const Vector &vector, const QString &frame)
{
    struct Read
    {
        std::variant<std::expected<PacketToClient, ParseError>, std::expected<PacketToServer, ParseError>> value;
    };
    if (vector.toServer)
        return Read{readPacketToServer(frame)};
    return Read{readPacketToClient(frame)};
}

QString jsonFrom(const Vector &vector, const QString &frame)
{
    return std::visit([](const auto &packet) { return jsonOf(packet); }, readFor(vector, frame).value);
}

QString textFrom(const Vector &vector, const QString &frame)
{
    return std::visit([](const auto &packet) { return textOf(packet); }, readFor(vector, frame).value);
}

bool samePacket(const Vector &vector, const QString &a, const QString &b)
{
    const auto left = readFor(vector, a).value;
    const auto right = readFor(vector, b).value;
    return left.index() == right.index()
        && std::visit(
               [&](const auto &x) {
                   const auto &y = std::get<std::decay_t<decltype(x)>>(right);
                   return x.has_value() && y.has_value() && *x == *y;
               },
               left);
}

void addRows(const QStringList &files)
{
    QTest::addColumn<QString>("file");
    QTest::addColumn<QString>("id");
    for (const QString &file : files) {
        for (const Vector &vector : loadVectors(file))
            QTest::newRow(qPrintable(file + u": "_s + vector.id)) << file << vector.id;
    }
}

const QStringList lenientFiles{u"lenient.json"_s, u"lenient-extended.json"_s};
const QStringList allFiles{u"vectors.json"_s, u"extended.json"_s, u"lenient.json"_s, u"lenient-extended.json"_s};
const QStringList exactFiles{u"vectors.json"_s, u"extended.json"_s};

Vector vectorFor(const QString &file, const QString &id)
{
    for (const Vector &vector : loadVectors(file)) {
        if (vector.id == id)
            return vector;
    }
    QTest::qFail("no such vector", __FILE__, __LINE__);
    return {};
}

} // namespace

class ConformanceTest : public QObject
{
    Q_OBJECT

private slots:
    void bothFormsReadTheSamePacket_data() { addRows(allFiles); }
    void bothFormsReadTheSamePacket();

    void jsonIsWrittenByteForByte_data() { addRows(exactFiles); }
    void jsonIsWrittenByteForByte();

    void textIsWrittenByteForByte_data() { addRows(exactFiles); }
    void textIsWrittenByteForByte();

    void jsonOnlyPacketsHaveNoText_data() { addRows(exactFiles); }
    void jsonOnlyPacketsHaveNoText();

    void lenientFramesMeanTheirJson_data() { addRows(lenientFiles); }
    void lenientFramesMeanTheirJson();
};

void ConformanceTest::bothFormsReadTheSamePacket()
{
    QFETCH(QString, file);
    QFETCH(QString, id);
    const Vector vector = vectorFor(file, id);
    if (!vector.hasText)
        QSKIP("a packet without a FantaCode form");
    QVERIFY2(samePacket(vector, vector.text, vector.json), qPrintable(textFrom(vector, vector.text)));
}

void ConformanceTest::jsonIsWrittenByteForByte()
{
    QFETCH(QString, file);
    QFETCH(QString, id);
    const Vector vector = vectorFor(file, id);
    QCOMPARE(jsonFrom(vector, vector.json), vector.json);
    if (vector.hasText)
        QCOMPARE(jsonFrom(vector, vector.text), vector.json);
}

void ConformanceTest::textIsWrittenByteForByte()
{
    QFETCH(QString, file);
    QFETCH(QString, id);
    const Vector vector = vectorFor(file, id);
    if (!vector.hasText)
        QSKIP("a packet without a FantaCode form");
    QCOMPARE(textFrom(vector, vector.text), vector.text);
    QCOMPARE(textFrom(vector, vector.json), vector.text);
}

void ConformanceTest::jsonOnlyPacketsHaveNoText()
{
    QFETCH(QString, file);
    QFETCH(QString, id);
    const Vector vector = vectorFor(file, id);
    if (vector.hasText)
        QSKIP("a packet with a FantaCode form");
    QVERIFY(textFrom(vector, vector.json).startsWith(u"unwritable"));

    // A frame with the header of a JSON-only packet in FantaCode is an unknown header.
    const QString fanta = vector.header + u"#x#%"_s;
    const auto read = readFor(vector, fanta);
    std::visit(
        [&](const auto &packet) {
            QVERIFY(!packet);
            QCOMPARE(packet.error().kind, ParseError::Kind::UnknownHeader);
        },
        read.value);
}

void ConformanceTest::lenientFramesMeanTheirJson()
{
    QFETCH(QString, file);
    QFETCH(QString, id);
    const Vector vector = vectorFor(file, id);
    QVERIFY2(samePacket(vector, vector.text, vector.json), qPrintable(jsonFrom(vector, vector.text)));
    QCOMPARE(jsonFrom(vector, vector.text), jsonFrom(vector, vector.json));
}

static RegisterTest<ConformanceTest> registration;

#include "conformance_test.moc"
