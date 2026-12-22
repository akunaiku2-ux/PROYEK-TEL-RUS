//! Parser rekursif turun: token → AST, dengan verifikasi CRC32 per baris.

use crate::ast::{Decl, DefKind, Definition, Param, Schema, TypeExpr};
use crate::crc;
use crate::lexer;
use crate::lexer::{LexError, Span, Token, TokenKind};
use crate::{MAX_DEFINITIONS, MAX_DEPTH, MAX_TOTAL_BYTES};

/// Kesalahan parser dengan lokasi sumber lengkap (Master Prompt §7.3).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{file}:{line}:{column}: {reason} (token `{token}`)")]
pub struct ParseError {
    /// Berkas sumber.
    pub file: String,
    /// Baris tempat kesalahan.
    pub line: usize,
    /// Kolom tempat kesalahan.
    pub column: usize,
    /// Alasan penolakan.
    pub reason: String,
    /// Token bermasalah.
    pub token: String,
}

impl ParseError {
    fn at(span: Span, file: &str, token: &str, reason: impl Into<String>) -> Self {
        Self {
            file: file.to_string(),
            line: span.line,
            column: span.column,
            reason: reason.into(),
            token: token.to_string(),
        }
    }
}

impl From<LexError> for ParseError {
    fn from(err: LexError) -> Self {
        Self {
            file: err.file,
            line: err.line,
            column: err.column,
            reason: err.reason,
            token: err.text,
        }
    }
}

/// Parse seluruh berkas `.tl` menjadi [`Schema`].
///
/// Setiap definisi ber-id diverifikasi CRC32-nya terhadap aturan normalisasi;
/// definisi tanpa id (`?`/absen) memperoleh id dari CRC32 hasil hitung.
pub fn parse(file: &str, source: &str) -> Result<Schema, ParseError> {
    if source.len() > MAX_TOTAL_BYTES {
        let span = Span { line: 1, column: 1 };
        return Err(ParseError::at(
            span,
            file,
            "<sumber>",
            format!("sumber {} byte melebihi {MAX_TOTAL_BYTES}", source.len()),
        ));
    }
    let tokens = lexer::tokenize(file, source)?;
    let lines: Vec<&str> = source.lines().collect();
    let mut parser = Parser {
        file: file.to_string(),
        tokens,
        pos: 0,
        section: DefKind::Constructor,
        lines,
        definitions: Vec::new(),
        names: std::collections::HashSet::new(),
    };
    while !parser.at_eof() {
        if let TokenKind::Section(name) = parser.peek().kind.clone() {
            let span = parser.peek().span;
            parser.bump();
            parser.section = match name.as_str() {
                "types" => DefKind::Constructor,
                "functions" => DefKind::Function,
                other => {
                    return Err(ParseError::at(
                        span,
                        &parser.file,
                        &format!("---{other}---"),
                        "penanda bagian tidak dikenal",
                    ));
                }
            };
            continue;
        }
        parser.parse_definition()?;
    }
    Ok(Schema {
        file: parser.file,
        definitions: parser.definitions,
    })
}

/// Gabungkan hasil `parse` beberapa berkas ke satu [`Schema`].
pub fn extend(into: &mut Schema, from: Schema) {
    into.definitions.extend(from.definitions);
}

struct Parser {
    file: String,
    tokens: Vec<Token>,
    pos: usize,
    section: DefKind,
    lines: Vec<&str>,
    definitions: Vec<Definition>,
    names: std::collections::HashSet<(DefKind, String)>,
}

impl Parser {
    fn peek(&self) -> &Token {
        &self.tokens[self.pos.min(self.tokens.len() - 1)]
    }

    fn peek_at(&self, offset: usize) -> &Token {
        let idx = (self.pos + offset).min(self.tokens.len() - 1);
        &self.tokens[idx]
    }

    fn bump(&mut self) -> Token {
        let token = self.tokens[self.pos.min(self.tokens.len() - 1)].clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        token
    }

    fn at_eof(&self) -> bool {
        matches!(self.peek().kind, TokenKind::Eof)
    }

    fn err(&self, token: &Token, reason: impl Into<String>) -> ParseError {
        ParseError::at(token.span, &self.file, &token.text, reason)
    }

    fn expect_symbol(&mut self, symbol: char) -> Result<Token, ParseError> {
        let token = self.peek().clone();
        if token.kind == TokenKind::Symbol(symbol) {
            Ok(self.bump())
        } else {
            Err(self.err(&token, format!("diharapkan `{symbol}`")))
        }
    }

    fn expect_ident(&mut self, what: &str) -> Result<(String, Span), ParseError> {
        let token = self.peek().clone();
        match token.kind {
            TokenKind::Ident(name) => {
                self.bump();
                Ok((name, token.span))
            }
            _ => Err(self.err(&token, format!("diharapkan {what}"))),
        }
    }

    fn parse_definition(&mut self) -> Result<(), ParseError> {
        let start = self.peek().clone();
        let name = self.parse_qualified_name("nama definisi")?;
        let mut id = None;
        match self.peek().kind.clone() {
            TokenKind::HexId(hex) => {
                self.bump();
                let value = u32::from_str_radix(&hex, 16).map_err(|_| {
                    self.err(&start, "id constructor bukan heksadesimal u32 valid")
                })?;
                id = Some(value);
            }
            TokenKind::Symbol('?') => {
                self.bump();
            }
            _ => {}
        }
        let mut box_params = Vec::new();
        while self.peek().kind == TokenKind::Symbol('{') {
            self.bump();
            let (param, _) = self.expect_ident("nama parameter tipe")?;
            self.expect_symbol(':')?;
            let (value, _) = self.expect_ident("tipe `Type`")?;
            if value != "Type" {
                return Err(self.err(self.peek(), "parameter kotak harus bertipe `Type`"));
            }
            self.expect_symbol('}')?;
            box_params.push(param);
        }
        let decl = self.parse_decl()?;
        let mut params = Vec::new();
        while self.peek().kind != TokenKind::Symbol('=') {
            if matches!(self.peek().kind, TokenKind::Eof) {
                return Err(self.err(self.peek(), "diharapkan `=` sebelum akhir berkas"));
            }
            params.push(self.parse_param()?);
        }
        self.expect_symbol('=')?;
        let result = self.parse_type(0)?;
        self.expect_symbol(';')?;
        let source_line = self
            .lines
            .get(start.span.line - 1)
            .map(|line| line.to_string())
            .unwrap_or_default();
        self.verify_crc(&start.span, &source_line, id)?;
        let id = Some(id.unwrap_or_else(|| crc::crc32_normalized(&source_line)));
        if !self.names.insert((self.section, name.clone())) {
            return Err(self.err(
                &start,
                format!(
                    "nama `{name}` ganda dalam berkas (bagian {:?})",
                    self.section
                ),
            ));
        }
        self.definitions.push(Definition {
            kind: self.section,
            name,
            id,
            box_params,
            decl,
            params,
            result,
            span: start.span,
            source_line,
        });
        if self.definitions.len() > MAX_DEFINITIONS {
            return Err(self.err(&start, "jumlah definisi melebihi batas"));
        }
        Ok(())
    }

    fn verify_crc(
        &self,
        span: &Span,
        source_line: &str,
        id: Option<u32>,
    ) -> Result<(), ParseError> {
        let Some(declared) = id else {
            return Ok(());
        };
        let computed = crc::crc32_normalized(source_line);
        if computed != declared {
            return Err(ParseError::at(
                *span,
                &self.file,
                &format!("#{declared:08x}"),
                format!("CRC32 tidak cocok: skema {declared:08x}, normalisasi {computed:08x}"),
            ));
        }
        Ok(())
    }

    fn parse_decl(&mut self) -> Result<Option<Decl>, ParseError> {
        let is_number = matches!(self.peek().kind, TokenKind::Number(_));
        let is_star = matches!(self.peek_at(1).kind, TokenKind::Symbol('*'));
        if is_number && is_star {
            let count = self.bump();
            let TokenKind::Number(count) = count.kind else {
                return Err(self.err(self.peek(), "diharapkan jumlah elemen"));
            };
            self.expect_symbol('*')?;
            self.expect_symbol('[')?;
            let inner = self.parse_type(0)?;
            self.expect_symbol(']')?;
            let count = u32::try_from(count).map_err(|_| self.err(self.peek(), "jumlah elemen"))?;
            return Ok(Some(Decl::FixedArray { count, inner }));
        }
        let is_hash = matches!(self.peek().kind, TokenKind::Symbol('#'));
        let is_bracket = matches!(self.peek_at(1).kind, TokenKind::Symbol('['));
        if is_hash && is_bracket {
            self.bump();
            self.expect_symbol('[')?;
            let inner = self.parse_type(0)?;
            self.expect_symbol(']')?;
            return Ok(Some(Decl::BareList(inner)));
        }
        Ok(None)
    }

    fn parse_param(&mut self) -> Result<Param, ParseError> {
        let (name, span) = self.expect_ident("nama parameter")?;
        self.expect_symbol(':')?;
        let ty = self.parse_conditional_or_type()?;
        Ok(Param { name, ty, span })
    }

    fn parse_conditional_or_type(&mut self) -> Result<TypeExpr, ParseError> {
        let is_conditional = matches!(self.peek().kind, TokenKind::Ident(_))
            && self.peek_at(1).kind == TokenKind::Symbol('.')
            && matches!(self.peek_at(2).kind, TokenKind::Number(_))
            && self.peek_at(3).kind == TokenKind::Symbol('?');
        if is_conditional {
            let (flags, _) = self.expect_ident("nama bendera")?;
            self.expect_symbol('.')?;
            let index_token = self.bump();
            let TokenKind::Number(index) = index_token.kind else {
                return Err(self.err(&index_token, "diharapkan indeks bit"));
            };
            if index >= 32 {
                return Err(self.err(&index_token, "indeks flag di luar 0..32"));
            }
            self.expect_symbol('?')?;
            let inner = self.parse_type(0)?;
            return Ok(TypeExpr::Conditional {
                flags,
                index: index as u32,
                inner: Box::new(inner),
            });
        }
        self.parse_type(0)
    }

    fn parse_type(&mut self, depth: usize) -> Result<TypeExpr, ParseError> {
        if depth >= MAX_DEPTH {
            let token = self.peek().clone();
            return Err(self.err(&token, "kedalaman tipe melebihi batas"));
        }
        let token = self.peek().clone();
        match &token.kind {
            TokenKind::Symbol('#') => {
                self.bump();
                Ok(TypeExpr::Flag)
            }
            TokenKind::Symbol('!') => {
                self.bump();
                let inner = self.parse_type(depth + 1)?;
                Ok(TypeExpr::Pure(Box::new(inner)))
            }
            TokenKind::Symbol('%') => {
                self.bump();
                let (name, _) = self.expect_ident("nama tipe bare")?;
                let args = self.parse_type_args(depth)?;
                Ok(TypeExpr::Named {
                    bare: true,
                    name,
                    args,
                })
            }
            TokenKind::Symbol('[') => Err(self.err(
                &token,
                "daftar `[ ... ]` hanya didukung pada deklarasi khusus",
            )),
            TokenKind::Ident(word) => {
                let primitive = primitive_of(word);
                if let Some(ty) = primitive {
                    self.bump();
                    return Ok(ty);
                }
                let name = self.parse_qualified_name("nama tipe")?;
                if (name == "Vector" || name == "vector")
                    && matches!(self.peek().kind, TokenKind::Ident(_))
                {
                    let inner = self.parse_type(depth + 1)?;
                    return Ok(TypeExpr::Named {
                        bare: false,
                        name,
                        args: vec![inner],
                    });
                }
                let args = self.parse_type_args(depth)?;
                Ok(TypeExpr::Named {
                    bare: false,
                    name,
                    args,
                })
            }
            other => Err(self.err(&token, format!("konstruk tipe tidak didukung: {other:?}"))),
        }
    }

    fn parse_type_args(&mut self, depth: usize) -> Result<Vec<TypeExpr>, ParseError> {
        if self.peek().kind != TokenKind::Symbol('<') {
            return Ok(Vec::new());
        }
        self.expect_symbol('<')?;
        let mut args = Vec::new();
        loop {
            args.push(self.parse_type(depth + 1)?);
            match self.peek().kind {
                TokenKind::Symbol(',') => {
                    self.bump();
                }
                TokenKind::Symbol('>') => {
                    self.bump();
                    break;
                }
                _ => return Err(self.err(self.peek(), "diharapkan `,` atau `>`")),
            }
        }
        Ok(args)
    }

    fn parse_qualified_name(&mut self, what: &str) -> Result<String, ParseError> {
        let (first, _) = self.expect_ident(what)?;
        let mut name = first;
        while self.peek().kind == TokenKind::Symbol('.')
            && matches!(self.peek_at(1).kind, TokenKind::Ident(_))
        {
            self.bump();
            let (part, _) = self.expect_ident("lanjutan nama bertitik")?;
            name.push('.');
            name.push_str(&part);
        }
        Ok(name)
    }
}

fn primitive_of(word: &str) -> Option<TypeExpr> {
    match word {
        "int" => Some(TypeExpr::Int),
        "long" => Some(TypeExpr::Long),
        "double" => Some(TypeExpr::Double),
        "string" => Some(TypeExpr::Str),
        "bytes" => Some(TypeExpr::Bytes),
        "int128" => Some(TypeExpr::Int128),
        "int256" => Some(TypeExpr::Int256),
        "true" => Some(TypeExpr::True),
        _ => None,
    }
}
