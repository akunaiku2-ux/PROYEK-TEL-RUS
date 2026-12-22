package id.telrus.drive

import id.telrus.drive.core.Command
import id.telrus.drive.core.CoreEngineGateway
import id.telrus.drive.core.EngineEvent
import id.telrus.drive.core.EngineException
import id.telrus.drive.core.EngineStore
import id.telrus.drive.core.ErrorCode
import id.telrus.drive.core.Fn
import id.telrus.drive.core.Query
import id.telrus.drive.core.Reply
import id.telrus.drive.core.SelfCheck
import id.telrus.drive.core.UiError
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableSharedFlow

const val NOW = 1_800_000_000L

fun failure(code: ErrorCode, retryAfter: Long? = null): Nothing = throw EngineException(UiError(code, retryAfter))

/** Engine stand-in with scripted answers. A query without an answer fails like a broken engine. */
class FakeGateway(
    private val answers: MutableMap<Query<*>, Any> = mutableMapOf(),
    var run: (Command) -> Reply = { Reply.Done },
    private val unavailableFunctions: Set<String> = emptySet(),
) : CoreEngineGateway {
    val executed = mutableListOf<Command>()
    val queried = mutableListOf<Query<*>>()
    override val events = MutableSharedFlow<EngineEvent>(extraBufferCapacity = 16)

    fun <T : Any> answer(query: Query<T>, value: T?) {
        if (value == null) answers -= query else answers[query] = value
    }

    override fun provides(function: String) = function !in unavailableFunctions

    @Suppress("UNCHECKED_CAST")
    override suspend fun <T> query(query: Query<T>): T {
        queried += query
        return (answers[query] ?: failure(ErrorCode.Network)) as T
    }

    override suspend fun execute(command: Command): Reply {
        executed += command
        return run(command)
    }

    override suspend fun selfCheck() = SelfCheck(null, dataWritable = true, cacheWritable = true, components = emptyList())
    override fun shutdown() = Unit

    /** Runs everything at once on the calling thread. [now] can be moved by the test. */
    fun store(now: () -> Long = { NOW }) = EngineStore(this, CoroutineScope(Dispatchers.Unconfined), Dispatchers.Unconfined, now)
}
