// SPDX-License-Identifier: GPL-3.0-only

#include "sofa/translations.h"

#include <QtCore/QCoreApplication>
#include <QtCore/QLibraryInfo>
#include <QtCore/QLocale>
#include <QtCore/QTranslator>

namespace sofa {

namespace {

const QString builtIn = QStringLiteral(":/sofa/i18n");

// Loads `name` for `locale` from `folder` and installs it; false when there is no catalogue for that language.
bool install(const QLocale &locale, const QString &name, const QString &folder)
{
    auto *app = QCoreApplication::instance();
    auto *translator = new QTranslator(app);
    if (!translator->load(locale, name, QStringLiteral("_"), folder)) {
        delete translator;
        return false;
    }
    return app->installTranslator(translator);
}

} // namespace

void installTranslations()
{
    if (QCoreApplication::instance() == nullptr) {
        return;
    }
    // The last one installed is asked first: English (plural forms only) stays under the system's language.
    install(QLocale(QLocale::English), QStringLiteral("sofa"), builtIn);
    const QLocale system;
    if (system.language() != QLocale::English && system.language() != QLocale::C) {
        install(system, QStringLiteral("sofa"), builtIn);
        install(system, QStringLiteral("qt"), QLibraryInfo::path(QLibraryInfo::TranslationsPath));
    }
}

} // namespace sofa
