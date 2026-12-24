@file:OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)

package id.telrus.drive.ui

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.FlowRowScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.error
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import id.telrus.drive.R
import id.telrus.drive.core.ErrorCode
import id.telrus.drive.core.Format
import id.telrus.drive.core.Query
import id.telrus.drive.core.Slot
import id.telrus.drive.core.UiError
import id.telrus.drive.core.textRes
import id.telrus.drive.ui.theme.LocalReduceMotion
import id.telrus.drive.ui.theme.LocalStatusColors
import id.telrus.drive.ui.theme.Space
import id.telrus.drive.ui.theme.numbers
import kotlinx.coroutines.delay

@Composable
fun Glyph(@DrawableRes id: Int, description: String? = null, modifier: Modifier = Modifier, tint: Color = LocalContentColor.current) =
    Icon(painterResource(id), description, modifier, tint)

@Composable
fun rememberFormat(): Format {
    val resources = LocalResources.current
    return remember(resources) { Format(resources) }
}

/** Current time in seconds. Recomposes the caller once per second. */
@Composable
fun rememberNow(): Long {
    val clock = LocalVm.current.store.now
    return produceState(clock()) {
        while (true) {
            delay(1000)
            value = clock()
        }
    }.value
}

@Composable
fun GlyphButton(@DrawableRes id: Int, @StringRes label: Int, enabled: Boolean = true, tint: Color = LocalContentColor.current, onClick: () -> Unit) {
    IconButton(onClick, enabled = enabled) { Glyph(id, stringResource(label), tint = if (enabled) tint else LocalContentColor.current) }
}

enum class Kind { Primary, Plain, Quiet, Danger }

@Composable
fun ActionButton(
    @StringRes label: Int,
    modifier: Modifier = Modifier,
    kind: Kind = Kind.Plain,
    @DrawableRes icon: Int? = null,
    enabled: Boolean = true,
    onClick: () -> Unit,
) {
    val content: @Composable RowScope.() -> Unit = {
        if (icon != null) {
            Glyph(icon, modifier = Modifier.size(18.dp))
            Spacer(Modifier.size(Space.s))
        }
        Text(stringResource(label))
    }
    val sized = modifier.heightIn(min = 48.dp)
    when (kind) {
        Kind.Primary -> Button(onClick, shapes = ButtonDefaults.shapes(), modifier = sized, enabled = enabled, content = content)
        Kind.Plain -> OutlinedButton(onClick, shapes = ButtonDefaults.shapes(), modifier = sized, enabled = enabled, content = content)
        Kind.Quiet -> TextButton(onClick, shapes = ButtonDefaults.shapes(), modifier = sized, enabled = enabled, content = content)
        Kind.Danger -> Button(
            onClick, shapes = ButtonDefaults.shapes(), modifier = sized, enabled = enabled, content = content,
            colors = ButtonDefaults.buttonColors(containerColor = MaterialTheme.colorScheme.error, contentColor = MaterialTheme.colorScheme.onError),
        )
    }
}

/** Button for an engine function. It is disabled while the call runs or when this engine lacks the function. */
@Composable
fun EngineButton(
    function: String,
    @StringRes label: Int,
    modifier: Modifier = Modifier,
    kind: Kind = Kind.Plain,
    @DrawableRes icon: Int? = null,
    enabled: Boolean = true,
    onClick: () -> Unit,
) {
    val vm = LocalVm.current
    val state by vm.state.collectAsStateWithLifecycle()
    val provided = vm.store.provides(function)
    val missing = stringResource(R.string.engine_missing_short)
    ActionButton(
        label,
        if (provided) modifier else modifier.semantics { stateDescription = missing },
        kind, icon, enabled && provided && !state.isBusy(function), onClick,
    )
}

@Composable
fun EngineGlyph(function: String, @DrawableRes icon: Int, @StringRes label: Int, enabled: Boolean = true, onClick: () -> Unit) {
    val vm = LocalVm.current
    val state by vm.state.collectAsStateWithLifecycle()
    val provided = vm.store.provides(function)
    val missing = stringResource(R.string.engine_missing_short)
    IconButton(
        onClick,
        modifier = if (provided) Modifier else Modifier.semantics { stateDescription = missing },
        enabled = enabled && provided && !state.isBusy(function),
    ) { Glyph(icon, stringResource(label), tint = if (provided) LocalContentColor.current else MaterialTheme.colorScheme.onSurfaceVariant) }
}

/** Says why the controls around it are disabled. Shows nothing when the function exists. */
@Composable
fun MissingNote(function: String, modifier: Modifier = Modifier) {
    if (!LocalVm.current.store.provides(function)) {
        Muted(stringResource(R.string.engine_missing_body), modifier)
    }
}

@Composable
fun Muted(text: String, modifier: Modifier = Modifier) =
    Text(text, modifier, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)

@Composable
fun SectionTitle(@StringRes text: Int, modifier: Modifier = Modifier) = Text(
    stringResource(text),
    modifier.padding(top = Space.m, bottom = Space.xs).semantics { heading() },
    style = MaterialTheme.typography.titleMedium,
)

/** Icon and label, so color is never the only signal. */
@Composable
fun StatusLabel(@DrawableRes icon: Int, text: String, color: Color, modifier: Modifier = Modifier) = Row(
    modifier, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.xs),
) {
    Glyph(icon, modifier = Modifier.size(16.dp), tint = color)
    Text(text, color = color, style = MaterialTheme.typography.labelLarge)
}

@Composable
fun Panel(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) = Card(
    modifier.fillMaxWidth(),
    colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow),
    border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
) { Column(Modifier.padding(Space.l), verticalArrangement = Arrangement.spacedBy(Space.s), content = content) }

@Composable
fun Actions(modifier: Modifier = Modifier, content: @Composable FlowRowScope.() -> Unit) = FlowRow(
    modifier, horizontalArrangement = Arrangement.spacedBy(Space.s), verticalArrangement = Arrangement.spacedBy(Space.xs), content = content,
)

/** Name and value on one line, wrapping the value when it is long. */
@Composable
fun Fact(@StringRes name: Int, value: String, modifier: Modifier = Modifier) = Row(
    modifier.fillMaxWidth().padding(vertical = 6.dp).semantics(mergeDescendants = true) {}, horizontalArrangement = Arrangement.spacedBy(Space.l),
) {
    Text(stringResource(name), Modifier.weight(0.42f), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
    Text(value, Modifier.weight(0.58f), style = MaterialTheme.typography.bodyMedium.numbers())
}

@Composable
fun Loading(modifier: Modifier = Modifier) {
    val text = stringResource(R.string.state_loading)
    Box(modifier.fillMaxWidth().padding(Space.xxl).semantics { contentDescription = text }, contentAlignment = Alignment.Center) {
        // The shape morph is decoration, so it is replaced by text when motion is reduced.
        if (LocalReduceMotion.current) Muted(text) else LoadingIndicator()
    }
}

@Composable
fun Message(@DrawableRes icon: Int, title: String, body: String?, modifier: Modifier = Modifier, actions: @Composable () -> Unit = {}) = Column(
    modifier.fillMaxWidth().padding(horizontal = Space.xl, vertical = 48.dp), horizontalAlignment = Alignment.CenterHorizontally,
    verticalArrangement = Arrangement.spacedBy(Space.s),
) {
    Glyph(icon, modifier = Modifier.size(40.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
    Text(title, style = MaterialTheme.typography.titleLarge, textAlign = TextAlign.Center)
    if (body != null) {
        Text(
            body, Modifier.widthIn(max = 420.dp), color = MaterialTheme.colorScheme.onSurfaceVariant, textAlign = TextAlign.Center,
            style = MaterialTheme.typography.bodyMedium,
        )
    }
    Spacer(Modifier.size(Space.xs))
    actions()
}

/** Failure of a whole list. Never shown as an empty list. */
@Composable
fun Failure(error: UiError, onRetry: () -> Unit) {
    if (error.code == ErrorCode.NotImplemented) {
        Message(R.drawable.ic_info, stringResource(R.string.engine_missing_title), stringResource(R.string.engine_missing_body)) {
            error.function?.let {
                Text(
                    stringResource(R.string.engine_missing_detail, it), style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant, textAlign = TextAlign.Center,
                )
            }
        }
    } else {
        Message(R.drawable.ic_error, stringResource(error.textRes), error.retryAfter?.let { stringResource(R.string.state_cooldown, rememberFormat().duration(it)) }) {
            if (error.retryable) ActionButton(R.string.action_retry, icon = R.drawable.ic_refresh, onClick = onRetry)
        }
    }
}

@Composable
fun InlineError(error: UiError, modifier: Modifier = Modifier) = Row(
    modifier.semantics { liveRegion = LiveRegionMode.Polite }, horizontalArrangement = Arrangement.spacedBy(Space.s),
) {
    Glyph(R.drawable.ic_error, tint = MaterialTheme.colorScheme.error, modifier = Modifier.size(20.dp))
    Text(stringResource(error.textRes), color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium)
}

@Composable
private fun Banner(@DrawableRes icon: Int, text: String, container: Color, content: Color) = Surface(color = container, contentColor = content) {
    Row(
        Modifier.fillMaxWidth().padding(horizontal = Space.l, vertical = Space.s).semantics(mergeDescendants = true) {},
        horizontalArrangement = Arrangement.spacedBy(Space.s), verticalAlignment = Alignment.CenterVertically,
    ) {
        Glyph(icon, modifier = Modifier.size(18.dp))
        Text(text, style = MaterialTheme.typography.bodySmall)
    }
}

/** Frame of every screen: title, sample-data and offline banners, content. */
@Composable
fun Screen(
    title: String,
    onBack: (() -> Unit)? = null,
    actions: @Composable RowScope.() -> Unit = {},
    floating: @Composable () -> Unit = {},
    content: @Composable ColumnScope.() -> Unit,
) {
    val vm = LocalVm.current
    val state by vm.state.collectAsStateWithLifecycle()
    Scaffold(
        topBar = {
            TopAppBar(
                title = {
                    // Large system text makes long titles smaller before it cuts them.
                    val size = TextAutoSize.StepBased(minFontSize = 13.sp, maxFontSize = MaterialTheme.typography.titleLarge.fontSize)
                    Text(title, Modifier.semantics { heading() }, autoSize = size, maxLines = 1, overflow = TextOverflow.Ellipsis)
                },
                navigationIcon = { if (onBack != null) GlyphButton(R.drawable.ic_arrow_back, R.string.action_back, onClick = onBack) },
                actions = actions,
            )
        },
        floatingActionButton = floating,
    ) { inner ->
        Column(Modifier.fillMaxSize().padding(inner)) {
            if (vm.store.isPreview) {
                val colors = MaterialTheme.colorScheme
                Banner(R.drawable.ic_info, stringResource(R.string.preview_banner), colors.tertiaryContainer, colors.onTertiaryContainer)
            }
            if (!state.online) {
                val colors = MaterialTheme.colorScheme
                Banner(R.drawable.ic_wifi_off, stringResource(R.string.state_offline), colors.surfaceContainerHighest, colors.onSurface)
            }
            content()
        }
    }
}

/** Reads [query] when shown and picks the right state for it. */
@Composable
fun <T> ColumnScope.Loaded(query: Query<T>, content: @Composable ColumnScope.(T) -> Unit) {
    val vm = LocalVm.current
    val state by vm.state.collectAsStateWithLifecycle()
    LaunchedEffect(query) { vm.store.load(query) }
    SlotView(state[query], { vm.store.load(query) }, content)
}

@Composable
fun <T> ColumnScope.SlotView(slot: Slot<T>, onRetry: () -> Unit, content: @Composable ColumnScope.(T) -> Unit) {
    val data = slot.data
    val error = slot.error
    when {
        data != null -> {
            // Older data stays readable, but the failed reload is not hidden.
            if (error != null) InlineError(error, Modifier.padding(horizontal = Space.l, vertical = Space.s))
            content(data)
        }
        error != null -> Column(Modifier.verticalScroll(rememberScrollState())) { Failure(error, onRetry) }
        else -> Loading()
    }
}

/** Scrolling page of panels with a readable maximum width. */
@Composable
fun Page(content: LazyListScope.() -> Unit) = Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
    LazyColumn(
        Modifier.widthIn(max = 720.dp).fillMaxSize(), contentPadding = PaddingValues(start = Space.l, end = Space.l, top = Space.s, bottom = 96.dp),
        verticalArrangement = Arrangement.spacedBy(Space.m), content = content,
    )
}

@Composable
fun Confirm(
    title: String,
    body: String,
    @StringRes action: Int,
    function: String? = null,
    danger: Boolean = true,
    onDismiss: () -> Unit,
    onConfirm: () -> Unit,
) = AlertDialog(
    onDismissRequest = onDismiss,
    title = { Text(title) },
    text = { Text(body) },
    confirmButton = {
        val kind = if (danger) Kind.Danger else Kind.Primary
        val accept = {
            onDismiss()
            onConfirm()
        }
        if (function == null) ActionButton(action, kind = kind, onClick = accept) else EngineButton(function, action, kind = kind, onClick = accept)
    },
    dismissButton = { ActionButton(R.string.action_cancel, kind = Kind.Quiet, onClick = onDismiss) },
)

@Composable
fun Sheet(title: String, onDismiss: () -> Unit, content: @Composable ColumnScope.() -> Unit) = ModalBottomSheet(
    onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
) {
    Column(
        Modifier.verticalScroll(rememberScrollState()).padding(start = Space.xl, end = Space.xl, bottom = Space.xl).navigationBarsPadding(),
        verticalArrangement = Arrangement.spacedBy(Space.m),
    ) {
        Text(title, Modifier.semantics { heading() }, style = MaterialTheme.typography.titleLarge)
        content()
    }
}

/**
 * Text input with its check. The problem shows after the first edit, not on an untouched field.
 * [secret] hides the value behind a button that is labelled for screen readers.
 */
@Composable
fun Input(
    value: String,
    onChange: (String) -> Unit,
    @StringRes label: Int,
    modifier: Modifier = Modifier,
    @StringRes problem: Int? = null,
    @StringRes help: Int? = null,
    secret: Boolean = false,
    keyboard: KeyboardType = KeyboardType.Text,
    lines: Int = 1,
    onDone: (() -> Unit)? = null,
) {
    var touched by rememberSaveable { mutableStateOf(false) }
    var shown by remember { mutableStateOf(false) }
    val visible = problem.takeIf { touched && value.isNotEmpty() }
    val validationMessage = visible?.let { stringResource(it) }
    OutlinedTextField(
        value = value,
        onValueChange = {
            touched = true
            onChange(it)
        },
        modifier = modifier.fillMaxWidth().semantics {
            validationMessage?.let { error(it) }
        },
        label = { Text(stringResource(label)) },
        supportingText = (visible ?: help)?.let { { Text(stringResource(it)) } },
        isError = visible != null,
        singleLine = lines == 1,
        minLines = lines,
        maxLines = if (lines == 1) 1 else lines * 2,
        visualTransformation = if (secret && !shown) PasswordVisualTransformation() else VisualTransformation.None,
        keyboardOptions = KeyboardOptions(
            autoCorrectEnabled = if (secret) false else null,
            keyboardType = if (secret && keyboard == KeyboardType.Text) KeyboardType.Password else keyboard,
            imeAction = if (lines > 1) ImeAction.Default else if (onDone != null) ImeAction.Done else ImeAction.Next,
        ),
        keyboardActions = if (onDone != null) KeyboardActions(onDone = { onDone() }) else KeyboardActions.Default,
        trailingIcon = if (secret) {
            {
                GlyphButton(
                    if (shown) R.drawable.ic_visibility_off else R.drawable.ic_visibility,
                    if (shown) R.string.action_hide_secret else R.string.action_show_secret,
                ) { shown = !shown }
            }
        } else {
            null
        },
    )
}

@Composable
fun <T> Choice(options: List<Pair<T, String>>, selected: T, modifier: Modifier = Modifier, enabled: Boolean = true, onSelect: (T) -> Unit) = Actions(modifier) {
    options.forEach { (value, label) ->
        FilterChip(
            selected = value == selected, onClick = { onSelect(value) }, label = { Text(label) }, enabled = enabled,
            leadingIcon = if (value == selected) ({ Glyph(R.drawable.ic_check, modifier = Modifier.size(18.dp)) }) else null,
        )
    }
}

@Composable
fun Toggle(@StringRes title: Int, checked: Boolean, note: String? = null, enabled: Boolean = true, onChange: (Boolean) -> Unit) = Row(
    Modifier.fillMaxWidth().toggleable(checked, enabled = enabled, role = Role.Switch, onValueChange = onChange).heightIn(min = 48.dp),
    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.l),
) {
    Column(Modifier.weight(1f)) {
        Text(stringResource(title), style = MaterialTheme.typography.bodyLarge)
        if (note != null) Text(note, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
    }
    Switch(checked, onCheckedChange = null, enabled = enabled)
}

/** Slider that reports a value once, when the finger is lifted. [label] turns the value into text. */
@Suppress("DEPRECATION")
@Composable
fun Steps(value: Float, range: ClosedFloatingPointRange<Float>, steps: Int, label: @Composable (Float) -> String, enabled: Boolean = true, onChange: (Float) -> Unit) {
    var moving by remember(value) { mutableFloatStateOf(value) }
    val text = label(moving)
    Column {
        Text(text, style = MaterialTheme.typography.bodyLarge)
        Slider(
            moving, { moving = it }, Modifier.semantics { stateDescription = text }, enabled = enabled, valueRange = range, steps = steps,
            onValueChangeFinished = { onChange(moving) },
        )
    }
}

val success: Color @Composable get() = LocalStatusColors.current.success
val warning: Color @Composable get() = LocalStatusColors.current.warning
