package id.telrus.drive.ui.screens

import android.graphics.Bitmap
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.rememberTransformableState
import androidx.compose.foundation.gestures.transformable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withLink
import androidx.compose.ui.text.withStyle
import androidx.core.net.toUri
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import id.telrus.drive.R
import id.telrus.drive.core.Command
import id.telrus.drive.core.Effect
import id.telrus.drive.core.EngineException
import id.telrus.drive.core.FileKind
import id.telrus.drive.core.Fn
import id.telrus.drive.core.Markdown
import id.telrus.drive.core.UiError
import id.telrus.drive.core.Validate
import id.telrus.drive.core.textRes
import id.telrus.drive.media.Documents
import id.telrus.drive.media.MediaPlayer
import id.telrus.drive.media.PdfPages
import id.telrus.drive.platform.ExternalPlayer
import id.telrus.drive.platform.open
import id.telrus.drive.ui.ActionButton
import id.telrus.drive.ui.Actions
import id.telrus.drive.ui.EngineButton
import id.telrus.drive.ui.Failure
import id.telrus.drive.ui.GlyphButton
import id.telrus.drive.ui.Input
import id.telrus.drive.ui.Kind
import id.telrus.drive.ui.Loading
import id.telrus.drive.ui.LocalVm
import id.telrus.drive.ui.Message
import id.telrus.drive.ui.Muted
import id.telrus.drive.ui.Page
import id.telrus.drive.ui.PreviewTarget
import id.telrus.drive.ui.Screen
import id.telrus.drive.ui.rememberFormat
import id.telrus.drive.ui.theme.Space
import id.telrus.drive.ui.theme.numbers
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private enum class Viewer { Image, Media, Pdf, Text, None }

private fun viewer(target: PreviewTarget): Viewer {
    val name = target.name.lowercase()
    return when (FileKind.of(target.mime, target.name)) {
        FileKind.Image -> Viewer.Image
        FileKind.Video, FileKind.Audio -> Viewer.Media
        FileKind.Document -> when {
            target.mime == "application/pdf" || name.endsWith(".pdf") -> Viewer.Pdf
            target.mime.startsWith("text/") || name.endsWith(".md") || name.endsWith(".txt") -> Viewer.Text
            else -> Viewer.None
        }
        else -> Viewer.None
    }
}

/** Result of loading a preview. Both fields are null while it loads. */
private class Answer<T>(val value: T? = null, val error: UiError? = null)

@Composable
private fun <T> loading(vararg keys: Any?, load: suspend () -> T): Answer<T> = produceState(Answer(), *keys) {
    value = Answer()
    value = try {
        Answer(value = load())
    } catch (e: EngineException) {
        Answer(error = e.error)
    }
}.value

@Composable
fun PreviewScreen(onBack: () -> Unit) {
    val vm = LocalVm.current
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val format = rememberFormat()
    val target by vm.preview.collectAsStateWithLifecycle()
    val current = target
    val documents = remember(vm) { Documents(vm.app, vm.store) }
    var expires by remember(current) { mutableStateOf<Long?>(null) }
    val fail: (Int) -> Unit = { vm.store.notify(Effect.Notify(it, error = true)) }
    val external: () -> Unit = {
        if (current != null) {
            scope.launch {
                try {
                    val uri = when (current) {
                        is PreviewTarget.Local -> current.uri
                        is PreviewTarget.Stored -> documents.stream(current, external = true).let {
                            expires = it.expiresAt
                            it.url.value.toUri()
                        }
                    }
                    val intent = ExternalPlayer.intent(uri, current.mime)
                    if (intent == null || !context.open(intent)) fail(R.string.preview_no_player)
                } catch (e: EngineException) {
                    fail(e.error.textRes)
                }
            }
        }
    }
    val canShare = current is PreviewTarget.Local || vm.store.provides(Fn.STREAM_URL)
    Screen(
        current?.name ?: stringResource(R.string.nav_preview), onBack,
        actions = { if (current != null) GlyphButton(R.drawable.ic_open_in_new, R.string.file_external, canShare, onClick = external) },
    ) {
        expires?.let { Muted(stringResource(R.string.preview_external_note, format.clock(it)), Modifier.padding(horizontal = Space.l, vertical = Space.s)) }
        if (current == null) {
            Message(R.drawable.ic_draft, stringResource(R.string.error_not_found), null)
        } else {
            when (viewer(current)) {
                Viewer.Image -> Gallery(current, documents) { vm.preview.value = it }
                Viewer.Media -> Media(current, documents)
                Viewer.Pdf -> Pdf(current, documents)
                Viewer.Text -> Note(current, documents)
                Viewer.None -> Message(R.drawable.ic_draft, stringResource(R.string.preview_failed), stringResource(R.string.preview_unsupported)) {
                    ActionButton(R.string.file_external, icon = R.drawable.ic_open_in_new, enabled = canShare, onClick = external)
                }
            }
        }
    }
}

@Composable
private fun Media(target: PreviewTarget, documents: Documents) {
    var round by remember(target) { mutableIntStateOf(0) }
    var broken by remember(target, round) { mutableStateOf<UiError?>(null) }
    val address = loading(target, round) { documents.playable(target) }
    val error = broken ?: address.error
    val uri = address.value
    when {
        error != null -> Failure(error) { round++ }
        uri == null -> Loading()
        else -> MediaPlayer(uri, target.name, video = FileKind.of(target.mime, target.name) == FileKind.Video) { broken = it }
    }
}

@Composable
private fun Gallery(target: PreviewTarget, documents: Documents, onShow: (PreviewTarget) -> Unit) {
    val pictures = remember {
        when (target) {
            is PreviewTarget.Stored -> target.siblings.filter { it.kind == FileKind.Image }.map { target.copy(entry = it) }.ifEmpty { listOf(target) }
            is PreviewTarget.Local -> listOf(target)
        }
    }
    val pager = rememberPagerState(pictures.indexOf(target).coerceAtLeast(0)) { pictures.size }
    val scope = rememberCoroutineScope()
    var zoomed by remember { mutableStateOf(false) }
    LaunchedEffect(pager.settledPage) { onShow(pictures[pager.settledPage]) }
    Column(Modifier.fillMaxSize()) {
        HorizontalPager(pager, Modifier.weight(1f), userScrollEnabled = !zoomed) { page ->
            val shown = pictures[page]
            var round by remember { mutableIntStateOf(0) }
            val picture = loading(shown, round) { documents.image(shown) }
            val bitmap = picture.value
            when {
                bitmap != null -> ZoomPicture(bitmap, shown.name, rotates = true) { if (page == pager.currentPage) zoomed = it }
                picture.error != null -> Failure(picture.error) { round++ }
                else -> Loading()
            }
        }
        if (pictures.size > 1) {
            Paging(pager.currentPage, pictures.size) {
                zoomed = false
                scope.launch { pager.animateScrollToPage(it) }
            }
        }
    }
}

/** Pinch, drag and double tap, with buttons that do the same. */
@Composable
private fun ZoomPicture(bitmap: Bitmap, name: String, rotates: Boolean, onZoomed: (Boolean) -> Unit) {
    var scale by remember(bitmap) { mutableFloatStateOf(1f) }
    var offset by remember(bitmap) { mutableStateOf(Offset.Zero) }
    var turns by remember(bitmap) { mutableIntStateOf(0) }
    BoxWithConstraints(Modifier.fillMaxSize().clipToBounds(), contentAlignment = Alignment.Center) {
        val width = constraints.maxWidth.toFloat()
        val height = constraints.maxHeight.toFloat()
        val zoom = { factor: Float, pan: Offset ->
            scale = (scale * factor).coerceIn(1f, 8f)
            // The picture cannot be dragged out of view.
            val x = width * (scale - 1) / 2
            val y = height * (scale - 1) / 2
            offset = Offset((offset.x + pan.x).coerceIn(-x, x), (offset.y + pan.y).coerceIn(-y, y))
            onZoomed(scale > 1f)
        }
        val gestures = rememberTransformableState { factor, pan, _ -> zoom(factor, pan) }
        // A picture on its side has to fit the swapped edges.
        val upright = minOf(width / bitmap.width, height / bitmap.height)
        val fit = if (turns % 2 == 1) minOf(width / bitmap.height, height / bitmap.width) / upright else 1f
        Image(
            bitmap.asImageBitmap(), name,
            Modifier.fillMaxSize().transformable(gestures, canPan = { scale > 1f })
                .pointerInput(bitmap) { detectTapGestures(onDoubleTap = { zoom(if (scale > 1f) 0f else 2.5f, Offset.Zero) }) }
                .graphicsLayer {
                    scaleX = scale * fit
                    scaleY = scale * fit
                    translationX = offset.x
                    translationY = offset.y
                    rotationZ = turns * 90f
                },
            contentScale = ContentScale.Fit,
        )
        Row(Modifier.align(Alignment.BottomEnd).padding(Space.m).background(MaterialTheme.colorScheme.surfaceContainerHigh, MaterialTheme.shapes.medium)) {
            GlyphButton(R.drawable.ic_zoom_out, R.string.preview_zoom_out, scale > 1f) { zoom(0.67f, Offset.Zero) }
            GlyphButton(R.drawable.ic_zoom_in, R.string.preview_zoom_in, scale < 8f) { zoom(1.5f, Offset.Zero) }
            if (rotates) GlyphButton(R.drawable.ic_rotate_right, R.string.preview_rotate) { turns = (turns + 1) % 4 }
        }
    }
}

@Composable
private fun Paging(page: Int, count: Int, onGo: (Int) -> Unit) = Row(
    Modifier.fillMaxWidth().padding(horizontal = Space.l), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween,
) {
    ActionButton(R.string.preview_previous, kind = Kind.Quiet, enabled = page > 0) { onGo(page - 1) }
    Text(stringResource(R.string.preview_page, (page + 1).toString(), count.toString()), style = MaterialTheme.typography.bodyMedium.numbers())
    ActionButton(R.string.preview_next, kind = Kind.Quiet, enabled = page < count - 1) { onGo(page + 1) }
}

@Composable
private fun Pdf(target: PreviewTarget, documents: Documents) {
    var round by remember(target) { mutableIntStateOf(0) }
    val document = loading(target, round) { documents.pdf(target) }
    val pages = document.value
    when {
        pages != null -> PdfDocument(pages, target.name)
        document.error != null -> Failure(document.error) { round++ }
        else -> Loading()
    }
}

@Composable
private fun PdfDocument(pages: PdfPages, name: String) {
    var page by rememberSaveable { mutableIntStateOf(0) }
    val shown = page.coerceIn(0, (pages.count - 1).coerceAtLeast(0))
    // Closing waits for a page that is still being drawn, so it stays off the main thread.
    DisposableEffect(pages) { onDispose { Thread(pages::close).start() } }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        // Twice the width, so zoomed text stays readable.
        val width = constraints.maxWidth * 2
        val picture by produceState<Bitmap?>(null, pages, shown, width) { value = withContext(Dispatchers.IO) { pages.render(shown, width) } }
        Column(Modifier.fillMaxSize()) {
            Box(Modifier.weight(1f)) {
                val drawn = picture
                if (drawn == null) Loading() else ZoomPicture(drawn, "$name ${shown + 1}", rotates = false) {}
            }
            Paging(shown, pages.count) { page = it }
        }
    }
}

@Composable
private fun Note(target: PreviewTarget, documents: Documents) {
    val vm = LocalVm.current
    var round by remember(target) { mutableIntStateOf(0) }
    var draft by rememberSaveable(target.name) { mutableStateOf<String?>(null) }
    val note = loading(target, round) { documents.text(target) }
    val text = note.value
    val editing = draft
    when {
        editing != null && target is PreviewTarget.Stored -> {
            val problem = Validate.note(editing)
            Page {
                item { Input(editing, { draft = it }, R.string.preview_edit_note, problem = problem, lines = 12) }
                item { Muted(stringResource(R.string.preview_note_size, rememberFormat().bytes(editing.toByteArray().size.toLong()))) }
                item {
                    Actions {
                        EngineButton(Fn.SAVE_NOTE, R.string.action_save, kind = Kind.Primary, enabled = problem == null) {
                            vm.viewModelScope.launch {
                                // The draft is kept until the engine confirmed that it was stored.
                                if (vm.store.call(Command.SaveNote(target.entry.id, null, target.name, editing)).isSuccess) {
                                    draft = null
                                    round++
                                }
                            }
                        }
                        ActionButton(R.string.action_cancel, kind = Kind.Quiet) { draft = null }
                    }
                }
            }
        }
        text != null -> SelectionContainer {
            val markdown = target.name.endsWith(".md", ignoreCase = true)
            val blocks = remember(text) { if (markdown) Markdown.parse(text) else text.lines().chunked(40).map { Markdown.Code(it.joinToString("\n")) } }
            Page {
                if (target is PreviewTarget.Stored && Validate.note(text) == null) {
                    item { EngineButton(Fn.SAVE_NOTE, R.string.preview_edit_note, icon = R.drawable.ic_edit) { draft = text } }
                }
                items(blocks) { MarkdownBlock(it) }
            }
        }
        note.error != null -> Failure(note.error) { round++ }
        else -> Loading()
    }
}

@Composable
private fun styled(spans: List<Markdown.Span>): AnnotatedString {
    val look = TextLinkStyles(SpanStyle(color = MaterialTheme.colorScheme.primary, textDecoration = TextDecoration.Underline))
    return buildAnnotatedString {
        spans.forEach { span ->
            val style = SpanStyle(
                fontWeight = if (span.bold) FontWeight.Bold else null, fontStyle = if (span.italic) FontStyle.Italic else null,
                fontFamily = if (span.code) FontFamily.Monospace else null,
            )
            val link = span.link
            if (link == null) withStyle(style) { append(span.text) } else withLink(LinkAnnotation.Url(link, look)) { append(span.text) }
        }
    }
}

@Composable
fun MarkdownBlock(block: Markdown.Block) {
    val type = MaterialTheme.typography
    val muted = MaterialTheme.colorScheme.onSurfaceVariant
    when (block) {
        is Markdown.Heading -> Text(
            styled(block.text), Modifier.semantics { heading() }.padding(top = Space.s),
            style = when (block.level) {
                1 -> type.headlineSmall
                2 -> type.titleLarge
                else -> type.titleMedium
            },
        )
        is Markdown.Paragraph -> Text(styled(block.text), style = type.bodyLarge)
        is Markdown.Item -> Row(Modifier.padding(start = Space.l * block.depth), horizontalArrangement = Arrangement.spacedBy(Space.s)) {
            Text(block.marker, color = muted, style = type.bodyLarge)
            Text(styled(block.text), style = type.bodyLarge)
        }
        is Markdown.Quote -> Text(styled(block.text), Modifier.padding(start = Space.l), color = muted, style = type.bodyLarge)
        is Markdown.Code -> Surface(Modifier.fillMaxWidth(), MaterialTheme.shapes.small, MaterialTheme.colorScheme.surfaceContainer) {
            Text(block.text, Modifier.horizontalScroll(rememberScrollState()).padding(Space.m), fontFamily = FontFamily.Monospace, style = type.bodyMedium)
        }
        is Markdown.Row -> Row(horizontalArrangement = Arrangement.spacedBy(Space.m)) {
            block.cells.forEach { Text(styled(it), Modifier.weight(1f), style = type.bodyMedium) }
        }
        Markdown.Rule -> HorizontalDivider()
    }
}
