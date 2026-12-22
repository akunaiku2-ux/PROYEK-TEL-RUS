//! Vektor CRC32 id TL — aturan normalisasi (README §2, prompt §7.2).
//!
//! Semua angka di bawah diverifikasi silang dengan implementasi acuan
//! (zlib CRC-32/ISO-HDLC) pada berkas skema yang sama.

use tl_codegen::crc::crc32_normalized;

#[test]
fn declared_ids_reproduce_from_normalized_source() {
    // Baris ber-id eksplisit: normalisasi membuang id lalu CRC menghasilkan
    // id yang sama kembali.
    assert_eq!(
        crc32_normalized("ping#7abe77ec ping_id:long = Pong;"),
        0x7abe_77ec
    );
    assert_eq!(
        crc32_normalized("inputPeerEmpty#7f3b18ea = InputPeer;"),
        0x7f3b_18ea
    );
    assert_eq!(
        crc32_normalized("vector#1cb5c415 {t:Type} # [ t ] = Vector t;"),
        0x1cb5_c415
    );
    assert_eq!(crc32_normalized("boolFalse#bc799737 = Bool;"), 0xbc79_9737);
    assert_eq!(
        crc32_normalized(
            "messages.sendMessage#545cd15a flags:# peer:InputPeer \
             message:string random_id:long = Updates;"
        ),
        0x545c_d15a
    );
}

#[test]
fn absent_ids_computed_from_source() {
    // Definisi tanpa id memperoleh id CRC dari sumbernya.
    assert_eq!(crc32_normalized("int ? = Int;"), 0xa850_9bda);
    assert_eq!(crc32_normalized("long ? = Long;"), 0x2207_6cba);
    assert_eq!(crc32_normalized("int128 4*[ int ] = Int128;"), 0x84cc_f7b7);
    // Konsistensi penting: `vector` tanpa id (mtproto.tl) = `vector#1cb5c415`
    // ber-id (api.tl) — definisi identik lintas berkas.
    assert_eq!(
        crc32_normalized("vector {t:Type} # [ t ] = Vector t;"),
        0x1cb5_c415
    );
    assert_eq!(
        crc32_normalized("message msg_id:long seqno:int bytes:int body:Object = Message;"),
        0x5bb8_e511
    );
}

#[test]
fn normalization_rules() {
    // (1) id pertama dibuang; (2) `?true` pada flag dibuang.
    assert_eq!(
        crc32_normalized("f:# a:flags.0?true = X;"),
        crc32_normalized("f:# = X")
    );
    // (3) `bytes` → `string`.
    assert_eq!(
        crc32_normalized("a:bytes = X;"),
        crc32_normalized("a:string = X;")
    );
    assert_eq!(
        crc32_normalized("a:flags.0?bytes = X;"),
        crc32_normalized("a:flags.0?string = X;")
    );
    // (4) kurung/bracket menjadi spasi tunggal + runtun spasi dilipat.
    assert_eq!(
        crc32_normalized("a<int> = X;"),
        crc32_normalized("a int = X")
    );
    // (5) `%Name` → `name` huruf kecil.
    assert_eq!(crc32_normalized("%Message"), crc32_normalized("message"));
    // (6) spasi awal/akhir dan `;` akhir berpengaruh setelah trim.
    assert_eq!(
        crc32_normalized("   ping = Pong;   "),
        crc32_normalized("ping = Pong")
    );
}

#[test]
fn declared_id_mismatch_is_detectable() {
    assert_ne!(
        crc32_normalized("ping#00000000 ping_id:long = Pong;"),
        0x0000_0000
    );
}
