package id.telrus.drive.platform

import androidx.annotation.StringRes
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.emptyPreferences
import androidx.datastore.preferences.core.intPreferencesKey
import androidx.datastore.preferences.core.stringPreferencesKey
import id.telrus.drive.R
import java.io.IOException
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.catch
import kotlinx.coroutines.flow.map

enum class ThemeMode(@param:StringRes val label: Int) {
    System(R.string.theme_system),
    Light(R.string.theme_light),
    Dark(R.string.theme_dark),
    Black(R.string.theme_amoled),
}

enum class Accent(@param:StringRes val label: Int) {
    Petrol(R.string.palette_petrol),
    Rust(R.string.palette_rust),
    Moss(R.string.palette_moss),
}

enum class Language(@param:StringRes val label: Int, val tag: String?) {
    System(R.string.language_system, null),
    English(R.string.language_en, "en"),
    Indonesian(R.string.language_id, "id"),
}

/** Preferences of the app itself. Engine settings and secrets are not kept here. */
data class AppSettings(
    val theme: ThemeMode = ThemeMode.System,
    val dynamicColor: Boolean = false,
    val accent: Accent = Accent.Petrol,
    val language: Language = Language.System,
    val reduceMotion: Boolean = false,
    val appLock: Boolean = false,
    val secureScreen: Boolean = false,
    val grid: Boolean = false,
    val welcomed: Boolean = false,
    val backupWifiOnly: Boolean = true,
    val backupChargingOnly: Boolean = false,
    val backupMinBattery: Int = 20,
)

class SettingsStore(private val store: DataStore<Preferences>) {
    /** An unreadable file falls back to defaults instead of stopping the app. */
    val settings: Flow<AppSettings> = store.data
        .catch { if (it is IOException) emit(emptyPreferences()) else throw it }
        .map(::read)

    suspend fun update(change: (AppSettings) -> AppSettings) {
        store.edit { prefs ->
            val new = change(read(prefs))
            prefs[THEME] = new.theme.name
            prefs[DYNAMIC] = new.dynamicColor
            prefs[ACCENT] = new.accent.name
            prefs[LANGUAGE] = new.language.name
            prefs[MOTION] = new.reduceMotion
            prefs[LOCK] = new.appLock
            prefs[SECURE] = new.secureScreen
            prefs[GRID] = new.grid
            prefs[WELCOMED] = new.welcomed
            prefs[WIFI] = new.backupWifiOnly
            prefs[CHARGING] = new.backupChargingOnly
            prefs[BATTERY] = new.backupMinBattery.coerceIn(0, 90)
        }
    }

    private fun read(prefs: Preferences) = AppSettings().let { d ->
        AppSettings(
            theme = named(prefs[THEME], d.theme),
            dynamicColor = prefs[DYNAMIC] ?: d.dynamicColor,
            accent = named(prefs[ACCENT], d.accent),
            language = named(prefs[LANGUAGE], d.language),
            reduceMotion = prefs[MOTION] ?: d.reduceMotion,
            appLock = prefs[LOCK] ?: d.appLock,
            secureScreen = prefs[SECURE] ?: d.secureScreen,
            grid = prefs[GRID] ?: d.grid,
            welcomed = prefs[WELCOMED] ?: d.welcomed,
            backupWifiOnly = prefs[WIFI] ?: d.backupWifiOnly,
            backupChargingOnly = prefs[CHARGING] ?: d.backupChargingOnly,
            backupMinBattery = prefs[BATTERY] ?: d.backupMinBattery,
        )
    }

    private inline fun <reified E : Enum<E>> named(value: String?, default: E): E = enumValues<E>().firstOrNull { it.name == value } ?: default

    private companion object {
        val THEME = stringPreferencesKey("theme")
        val DYNAMIC = booleanPreferencesKey("dynamic")
        val ACCENT = stringPreferencesKey("accent")
        val LANGUAGE = stringPreferencesKey("language")
        val MOTION = booleanPreferencesKey("reduce_motion")
        val LOCK = booleanPreferencesKey("app_lock")
        val SECURE = booleanPreferencesKey("secure_screen")
        val GRID = booleanPreferencesKey("grid")
        val WELCOMED = booleanPreferencesKey("welcomed")
        val WIFI = booleanPreferencesKey("backup_wifi")
        val CHARGING = booleanPreferencesKey("backup_charging")
        val BATTERY = intPreferencesKey("backup_battery")
    }
}
