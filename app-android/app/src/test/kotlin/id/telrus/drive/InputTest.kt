package id.telrus.drive

import id.telrus.drive.core.Entry
import id.telrus.drive.core.FileFilter
import id.telrus.drive.core.FileKind
import id.telrus.drive.core.Markdown
import id.telrus.drive.core.SortKey
import id.telrus.drive.core.TorrentChoice
import id.telrus.drive.core.Validate
import id.telrus.drive.core.arrange
import id.telrus.drive.platform.SafFdOpener
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class InputTest {
    @Test
    fun `download links must be public http addresses`() {
        for (good in listOf("https://example.org/a.iso", "http://example.org:8080/x?y=1#z", "https://[2001:db8::1]/a", "https://contoh.id")) {
            assertNull(good, Validate.downloadUrl(good))
        }
        val bad = mapOf(
            "" to R.string.invalid_required,
            "ftp://example.org/a" to R.string.invalid_url_scheme,
            "file:///sdcard/a" to R.string.invalid_url_scheme,
            "javascript:alert(1)" to R.string.invalid_url_scheme,
            "https://user:pw@example.org/" to R.string.invalid_url_credentials,
            "https:///a" to R.string.invalid_url_host,
            "https://example.org:99999/" to R.string.invalid_url_host,
            "https://exa mple.org/" to R.string.invalid_url_host,
            "http://localhost/a" to R.string.invalid_url_loopback,
            "http://127.0.0.1:80/a" to R.string.invalid_url_loopback,
            "http://127.1/a" to R.string.invalid_url_loopback,
            "http://[::1]/a" to R.string.invalid_url_loopback,
        )
        bad.forEach { (url, message) -> assertEquals(url, message, Validate.downloadUrl(url)) }
    }

    @Test
    fun `only loopback stream links with a token are playable`() {
        assertTrue(Validate.isStreamUrl("http://127.0.0.1:41234/stream/abc123"))
        for (bad in listOf(
            "http://127.0.0.1:41234/", "http://127.0.0.1/stream/x", "https://127.0.0.1:41234/x", "http://localhost:41234/x", "http://127.0.0.1:0/x",
            "http://127.0.0.1:70000/x", "http://127.0.0.1.evil.example:80/x", "http://127.0.0.1:80@evil.example/x", "http://example.org:80/x",
            "http://127.0.0.1:80/a b", "file:///data/x", " http://127.0.0.1:80/x",
        )) {
            assertFalse(bad, Validate.isStreamUrl(bad))
        }
    }

    @Test
    fun `magnet links need a known hash`() {
        val hash = "a".repeat(40)
        assertNull(Validate.magnet("magnet:?xt=urn:btih:$hash&dn=x"))
        assertNull(Validate.magnet("magnet:?dn=x&xt=urn:btmh:1220${"b".repeat(64)}"))
        assertNotNull(Validate.magnet("magnet:?xt=urn:btih:short"))
        assertNotNull(Validate.magnet("magnet:?dn=$hash"))
        assertNotNull(Validate.magnet("https://example.org/?xt=urn:btih:$hash"))
    }

    @Test
    fun `phone, code, name and passphrase limits`() {
        assertEquals("+628123456789", Validate.phoneNumber("+62 812-345-6789"))
        assertNull(Validate.phoneNumber("0812345678"))
        assertNull(Validate.code("12345"))
        assertNotNull(Validate.code("1234"))
        assertNotNull(Validate.itemName("a/b"))
        assertNotNull(Validate.itemName("a..b"))
        assertNotNull(Validate.itemName("x".repeat(256)))
        assertNull(Validate.itemName("laporan akhir.pdf"))
        assertEquals(R.string.invalid_passphrase_length, Validate.passphrase("short", "short"))
        assertEquals(R.string.invalid_passphrase_match, Validate.passphrase("long enough phrase", "long enough phrasE"))
        assertNull(Validate.passphrase("long enough phrase", "long enough phrase"))
    }

    @Test
    fun `exclusions stay inside the backup folder`() {
        assertNull(Validate.exclusions("*.tmp\n.cache/**\n"))
        for (bad in listOf("../x", "/etc", "C:\\x", "[abc", "{a,b")) assertNotNull(bad, Validate.exclusions(bad))
    }

    @Test
    fun `note limit counts bytes`() {
        assertNull(Validate.note("a".repeat(Validate.NOTE_MAX)))
        assertNotNull(Validate.note("é".repeat(Validate.NOTE_MAX / 2 + 1)))
    }

    @Test
    fun `torrent selection keeps sizes in step and refuses nothing`() {
        val all = TorrentChoice(listOf(10, 20, 30))
        assertEquals(60, all.selected)
        val some = all.toggle(1)
        assertEquals(40, some.selected)
        assertEquals(setOf(0, 2), some.chosen)
        assertTrue(some.valid)
        assertFalse(all.all(false).valid)
        assertEquals(all, some.toggle(1))
    }

    @Test
    fun `folders stay first in both directions`() {
        fun entry(name: String, kind: FileKind, size: Long) = Entry(name, name, "/$name", kind, "", size, size)
        val list = listOf(entry("b", FileKind.Image, 1), entry("Z", FileKind.Folder, 0), entry("A", FileKind.Video, 9), entry("c", FileKind.Folder, 0))
        assertEquals(listOf("c", "Z", "A", "b"), arrange(list, FileFilter.All, SortKey.Name, false).map { it.name })
        assertEquals(listOf("Z", "c", "b", "A"), arrange(list, FileFilter.All, SortKey.Name, true).map { it.name })
        assertEquals(listOf("A"), arrange(list, FileFilter.Videos, SortKey.Size, true).map { it.name })
    }

    @Test
    fun `provider names lose their path`() {
        assertEquals("c.txt", SafFdOpener.safeName("/a/b/c.txt"))
        assertEquals("c.txt", SafFdOpener.safeName("a\\c.txt"))
        assertEquals("_", SafFdOpener.safeName("../.."))
        assertEquals("file", SafFdOpener.safeName(" \n"))
    }

    @Test
    fun `markdown keeps unsafe content as text`() {
        val blocks = Markdown.parse("# Title\n\nA **bold** [site](https://example.org) [bad](javascript:x)\n<script>x</script>\n\n- one\n  more\n\n```\n**raw**\n")
        assertEquals("Title", (blocks[0] as Markdown.Heading).text.single().text)
        val spans = (blocks[1] as Markdown.Paragraph).text
        assertTrue(spans.any { it.bold && it.text == "bold" })
        assertEquals(listOf("https://example.org"), spans.mapNotNull { it.link })
        assertTrue(spans.any { "<script>" in it.text })
        assertEquals("one more", (blocks[2] as Markdown.Item).text.joinToString("") { it.text })
        assertEquals("**raw**\n", (blocks[3] as Markdown.Code).text)
    }
}
