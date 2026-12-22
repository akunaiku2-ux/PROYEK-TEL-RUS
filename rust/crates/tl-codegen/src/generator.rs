//! Generator kode Rust deterministik dari AST (Master Prompt §7.5).
//!
//! Urutan output mengikuti urutan sumber skema (tanpa HashMap) sehingga
//! hasil dapat direproduksi dari `schemas/*.tl` + versi generator.

use crate::ast::{DefKind, Definition, Param, Schema, TypeExpr};

/// Akar subset engine (Master Prompt §7 tree-shaking + pemetaan ADR 0002).
///
/// Nama yang tidak ada di skema dipetakan ke padanan resminya; pola
/// berakhiran `*` (mis. `documentAttribute*`) cocok sebagai prefiks.
pub fn engine_roots() -> &'static [&'static str] {
    &[
        // MTProto core (schemas/mtproto.tl)
        "req_pq_multi",
        "resPQ",
        "p_q_inner_data",
        "p_q_inner_data_dc",
        "req_DH_params",
        "server_DH_params_ok",
        "server_DH_inner_data",
        "set_client_DH_params",
        "client_DH_inner_data",
        "dh_gen_ok",
        "dh_gen_retry",
        "dh_gen_fail",
        "ping",
        "ping_delay_disconnect",
        "pong",
        "msgs_ack",
        "bad_msg_notification",
        "bad_server_salt",
        "msg_container",
        "gzip_packed",
        "rpc_result",
        "rpc_error",
        "new_session_created",
        "destroy_session",
        "rpc_drop_answer",
        // System/Init
        "invokeWithLayer",
        "initConnection",
        "help.getConfig",
        "help.getNearestDc",
        // Auth/Account
        "auth.sendCode",
        "auth.signIn",
        "auth.resendCode",
        "auth.cancelCode",
        "auth.checkPassword",
        "auth.exportLoginToken",
        "auth.importLoginToken",
        "auth.acceptLoginToken",
        "auth.importBotAuthorization",
        "auth.exportAuthorization",
        "auth.importAuthorization",
        "auth.logOut",
        "account.getPassword",
        // Users/Peers/Dialogs/Channels/Admin (dengan pemetaan ADR 0002)
        "users.getFullUser",
        "users.getUsers",
        "contacts.resolveUsername",
        "messages.getDialogs",
        "channels.createChannel",
        "channels.editTitle",
        "messages.editChatAbout",
        "channels.deleteChannel",
        "channels.getChannels",
        "channels.getFullChannel",
        "channels.getParticipants",
        "channels.getParticipant",
        "channels.editAdmin",
        "channels.inviteToChannel",
        "channels.leaveChannel",
        "chatAdminRights",
        "channelParticipantsBots",
        "channelParticipantsAdmins",
        // Messages/Media/Files/Updates
        "messages.getHistory",
        "messages.getMessages",
        "messages.search",
        "messages.sendMessage",
        "messages.sendMedia",
        "messages.editMessage",
        "messages.deleteMessages",
        "messages.forwardMessages",
        "messages.uploadMedia",
        "channels.getMessages",
        "channels.deleteMessages",
        "inputMediaUploadedDocument",
        "inputMediaDocument",
        "inputFileBig",
        "inputFile",
        "inputDocument",
        "inputDocumentFileLocation",
        "documentAttribute*",
        "upload.saveBigFilePart",
        "upload.saveFilePart",
        "upload.getFile",
        "upload.getFileHashes",
        "upload.file",
        "upload.fileCdnRedirect",
        "updates.getState",
        "updates.getDifference",
        "updates.getChannelDifference",
    ]
}

/// Hasil subset: definisi terjangkau dalam urutan sumber.
pub fn subset<'a>(schema: &'a Schema, roots: &[&str]) -> Vec<&'a Definition> {
    let mut type_reached: Vec<String> = Vec::new();
    let mut def_reached: Vec<bool> = vec![false; schema.definitions.len()];
    let mut queue: Vec<String> = Vec::new();
    for root in roots {
        queue.push(resolve_alias(root).to_string());
    }
    while let Some(name) = queue.pop() {
        if type_reached.contains(&name) {
            continue;
        }
        type_reached.push(name.clone());
        for (index, def) in schema.definitions.iter().enumerate() {
            let matches_name = def.name == name
                || (name.ends_with('*') && def.name.starts_with(&name[..name.len() - 1]));
            if matches_name {
                def_reached[index] = true;
                collect_types(&def.params, &mut queue);
                collect_type(&def.result, &mut queue);
            } else if def.kind == DefKind::Constructor && type_matches(&def.result, &name) {
                // Function hanya tereksekusi lewat nama akar (tree-shaking);
                // constructor tereksekusi juga lewat tipe hasilnya.
                def_reached[index] = true;
                collect_types(&def.params, &mut queue);
            }
        }
    }
    schema
        .definitions
        .iter()
        .zip(def_reached.iter())
        .filter(|(_, reached)| **reached)
        .map(|(def, _)| def)
        .collect()
}

/// Hasilkan kode Rust untuk subset dari akar yang diberikan.
pub fn generate(schema: &Schema, roots: &[&str]) -> String {
    let chosen = subset(schema, roots);
    let mut out = String::new();
    out.push_str("// @generated oleh tl-codegen — JANGAN EDIT.\n");
    out.push_str(&format!(
        "// Reproduksi: skema {} + TL_LAYER = {}.\n",
        schema.file,
        crate::TL_LAYER
    ));
    let mut emitted: std::collections::HashSet<String> = std::collections::HashSet::new();
    for def in &chosen {
        emit_definition(&mut out, def, &mut emitted);
    }
    out
}

fn emit_definition(
    out: &mut String,
    def: &Definition,
    emitted: &mut std::collections::HashSet<String>,
) {
    match def.kind {
        DefKind::Function => {
            let const_name = const_name(&def.name);
            out.push_str(&format!("/// `{}` — id function.\n", def.name));
            out.push_str(&format!(
                "pub const {const_name}: u32 = {:#010x};\n\n",
                def.id.unwrap_or_default()
            ));
        }
        DefKind::Constructor => {
            if !def.box_params.is_empty() || def.decl.is_some() {
                // Constructor generik (`vector`, `int128`, ...) tidak
                // digenerikkan sebagai struct pada subset engine.
                return;
            }
            let struct_name = struct_name(&def.name);
            if !emitted.insert(struct_name.clone()) {
                // Nama struct sama antar-berkas (`message`): berkas pertama
                // (urutan skema) menang.
                return;
            }
            let id_note = match def.id {
                Some(id) => format!(" (`#{id:08x}`)"),
                None => String::new(),
            };
            out.push_str(&format!("/// `{}`{id_note}.\n", def.name));
            out.push_str("#[derive(Debug, Clone, PartialEq)]\n");
            out.push_str(&format!("pub struct {struct_name} {{\n"));
            for param in &def.params {
                let field = field_name(&param.name);
                let ty = rust_type(&param.ty);
                out.push_str(&format!("    pub {field}: {ty},\n"));
            }
            out.push_str("}\n\n");
        }
    }
}

fn rust_type(ty: &TypeExpr) -> String {
    match ty {
        TypeExpr::Flag => "u32".to_string(),
        TypeExpr::True => "bool".to_string(),
        TypeExpr::Int => "i32".to_string(),
        TypeExpr::Long => "i64".to_string(),
        TypeExpr::Double => "f64".to_string(),
        TypeExpr::Str => "String".to_string(),
        TypeExpr::Bytes | TypeExpr::Int128 | TypeExpr::Int256 => "Vec<u8>".to_string(),
        TypeExpr::Pure(inner) => rust_type(inner),
        TypeExpr::Conditional { inner, .. } => {
            if matches!(**inner, TypeExpr::True) {
                "bool".to_string()
            } else {
                format!("Option<{}>", rust_type(inner))
            }
        }
        TypeExpr::Named { name, args, .. } => {
            if (name == "Vector" || name == "vector") && args.len() == 1 {
                return format!("Vec<{}>", rust_type(&args[0]));
            }
            if name == "Bool" {
                return "bool".to_string();
            }
            struct_name(name)
        }
    }
}

fn struct_name(name: &str) -> String {
    name.split('.')
        .map(pascal_case)
        .collect::<Vec<String>>()
        .join("")
}

fn pascal_case(part: &str) -> String {
    let mut out = String::with_capacity(part.len());
    let mut upper = true;
    for ch in part.chars() {
        if ch == '_' {
            upper = true;
            continue;
        }
        if upper {
            out.extend(ch.to_uppercase());
            upper = false;
        } else {
            out.push(ch);
        }
    }
    out
}

fn const_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for ch in name.chars() {
        if ch.is_ascii_uppercase() {
            out.push('_');
            out.push(ch);
        } else if ch == '.' {
            out.push('_');
        } else {
            out.push(ch.to_ascii_uppercase());
        }
    }
    out.trim_start_matches('_').to_string()
}

fn field_name(name: &str) -> String {
    const KEYWORDS: &[&str] = &[
        "as", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false",
        "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
        "ref", "return", "self", "static", "struct", "super", "trait", "true", "type", "unsafe",
        "use", "where", "while", "async", "await",
    ];
    if KEYWORDS.contains(&name) {
        format!("r#{name}")
    } else {
        name.to_string()
    }
}

fn resolve_alias(root: &str) -> &str {
    match root {
        "p_q_inner_data" => "p_q_inner_data_dc",
        "channels.editAbout" => "messages.editChatAbout",
        "channelAdminRights" => "chatAdminRights",
        other => other,
    }
}

fn collect_types(params: &[Param], queue: &mut Vec<String>) {
    for param in params {
        collect_type(&param.ty, queue);
    }
}

fn collect_type(ty: &TypeExpr, queue: &mut Vec<String>) {
    match ty {
        TypeExpr::Named { name, args, .. } => {
            if name != "Vector" && name != "vector" {
                queue.push(name.clone());
            }
            for arg in args {
                collect_type(arg, queue);
            }
        }
        TypeExpr::Pure(inner) | TypeExpr::Conditional { inner, .. } => {
            collect_type(inner, queue);
        }
        _ => {}
    }
}

fn type_matches(result: &TypeExpr, name: &str) -> bool {
    matches!(
        result,
        TypeExpr::Named { name: result_name, .. } if result_name == name
    )
}
