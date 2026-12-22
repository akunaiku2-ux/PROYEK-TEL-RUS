package id.telrus.drive.ui

import android.net.Uri
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import id.telrus.drive.DriveApp
import id.telrus.drive.core.Command
import id.telrus.drive.core.Effect
import id.telrus.drive.core.EngineException
import id.telrus.drive.core.EngineStore
import id.telrus.drive.core.Entry
import id.telrus.drive.core.FileFilter
import id.telrus.drive.core.Query
import id.telrus.drive.core.SortKey
import id.telrus.drive.core.Validate
import id.telrus.drive.core.textRes
import id.telrus.drive.platform.AppLock
import id.telrus.drive.platform.AppSettings
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

val LocalVm = staticCompositionLocalOf<AppViewModel> { error("no view model") }

data class Crumb(val id: String, val name: String)

/** What the file browser shows. [text] is what is typed, [searched] is what was sent to the engine. */
data class Browse(
    val path: List<Crumb> = emptyList(),
    val selection: Set<String> = emptySet(),
    val filter: FileFilter = FileFilter.All,
    val sort: SortKey = SortKey.Name,
    val descending: Boolean = false,
    val text: String = "",
    val searched: String = "",
) {
    val folder: String? get() = path.lastOrNull()?.id
    val query: Query<List<Entry>> get() = if (searched.isEmpty()) Query.Folder(folder) else Query.Search(searched)

    fun toggle(id: String) = copy(selection = if (id in selection) selection - id else selection + id)

    /** Drops selected ids that are no longer listed. */
    fun keepOnly(ids: Set<String>) = if (selection.all { it in ids }) this else copy(selection = selection intersect ids)
}

sealed interface PreviewTarget {
    val name: String
    val mime: String

    data class Stored(val entry: Entry, val siblings: List<Entry>) : PreviewTarget {
        override val name get() = entry.name
        override val mime get() = entry.mime
    }

    data class Local(val uri: Uri, override val name: String, override val mime: String) : PreviewTarget
}

/** Interface state that survives rotation. Engine state lives in [EngineStore]. */
class AppViewModel(val app: DriveApp, val store: EngineStore = app.store) : ViewModel() {
    val state = store.state

    /** Null until the stored settings were read once. */
    val settings: StateFlow<AppSettings?> = app.settings.settings.stateIn(viewModelScope, SharingStarted.Eagerly, null)
    val lock = AppLock(store.now)

    private val _browse = MutableStateFlow(Browse())
    val browse: StateFlow<Browse> = _browse
    val preview = MutableStateFlow<PreviewTarget?>(null)

    /** A magnet link another app handed over. Shown for review, never started on its own. */
    val magnet = MutableStateFlow<String?>(null)

    private var typing: Job? = null

    init {
        store.visibleLists = { listOf(_browse.value.query) }
    }

    fun setSettings(change: (AppSettings) -> AppSettings) {
        viewModelScope.launch { app.settings.update(change) }
    }

    fun change(update: (Browse) -> Browse) = _browse.update(update)

    fun openFolder(entry: Entry) {
        typing?.cancel()
        _browse.update {
            // Search results do not know the folders in between, so the trail restarts there.
            val trail = if (it.searched.isEmpty()) it.path else emptyList()
            it.copy(path = trail + Crumb(entry.id, entry.name), selection = emptySet(), text = "", searched = "")
        }
    }

    /** Opens the folder at [depth], 0 is the root. */
    fun goTo(depth: Int) = _browse.update { it.copy(path = it.path.take(depth), selection = emptySet()) }

    fun type(text: String) {
        _browse.update { it.copy(text = text.take(SEARCH_MAX)) }
        typing?.cancel()
        typing = viewModelScope.launch {
            if (text.isNotBlank()) delay(SEARCH_DELAY)
            _browse.update { it.copy(searched = it.text.trim(), selection = emptySet()) }
        }
    }

    /** Checks every document first, so an unreadable one is reported instead of queued. */
    fun upload(uris: List<Uri>) {
        if (uris.isEmpty()) return
        val parent = _browse.value.folder
        viewModelScope.launch {
            val (good, bad) = withContext(Dispatchers.IO) {
                uris.map { uri ->
                    uri to try {
                        app.documents.check(uri)
                        null
                    } catch (e: EngineException) {
                        e.error
                    }
                }.partition { it.second == null }
            }
            bad.firstOrNull()?.second?.let { store.notify(Effect.Notify(it.textRes, error = true)) }
            if (good.isNotEmpty()) store.execute(Command.Upload(good.map { it.first.toString() }, parent))
        }
    }

    fun incoming(uri: Uri?) {
        val text = uri?.toString() ?: return
        if (Validate.magnet(text) == null) magnet.value = text
    }

    /** Events may have been missed while the app was in the background. */
    fun resumed() {
        if (store.provides(Query.Transfers.function)) store.load(Query.Transfers)
    }

    companion object {
        const val SEARCH_DELAY = 300L
        const val SEARCH_MAX = 512
    }
}
