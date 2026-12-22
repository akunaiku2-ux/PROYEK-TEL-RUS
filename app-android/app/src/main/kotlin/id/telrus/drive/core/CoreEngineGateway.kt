package id.telrus.drive.core

import kotlinx.coroutines.flow.Flow

/** Boundary between the interface and the engine. Calls may take long and run off the main thread. */
interface CoreEngineGateway {
    val isPreview: Boolean get() = false

    /** Whether this engine build provides the named contract method. */
    fun provides(function: String): Boolean

    /** @throws EngineException */
    suspend fun <T> query(query: Query<T>): T

    /** @throws EngineException */
    suspend fun execute(command: Command): Reply

    suspend fun selfCheck(): SelfCheck

    val events: Flow<EngineEvent>

    fun shutdown()
}
