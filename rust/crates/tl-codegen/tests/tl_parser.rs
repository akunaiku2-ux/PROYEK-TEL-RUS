//! Parser TL nyata (`schemas/*.tl`) + kasus malformed (prompt §7.3).

use tl_codegen::MAX_TOTAL_BYTES;
use tl_codegen::ast::{Decl, DefKind, TypeExpr};
use tl_codegen::crc::declared_id;
use tl_codegen::parser::{extend, parse};
use tl_codegen::semantic::validate;

const API_TL: &str = include_str!("../../../../schemas/api.tl");
const MTPROTO_TL: &str = include_str!("../../../../schemas/mtproto.tl");

fn combined() -> tl_codegen::ast::Schema {
    let api = parse("schemas/api.tl", API_TL).expect("api.tl harus parse");
    let mtproto = parse("schemas/mtproto.tl", MTPROTO_TL).expect("mtproto.tl harus parse");
    let mut schema = api;
    extend(&mut schema, mtproto);
    schema
}

#[test]
fn api_tier_parses_with_crc_verified_ids() {
    let schema = parse("schemas/api.tl", API_TL).expect("api.tl harus parse");
    assert_eq!(schema.definitions.len(), 2356);
    // Setiap baris api.tl membawa id eksplisit dan lolos verifikasi CRC.
    assert!(schema.definitions.iter().all(|def| def.id.is_some()));
    validate(&schema).expect("api.tl harus lolos validasi semantik");
    let send = schema
        .definitions
        .iter()
        .find(|def| def.name == "messages.sendMessage")
        .expect("messages.sendMessage harus ada");
    assert_eq!(send.kind, DefKind::Function);
    assert_eq!(send.id, Some(0x545c_d15a));
}

#[test]
fn mtproto_tier_computes_absent_ids() {
    let schema = parse("schemas/mtproto.tl", MTPROTO_TL).expect("mtproto.tl harus parse");
    assert_eq!(schema.definitions.len(), 54);
    // Parser mengisi id hasil-hitung sebagai Some — kenali ketiadaan id
    // eksplisit dari baris sumbernya.
    let absent: Vec<&str> = schema
        .definitions
        .iter()
        .filter(|def| declared_id(&def.source_line).is_none())
        .map(|def| def.name.as_str())
        .collect();
    assert_eq!(
        absent,
        [
            "int", "long", "double", "string", "vector", "int128", "int256", "message"
        ]
    );
    let message = schema
        .definitions
        .iter()
        .find(|def| def.name == "message")
        .expect("container message harus ada");
    assert_eq!(message.id, Some(0x5bb8_e511));
    validate(&schema).expect("mtproto.tl harus lolos validasi semantik");
}

#[test]
fn combined_schema_validates_despite_cross_file_duplicates() {
    let schema = combined();
    assert_eq!(schema.definitions.len(), 2410);
    validate(&schema).expect("gabungan skema harus valid");
}

#[test]
fn sections_split_constructors_and_functions() {
    let schema = combined();
    let send = schema
        .definitions
        .iter()
        .find(|def| def.name == "messages.sendMessage")
        .unwrap();
    assert_eq!(send.kind, DefKind::Function);
    let peer = schema
        .definitions
        .iter()
        .find(|def| def.name == "inputPeerEmpty")
        .unwrap();
    assert_eq!(peer.kind, DefKind::Constructor);
}

#[test]
fn conditional_flags_flags2_and_declarations() {
    let schema = combined();
    let send = schema
        .definitions
        .iter()
        .find(|def| def.name == "messages.sendMessage")
        .unwrap();
    let reply_to = send
        .params
        .iter()
        .find(|param| param.name == "reply_to")
        .unwrap();
    assert!(matches!(
        reply_to.ty,
        TypeExpr::Conditional {
            ref flags,
            index: 0,
            ..
        } if flags == "flags"
    ));
    let message = schema
        .definitions
        .iter()
        .find(|def| def.name == "message" && def.span.line < 200)
        .unwrap();
    assert!(message.params.iter().any(|param| {
        matches!(
            param.ty,
            TypeExpr::Conditional {
                ref flags,
                ..
            } if flags == "flags2"
        )
    }));

    // Deklarasi khusus.
    let int128 = schema
        .definitions
        .iter()
        .find(|def| def.name == "int128")
        .unwrap();
    assert!(matches!(
        int128.decl,
        Some(Decl::FixedArray { count: 4, .. })
    ));
    let vector = schema
        .definitions
        .iter()
        .find(|def| def.name == "vector" && def.span.line < 10)
        .unwrap();
    assert!(matches!(vector.decl, Some(Decl::BareList(_))));
    assert_eq!(vector.box_params, ["t"]);
}

#[test]
fn generic_box_and_pure_types() {
    let schema = combined();
    let init = schema
        .definitions
        .iter()
        .find(|def| def.name == "initConnection")
        .unwrap();
    assert_eq!(init.box_params, ["X"]);
    assert!(init.params.iter().any(|param| matches!(
        &param.ty,
        TypeExpr::Pure(inner) if matches!(&**inner, TypeExpr::Named { name, .. } if name == "X")
    )));
    validate(&schema).expect("skema dengan !X harus valid");
}

#[test]
fn malformed_inputs_are_rejected() {
    // Token tidak dikenal.
    let err = parse("x.tl", "foo bar@").expect_err("harus ditolak");
    assert_eq!(err.line, 1);
    assert!(err.column > 0);

    // Kedalaman tipe meledak (DoS): `a<a<a<...int...>>>`.
    let deep = format!("foo ? x:{}int{} = X;", "a<".repeat(80), ">".repeat(80));
    let err = parse("x.tl", &deep).expect_err("harus ditolak");
    assert!(err.reason.contains("kedalaman"), "{err}");

    // Input raksasa melebihi batas byte.
    let huge = "a".repeat(MAX_TOTAL_BYTES + 1);
    let err = parse("x.tl", &huge).expect_err("harus ditolak");
    assert!(err.reason.contains("melebihi"), "{err}");

    // Id tidak valid (bukan heksadesimal).
    assert!(parse("x.tl", "ping#zzzz ping_id:long = Pong;").is_err());

    // Id tidak cocok dengan CRC sumber.
    let err = parse("x.tl", "ping#00000000 ping_id:long = Pong;").expect_err("harus ditolak");
    assert!(err.reason.contains("CRC32"), "{err}");

    // Nama ganda dalam satu berkas.
    let err = parse("x.tl", "foo ? = X;\nfoo ? = Y;").expect_err("harus ditolak");
    assert!(err.reason.contains("ganda"), "{err}");
}

#[test]
fn semantic_rejects_bad_flag_and_generic_references() {
    // Kondisi memakai bendera yang belum ada.
    let schema = parse("x.tl", "foo ? x:flags.0?int = X;").expect("parse ok");
    let err = validate(&schema).expect_err("harus ditolak");
    assert!(err.reason.contains("bendera"), "{err}");

    // `!X` tanpa deklarasi parameter tipe generik.
    let schema = parse("x.tl", "bar ? query:!X = X;").expect("parse ok");
    let err = validate(&schema).expect_err("harus ditolak");
    assert!(err.reason.contains("generik"), "{err}");
}

#[test]
fn parser_rejects_flag_index_out_of_range() {
    // Indeks flag di luar 32 bit ditolak saat parsing.
    let err = parse("x.tl", "foo ? f:# a:flags.32?int = X;").expect_err("harus ditolak");
    assert!(err.reason.contains("32"), "{err}");
}
