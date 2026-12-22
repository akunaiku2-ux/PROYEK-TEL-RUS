//! Generator deterministik + subset reachability engine (prompt §7.5).

use tl_codegen::ast::Schema;
use tl_codegen::generator::{engine_roots, generate};
use tl_codegen::parser::{extend, parse};
use tl_codegen::semantic::validate;

const API_TL: &str = include_str!("../../../../schemas/api.tl");
const MTPROTO_TL: &str = include_str!("../../../../schemas/mtproto.tl");

fn combined() -> Schema {
    let api = parse("schemas/api.tl", API_TL).expect("api.tl harus parse");
    let mtproto = parse("schemas/mtproto.tl", MTPROTO_TL).expect("mtproto.tl harus parse");
    let mut schema = api;
    extend(&mut schema, mtproto);
    validate(&schema).expect("skema harus valid");
    schema
}

#[test]
fn generation_is_deterministic() {
    let schema = combined();
    let first = generate(&schema, engine_roots());
    let second = generate(&schema, engine_roots());
    assert_eq!(first, second, "dua run harus identik");
    assert!(
        first.starts_with("// @generated oleh tl-codegen"),
        "harus ada penanda @generated"
    );
    assert!(
        first.contains(&format!("TL_LAYER = {}.", tl_codegen::TL_LAYER)),
        "harus mencantumkan layer"
    );
}

#[test]
fn subset_contains_handshake_and_root_constructors() {
    let schema = combined();
    let code = generate(&schema, engine_roots());
    // Constructor handshake.
    assert!(code.contains("pub struct ResPQ {"), "ResPQ harus ada");
    assert!(
        code.contains("pub nonce: Vec<u8>"),
        "int128 harus dipetakan ke Vec<u8>"
    );
    assert!(code.contains("pub struct DhGenOk {"), "dh_gen_ok harus ada");
    // `ping` adalah constructor mtproto (bukan function) → struct + id di doc.
    assert!(code.contains("pub struct Ping {"), "ping harus tergenerasi");
    assert!(code.contains("`ping#7abe77ec`"), "id ping tercantum");
    assert!(
        code.contains("pub const MESSAGES_SEND_MESSAGE: u32 = 0x545cd15a;"),
        "messages.sendMessage harus tergenerasi"
    );
    assert!(
        code.contains("pub const HELP_GET_CONFIG: u32 = 0xc4f9186b;"),
        "help.getConfig harus tergenerasi"
    );
    // initConnection/invokeWithLayer adalah function bertipe generik.
    assert!(
        code.contains("pub const INIT_CONNECTION: u32 = 0xc1cd5ea9;"),
        "initConnection harus tergenerasi sebagai const"
    );
    // Constructor generik tidak menjadi struct.
    assert!(!code.contains("pub struct Vector "), "vector dilewati");
    assert!(!code.contains("pub struct Int128"), "int128 dilewati");
}

#[test]
fn subset_is_bounded_and_skips_unrelated_definitions() {
    let schema = combined();
    let code = generate(&schema, engine_roots());
    // Sanity: subset jauh lebih kecil dari seluruh layer225.
    assert!(code.len() > 10_000, "subset terlalu kecil");
    assert!(code.len() < 2_000_000, "subset harus terbatas");
    // Fungsi yang bukan bagian dari closure akar tidak ikut.
    assert!(
        !code.contains("MESSAGES_CHECK_QUICK_REPLY_SHORTCUT"),
        "fungsi di luar closure akar tidak boleh ada"
    );
}

#[test]
fn alias_and_wildcard_roots_resolve() {
    let schema = combined();
    // `p_q_inner_data` dipetakan ke `p_q_inner_data_dc` (ADR 0002).
    assert!(
        schema
            .definitions
            .iter()
            .any(|def| def.name == "p_q_inner_data_dc")
    );
    let code = generate(&schema, &["p_q_inner_data"]);
    assert!(
        code.contains("pub struct PQInnerDataDc {"),
        "alias harus menghasilkan konstruktor tujuan"
    );
    // Wildcard `documentAttribute*` menghasilkan turunannya.
    let code = generate(&schema, &["documentAttribute*"]);
    assert!(
        code.contains("pub struct DocumentAttributeFilename {"),
        "wildcard harus cocok sebagai prefiks"
    );
    // Pemetaan kanal: channels.editAbout → messages.editChatAbout.
    let code = generate(&schema, &["channels.editAbout"]);
    assert!(
        code.contains("MESSAGES_EDIT_CHAT_ABOUT"),
        "alias kanal harus dipetakan"
    );
}
