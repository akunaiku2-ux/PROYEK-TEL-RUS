package id.telrus.drive.core

/** Small Markdown reader for notes. HTML, images and scripts stay plain text and are never run or loaded. */
object Markdown {
    sealed interface Block
    data class Heading(val level: Int, val text: List<Span>) : Block
    data class Paragraph(val text: List<Span>) : Block
    data class Item(val marker: String, val depth: Int, val text: List<Span>) : Block
    data class Quote(val text: List<Span>) : Block
    data class Code(val text: String) : Block
    data class Row(val cells: List<List<Span>>) : Block
    data object Rule : Block

    data class Span(val text: String, val bold: Boolean = false, val italic: Boolean = false, val code: Boolean = false, val link: String? = null)

    private val heading = Regex("(#{1,6}) +(.*?)( +#+)?")
    private val item = Regex("( *)([-*+]|[0-9]{1,9}[.)]) +(.*)")
    private val rule = Regex(" *([-*_])( *\\1){2,} *")
    private val divider = Regex("[|: -]*-[|: -]*")
    private val inline = Regex("`([^`]+)`|\\*\\*(.+?)\\*\\*|(?<!\\w)\\*([^*\\s][^*]*)\\*|(?<!\\w)_([^_\\s][^_]*)_(?!\\w)|\\[([^\\]]+)\\]\\(([^()\\s]+)\\)")

    fun parse(source: String): List<Block> {
        val blocks = mutableListOf<Block>()
        val paragraph = mutableListOf<String>()
        fun flush() {
            if (paragraph.isNotEmpty()) blocks += Paragraph(spans(paragraph.joinToString(" ")))
            paragraph.clear()
        }

        var code: MutableList<String>? = null
        for (raw in source.lineSequence()) {
            val line = raw.trimEnd()
            val open = code
            if (open != null) {
                if (line.trimStart().startsWith("```")) {
                    blocks += Code(open.joinToString("\n"))
                    code = null
                } else {
                    open += raw
                }
                continue
            }
            val head = heading.matchEntire(line)
            val entry = item.matchEntire(line)
            val last = blocks.lastOrNull()
            when {
                line.trimStart().startsWith("```") -> {
                    flush()
                    code = mutableListOf()
                }
                line.isBlank() -> flush()
                head != null -> {
                    flush()
                    blocks += Heading(head.groupValues[1].length, spans(head.groupValues[2].trim()))
                }
                rule.matches(line) -> {
                    flush()
                    blocks += Rule
                }
                entry != null -> {
                    flush()
                    val (space, mark, text) = entry.destructured
                    blocks += Item(if (mark.first().isDigit()) mark else "\u2022", (space.length / 2).coerceAtMost(4), spans(text))
                }
                line.startsWith(">") -> {
                    flush()
                    blocks += Quote(spans(line.trimStart('>', ' ')))
                }
                line.startsWith("|") -> {
                    flush()
                    if (!divider.matches(line)) blocks += Row(line.trim('|').split('|').map { spans(it.trim()) })
                }
                // Indented text continues the list item above it.
                line.startsWith("  ") && paragraph.isEmpty() && last is Item ->
                    blocks[blocks.lastIndex] = last.copy(text = last.text + spans(" " + line.trim()))
                else -> paragraph += line.trim()
            }
        }
        flush()
        // A fence that was never closed still shows its text.
        code?.let { blocks += Code(it.joinToString("\n")) }
        return blocks
    }

    private fun spans(text: String): List<Span> {
        val found = mutableListOf<Span>()
        var at = 0
        for (match in inline.findAll(text)) {
            if (match.range.first > at) found += Span(text.substring(at, match.range.first))
            val (code, bold, star, underscore, label, target) = match.destructured
            found += when {
                code.isNotEmpty() -> Span(code, code = true)
                bold.isNotEmpty() -> Span(bold, bold = true)
                star.isNotEmpty() -> Span(star, italic = true)
                underscore.isNotEmpty() -> Span(underscore, italic = true)
                // Other schemes could start apps or scripts, so only their text is kept.
                else -> Span(label, link = target.takeIf { Validate.downloadUrl(it) == null })
            }
            at = match.range.last + 1
        }
        if (at < text.length) found += Span(text.substring(at))
        return found
    }
}
