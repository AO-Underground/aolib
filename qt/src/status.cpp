#include "status.h"

namespace ao2::detail {

void Status::failField(QLatin1StringView field, const QString &problem)
{
    fail(QString(field) + QStringLiteral(": ") + problem);
}

void Status::absorb(const Status &other, QLatin1StringView field)
{
    if (other.failed())
        failField(field, other.reason());
}

QString notANumber(QStringView token)
{
    return QStringLiteral("not a number: '") + token.toString() + QLatin1Char('\'');
}

QString unknownNumber(int number)
{
    return QStringLiteral("unknown value ") + QString::number(number);
}

QString unknownName(QStringView name)
{
    return QStringLiteral("unknown value '") + name.toString() + QLatin1Char('\'');
}

} // namespace ao2::detail
