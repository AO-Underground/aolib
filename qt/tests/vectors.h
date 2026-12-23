#pragma once

#include <QList>
#include <QString>

// One entry of conformance/*.json.
struct Vector
{
    QString file;
    QString id;
    QString header;
    bool toServer = false;
    bool hasText = true; // false for packets without a FantaCode form
    QString text;
    QString json; // compact, with the keys in the order of the file
};

// Reads every vector of a file; fails the running test when the file cannot be read.
QList<Vector> loadVectors(const QString &file);

// The text of a JSON document without the whitespace between its tokens.
QString compactJson(QStringView json);
