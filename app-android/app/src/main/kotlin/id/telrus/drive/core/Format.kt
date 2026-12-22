package id.telrus.drive.core

import android.content.res.Resources
import id.telrus.drive.R
import java.time.Instant
import java.time.LocalDateTime
import java.time.ZoneId
import java.util.Locale

/** Sizes, speeds, durations and dates in the language of [resources]. Sizes use 1024 steps. */
class Format(private val resources: Resources, private val zone: ZoneId = ZoneId.systemDefault()) {
    private val indonesian = isIndonesian(resources.configuration.locales[0])

    private fun decimal(value: Double) = String.format(Locale.ROOT, "%.1f", value).let { if (indonesian) it.replace('.', ',') else it }

    fun bytes(value: Long): String {
        var size = value.coerceAtLeast(0).toDouble()
        var unit = 0
        while (size >= 1024 && unit < UNITS.lastIndex) {
            size /= 1024
            unit++
        }
        // 1023.96 KB would print as "1024.0 KB".
        if (unit > 0 && unit < UNITS.lastIndex && size >= 1023.95) {
            size = 1.0
            unit++
        }
        return "${if (unit == 0) size.toLong().toString() else decimal(size)} ${UNITS[unit]}"
    }

    fun speed(perSecond: Long) = "${bytes(perSecond)}/${if (indonesian) "dtk" else "s"}"

    /** Never rounds up to 100 while data is still missing. */
    fun percent(fraction: Float): String {
        val tenths = kotlin.math.floor(fraction.coerceIn(0f, 1f).toDouble() * 1000 + 1e-4).toInt()
        return if (tenths % 10 == 0) "${tenths / 10}%" else "${decimal(tenths / 10.0)}%"
    }

    fun duration(seconds: Long): String {
        val h = seconds / 3600
        val m = seconds % 3600 / 60
        val s = seconds % 60
        return when {
            h > 0 -> resources.getString(R.string.time_hours_minutes, h.toString(), m.toString())
            m > 0 && s > 0 -> resources.getString(R.string.time_minutes_seconds, m.toString(), s.toString())
            m > 0 -> resources.getString(R.string.time_minutes, m.toString())
            else -> resources.getString(R.string.time_seconds, s.toString())
        }
    }

    private fun local(at: Long) = LocalDateTime.ofInstant(Instant.ofEpochSecond(at), zone)

    fun dateTime(at: Long): String = local(at).run {
        if (indonesian) {
            String.format(Locale.ROOT, "%02d/%02d/%d %02d.%02d", dayOfMonth, monthValue, year, hour, minute)
        } else {
            String.format(Locale.ROOT, "%d-%02d-%02d %02d:%02d", year, monthValue, dayOfMonth, hour, minute)
        }
    }

    fun clock(at: Long): String = local(at).run {
        String.format(Locale.ROOT, if (indonesian) "%02d.%02d" else "%02d:%02d", hour, minute)
    }

    /** Media position, for example 3:07 or 1:02:09. */
    fun position(ms: Long): String {
        val all = ms.coerceAtLeast(0) / 1000
        val tail = String.format(Locale.ROOT, if (all >= 3600) "%02d:%02d" else "%d:%02d", all % 3600 / 60, all % 60)
        return if (all >= 3600) "${all / 3600}:$tail" else tail
    }

    companion object {
        private val UNITS = listOf("B", "KB", "MB", "GB", "TB")

        /** Older Android versions still report the legacy code "in". */
        fun isIndonesian(locale: Locale) = locale.language == "id" || locale.language == "in"
    }
}
