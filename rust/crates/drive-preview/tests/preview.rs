//! Matriks uji §19 `drive-preview`: anti zip-bomb (rasio/entry/total/waktu),
//! path traversal, XML entity/DOCTYPE, tipe tak cocok, happy path DOCX/MD.

use std::io::Write;

use drive_preview::{
    DocKind, ExtractLimits, PreviewError, extract_preview, validate_entry_path, validate_xml,
};

/// Buat ZIP in-memory dari (nama, isi).
fn make_zip(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts: zip::write::SimpleFileOptions = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, data) in entries {
        w.start_file(*name, opts).expect("start");
        w.write_all(data).expect("tulis");
    }
    w.finish().expect("finish").into_inner()
}

/// DOCX sah → teks keluar.
#[test]
fn docx_happy_path() {
    let xml = br#"<?xml version="1.0"?><w:document xmlns:w="x"><w:p><w:r><w:t>Laporan Q4</w:t></w:r></w:p></w:document>"#;
    let zip = make_zip(&[("word/document.xml", xml.to_vec())]);
    let p = extract_preview(&zip, DocKind::Docx, ExtractLimits::default()).expect("preview");
    assert!(p.text.contains("Laporan Q4"), "teks: {:?}", p.text);
    assert_eq!(p.entries_scanned, 1);
    assert!(p.total_expanded > 0);
}

/// Markdown mentah tanpa ZIP.
#[test]
fn markdown_happy_path() {
    let md = b"# Judul\nIsi catatan.";
    let p = extract_preview(md, DocKind::Markdown, ExtractLimits::default()).expect("md");
    assert!(p.text.contains("Judul"));
}

/// Zip-bomb: 4 MiB nol terkompresi rapat → rasio meledak → DITOLAK.
#[test]
fn zip_bomb_rasio_ditolak() {
    let zeros = vec![0u8; 4 * 1024 * 1024];
    let zip = make_zip(&[("word/document.xml", zeros)]);
    let err = extract_preview(&zip, DocKind::Docx, ExtractLimits::default()).expect_err("bomb");
    assert!(
        matches!(
            err,
            PreviewError::CompressionRatio { .. } | PreviewError::TotalExpandedTooLarge(_)
        ),
        "{err:?}"
    );
}

/// Jumlah entry melebihi batas → ditolak.
#[test]
fn terlalu_banyak_entry() {
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    for i in 0..50 {
        entries.push((format!("dir/f{i}.xml"), vec![b'x'; 10]));
    }
    let refs: Vec<(&str, Vec<u8>)> = entries
        .iter()
        .map(|(n, d)| (n.as_str(), d.clone()))
        .collect();
    let zip = make_zip(&refs);
    let limits = ExtractLimits {
        max_entries: 10,
        ..ExtractLimits::default()
    };
    let err = extract_preview(&zip, DocKind::Docx, limits).expect_err("banyak");
    assert!(matches!(err, PreviewError::TooManyEntries(_)), "{err:?}");
}

/// Path traversal di entry ZIP ditolak sebelum dibaca.
#[test]
fn traversal_entry_ditolak() {
    let zip = make_zip(&[("../evil.xml", b"x".to_vec())]);
    let err = extract_preview(&zip, DocKind::Docx, ExtractLimits::default()).expect_err("evil");
    assert!(matches!(err, PreviewError::UnsafeEntryPath(_)), "{err:?}");
    // Guard unit juga menutup kasus lain.
    let l = ExtractLimits::default();
    assert!(validate_entry_path("..", &l).is_err());
    assert!(validate_entry_path("a/../../b", &l).is_err());
}

/// XML DOCTYPE/ENTITY (billion laughs) ditolak.
#[test]
fn xml_billion_laughs_ditolak() {
    let evil = b"<!DOCTYPE lolz [<!ENTITY lol \"lol\"><!ENTITY lol2 \"&lol;&lol;\"><!ENTITY lol3 \"&lol2;&lol2;\"><!ENTITY lol4 \"&lol3;&lol3;\">]><w:document>&lol4;</w:document>";
    let zip = make_zip(&[("word/document.xml", evil.to_vec())]);
    let err = extract_preview(&zip, DocKind::Docx, ExtractLimits::default()).expect_err("xxe");
    assert!(matches!(err, PreviewError::UnsafeXml(_)), "{err:?}");
    assert!(validate_xml(b"<!DOCTYPE x []>", &ExtractLimits::default()).is_err());
    assert!(validate_xml(b"<a>bersih</a>", &ExtractLimits::default()).is_ok());
}

/// Tipe tak cocok (EXE dilabeli docx) ditolak lewat magic.
#[test]
fn tipe_tak_cocok_ditolak() {
    let exe = b"MZ\x90\x00\x03\x00\x00\x00";
    let err = extract_preview(exe, DocKind::Docx, ExtractLimits::default()).expect_err("mz");
    assert!(matches!(err, PreviewError::TypeMismatch(_)), "{err:?}");
    // PNG dilabeli markdown → Text guard menolak biner.
    let png = [0x89u8, b'P', b'N', b'G', 0, 0, 0, 0];
    let err = extract_preview(&png, DocKind::Markdown, ExtractLimits::default()).expect_err("png");
    assert!(matches!(err, PreviewError::TypeMismatch(_)), "{err:?}");
}

/// Waktu ekstraksi: budget ketat menolak pekerjaan panjang.
#[test]
fn batas_waktu() {
    let limits = ExtractLimits {
        max_duration: std::time::Duration::from_nanos(1),
        ..ExtractLimits::default()
    };
    let zip = make_zip(&[("word/document.xml", vec![b'x'; 100])]);
    // Sleep kecil agar elapsed > 1ns.
    std::thread::sleep(std::time::Duration::from_millis(2));
    let err = extract_preview(&zip, DocKind::Docx, limits).expect_err("waktu");
    assert!(
        matches!(err, PreviewError::TimeBudgetExceeded(_)),
        "{err:?}"
    );
}

/// XLSX sharedStrings + ODF content.xml masuk daftar kandidat.
#[test]
fn kandidat_lintas_format() {
    let ss = br#"<?xml version="1.0"?><sst xmlns="x"><si><t>Angka</t></si></sst>"#;
    let zip = make_zip(&[("xl/sharedStrings.xml", ss.to_vec())]);
    let p = extract_preview(&zip, DocKind::Xlsx, ExtractLimits::default()).expect("xlsx");
    assert!(p.text.contains("Angka"), "{:?}", p.text);

    let content = br#"<office:document-content xmlns:office="x"><text:p>Isi lembar</text:p></office:document-content>"#;
    let zip = make_zip(&[("content.xml", content.to_vec())]);
    let p = extract_preview(&zip, DocKind::Odf, ExtractLimits::default()).expect("odf");
    assert!(p.text.contains("Isi lembar"), "{:?}", p.text);
}
