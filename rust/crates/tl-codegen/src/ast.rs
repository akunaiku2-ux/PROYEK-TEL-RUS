//! AST skema TL: definisi, parameter, dan ekspresi tipe.

use crate::lexer::Span;

/// Ekspresi tipe dalam skema TL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeExpr {
    /// `#` — medan bendera (int32 penampung bit).
    Flag,
    /// `true` — keberadaan tanpa payload.
    True,
    /// `int` — 32-bit little-endian.
    Int,
    /// `long` — 64-bit little-endian.
    Long,
    /// `double` — IEEE-754 64-bit little-endian.
    Double,
    /// `string` — bytes valid UTF-8 ber-prefix panjang.
    Str,
    /// `bytes` — bytes mentah ber-prefix panjang.
    Bytes,
    /// `int128` — 16 byte mentah.
    Int128,
    /// `int256` — 32 byte mentah.
    Int256,
    /// Referensi tipe; `bare` menandai `%Name`, `args` untuk generik
    /// (`Vector<long>`, `vector t`).
    Named {
        /// true bila ditulis `%Name` (representasi bare).
        bare: bool,
        /// Nama tipe (boleh bertitik: `messages.Messages`).
        name: String,
        /// Argumen tipe generik.
        args: Vec<TypeExpr>,
    },
    /// `!X` — instansiasi parameter tipe generik.
    Pure(Box<TypeExpr>),
    /// `flags.N?T` — field bersyarat pada bit ke-N dari `flags`.
    Conditional {
        /// Nama parameter bendera yang dirujuk (`flags`, `flags2`, ...).
        flags: String,
        /// Indeks bit (0..32).
        index: u32,
        /// Tipe payload.
        inner: Box<TypeExpr>,
    },
}

/// Deklarasi khusus setelah nama/id sebuah definisi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decl {
    /// `count * [ type ]` — deklarasi `int128`/`int256`.
    FixedArray {
        /// Jumlah elemen tetap.
        count: u32,
        /// Tipe elemen.
        inner: TypeExpr,
    },
    /// `# [ type ]` — deklarasi bentuk bare `vector`.
    BareList(TypeExpr),
}

/// Satu parameter `nama:Tipe` (atau bersyarat `nama:flags.N?Tipe`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Param {
    /// Nama parameter.
    pub name: String,
    /// Tipe parameter.
    pub ty: TypeExpr,
    /// Posisi deklarasi (untuk error semantik).
    pub span: Span,
}

/// Jenis definisi mengikuti bagian skema.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DefKind {
    /// Constructor (sebelum `---functions---`).
    Constructor,
    /// Function (setelah `---functions---`).
    Function,
}

/// Satu definisi constructor/function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Definition {
    /// Constructor atau function.
    pub kind: DefKind,
    /// Nama lengkap (boleh bertitik).
    pub name: String,
    /// Id constructor/function; `None` bila tidak ditulis (`?`/absen) —
    /// nilai diisi dari CRC32 normalisasi oleh validasi.
    pub id: Option<u32>,
    /// Parameter tipe generik `{X:Type}`.
    pub box_params: Vec<String>,
    /// Deklarasi khusus (`4*[ int ]` / `# [ t ]`).
    pub decl: Option<Decl>,
    /// Parameter biasa.
    pub params: Vec<Param>,
    /// Tipe hasil setelah `=`.
    pub result: TypeExpr,
    /// Posisi awal definisi.
    pub span: Span,
    /// Teks baris sumber utuh (untuk verifikasi CRC32).
    pub source_line: String,
}

/// Seluruh definisi dari satu berkas `.tl`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Schema {
    /// Berkas sumber (untuk pesan error).
    pub file: String,
    /// Definisi dalam urutan sumber (deterministik).
    pub definitions: Vec<Definition>,
}

impl Schema {
    /// Cari definisi berdasarkan nama persis.
    pub fn find(&self, name: &str) -> Option<&Definition> {
        self.definitions.iter().find(|def| def.name == name)
    }
}
