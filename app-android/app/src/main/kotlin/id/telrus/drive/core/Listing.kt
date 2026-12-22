package id.telrus.drive.core

import androidx.annotation.StringRes
import id.telrus.drive.R

enum class FileFilter(@param:StringRes val label: Int) {
    All(R.string.filter_all),
    Images(R.string.filter_images),
    Videos(R.string.filter_videos),
    Audio(R.string.filter_audio),
    Documents(R.string.filter_documents),
    Archives(R.string.filter_archives),
    Favorites(R.string.filter_favorites);

    fun matches(entry: Entry) = when (this) {
        All -> true
        Images -> entry.kind == FileKind.Image
        Videos -> entry.kind == FileKind.Video
        Audio -> entry.kind == FileKind.Audio
        Documents -> entry.kind == FileKind.Document
        Archives -> entry.kind == FileKind.Archive
        Favorites -> entry.favorite
    }
}

enum class SortKey(@param:StringRes val label: Int) {
    Name(R.string.sort_name),
    Date(R.string.sort_date),
    Size(R.string.sort_size),
    Type(R.string.sort_type),
}

/** Filters and sorts what the engine returned. Folders stay first. */
fun arrange(entries: List<Entry>, filter: FileFilter, sort: SortKey, descending: Boolean): List<Entry> {
    val byName = compareBy<Entry>({ it.name.lowercase() }, { it.id })
    val order = when (sort) {
        SortKey.Name -> byName
        SortKey.Date -> compareBy<Entry> { it.modified }.then(byName)
        SortKey.Size -> compareBy<Entry> { it.size }.then(byName)
        SortKey.Type -> compareBy<Entry> { it.kind }.then(byName)
    }
    return entries.filter(filter::matches).sortedWith(compareByDescending<Entry> { it.isFolder }.then(if (descending) order.reversed() else order))
}

enum class TransferFilter(@param:StringRes val label: Int, private val source: TransferSource?) {
    All(R.string.transfer_tab_all, null),
    Uploads(R.string.transfer_tab_uploads, TransferSource.Upload),
    Downloads(R.string.transfer_tab_downloads, TransferSource.Download),
    Links(R.string.transfer_tab_http, TransferSource.Link),
    Torrents(R.string.transfer_tab_torrents, TransferSource.Torrent);

    fun matches(transfer: Transfer) = source == null || transfer.source == source
}

/** Which files of a torrent to download. */
data class TorrentChoice(val sizes: List<Long>, val chosen: Set<Int> = sizes.indices.toSet()) {
    val total get() = sizes.sum()
    val selected get() = chosen.sumOf { sizes[it] }
    val valid get() = chosen.isNotEmpty()
    fun toggle(index: Int) = copy(chosen = if (index in chosen) chosen - index else chosen + index)
    fun all(on: Boolean) = copy(chosen = if (on) sizes.indices.toSet() else emptySet())
}
