// SPDX-License-Identifier: GPL-3.0-only

#include "sofa/picture.h"

#include <QtCore/QSaveFile>
#include <QtGui/QImage>
#include <QtGui/QImageReader>
#include <QtGui/QPainter>

namespace sofa {

namespace {

// Whether the picture lies on its side in the file (its orientation turns it a quarter).
bool sideways(const QImageReader &reader)
{
    return reader.transformation().testFlag(QImageIOHandler::TransformationRotate90);
}

} // namespace

std::int64_t pictureSize(const QString &path)
{
    QImageReader reader(path);
    reader.setAutoTransform(true);
    const QSize size = reader.size();
    if (!reader.canRead() || !size.isValid() || size.isEmpty()) {
        return 0;
    }
    const QSize upright = sideways(reader) ? size.transposed() : size;
    return (static_cast<std::int64_t>(upright.width()) << 32) | static_cast<std::int64_t>(upright.height());
}

bool storePicture(const QString &source, std::int32_t scaledWidth, std::int32_t scaledHeight, std::int32_t x,
                  std::int32_t y, std::int32_t width, std::int32_t height, const QString &dest)
{
    const QSize scaled(scaledWidth, scaledHeight);
    const QRect part(x, y, width, height);
    if (scaled.isEmpty() || part.isEmpty() || !QRect(QPoint(0, 0), scaled).contains(part)) {
        return false;
    }
    QImageReader reader(source);
    reader.setAutoTransform(true);
    // The scaled size is asked of the picture as it lies in the file; a format that can (JPEG) then decodes at that
    // size, never holding the whole picture.
    reader.setScaledSize(sideways(reader) ? scaled.transposed() : scaled);
    QImage image = reader.read();
    if (image.isNull()) {
        return false;
    }
    if (image.size() != scaled) {
        image = image.scaled(scaled, Qt::IgnoreAspectRatio, Qt::SmoothTransformation);
    }
    // JPEG has no transparency: see-through parts come out black.
    QImage kept(part.size(), QImage::Format_RGB32);
    kept.fill(Qt::black);
    {
        QPainter painter(&kept);
        painter.drawImage(QPoint(0, 0), image, part);
    }
    QSaveFile file(dest);
    if (!file.open(QIODevice::WriteOnly) || !kept.save(&file, "JPEG", 90)) {
        file.cancelWriting();
        return false;
    }
    return file.commit();
}

} // namespace sofa
