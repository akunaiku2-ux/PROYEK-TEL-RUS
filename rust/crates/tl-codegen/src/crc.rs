//! Normalisasi definisi TL dan CRC32 constructor (ADR 0002 §Keputusan 4).
//!
//! Aturan (divalidasi terhadap seluruh 2402 definisi ber-id di
//! `schemas/api.tl` + `schemas/mtproto.tl`):
//!
//! 1. `strip()` baris, buang `;` di akhir.
//! 2. Buang `#<hex-id>` **pertama** saja (id constructor).
//! 3. Buang token parameter bersyarat tanpa payload `nama:flagsN.M?true`
//!    beserta spasi sesudahnya.
//! 4. `:bytes`/`?bytes` → `:string`/`?string` (setara wire).
//! 5. `{` `}` `<` `>` → spasi tunggal.
//! 6. Runtuhkan spasi berulang menjadi satu (tanpa mengubah spasi lain).
//! 7. `%Name` → `name` (buang `%`, huruf pertama kecil).
//! 8. `strip()` hasil akhir; `crc32` (ISO-HDLC) atas hasilnya = id.

use crc32fast::hash;

/// Normalisasi satu baris definisi sesuai aturan ADR 0002.
pub fn normalize(line: &str) -> String {
    let mut s = line.trim().to_string();
    if let Some(stripped) = s.strip_suffix(';') {
        s = stripped.to_string();
    }
    if let Some(pos) = s.find('#') {
        let rest = &s[pos + 1..];
        let hex_len = rest
            .bytes()
            .take_while(|b| b.is_ascii_hexdigit())
            .count();
        if hex_len > 0 {
            s.replace_range(pos..pos + 1 + hex_len, "");
        }
    }
    s = remove_true_flags(&s);
    s = s.replace(":bytes", ":string").replace("?bytes", "?string");
    for ch in ['{', '}', '<', '>'] {
        s = s.replace(ch, " ");
    }
    s = collapse_spaces(&s);
    s = lowercase_after_percent(&s);
    s.trim().to_string()
}

/// CRC32 ISO-HDLC atas definisi ternormalisasi.
pub fn crc32_normalized(line: &str) -> u32 {
    hash(normalize(line).as_bytes())
}

/// Ambil id heksadesimal pertama dari baris (`None` bila tidak ada).
pub fn declared_id(line: &str) -> Option<u32> {
    let trimmed = line.trim();
    let pos = trimmed.find('#')?;
    let rest = &trimmed[pos + 1..];
    let hex_len = rest.bytes().take_while(|b| b.is_ascii_hexdigit()).count();
    if hex_len == 0 {
        return None;
    }
    u32::from_str_radix(&rest[..hex_len], 16).ok()
}

/// Buang token `nama:flagsN.M?true` (payloadless) + spasi sesudahnya.
fn remove_true_flags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if let Some(len) = true_flag_token_at(bytes, i) {
            while out.ends_with(' ') {
                out.pop();
            }
            i += len;
            if i < bytes.len() && bytes[i] == b' ' {
                i += 1;
            }
            out.push(' ');
            continue;
        }
        let ch_len = utf8_len(bytes[i]);
        out.push_str(&s[i..i + ch_len]);
        i += ch_len;
    }
    out
}

/// Panjang token `nama:flagsN.M?true` yang dimulai tepat di `i` (0 bila tidak).
fn true_flag_token_at(bytes: &[u8], i: usize) -> Option<usize> {
    // format: ident ':' 'flags' ('2')? '.' digits '?' 'true'
    let mut j = i;
    let name_start = j;
    while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
        j += 1;
    }
    if j == name_start || j >= bytes.len() || bytes[j] != b':' {
        return None;
    }
    j += 1;
    if !bytes[j..].starts_with(b"flags") {
        return None;
    }
    j += 5;
    while j < bytes.len() && bytes[j].is_ascii_digit() {
        j += 1;
    }
    if j >= bytes.len() || bytes[j] != b'.' {
        return None;
    }
    j += 1;
    let digits = j;
    while j < bytes.len() && bytes[j].is_ascii_digit() {
        j += 1;
    }
    if j == digits || !bytes[j..].starts_with(b"?true") {
        return None;
    }
    j += 4;
    if j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
        return None;
    }
    Some(j - i)
}

fn collapse_spaces(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = false;
    for ch in s.chars() {
        if ch == ' ' {
            if !prev_space {
                out.push(' ');
            }
            prev_space = true;
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out
}

fn lowercase_after_percent(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '%' {
            if let Some(&next) = chars.peek() {
                if next.is_ascii_alphabetic() {
                    out.push(next.to_ascii_lowercase());
                    chars.next();
                    continue;
                }
            }
            continue;
        }
        out.push(ch);
    }
    out
}

fn utf8_len(first: u8) -> usize {
    match first {
        0x00..=0x7f => 1,
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        _ => 4,
    }
}
