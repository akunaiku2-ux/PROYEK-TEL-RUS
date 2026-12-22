package id.telrus.drive.core

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Process-wide holder of [AppState]. Screens, the transfer service and workers share one instance. */
class EngineStore(
    private val gateway: CoreEngineGateway,
    private val scope: CoroutineScope,
    private val io: CoroutineDispatcher = Dispatchers.IO,
    val now: () -> Long = { System.currentTimeMillis() / 1000 },
) {
    private val _state = MutableStateFlow(AppState())
    val state: StateFlow<AppState> = _state.asStateFlow()

    private val _notices = MutableSharedFlow<Effect.Notify>(extraBufferCapacity = 8, onBufferOverflow = BufferOverflow.DROP_OLDEST)
    val notices: SharedFlow<Effect.Notify> = _notices.asSharedFlow()

    /** Folder or search lists currently on screen. */
    var visibleLists: () -> List<Query<*>> = { listOf(Query.Folder(null)) }

    val isPreview get() = gateway.isPreview

    init {
        scope.launch { gateway.events.collect { event -> transition { Reducer.event(it, event, now()) } } }
    }

    fun provides(function: String) = gateway.provides(function)

    fun load(query: Query<*>) {
        _state.update { Reducer.loading(it, query) }
        scope.launch { fetch(query) }
    }

    suspend fun <T> fetch(query: Query<T>): Result<T> {
        val result = attempt { gateway.query(query) }
        _state.update { Reducer.loaded(it, query, result, now()) }
        return result
    }

    fun execute(command: Command) {
        scope.launch { call(command) }
    }

    suspend fun call(command: Command): Result<Reply> {
        _state.update { Reducer.executing(it, command) }
        val result = attempt { gateway.execute(command) }
        transition { Reducer.replied(it, command, result, now()) }
        return result
    }

    suspend fun selfCheck() {
        val report = withContext(io) { gateway.selfCheck() }
        _state.update { it.copy(selfCheck = report) }
    }

    fun setOnline(online: Boolean) = _state.update { it.copy(online = online) }

    fun clearForms() = _state.update { it.copy(probe = Slot(), torrent = Slot(), scan = Slot()) }

    fun notify(notice: Effect.Notify) {
        _notices.tryEmit(notice)
    }

    private suspend fun <T> attempt(block: suspend () -> T): Result<T> = withContext(io) {
        try {
            Result.success(block())
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            Result.failure(e)
        }
    }

    private fun transition(step: (AppState) -> Step) {
        var effects = emptyList<Effect>()
        _state.update { before -> step(before).also { effects = it.effects }.state }
        effects.forEach {
            when (it) {
                is Effect.Load -> load(it.query)
                Effect.ReloadFiles -> visibleLists().forEach(::load)
                is Effect.Notify -> _notices.tryEmit(it)
            }
        }
    }
}
