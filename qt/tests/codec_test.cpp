#include "ao2/codec.h"
#include "registry.h"

#include <QtTest>

using namespace ao2;
using namespace Qt::StringLiterals;

Q_DECLARE_METATYPE(ao2::PacketToClient)

namespace {

const QString msFrame = u"MS#1##Phoenix#normal#Gotcha!#pro##0#2#0#0#0#0#0#2#Nick#-1###0&0#0&0#0#0#0#0####0#realization|custom|realize.wav#%"_s;

template<class Packet, class Variant>
const Packet &as(const std::expected<Variant, ParseError> &result)
{
    return std::get<Packet>(*result);
}

QString reasonOf(const std::expected<PacketToClient, ParseError> &result)
{
    return result ? QString() : result.error().reason;
}

} // namespace

class CodecTest : public QObject
{
    Q_OBJECT

private slots:
    void damagedFramesAreRefused_data();
    void damagedFramesAreRefused();

    void unknownHeadersAreToldApart_data();
    void unknownHeadersAreToldApart();

    void missingTrailingSlotsKeepTheDefaults();
    void blankNumbersWithADefaultKeepIt();
    void unknownNumbersReadAsTheSpecSays();
    void oddBooleansAndNumbersReadLikeAO2Client();
    void customShoutsAndBlipsRoundTrip();
    void specDefaultsOfTextFieldsApply();
    void escapedTextComesBack();
    void positionOnlyExistsWhenItIsSent();

    void extrasAreKeptAndSortedAfterTheFields();
    void extrasNeverComeFromFantaCode();
    void extrasCannotTakeAFieldsName_data();
    void extrasCannotTakeAFieldsName();
    void theLegacyHeaderKeyIsNotAnExtra();
    void constantFieldsOfTheFrameAreIgnored();

    void packetsThatDoNotFitTheFormatAreNotWritten_data();
    void packetsThatDoNotFitTheFormatAreNotWritten();

    void areaUpdatesCarryNumbersOrText();
    void judgeControlFollowsItsCodec();
    void headersCanBeReadAlone_data();
    void headersCanBeReadAlone();

    void playerMarksAreSplitOff_data();
    void playerMarksAreSplitOff();
    void playerMarksAreAdded();
};

void CodecTest::damagedFramesAreRefused_data()
{
    QTest::addColumn<bool>("toServer");
    QTest::addColumn<QString>("frame");
    QTest::addColumn<QString>("header");
    QTest::addColumn<QString>("reason");

    const auto row = [](const char *name, bool toServer, const QString &frame, const QString &header, const QString &reason) {
        QTest::newRow(name) << toServer << frame << header << reason;
    };
    row("empty frame", false, u""_s, u""_s, u"header is empty"_s);
    row("blank header", false, u"  #x#%"_s, u""_s, u"header is empty"_s);
    row("only the closing mark", false, u"%"_s, u""_s, u"header is empty"_s);
    row("number is text", false, u"HP#1#abc#%"_s, u"HP"_s, u"not a number"_s);
    row("number is blank", false, u"HP#1##%"_s, u"HP"_s, u"not a number"_s);
    row("number is too big", false, u"HP#1#99999999999#%"_s, u"HP"_s, u"not a number"_s);
    row("number does not fit an int", false, u"HP#1#99999999999999999999#%"_s, u"HP"_s, u"not a number"_s);
    row("fallback field with text", false, u"MS#1##Phoenix#normal#Hi#def##0#2#0#0#0#x#0#0#%"_s, u"MS"_s, u"flip"_s);
    row("shout with text", false, u"MS#1##Phoenix#normal#Hi#def##0#2#0#x&name#0#0#0#0#%"_s, u"MS"_s, u"shout_modifier"_s);
    row("number has a fraction", false, u"HP#1#1.5#%"_s, u"HP"_s, u"not a number"_s);
    row("number above its maximum", false, u"HP#1#11#%"_s, u"HP"_s, u"from 0 to 10"_s);
    row("number below its minimum", false, u"HP#1#-1#%"_s, u"HP"_s, u"from 0 to 10"_s);
    row("enum number is unknown", false, u"HP#3#5#%"_s, u"HP"_s, u"unknown value 3"_s);
    row("boolean is not 0 or 1", false, u"ST#theme#2#%"_s, u"ST"_s, u"expected 0 or 1"_s);
    row("fewer fields than AO2-Client reads", false, u"MS#1##Phoenix#normal#Hi#def##0#2#0#0#0#0#%"_s, u"MS"_s,
        u"at least 15 fields"_s);
    row("item number is text", false, u"CI#1#x&data#%"_s, u"CI"_s, u"entries"_s);
    row("arup type is unknown", false, u"ARUP#7#1#%"_s, u"ARUP"_s, u"unknown value 7"_s);
    row("arup count is text", false, u"ARUP#0#x#%"_s, u"ARUP"_s, u"update_data"_s);
    row("judge variant is unknown", false, u"RT#judgeruling#2#%"_s, u"RT"_s, u"variant"_s);
    row("judge animation is empty", false, u"RT##%"_s, u"RT"_s, u"empty"_s);

    row("json is not json", false, u"{"_s, u""_s, u"invalid JSON"_s);
    row("json has no header", false, u"{\"hdid\":\"x\"}"_s, u""_s, u"$header"_s);
    row("json header is a number", false, u"{\"$header\":1}"_s, u""_s, u"$header"_s);
    row("json has trailing text", true, u"{\"$header\":\"HI\",\"hdid\":\"x\"} x"_s, u""_s, u"invalid JSON"_s);
    row("json field is missing", true, u"{\"$header\":\"HI\"}"_s, u"HI"_s, u"hdid: missing"_s);
    row("json field has the wrong type", true, u"{\"$header\":\"HI\",\"hdid\":5}"_s, u"HI"_s, u"hdid"_s);
    row("json null is no string", true, u"{\"$header\":\"HI\",\"hdid\":null}"_s, u"HI"_s, u"hdid"_s);
    row("json number above its maximum", false, u"{\"$header\":\"HP\",\"bar\":\"defense\",\"value\":11}"_s, u"HP"_s,
        u"from 0 to 10"_s);
    row("json number with a fraction", false, u"{\"$header\":\"HP\",\"bar\":\"defense\",\"value\":1.5}"_s, u"HP"_s,
        u"value"_s);
    row("json number too big", false, u"{\"$header\":\"HP\",\"bar\":\"defense\",\"value\":3000000000}"_s, u"HP"_s,
        u"value"_s);
    row("json enum is unknown", false, u"{\"$header\":\"HP\",\"bar\":\"judge\",\"value\":1}"_s, u"HP"_s, u"bar"_s);
    row("json enum is a number", false, u"{\"$header\":\"HP\",\"bar\":1,\"value\":1}"_s, u"HP"_s, u"bar"_s);
    row("json list is not a list", false, u"{\"$header\":\"SD\",\"positions\":\"x\"}"_s, u"SD"_s, u"positions"_s);
    row("json list item has the wrong type", false, u"{\"$header\":\"FA\",\"areas\":[\"a\",1]}"_s, u"FA"_s, u"areas"_s);
    row("json item field is missing", false, u"{\"$header\":\"SC\",\"char_data\":[{\"desc\":\"x\"}]}"_s, u"SC"_s,
        u"name: missing"_s);
    row("json item has a key of its own", false,
        u"{\"$header\":\"SC\",\"char_data\":[{\"name\":\"a\",\"more\":1}]}"_s, u"SC"_s, u"key the spec does not define"_s);
    row("json object field is missing", false,
        u"{\"$header\":\"MC\",\"name\":\"a\",\"char_id\":1,\"effects\":{\"fade_in\":true}}"_s, u"MC"_s, u"effects"_s);
    row("json object has a key of its own", false,
        u"{\"$header\":\"MC\",\"name\":\"a\",\"char_id\":1,\"effects\":{\"fade_in\":true,\"fade_out\":false,"
        u"\"sync_position\":false,\"x\":1}}"_s,
        u"MC"_s, u"key the spec does not define"_s);
    row("json offset lacks y", false,
        u"{\"$header\":\"MS\",\"character\":\"a\",\"emote\":\"b\",\"message\":\"c\",\"side\":\"def\",\"char_id\":1,"
        u"\"offset\":{\"x\":1}}"_s,
        u"MS"_s, u"y: missing"_s);
    row("json custom animation without a name", false, u"{\"$header\":\"RT\",\"animation\":\"custom\"}"_s, u"RT"_s,
        u"not be empty"_s);
    row("json animation with a name", false, u"{\"$header\":\"RT\",\"animation\":\"guilty\",\"name\":\"x\"}"_s, u"RT"_s,
        u"must be empty"_s);
    row("json arup item is a boolean", false,
        u"{\"$header\":\"ARUP\",\"update_type\":\"status\",\"update_data\":[true]}"_s, u"ARUP"_s, u"update_data"_s);
}

void CodecTest::damagedFramesAreRefused()
{
    QFETCH(bool, toServer);
    QFETCH(QString, frame);
    QFETCH(QString, header);
    QFETCH(QString, reason);

    ParseError error;
    if (toServer) {
        const auto result = readPacketToServer(frame);
        QVERIFY(!result);
        error = result.error();
    } else {
        const auto result = readPacketToClient(frame);
        QVERIFY(!result);
        error = result.error();
    }
    QCOMPARE(error.kind, ParseError::Kind::Damaged);
    QCOMPARE(error.header, header);
    QVERIFY2(error.reason.contains(reason), qPrintable(error.reason));
}

void CodecTest::unknownHeadersAreToldApart_data()
{
    QTest::addColumn<bool>("toServer");
    QTest::addColumn<QString>("frame");
    QTest::addColumn<QString>("header");

    QTest::newRow("a server packet sent to a client") << false << u"HI#x#%"_s << u"HI"_s;
    QTest::newRow("a client packet sent to a server") << true << u"PN#1#2#%"_s << u"PN"_s;
    QTest::newRow("made up") << false << u"NOPE#1#%"_s << u"NOPE"_s;
    QTest::newRow("without slots") << false << u"NOPE"_s << u"NOPE"_s;
    QTest::newRow("another case") << true << u"hi#x#%"_s << u"hi"_s;
    QTest::newRow("json") << false << u"{\"$header\":\"NOPE\"}"_s << u"NOPE"_s;
    QTest::newRow("json of the other side") << false << u"{\"$header\":\"HI\",\"hdid\":\"x\"}"_s << u"HI"_s;
    QTest::newRow("json with an empty header") << true << u"{\"$header\":\"\"}"_s << u""_s;
    QTest::newRow("a json-only packet in FantaCode") << false << u"GP#g#%"_s << u"GP"_s;
    QTest::newRow("a player mark") << false << u"@3#MC#x#1#%"_s << u"@3"_s;
}

void CodecTest::unknownHeadersAreToldApart()
{
    QFETCH(bool, toServer);
    QFETCH(QString, frame);
    QFETCH(QString, header);

    ParseError error;
    if (toServer) {
        const auto result = readPacketToServer(frame);
        QVERIFY(!result);
        error = result.error();
    } else {
        const auto result = readPacketToClient(frame);
        QVERIFY(!result);
        error = result.error();
    }
    QCOMPARE(error.kind, ParseError::Kind::UnknownHeader);
    QCOMPARE(error.header, header);
}

void CodecTest::missingTrailingSlotsKeepTheDefaults()
{
    const auto result = readPacketToClient(u"MS#1##Phoenix#normal#Hi#def##0#2#0#0#0#0#0#0#%"_s);
    QVERIFY2(result, qPrintable(reasonOf(result)));
    MSToClient expected;
    expected.character = u"Phoenix"_s;
    expected.emote = u"normal"_s;
    expected.message = u"Hi"_s;
    expected.side = u"def"_s;
    expected.char_id = 2;
    QVERIFY(as<MSToClient>(result) == expected);
}

void CodecTest::blankNumbersWithADefaultKeepIt()
{
    const auto count = readPacketToClient(u"SI#110###%"_s);
    QVERIFY(count);
    QCOMPARE(as<SI>(count).char_count, 110);
    QCOMPARE(as<SI>(count).evi_count, 0);

    const auto player = readPacketToClient(u"PV###7#%"_s);
    QVERIFY(player);
    QCOMPARE(as<PV>(player).player_id, -1);
    QCOMPARE(as<PV>(player).char_id, 7);

    const auto offset = readPacketToClient(QString(msFrame).replace(u"#0&0#"_s, u"##"_s));
    QVERIFY(offset);
    QCOMPARE(as<MSToClient>(offset).offset.x, 0);
}

void CodecTest::unknownNumbersReadAsTheSpecSays()
{
    const auto result = readPacketToClient(
        u"MS#9##Phoenix#normal#Hi#def##9#2#0#8#0#7#0#12#Nick#-1###0&0#0&0#-4#0#0#0####0#||#%"_s);
    QVERIFY2(result, qPrintable(reasonOf(result)));
    const MSToClient &ms = as<MSToClient>(result);
    QVERIFY(ms.desk_modifier == DeskModifier::shown);
    QVERIFY(ms.emote_modifier == EmoteModifier::no_preanim);
    QVERIFY(ms.shout_modifier == ShoutModifier::none);
    QVERIFY(ms.flip == Flip::none);
    QVERIFY(ms.text_color == TextColor::white);
    QVERIFY(ms.paired_flip == Flip::none);

    // The same frame to a field that has no fallback, and a number too big for an int, stay refused or fall back as written.
    QVERIFY(!readPacketToClient(u"HP#9#5#%"_s));
    const auto huge = readPacketToClient(u"MS#1##Phoenix#normal#Hi#def##0#2#0#99999999999999999999#0#0#0#0#%"_s);
    QVERIFY(huge);
    QVERIFY(as<MSToClient>(huge).shout_modifier == ShoutModifier::none);
}

void CodecTest::oddBooleansAndNumbersReadLikeAO2Client()
{
    // Replaces slots of msFrame, counted after the header.
    const auto withSlots = [](const QList<std::pair<qsizetype, QString>> &set) {
        QStringList parts = msFrame.split(u'#');
        for (const auto &[slot, value] : set)
            parts[slot + 1] = value;
        return parts.join(u'#');
    };

    const auto odd = readPacketToClient(withSlots({{13, u"x"_s}, {22, u""_s}, {23, u"2"_s}, {24, u"yes"_s}, {28, u"01"_s},
                                                   {9, u"abc"_s}, {11, u""_s}, {16, u"x^y"_s}, {19, u"5&1&2"_s},
                                                   {20, u"1&x"_s}}));
    QVERIFY2(odd, qPrintable(reasonOf(odd)));
    const MSToClient &ms = as<MSToClient>(odd);
    QVERIFY(!ms.realization && !ms.noninterrupting_preanim && !ms.sfx_looping && !ms.screenshake && !ms.additive);
    QCOMPARE(ms.sfx_delay, 0);
    QCOMPARE(ms.evidence_id, 0);
    QCOMPARE(ms.paired_charid, -1);
    QCOMPARE(ms.paired_order, 0);
    QCOMPARE(ms.offset.x, 5);
    QCOMPARE(ms.offset.y, 1);
    QCOMPARE(ms.paired_offset.x, 1);
    QCOMPARE(ms.paired_offset.y, 0);

    // Only a character that is no number refuses the packet: AO2-Client would show character 0.
    for (const QString &id : {u"x"_s, u""_s, u"99999999999999999999"_s}) {
        const auto refused = readPacketToClient(withSlots({{8, id}}));
        QVERIFY(!refused);
        QVERIFY(reasonOf(refused).contains(u"char_id"_s));
    }
}

void CodecTest::customShoutsAndBlipsRoundTrip()
{
    MSToServer packet;
    packet.shout_modifier = ShoutModifier::custom;
    packet.custom_shout = u"my & shout"_s;
    packet.blip_name = u"male"_s;
    packet.slide = true;
    const auto text = writePacket(PacketToServer(packet), WireFormat::Text);
    QVERIFY(text);
    QVERIFY2(text->contains(u"#4&my <and> shout#"_s), qPrintable(*text));
    QVERIFY(text->endsWith(u"#male#1#%"_s));
    const auto back = readPacketToServer(*text);
    QVERIFY(back);
    QVERIFY(std::get<MSToServer>(*back).custom_shout == packet.custom_shout);
    QVERIFY(std::get<MSToServer>(*back).slide == true);

    // Unset blip name and slide leave the packet as it was before they existed.
    packet.blip_name.reset();
    packet.slide.reset();
    const auto plain = writePacket(PacketToServer(packet), WireFormat::Json);
    QVERIFY(plain);
    QVERIFY(!plain->contains(u"blip_name"_s));
    QVERIFY(!plain->contains(u"slide"_s));
    packet.slide = false;
    QVERIFY(writePacket(PacketToServer(packet), WireFormat::Text)->endsWith(u"##0#%"_s));
}

void CodecTest::specDefaultsOfTextFieldsApply()
{
    const MSToServer packet;
    QCOMPARE(packet.sfx_name, u"0"_s);
    QCOMPARE(packet.frames_shake, u"-"_s);
    QCOMPARE(packet.side, QString(Side::def));
    QCOMPARE(packet.paired_charid, -1);
    QVERIFY(packet.desk_modifier == DeskModifier::shown);
    QVERIFY(packet.emote_modifier == EmoteModifier::no_preanim);

    const auto json = readPacketToServer(
        u"{\"$header\":\"MS\",\"character\":\"a\",\"emote\":\"b\",\"message\":\"c\",\"side\":\"def\",\"char_id\":1}"_s);
    QVERIFY(json);
    QCOMPARE(std::get<MSToServer>(*json).sfx_name, u"0"_s);
}

void CodecTest::escapedTextComesBack()
{
    CTToServer packet;
    packet.name = u"a#b&c%d$e<f>"_s;
    packet.message = u"<num> is #"_s;
    for (const WireFormat format : {WireFormat::Text, WireFormat::Json}) {
        const auto frame = writePacket(PacketToServer(packet), format);
        QVERIFY(frame);
        const auto result = readPacketToServer(*frame);
        QVERIFY(result);
        QCOMPARE(std::get<CTToServer>(*result).name, packet.name);
        // A literal "<num>" is what the text form reads as '#'; JSON keeps it.
        QCOMPARE(std::get<CTToServer>(*result).message == packet.message, format == WireFormat::Json);
    }
    const auto frame = writePacket(PacketToServer(packet), WireFormat::Text);
    QCOMPARE(*frame, u"CT#a<num>b<and>c<percent>d<dollar>e<f>#<num> is <num>#%"_s);
}

void CodecTest::positionOnlyExistsWhenItIsSent()
{
    BN packet;
    packet.background = u"gothic"_s;
    QCOMPARE(*writePacket(PacketToClient(packet), WireFormat::Text), u"BN#gothic#%"_s);
    QCOMPARE(*writePacket(PacketToClient(packet), WireFormat::Json), u"{\"$header\":\"BN\",\"background\":\"gothic\"}"_s);
    packet.position = QString();
    QCOMPARE(*writePacket(PacketToClient(packet), WireFormat::Text), u"BN#gothic##%"_s);
    QCOMPARE(*writePacket(PacketToClient(packet), WireFormat::Json),
             u"{\"$header\":\"BN\",\"background\":\"gothic\",\"position\":\"\"}"_s);
    QVERIFY(!as<BN>(readPacketToClient(u"BN#gothic#%"_s)).position);
    QVERIFY(as<BN>(readPacketToClient(u"BN#gothic##%"_s)).position);
}

void CodecTest::extrasAreKeptAndSortedAfterTheFields()
{
    const auto result = readPacketToServer(
        u"{\"zeta\":1,\"$header\":\"HI\",\"alpha\":{\"b\":2,\"a\":[1,true,null,\"s\",1.5]},\"hdid\":\"x\"}"_s);
    QVERIFY(result);
    const QJsonObject extras = std::get<HI>(*result).extras;
    QCOMPARE(extras.keys().size(), 2);
    QCOMPARE(extras[u"zeta"].toInt(), 1);
    QVERIFY(extras[u"alpha"].isObject());

    const auto frame = writePacket(*result, WireFormat::Json);
    QVERIFY(frame);
    QCOMPARE(*frame,
             u"{\"$header\":\"HI\",\"hdid\":\"x\",\"alpha\":{\"a\":[1,true,null,\"s\",1.5],\"b\":2},\"zeta\":1}"_s);
    QVERIFY(*readPacketToServer(*frame) == *result);
}

void CodecTest::extrasNeverComeFromFantaCode()
{
    HI packet;
    packet.hdid = u"x"_s;
    packet.extras.insert(u"more"_s, 1);
    QCOMPARE(*writePacket(PacketToServer(packet), WireFormat::Text), u"HI#x#%"_s);
    QVERIFY(std::get<HI>(*readPacketToServer(u"HI#x#extra#%"_s)).extras.isEmpty());
}

void CodecTest::extrasCannotTakeAFieldsName_data()
{
    QTest::addColumn<QString>("key");
    QTest::newRow("a field") << u"hdid"_s;
    QTest::newRow("the header") << u"$header"_s;
    QTest::newRow("reserved") << u"$more"_s;
}

void CodecTest::extrasCannotTakeAFieldsName()
{
    QFETCH(QString, key);
    HI packet;
    packet.extras.insert(key, 1);
    const auto frame = writePacket(PacketToServer(packet), WireFormat::Json);
    QVERIFY(!frame);
    QCOMPARE(frame.error().header, u"HI"_s);

    // A field that is not sent still has its name.
    BN background;
    background.extras.insert(u"position"_s, 1);
    QVERIFY(!writePacket(PacketToClient(background), WireFormat::Json));
}

void CodecTest::theLegacyHeaderKeyIsNotAnExtra()
{
    const auto result = readPacketToServer(u"{\"header\":\"HI\",\"hdid\":\"x\"}"_s);
    QVERIFY(result);
    QVERIFY(std::get<HI>(*result).extras.isEmpty());

    const auto both = readPacketToServer(u"{\"$header\":\"HI\",\"header\":\"x\",\"hdid\":\"y\"}"_s);
    QVERIFY(both);
    QVERIFY(std::get<HI>(*both).extras.isEmpty());

    const auto fallback = readPacketToServer(u"{\"$header\":5,\"header\":\"HI\",\"hdid\":\"y\"}"_s);
    QVERIFY(fallback);
}

void CodecTest::constantFieldsOfTheFrameAreIgnored()
{
    const auto result = readPacketToClient(u"{\"$header\":\"PV\",\"player_id\":1,\"_cid\":\"other\",\"char_id\":2}"_s);
    QVERIFY(result);
    QVERIFY(as<PV>(result).extras.isEmpty());
    QCOMPARE(*writePacket(*result, WireFormat::Json),
             u"{\"$header\":\"PV\",\"player_id\":1,\"_cid\":\"CID\",\"char_id\":2}"_s);
    QCOMPARE(*writePacket(*result, WireFormat::Text), u"PV#1#CID#2#%"_s);
}

void CodecTest::packetsThatDoNotFitTheFormatAreNotWritten_data()
{
    QTest::addColumn<PacketToClient>("packet");
    QTest::addColumn<int>("format");
    QTest::addColumn<QString>("reason");

    const auto text = static_cast<int>(WireFormat::Text);
    const auto json = static_cast<int>(WireFormat::Json);

    QTest::newRow("json-only in text") << PacketToClient(GP{}) << text << u"no FantaCode form"_s;

    HPToClient tooHigh;
    tooHigh.value = 11;
    QTest::newRow("number too high, text") << PacketToClient(tooHigh) << text << u"from 0 to 10"_s;
    QTest::newRow("number too high, json") << PacketToClient(tooHigh) << json << u"from 0 to 10"_s;

    RTToClient custom;
    custom.animation = RTAnimation::custom;
    QTest::newRow("custom animation without a name, text") << PacketToClient(custom) << text << u"not be empty"_s;
    QTest::newRow("custom animation without a name, json") << PacketToClient(custom) << json << u"not be empty"_s;
    RTToClient named;
    named.animation = RTAnimation::guilty;
    named.name = u"x"_s;
    QTest::newRow("named built-in animation") << PacketToClient(named) << text << u"must be empty"_s;

    MSToClient effect;
    effect.effect.name = u"a|b"_s;
    QTest::newRow("effect text with its separator") << PacketToClient(effect) << text << u"separator '|'"_s;

    SD positions;
    positions.positions = {u"a*b"_s};
    QTest::newRow("position with its separator") << PacketToClient(positions) << text << u"separator '*'"_s;

    ARUP counts;
    counts.update_data = {u"1"_s, u"many"_s};
    QTest::newRow("area count that is no number, text") << PacketToClient(counts) << text << u"not a number"_s;
    QTest::newRow("area count that is no number, json") << PacketToClient(counts) << json << u"not a number"_s;
}

void CodecTest::packetsThatDoNotFitTheFormatAreNotWritten()
{
    QFETCH(PacketToClient, packet);
    QFETCH(int, format);
    QFETCH(QString, reason);
    const auto frame = writePacket(packet, static_cast<WireFormat>(format));
    QVERIFY(!frame);
    QVERIFY2(frame.error().reason.contains(reason), qPrintable(frame.error().reason));
    QVERIFY(!frame.error().header.isEmpty());
}

void CodecTest::areaUpdatesCarryNumbersOrText()
{
    const auto counts = readPacketToClient(u"ARUP#0#4#007#-3#%"_s);
    QVERIFY(counts);
    QCOMPARE(as<ARUP>(counts).update_data, (QStringList{u"4"_s, u"7"_s, u"-3"_s}));
    QCOMPARE(*writePacket(*counts, WireFormat::Json),
             u"{\"$header\":\"ARUP\",\"update_type\":\"player_count\",\"update_data\":[4,7,-3]}"_s);
    QCOMPARE(*writePacket(*counts, WireFormat::Text), u"ARUP#0#4#7#-3#%"_s);

    const auto states = readPacketToClient(u"ARUP#1#IDLE#<num>x#%"_s);
    QVERIFY(states);
    QCOMPARE(as<ARUP>(states).update_data, (QStringList{u"IDLE"_s, u"#x"_s}));

    const auto json = readPacketToClient(u"{\"$header\":\"ARUP\",\"update_type\":\"status\",\"update_data\":[1,\"x\"]}"_s);
    QVERIFY(json);
    QCOMPARE(as<ARUP>(json).update_data, (QStringList{u"1"_s, u"x"_s}));

    const auto none = readPacketToClient(u"ARUP#%"_s);
    QVERIFY(none);
    QVERIFY(as<ARUP>(none).update_data.isEmpty());
}

void CodecTest::judgeControlFollowsItsCodec()
{
    const auto animation = [](const QString &frame) {
        const auto result = readPacketToServer(frame);
        return result ? std::get<RTToServer>(*result).animation : RTAnimation::custom;
    };
    QVERIFY(animation(u"RT#testimony1#x#%"_s) == RTAnimation::witness_testimony);
    QVERIFY(animation(u"RT#testimony1#1#%"_s) == RTAnimation::end_animation);
    QVERIFY(animation(u"RT#testimony2#5#%"_s) == RTAnimation::cross_examination);
    QVERIFY(animation(u"RT#judgeruling#0#%"_s) == RTAnimation::not_guilty);
    QVERIFY(animation(u"RT#judgeruling#1#%"_s) == RTAnimation::guilty);

    const auto custom = readPacketToServer(u"RT#my<num>wtce#%"_s);
    QVERIFY(custom);
    QVERIFY(std::get<RTToServer>(*custom).animation == RTAnimation::custom);
    QCOMPARE(std::get<RTToServer>(*custom).name, u"my#wtce"_s);
    QCOMPARE(*writePacket(*custom, WireFormat::Text), u"RT#my<num>wtce#%"_s);
}

void CodecTest::headersCanBeReadAlone_data()
{
    QTest::addColumn<QString>("frame");
    QTest::addColumn<QString>("header");
    QTest::newRow("text") << u"MS#1#2#%"_s << u"MS"_s;
    QTest::newRow("without slots") << u"DONE#%"_s << u"DONE"_s;
    QTest::newRow("without a mark") << u"DONE"_s << u"DONE"_s;
    QTest::newRow("json") << u"{\"a\":1,\"$header\":\"MC\"}"_s << u"MC"_s;
    QTest::newRow("unknown") << u"NOPE#1#%"_s << u"NOPE"_s;
    QTest::newRow("empty") << u""_s << QString();
    QTest::newRow("blank") << u" #1#%"_s << QString();
    QTest::newRow("broken json") << u"{"_s << QString();
}

void CodecTest::headersCanBeReadAlone()
{
    QFETCH(QString, frame);
    QFETCH(QString, header);
    const auto result = readHeader(frame);
    QCOMPARE(result.has_value(), !header.isNull());
    if (result)
        QCOMPARE(*result, header);
    else
        QCOMPARE(result.error().kind, ParseError::Kind::Damaged);
}

void CodecTest::playerMarksAreSplitOff_data()
{
    QTest::addColumn<QString>("frame");
    QTest::addColumn<int>("player");
    QTest::addColumn<QString>("rest");

    QTest::newRow("text") << u"@12#MC#song.opus#3#%"_s << 12 << u"MC#song.opus#3#%"_s;
    QTest::newRow("json") << u"@3#{\"$header\":\"MC\"}"_s << 3 << u"{\"$header\":\"MC\"}"_s;
    QTest::newRow("zero") << u"@0#DONE#%"_s << 0 << u"DONE#%"_s;
    QTest::newRow("leading zeros") << u"@007#DONE#%"_s << 7 << u"DONE#%"_s;
    QTest::newRow("the largest") << u"@2147483647#x"_s << 2147483647 << u"x"_s;
    QTest::newRow("only the mark") << u"@3#"_s << 3 << QString();
    QTest::newRow("no mark") << u"MC#song.opus#3#%"_s << -1 << u"MC#song.opus#3#%"_s;
    QTest::newRow("empty") << QString() << -1 << QString();
    QTest::newRow("no number") << u"@#MC#%"_s << -1 << u"@#MC#%"_s;
    QTest::newRow("no closing hash") << u"@3"_s << -1 << u"@3"_s;
    QTest::newRow("other character") << u"@3x#MC#%"_s << -1 << u"@3x#MC#%"_s;
    QTest::newRow("negative") << u"@-1#MC#%"_s << -1 << u"@-1#MC#%"_s;
    QTest::newRow("too large") << u"@2147483648#MC#%"_s << -1 << u"@2147483648#MC#%"_s;
    const QString huge = u"@"_s + QString(5000, u'9') + u"#x"_s;
    QTest::newRow("huge") << huge << -1 << huge;
}

void CodecTest::playerMarksAreSplitOff()
{
    QFETCH(QString, frame);
    QFETCH(int, player);
    QFETCH(QString, rest);
    const MarkedFrame marked = splitPlayerMark(frame);
    QCOMPARE(marked.player.value_or(-1), player);
    QCOMPARE(marked.frame, rest);
}

void CodecTest::playerMarksAreAdded()
{
    QCOMPARE(*addPlayerMark(12, u"MC#song.opus#3#%"), u"@12#MC#song.opus#3#%"_s);
    QCOMPARE(*addPlayerMark(0, u"{}"), u"@0#{}"_s);
    QVERIFY(!addPlayerMark(-1, u"MC#%"));

    const MarkedFrame marked = splitPlayerMark(*addPlayerMark(41, u"DONE#%"));
    QCOMPARE(marked.player, std::optional<int>(41));
    QCOMPARE(marked.frame, u"DONE#%"_s);
}

static RegisterTest<CodecTest> registration;

#include "codec_test.moc"
