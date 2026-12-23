#include "vectors.h"

#include <QFile>
#include <QHash>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QtTest>

namespace {

// The raw text of the "json" member of every entry of a top-level array of objects.
QStringList rawJsonMembers(const QString &text)
{
    constexpr int entryDepth = 2;
    QStringList members;
    int depth = 0;
    qsizetype pos = 0;
    while (pos < text.size()) {
        const QChar c = text[pos];
        if (c == u'"') {
            qsizetype end = pos + 1;
            while (text[end] != u'"')
                end += text[end] == u'\\' ? 2 : 1;
            const QString token = text.mid(pos + 1, end - pos - 1);
            pos = end + 1;
            if (depth != entryDepth || token != u"json")
                continue;
            while (text[pos] != u'{')
                ++pos;
            qsizetype start = pos;
            int inner = 0;
            for (; pos < text.size(); ++pos) {
                if (text[pos] == u'"') {
                    ++pos;
                    while (text[pos] != u'"')
                        pos += text[pos] == u'\\' ? 2 : 1;
                } else if (text[pos] == u'{') {
                    ++inner;
                } else if (text[pos] == u'}' && --inner == 0) {
                    ++pos;
                    break;
                }
            }
            members.append(compactJson(QStringView(text).sliced(start, pos - start)));
            continue;
        }
        if (c == u'{' || c == u'[')
            ++depth;
        else if (c == u'}' || c == u']')
            --depth;
        ++pos;
    }
    return members;
}

} // namespace

QString compactJson(QStringView json)
{
    QString out;
    for (qsizetype pos = 0; pos < json.size(); ++pos) {
        const QChar c = json[pos];
        if (c == u'"') {
            qsizetype end = pos + 1;
            while (json[end] != u'"')
                end += json[end] == u'\\' ? 2 : 1;
            out += json.sliced(pos, end - pos + 1);
            pos = end;
        } else if (!c.isSpace()) {
            out += c;
        }
    }
    return out;
}

QList<Vector> loadVectors(const QString &file)
{
    static QHash<QString, QList<Vector>> loaded;
    if (const auto found = loaded.constFind(file); found != loaded.constEnd())
        return *found;
    QFile source(QStringLiteral(AOLIB_CONFORMANCE_DIR) + u'/' + file);
    if (!source.open(QIODevice::ReadOnly))
        QTest::qFail("cannot open the conformance file", __FILE__, __LINE__);
    const QString text = QString::fromUtf8(source.readAll());
    const QJsonArray entries = QJsonDocument::fromJson(text.toUtf8()).array();
    const QStringList json = rawJsonMembers(text);
    if (entries.isEmpty() || entries.size() != json.size())
        QTest::qFail("the conformance file does not hold the entries it should", __FILE__, __LINE__);

    QList<Vector> vectors;
    for (qsizetype i = 0; i < entries.size(); ++i) {
        const QJsonObject entry = entries[i].toObject();
        Vector vector;
        vector.file = file;
        vector.id = entry[u"id"].toString();
        vector.header = entry[u"header"].toString();
        vector.toServer = entry[u"receiver"].toString() == u"server";
        vector.hasText = !entry[u"fanta"].isNull();
        vector.text = entry[u"fanta"].toString();
        vector.json = json[i];
        vectors.append(vector);
    }
    loaded.insert(file, vectors);
    return vectors;
}
