#pragma once
#include <QtCore/QAbstractListModel>
#include <QtCore/QDateTime>
#include <QtCore/QLocale>
#include <QtCore/QTimeZone>
#include <rust/cxx.h>
#include <cstdint>

inline QString gust_list_time(std::int64_t seconds) {
    static const QLocale locale = [] {
        for (const char *key : {"LC_ALL", "LC_TIME", "LANG"}) {
            const auto value = qEnvironmentVariable(key);
            if (!value.isEmpty())
                return QLocale(value.section(u'.', 0, 0).section(u'@', 0, 0));
        }
        return QLocale::system();
    }();
    const auto timestamp = QDateTime::fromSecsSinceEpoch(seconds, QTimeZone(QTimeZone::LocalTime));
    if (timestamp.date() == QDate::currentDate()) {
        // CLDR puts a narrow no-break space (U+202F) before AM/PM. Most
        // monospace fonts lack it, and the fallback font lifts the whole
        // label off the row's baseline and swallows the gap.
        auto time = locale.toString(timestamp.time(), QLocale::ShortFormat);
        return time.replace(QChar(0x202F), QChar(0x00A0));
    }
    return locale.toString(timestamp.date(), QLocale::ShortFormat);
}

// The concrete Rust model mutates its immutable frame between these calls.
// Qt persistent indices track exact old-to-new rows prepared on the worker.
class GustListModel : public QAbstractListModel {
public:
    using QAbstractListModel::QAbstractListModel;
    void beginSortLayout() {
        emit layoutAboutToBeChanged({}, QAbstractItemModel::VerticalSortHint);
        oldPersistent = persistentIndexList();
    }
    void endSortLayout(rust::Slice<const std::int32_t> rows) {
        QModelIndexList mapped;
        mapped.reserve(oldPersistent.size());
        for (const QModelIndex &old : oldPersistent) {
            const auto row = old.row();
            const auto next = row >= 0 && std::size_t(row) < rows.size() ? rows[std::size_t(row)] : -1;
            mapped.append(next < 0 ? QModelIndex{} : index(next, old.column(), old.parent()));
        }
        changePersistentIndexList(oldPersistent, mapped);
        oldPersistent.clear();
        emit layoutChanged({}, QAbstractItemModel::VerticalSortHint);
    }
private:
    QModelIndexList oldPersistent;
};
