// SPDX-License-Identifier: GPL-3.0-only
//
// Sofa's texts in the system's language: the catalogues built into the program (translations/ in the source) and
// Qt's own for its standard dialogs.

#pragma once

#include <QtCore/QString>

namespace sofa {

// Installs the catalogues for the system's language; must run after the application object exists and before the
// QML is loaded. English is always installed first: it holds the English plural forms ("1 bookmark", "2 bookmarks").
void installTranslations();

} // namespace sofa
