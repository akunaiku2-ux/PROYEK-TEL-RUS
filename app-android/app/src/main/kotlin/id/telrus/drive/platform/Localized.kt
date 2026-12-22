package id.telrus.drive.platform

import android.content.Context
import android.content.res.Configuration
import java.util.Locale

/** Same context with resources in the chosen language. */
fun Context.localized(language: Language): Context {
    val tag = language.tag ?: return this
    return createConfigurationContext(Configuration().apply { setLocale(Locale.forLanguageTag(tag)) })
}
