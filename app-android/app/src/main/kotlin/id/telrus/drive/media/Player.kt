@file:androidx.annotation.OptIn(androidx.media3.common.util.UnstableApi::class)

package id.telrus.drive.media

import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import android.media.AudioManager
import android.net.Uri
import android.view.SurfaceView
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.compose.LifecycleStartEffect
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.TrackSelectionOverride
import androidx.media3.common.TrackSelectionParameters
import androidx.media3.common.Tracks
import androidx.media3.common.VideoSize
import androidx.media3.common.text.CueGroup
import androidx.media3.exoplayer.ExoPlayer
import id.telrus.drive.R
import id.telrus.drive.core.ErrorCode
import id.telrus.drive.core.UiError
import id.telrus.drive.ui.Glyph
import id.telrus.drive.ui.GlyphButton
import id.telrus.drive.ui.Loading
import id.telrus.drive.ui.SectionTitle
import id.telrus.drive.ui.Sheet
import id.telrus.drive.ui.rememberFormat
import id.telrus.drive.ui.theme.Space
import id.telrus.drive.ui.theme.numbers
import java.util.Locale
import kotlin.math.roundToInt
import kotlinx.coroutines.delay

private const val SEEK_MS = 10_000L

/** Error to show when playback stops. */
fun playbackError(code: Int): UiError = UiError(
    when (code) {
        PlaybackException.ERROR_CODE_IO_FILE_NOT_FOUND, PlaybackException.ERROR_CODE_IO_BAD_HTTP_STATUS -> ErrorCode.NotFound
        PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_FAILED, PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_TIMEOUT,
        PlaybackException.ERROR_CODE_IO_UNSPECIFIED,
        -> ErrorCode.Io
        else -> ErrorCode.Unsupported
    },
)

/** What the controls show. Filled from player callbacks. */
private class Playback(context: Context, uri: Uri, private val onError: (UiError) -> Unit) : Player.Listener {
    var playing by mutableStateOf(false)
    var buffering by mutableStateOf(true)
    var ratio by mutableFloatStateOf(0f)
    var tracks by mutableStateOf(Tracks.EMPTY)
    var subtitle by mutableStateOf("")
    val player: ExoPlayer = ExoPlayer.Builder(context).build()

    init {
        val attributes = AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MOVIE).build()
        player.setAudioAttributes(attributes, true)
        player.setHandleAudioBecomingNoisy(true)
        player.addListener(this)
        player.setMediaItem(MediaItem.fromUri(uri))
        player.playWhenReady = true
        player.prepare()
    }

    override fun onIsPlayingChanged(isPlaying: Boolean) {
        playing = isPlaying
    }

    override fun onPlaybackStateChanged(playbackState: Int) {
        buffering = playbackState == Player.STATE_BUFFERING
    }

    override fun onVideoSizeChanged(videoSize: VideoSize) {
        ratio = if (videoSize.height == 0) 0f else videoSize.width * videoSize.pixelWidthHeightRatio / videoSize.height
    }

    override fun onTracksChanged(tracks: Tracks) {
        this.tracks = tracks
    }

    override fun onCues(cueGroup: CueGroup) {
        subtitle = cueGroup.cues.mapNotNull { it.text }.joinToString("\n")
    }

    override fun onPlayerError(error: PlaybackException) = onError(playbackError(error.errorCode))

    fun toggle() {
        if (player.playbackState == Player.STATE_ENDED) player.seekTo(0)
        if (player.isPlaying) player.pause() else player.play()
    }

    fun skip(by: Long) {
        val end = player.duration.takeIf { it != C.TIME_UNSET } ?: Long.MAX_VALUE
        player.seekTo((player.currentPosition + by).coerceIn(0, end))
    }
}

private tailrec fun Context.activity(): Activity? = when (this) {
    is Activity -> this
    is ContextWrapper -> baseContext.activity()
    else -> null
}

/** Player for video and audio. It stops when the app leaves the screen. */
@Composable
fun MediaPlayer(uri: Uri, name: String, video: Boolean, onError: (UiError) -> Unit) {
    val context = LocalContext.current
    val playback = remember(uri) { Playback(context, uri, onError) }
    var picking by remember { mutableStateOf(false) }
    DisposableEffect(playback) { onDispose { playback.player.release() } }
    LifecycleStartEffect(playback) { onStopOrDispose { playback.player.pause() } }
    Column(Modifier.fillMaxSize()) {
        Box(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
            if (video) VideoArea(playback, name) else Glyph(R.drawable.ic_music_note, name, Modifier.size(96.dp), MaterialTheme.colorScheme.primary)
            if (playback.buffering) Loading()
        }
        Controls(playback) { picking = true }
    }
    if (picking) TrackSheet(playback) { picking = false }
}

/** Double tap skips. Dragging up or down sets brightness on the left half and volume on the right half. */
@Composable
private fun VideoArea(playback: Playback, name: String) {
    val context = LocalContext.current
    val window = remember(context) { context.activity()?.window }
    val audio = remember(context) { context.getSystemService(AudioManager::class.java) }
    val format = rememberFormat()
    var hint by remember { mutableStateOf<Pair<Int, Float>?>(null) }
    LaunchedEffect(hint) {
        delay(1200)
        hint = null
    }
    DisposableEffect(window) {
        val before = window?.attributes?.screenBrightness
        onDispose { if (window != null && before != null) window.attributes = window.attributes.apply { screenBrightness = before } }
    }
    BoxWithConstraints(Modifier.fillMaxSize().background(Color.Black), contentAlignment = Alignment.Center) {
        val screen = maxWidth / maxHeight
        val ratio = playback.ratio
        AndroidView(
            factory = { SurfaceView(it).apply { contentDescription = name } },
            modifier = when {
                ratio <= 0f -> Modifier.fillMaxSize()
                ratio > screen -> Modifier.fillMaxWidth().aspectRatio(ratio)
                else -> Modifier.fillMaxHeight().aspectRatio(ratio, matchHeightConstraintsFirst = true)
            },
            onRelease = { playback.player.clearVideoSurfaceView(it) },
            update = { playback.player.setVideoSurfaceView(it) },
        )
        Box(
            Modifier.fillMaxSize().pointerInput(playback) {
                detectTapGestures(onDoubleTap = { playback.skip(if (it.x < size.width / 2) -SEEK_MS else SEEK_MS) }, onTap = { playback.toggle() })
            }.pointerInput(playback) {
                var left = false
                var level = 0f
                val loudest = audio.getStreamMaxVolume(AudioManager.STREAM_MUSIC)
                detectVerticalDragGestures(
                    onDragStart = { start ->
                        left = start.x < size.width / 2
                        level = if (left) {
                            window?.attributes?.screenBrightness?.takeIf { it >= 0 } ?: 0.5f
                        } else {
                            audio.getStreamVolume(AudioManager.STREAM_MUSIC).toFloat() / loudest
                        }
                    },
                ) { _, amount ->
                    level = (level - amount / size.height).coerceIn(0f, 1f)
                    if (left) {
                        window?.attributes = window.attributes.apply { screenBrightness = level.coerceAtLeast(0.01f) }
                    } else {
                        audio.setStreamVolume(AudioManager.STREAM_MUSIC, (level * loudest).roundToInt(), 0)
                    }
                    hint = (if (left) R.string.preview_brightness else R.string.preview_volume) to level
                }
            },
        )
        hint?.let { (label, value) -> Caption(stringResource(label, format.percent((value * 100).roundToInt() / 100f)), Modifier.align(Alignment.TopCenter)) }
        if (playback.subtitle.isNotEmpty()) Caption(playback.subtitle, Modifier.align(Alignment.BottomCenter))
    }
}

@Composable
private fun Caption(text: String, modifier: Modifier) = Text(
    text, modifier.padding(Space.l).background(Color.Black.copy(alpha = 0.7f)).padding(horizontal = Space.m, vertical = Space.xs), color = Color.White,
    textAlign = TextAlign.Center, style = MaterialTheme.typography.titleMedium,
)

@Suppress("DEPRECATION")
@Composable
private fun Controls(playback: Playback, onTracks: () -> Unit) = Column(Modifier.fillMaxWidth().padding(horizontal = Space.l, vertical = Space.s)) {
    val format = rememberFormat()
    var position by remember(playback) { mutableLongStateOf(0) }
    var length by remember(playback) { mutableLongStateOf(0) }
    var dragging by remember(playback) { mutableStateOf<Float?>(null) }
    LaunchedEffect(playback) {
        while (true) {
            position = playback.player.currentPosition
            length = playback.player.duration.takeIf { it != C.TIME_UNSET } ?: 0
            delay(250)
        }
    }
    val shown = dragging?.toLong() ?: position
    val end = length.coerceAtLeast(1).toFloat()
    val text = stringResource(R.string.transfer_progress, format.position(shown), format.position(length))
    val label = stringResource(R.string.preview_position)
    Slider(
        shown.toFloat().coerceIn(0f, end), { dragging = it },
        Modifier.semantics {
            contentDescription = label
            stateDescription = text
        },
        enabled = length > 0 && playback.player.isCurrentMediaItemSeekable, valueRange = 0f..end,
        onValueChangeFinished = {
            dragging?.let { playback.player.seekTo(it.toLong()) }
            dragging = null
        },
    )
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.xs)) {
        Text(text, Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium.numbers())
        GlyphButton(R.drawable.ic_replay_10, R.string.preview_seek_back) { playback.skip(-SEEK_MS) }
        GlyphButton(if (playback.playing) R.drawable.ic_pause else R.drawable.ic_play_arrow, if (playback.playing) R.string.preview_pause else R.string.preview_play) {
            playback.toggle()
        }
        GlyphButton(R.drawable.ic_forward_10, R.string.preview_seek_forward) { playback.skip(SEEK_MS) }
        GlyphButton(R.drawable.ic_subtitles, R.string.preview_subtitles, onClick = onTracks)
    }
}

/** Name of a track in the user's language, or its technical type when the file does not say. */
private fun trackName(group: Tracks.Group, index: Int): String {
    val format = group.getTrackFormat(index)
    val language = format.language?.takeIf { it != "und" }?.let { Locale.forLanguageTag(it).displayLanguage }
    return listOfNotNull(format.label, language).distinct().joinToString().ifEmpty { "${index + 1}: ${format.sampleMimeType.orEmpty()}" }
}

@Composable
private fun TrackSheet(playback: Playback, onDismiss: () -> Unit) = Sheet(stringResource(R.string.preview_subtitles), onDismiss) {
    val player = playback.player
    val change = { edit: TrackSelectionParameters.Builder.() -> Unit ->
        player.trackSelectionParameters = player.trackSelectionParameters.buildUpon().apply(edit).build()
    }
    listOf(C.TRACK_TYPE_AUDIO to R.string.filter_audio, C.TRACK_TYPE_TEXT to R.string.preview_subtitles).forEach { (type, title) ->
        val groups = playback.tracks.groups.filter { it.type == type }
        SectionTitle(title)
        TrackOption(stringResource(R.string.preview_track_off), groups.none { it.isSelected }) { change { setTrackTypeDisabled(type, true) } }
        groups.forEach { group ->
            for (index in 0 until group.length) {
                if (group.isTrackSupported(index)) {
                    TrackOption(trackName(group, index), group.isTrackSelected(index)) {
                        change {
                            setTrackTypeDisabled(type, false)
                            setOverrideForType(TrackSelectionOverride(group.mediaTrackGroup, index))
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun TrackOption(text: String, selected: Boolean, onClick: () -> Unit) = Row(
    Modifier.fillMaxWidth().selectable(selected, role = Role.RadioButton, onClick = onClick).heightIn(min = 48.dp),
    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.m),
) {
    RadioButton(selected, onClick = null)
    Text(text, style = MaterialTheme.typography.bodyLarge)
}
