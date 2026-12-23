#include "registry.h"

#include <QCoreApplication>
#include <QtTest>

using namespace Qt::StringLiterals;

// Runs every registered test class; with "-o file,format" each class logs to "<file>.<class name>".
int main(int argc, char *argv[])
{
    QCoreApplication app(argc, argv);
    int failures = 0;
    for (const auto &make : testFactories()) {
        const std::unique_ptr<QObject> test = make();
        QStringList arguments = app.arguments();
        for (qsizetype i = 0; i + 1 < arguments.size(); ++i) {
            if (arguments[i] != u"-o"_s)
                continue;
            const qsizetype comma = arguments[i + 1].lastIndexOf(u',');
            const QString file = arguments[i + 1].left(comma);
            if (file != u"-"_s)
                arguments[i + 1] = file + u'.' + QString::fromLatin1(test->metaObject()->className()) + arguments[i + 1].mid(comma);
        }
        QList<QByteArray> storage;
        for (const QString &argument : arguments)
            storage.append(argument.toLocal8Bit());
        QList<char *> pointers;
        for (QByteArray &argument : storage)
            pointers.append(argument.data());
        failures += QTest::qExec(test.get(), static_cast<int>(pointers.size()), pointers.data());
    }
    return failures;
}
