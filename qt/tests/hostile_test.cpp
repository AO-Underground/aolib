#include "ao2/codec.h"
#include "registry.h"

#include <QElapsedTimer>
#include <QtTest>

using namespace ao2;
using namespace Qt::StringLiterals;

namespace {

// Far more than a linear reader needs on any machine.
constexpr qint64 patienceMs = 20000;
// Four times the input may take less than nine times as long; a quadratic reader needs sixteen.
constexpr qsizetype growth = 4;
constexpr double timeGrowthLimit = 9.0;
constexpr qint64 noiseMs = 30;

template<class Make>
qint64 readMilliseconds(Make make)
{
    const QString frame = make();
    QElapsedTimer timer;
    timer.start();
    const auto result = readPacketToClient(frame);
    Q_UNUSED(result)
    return timer.elapsed();
}

// Times a frame of `count` items and one of four times as many; fails when the time grows faster than the size.
template<class Make>
void verifyLinear(Make make, qsizetype count)
{
    const qint64 small = readMilliseconds([&] { return make(count); });
    const qint64 large = readMilliseconds([&] { return make(count * growth); });
    QVERIFY2(large < patienceMs, "too slow");
    QVERIFY2(static_cast<double>(large) <= timeGrowthLimit * static_cast<double>(std::max(small, noiseMs)),
             qPrintable(u"%1 ms for %2 items, %3 ms for %4"_s.arg(small).arg(count).arg(large).arg(count * growth)));
}

} // namespace

class HostileTest : public QObject
{
    Q_OBJECT

private slots:
    void deeplyNestedJsonIsRefusedOrKept();
    void hugeFramesAreRead();
    void manySlotsTakeLinearTime_data();
    void manySlotsTakeLinearTime();
    void manyKeysTakeLinearTime();
    void longTextsTakeLinearTime();
    void oddInputNeitherCrashesNorHangs();
};

void HostileTest::deeplyNestedJsonIsRefusedOrKept()
{
    for (const qsizetype depth : {10, 500, 1000, 100000, 1000000}) {
        const QString arrays = QString(depth, u'[') + QString(depth, u']');
        const QString objects = u"{\"a\":"_s.repeated(depth) + u"1"_s + u"}"_s.repeated(depth);
        for (const QString &nested : {arrays, objects}) {
            const QString frame = u"{\"$header\":\"HI\",\"hdid\":\"x\",\"deep\":"_s + nested + u"}"_s;
            QElapsedTimer timer;
            timer.start();
            const auto result = readPacketToServer(frame);
            QVERIFY2(timer.elapsed() < patienceMs, "too slow");
            if (result) {
                QVERIFY(std::get<HI>(*result).extras.contains(u"deep"_s));
                QVERIFY(writePacket(*result, WireFormat::Json));
            } else {
                QCOMPARE(result.error().kind, ParseError::Kind::Damaged);
            }
        }
    }
}

void HostileTest::hugeFramesAreRead()
{
    constexpr qsizetype hugeLength = 32 * 1024 * 1024;
    QElapsedTimer timer;
    timer.start();
    const QString text = u"HI#"_s + QString(hugeLength, u'a') + u"#%"_s;
    const auto fromText = readPacketToServer(text);
    QVERIFY(fromText);
    QCOMPARE(std::get<HI>(*fromText).hdid.size(), hugeLength);

    const QString json = u"{\"$header\":\"HI\",\"hdid\":\""_s + QString(hugeLength, u'a') + u"\"}"_s;
    const auto fromJson = readPacketToServer(json);
    QVERIFY(fromJson);
    QCOMPARE(std::get<HI>(*fromJson).hdid.size(), hugeLength);

    const QString extra = u"{\"$header\":\"HI\",\"hdid\":\"x\",\"more\":\""_s + QString(hugeLength, u'b') + u"\"}"_s;
    QVERIFY(readPacketToServer(extra));
    QVERIFY2(timer.elapsed() < patienceMs, "too slow");
}

void HostileTest::manySlotsTakeLinearTime_data()
{
    QTest::addColumn<QString>("header");
    QTest::addColumn<QString>("slot");
    QTest::newRow("strings") << u"FA"_s << u"area"_s;
    QTest::newRow("numbers") << u"CharsCheck"_s << u"0"_s;
    QTest::newRow("items") << u"SC"_s << u"a&b&c"_s;
    QTest::newRow("empty slots") << u"FL"_s << u""_s;
    QTest::newRow("escapes") << u"SM"_s << u"<num><and><percent><dollar>"_s;
    QTest::newRow("an unknown packet") << u"NOPE"_s << u"x"_s;
}

void HostileTest::manySlotsTakeLinearTime()
{
    QFETCH(QString, header);
    QFETCH(QString, slot);
    const qsizetype count = 100000;
    verifyLinear([&](qsizetype n) { return header + (u"#"_s + slot).repeated(n) + u"#%"_s; }, count);
}

void HostileTest::manyKeysTakeLinearTime()
{
    const auto make = [](qsizetype n) {
        QStringList keys;
        keys.reserve(n);
        for (qsizetype i = 0; i < n; ++i)
            keys.append(u"\"k"_s + QString::number(i) + u"\":1"_s);
        return u"{\"$header\":\"DONE\","_s + keys.join(u',') + u"}"_s;
    };
    const qsizetype count = 20000;
    verifyLinear(make, count);

    const auto result = readPacketToClient(make(count));
    QVERIFY(result);
    const auto frame = writePacket(*result, WireFormat::Json);
    QVERIFY(frame);
    QVERIFY(readPacketToClient(*frame));
}

void HostileTest::longTextsTakeLinearTime()
{
    const auto make = [](qsizetype n) { return u"BB#"_s + u"<num>x"_s.repeated(n) + u"#%"_s; };
    const qsizetype count = 200000;
    verifyLinear(make, count);

    const auto result = readPacketToClient(make(count));
    QVERIFY(result);
    QCOMPARE(std::get<BB>(*result).message.size(), count * 2);
    QVERIFY(writePacket(*result, WireFormat::Text));
    QVERIFY(writePacket(*result, WireFormat::Json));
}

void HostileTest::oddInputNeitherCrashesNorHangs()
{
    const QChar lone(0xD800);
    const QStringList frames{
        u"#"_s,
        u"##"_s,
        u"%%%"_s,
        u"#%"_s,
        u"{"_s,
        u"{}"_s,
        u"{\"$header\""_s,
        u"{\"$header\":\"\"}"_s,
        u"[]"_s,
        QString(1, QChar(u'\0')) + u"#"_s,
        u"MS#"_s + QString(1, QChar(u'\0')) + u"#%"_s,
        QString(3, lone),
        u"HI#"_s + lone + u"#%"_s,
        u"{\"$header\":\"HI\",\"hdid\":\""_s + lone + u"\"}"_s,
        u"{\"$header\":\"HI\",\"hdid\":\"x\",\"a\":1e999}"_s,
        u"{\"$header\":\"HI\",\"hdid\":\"x\",\"a\":-}"_s,
        u"{\"$header\":\"HI\",\"hdid\":\"x\",\"a\":01}"_s,
        u"{\"$header\":\"HI\",\"hdid\":\"x\",}"_s,
        u"MS#"_s + u"^"_s.repeated(1000) + u"#%"_s,
        u"ARUP#0#"_s + u"9"_s.repeated(100) + u"#%"_s,
        u"HP#1#+#%"_s,
        u"HP#1#-#%"_s,
        u"HP#1# 5#%"_s,
    };
    for (const QString &frame : frames) {
        const auto toClient = readPacketToClient(frame);
        const auto toServer = readPacketToServer(frame);
        const auto header = readHeader(frame);
        Q_UNUSED(toServer)
        Q_UNUSED(header)
        if (toClient) {
            const auto written = writePacket(*toClient, WireFormat::Json);
            Q_UNUSED(written)
        }
    }

    // Zeros in front of a number do not make it another number.
    const auto padded = readPacketToClient(u"HP#1#"_s + u"0"_s.repeated(100000) + u"5#%"_s);
    QVERIFY(padded);
    QCOMPARE(std::get<HPToClient>(*padded).value, 5);
}

static RegisterTest<HostileTest> registration;

#include "hostile_test.moc"
