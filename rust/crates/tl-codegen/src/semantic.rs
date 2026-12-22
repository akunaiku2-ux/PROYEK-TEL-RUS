//! Validasi semantik AST: id unik, rujukan bendera, dan parameter tipe generik.

use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::ast::{DefKind, Schema, TypeExpr};
use crate::lexer::Span;

/// Kesalahan semantik dengan lokasi sumber.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticError {
    /// Berkas sumber.
    pub file: String,
    /// Baris.
    pub line: usize,
    /// Kolom.
    pub column: usize,
    /// Alasan penolakan.
    pub reason: String,
}

impl fmt::Display for SemanticError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{}:{}: {}",
            self.file, self.line, self.column, self.reason
        )
    }
}

impl std::error::Error for SemanticError {}

/// Validasi seluruh skema; id dihitung ulang dari CRC32 bila absen.
///
/// Nama ganda hanya ditolak dalam satu berkas (lihat [`crate::parser`]);
/// id yang sama hanya sah bila menamai definisi yang sama — mis. `vector`
/// didefinisikan identik di `api.tl` dan `mtproto.tl`.
pub fn validate(schema: &Schema) -> Result<(), SemanticError> {
    let mut ids: HashMap<u32, (DefKind, &str)> = HashMap::new();
    for def in &schema.definitions {
        if let Some(id) = def.id {
            match ids.get(&id) {
                Some((kind, name)) if *kind == def.kind && *name == def.name => {}
                Some(_) => {
                    return Err(error(
                        schema,
                        def.span,
                        format!("id konstruktor #{id:08x} ganda"),
                    ));
                }
                None => {
                    ids.insert(id, (def.kind, def.name.as_str()));
                }
            }
        }
        let mut box_names: HashSet<&str> = HashSet::new();
        for param in &def.box_params {
            if !box_names.insert(param.as_str()) {
                return Err(error(
                    schema,
                    def.span,
                    format!("parameter tipe generik `{param}` ganda"),
                ));
            }
        }
        let mut param_names: HashSet<&str> = HashSet::new();
        for (index, param) in def.params.iter().enumerate() {
            if !param_names.insert(param.name.as_str()) {
                return Err(error(
                    schema,
                    param.span,
                    format!("parameter `{}` ganda", param.name),
                ));
            }
            validate_type(
                schema,
                def.span,
                &param.ty,
                &box_names,
                &def.params[..index],
            )?;
        }
        validate_type(schema, def.span, &def.result, &box_names, &def.params)?;
    }
    Ok(())
}

fn validate_type(
    schema: &Schema,
    span: Span,
    ty: &TypeExpr,
    box_names: &HashSet<&str>,
    preceding: &[crate::ast::Param],
) -> Result<(), SemanticError> {
    match ty {
        TypeExpr::Conditional {
            flags,
            index,
            inner,
        } => {
            if *index >= 32 {
                return Err(error(
                    schema,
                    span,
                    format!("indeks flag {flags}.{index} di luar 0..32"),
                ));
            }
            let found = preceding
                .iter()
                .any(|param| param.name == *flags && matches!(param.ty, TypeExpr::Flag));
            if !found {
                return Err(error(
                    schema,
                    span,
                    format!("bendera `{flags}` belum dideklarasikan sebagai `#` sebelumnya"),
                ));
            }
            validate_type(schema, span, inner, box_names, preceding)
        }
        TypeExpr::Pure(inner) => {
            if let TypeExpr::Named { name, args, .. } = inner.as_ref() {
                if args.is_empty() && !box_names.contains(name.as_str()) {
                    return Err(error(
                        schema,
                        span,
                        format!("`!{name}` bukan parameter tipe generik yang dideklarasikan"),
                    ));
                }
            }
            validate_type(schema, span, inner, box_names, preceding)
        }
        TypeExpr::Named { args, .. } => {
            for arg in args {
                validate_type(schema, span, arg, box_names, preceding)?;
            }
            Ok(())
        }
        TypeExpr::Flag
        | TypeExpr::True
        | TypeExpr::Int
        | TypeExpr::Long
        | TypeExpr::Double
        | TypeExpr::Str
        | TypeExpr::Bytes
        | TypeExpr::Int128
        | TypeExpr::Int256 => Ok(()),
    }
}

fn error(schema: &Schema, span: Span, reason: String) -> SemanticError {
    SemanticError {
        file: schema.file.clone(),
        line: span.line,
        column: span.column,
        reason,
    }
}
