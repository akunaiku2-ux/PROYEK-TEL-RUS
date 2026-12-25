package id.telrus.drive.ui.theme

import android.os.Build
import android.provider.Settings
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.snap
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialExpressiveTheme
import androidx.compose.material3.MotionScheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import id.telrus.drive.R
import id.telrus.drive.platform.Accent
import id.telrus.drive.platform.AppSettings
import id.telrus.drive.platform.ThemeMode

/** Status colors that Material does not define. */
data class StatusColors(val success: Color, val warning: Color)

val LocalStatusColors = staticCompositionLocalOf { StatusColors(Color(0xFF276B3C), Color(0xFF855200)) }
val LocalReduceMotion = staticCompositionLocalOf { false }

/** Spacing steps used by every screen. */
object Space {
    val xs = 4.dp
    val s = 8.dp
    val m = 12.dp
    val l = 16.dp
    val xl = 24.dp
    val xxl = 32.dp
}

private data class Tint(val main: Long, val onMain: Long, val soft: Long, val onSoft: Long)

private fun tint(accent: Accent, dark: Boolean) = when (accent) {
    Accent.Petrol -> if (dark) Tint(0xFF7CC9D2, 0xFF05262B, 0xFF17434A, 0xFFC4EBEF) else Tint(0xFF0E5A63, 0xFFFFFFFF, 0xFFD3E8EA, 0xFF0A4149)
    Accent.Rust -> if (dark) Tint(0xFFF0A583, 0xFF3A1505, 0xFF5A2C17, 0xFFFBDDCE) else Tint(0xFF9A4420, 0xFFFFFFFF, 0xFFF3DFD5, 0xFF6E2F14)
    Accent.Moss -> if (dark) Tint(0xFFB1CC8F, 0xFF1C2A0C, 0xFF36491F, 0xFFDCEAC7) else Tint(0xFF47632A, 0xFFFFFFFF, 0xFFE0E9D3, 0xFF33491D)
}

private val lightStatus = StatusColors(Color(0xFF276B3C), Color(0xFF855200))
private val darkStatus = StatusColors(Color(0xFF86D29B), Color(0xFFF0BE6C))

internal fun statusColors(dark: Boolean): StatusColors = if (dark) darkStatus else lightStatus

fun colorScheme(accent: Accent, dark: Boolean, black: Boolean): ColorScheme {
    val t = tint(accent, dark)
    val main = Color(t.main)
    val onMain = Color(t.onMain)
    val soft = Color(t.soft)
    val onSoft = Color(t.onSoft)
    if (!dark) {
        return lightColorScheme(
            primary = main, onPrimary = onMain, primaryContainer = soft, onPrimaryContainer = onSoft, inversePrimary = Color(tint(accent, true).main),
            secondary = Color(0xFF526165), onSecondary = Color.White, secondaryContainer = soft, onSecondaryContainer = onSoft,
            tertiary = Color(0xFF855200), onTertiary = Color.White, tertiaryContainer = Color(0xFFF6E6CD), onTertiaryContainer = Color(0xFF5A3700),
            error = Color(0xFFB3261E), onError = Color.White, errorContainer = Color(0xFFF9DEDC), onErrorContainer = Color(0xFF7A1712),
            background = Color(0xFFFBFCFC), onBackground = Color(0xFF172124), surface = Color(0xFFFBFCFC), onSurface = Color(0xFF172124),
            surfaceVariant = Color(0xFFE7ECED), onSurfaceVariant = Color(0xFF526165), surfaceTint = main,
            inverseSurface = Color(0xFF263134), inverseOnSurface = Color(0xFFF0F3F4), outline = Color(0xFF6F7D81), outlineVariant = Color(0xFFD5DCDE),
            surfaceBright = Color(0xFFFBFCFC), surfaceDim = Color(0xFFDDE3E4), surfaceContainerLowest = Color.White,
            surfaceContainerLow = Color(0xFFF4F6F7), surfaceContainer = Color(0xFFF0F3F4), surfaceContainerHigh = Color(0xFFEBEFF0),
            surfaceContainerHighest = Color(0xFFE7ECED),
        )
    }
    val base = darkColorScheme(
        primary = main, onPrimary = onMain, primaryContainer = soft, onPrimaryContainer = onSoft, inversePrimary = Color(tint(accent, false).main),
        secondary = Color(0xFFA3B1B5), onSecondary = Color(0xFF14191B), secondaryContainer = soft, onSecondaryContainer = onSoft,
        tertiary = Color(0xFFF0BE6C), onTertiary = Color(0xFF3B2600), tertiaryContainer = Color(0xFF4D370F), onTertiaryContainer = Color(0xFFF8DFB4),
        error = Color(0xFFFFB4AB), onError = Color(0xFF5C0A06), errorContainer = Color(0xFF5F1712), onErrorContainer = Color(0xFFFFDAD5),
        background = Color(0xFF14191B), onBackground = Color(0xFFE6ECED), surface = Color(0xFF14191B), onSurface = Color(0xFFE6ECED),
        surfaceVariant = Color(0xFF2B3538), onSurfaceVariant = Color(0xFFA3B1B5), surfaceTint = main,
        inverseSurface = Color(0xFFE6ECED), inverseOnSurface = Color(0xFF172124), outline = Color(0xFF82949A), outlineVariant = Color(0xFF323D40),
        surfaceBright = Color(0xFF353F42), surfaceDim = Color(0xFF14191B), surfaceContainerLowest = Color(0xFF0F1315),
        surfaceContainerLow = Color(0xFF1B2224), surfaceContainer = Color(0xFF1E2629), surfaceContainerHigh = Color(0xFF222A2D),
        surfaceContainerHighest = Color(0xFF2B3538),
    )
    return if (black) base.pureBlack() else base
}

/** Black background. Cards and bars stay a step lighter so they can be told apart. */
private fun ColorScheme.pureBlack() = copy(
    background = Color.Black, surface = Color.Black, surfaceDim = Color.Black, surfaceContainerLowest = Color.Black,
    surfaceContainerLow = Color(0xFF0D1011), surfaceContainer = Color(0xFF111517), surfaceContainerHigh = Color(0xFF161B1D),
    surfaceContainerHighest = Color(0xFF20272A), outlineVariant = Color(0xFF2A3336),
)

private val jakarta = FontFamily(
    Font(R.font.plus_jakarta_regular, FontWeight.Normal),
    Font(R.font.plus_jakarta_medium, FontWeight.Medium),
    Font(R.font.plus_jakarta_semibold, FontWeight.SemiBold),
    Font(R.font.plus_jakarta_bold, FontWeight.Bold),
)

internal val typography = Typography().run {
    fun TextStyle.own(weight: FontWeight? = null) = copy(
        fontFamily = jakarta,
        fontWeight = weight ?: fontWeight,
        fontFeatureSettings = "tnum",
    )
    copy(
        displayLarge = displayLarge.own(FontWeight.SemiBold), displayMedium = displayMedium.own(FontWeight.SemiBold),
        displaySmall = displaySmall.own(FontWeight.SemiBold), headlineLarge = headlineLarge.own(FontWeight.SemiBold),
        headlineMedium = headlineMedium.own(FontWeight.SemiBold), headlineSmall = headlineSmall.own(FontWeight.SemiBold),
        titleLarge = titleLarge.own(FontWeight.SemiBold), titleMedium = titleMedium.own(FontWeight.SemiBold), titleSmall = titleSmall.own(FontWeight.SemiBold),
        bodyLarge = bodyLarge.own(), bodyMedium = bodyMedium.own(), bodySmall = bodySmall.own(),
        labelLarge = labelLarge.own(FontWeight.Medium), labelMedium = labelMedium.own(FontWeight.Medium), labelSmall = labelSmall.own(FontWeight.Medium),
    )
}

/** Digits of equal width, so changing figures do not shift the text around them. */
fun TextStyle.numbers() = copy(fontFeatureSettings = "tnum")

private val shapes = Shapes(
    extraSmall = RoundedCornerShape(6.dp),
    small = RoundedCornerShape(8.dp),
    medium = RoundedCornerShape(12.dp),
    large = RoundedCornerShape(16.dp),
    extraLarge = RoundedCornerShape(24.dp),
)

/** Every transition jumps to its end state. */
private object StillMotion : MotionScheme {
    override fun <T> defaultSpatialSpec(): FiniteAnimationSpec<T> = snap()
    override fun <T> fastSpatialSpec(): FiniteAnimationSpec<T> = snap()
    override fun <T> slowSpatialSpec(): FiniteAnimationSpec<T> = snap()
    override fun <T> defaultEffectsSpec(): FiniteAnimationSpec<T> = snap()
    override fun <T> fastEffectsSpec(): FiniteAnimationSpec<T> = snap()
    override fun <T> slowEffectsSpec(): FiniteAnimationSpec<T> = snap()
}

@Composable
fun isDark(settings: AppSettings) = when (settings.theme) {
    ThemeMode.System -> isSystemInDarkTheme()
    ThemeMode.Light -> false
    ThemeMode.Dark, ThemeMode.Black -> true
}

@Composable
fun TelRusTheme(settings: AppSettings, content: @Composable () -> Unit) {
    val context = LocalContext.current
    val dark = isDark(settings)
    val black = settings.theme == ThemeMode.Black
    val scheme = remember(settings.accent, settings.dynamicColor, dark, black, context) {
        if (settings.dynamicColor && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            val wallpaper = if (dark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
            if (black) wallpaper.pureBlack() else wallpaper
        } else {
            colorScheme(settings.accent, dark, black)
        }
    }
    val systemStill = remember(context) { Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f }
    val still = settings.reduceMotion || systemStill
    CompositionLocalProvider(LocalStatusColors provides if (dark) darkStatus else lightStatus, LocalReduceMotion provides still) {
        MaterialExpressiveTheme(
            colorScheme = scheme,
            motionScheme = if (still) StillMotion else MotionScheme.standard(),
            shapes = shapes,
            typography = typography,
            content = content,
        )
    }
}
