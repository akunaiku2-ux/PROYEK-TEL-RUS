//! Skema SQL ternormalisasi + daftar migrasi (Master Prompt §11.2–§11.3).
//!
//! **Jumlah tabel aktual: 23** (naskah menyebut "Normalized 19-Table" — sesuai
//! §11.2 jumlah TIDAK dikunci pada judul; daftar final per butir ada di
//! `docs/contracts/db-schema.md`): 22 tabel data pada migrasi v1 + `files_fts`
//! (FTS5) pada migrasi v2.

use sha2::{Digest, Sha256};

/// Bootstrap framework — dibuat SEBELUM pembacaan/penulisan `schema_migrations`.
pub const BOOTSTRAP: &str = "
CREATE TABLE IF NOT EXISTS schema_migrations (
    version      INTEGER PRIMARY KEY,
    name         TEXT    NOT NULL,
    checksum     TEXT    NOT NULL,
    applied_at_ms INTEGER NOT NULL
);
";

/// Migrasi v1 — seluruh tabel data inti (22 tabel).
pub const V1_SQL: &str = "
CREATE TABLE accounts (
    id           TEXT PRIMARY KEY,
    username     TEXT,
    is_premium   INTEGER NOT NULL DEFAULT 0,
    dc_id        INTEGER,
    is_active    INTEGER NOT NULL DEFAULT 1,
    created_at_ms INTEGER NOT NULL
);

CREATE TABLE sessions (
    id            TEXT PRIMARY KEY,
    owner_id      TEXT NOT NULL,
    owner_kind    TEXT NOT NULL CHECK (owner_kind IN ('user','bot')),
    dc_id         INTEGER,
    auth_key_blob BLOB,
    server_salt   BLOB,
    time_offset_ms INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE storage_channels (
    id                     TEXT PRIMARY KEY,
    group_prefix           TEXT NOT NULL,
    rollover_index         INTEGER NOT NULL DEFAULT 0,
    is_primary             INTEGER NOT NULL DEFAULT 0,
    is_encrypted           INTEGER NOT NULL DEFAULT 0,
    kdf_key_ref            TEXT,
    part_limit_threshold   INTEGER NOT NULL DEFAULT 4000,
    message_count_est      INTEGER NOT NULL DEFAULT 0,
    last_pts               INTEGER,
    admin_count_est        INTEGER NOT NULL DEFAULT 0,
    auto_rollover_enabled  INTEGER NOT NULL DEFAULT 1,
    folder_state_msg_id    INTEGER,
    index_snapshot_msg_id  INTEGER
);

CREATE TABLE bot_workers (
    id                   TEXT PRIMARY KEY,
    tg_bot_user_id       INTEGER,
    username             TEXT,
    token_sealed         BLOB NOT NULL,
    status               TEXT NOT NULL,
    cooldown_until_ms    INTEGER NOT NULL DEFAULT 0,
    rate_interval_ms     INTEGER NOT NULL DEFAULT 80,
    rate_burst           INTEGER NOT NULL DEFAULT 4,
    max_parallel         INTEGER NOT NULL DEFAULT 4,
    total_uploads        INTEGER NOT NULL DEFAULT 0,
    total_flood_waits    INTEGER NOT NULL DEFAULT 0,
    last_error_code      INTEGER,
    last_health_check_at INTEGER
);

CREATE TABLE channel_bot_bindings (
    id                   TEXT PRIMARY KEY,
    channel_id           TEXT NOT NULL REFERENCES storage_channels(id) ON DELETE CASCADE,
    bot_id               TEXT NOT NULL REFERENCES bot_workers(id) ON DELETE CASCADE,
    is_admin_promoted    INTEGER NOT NULL DEFAULT 0,
    admin_rights_mask    INTEGER NOT NULL DEFAULT 0,
    pending_admin_revokes TEXT NOT NULL DEFAULT '[]',
    UNIQUE (channel_id, bot_id)
);

CREATE TABLE folders (
    id               TEXT PRIMARY KEY,
    channel_group_id TEXT NOT NULL,
    parent_id        TEXT,
    name             TEXT NOT NULL,
    created_at_ms    INTEGER NOT NULL,
    mtime_ms         INTEGER NOT NULL
);
-- Ekspresi dilarang di inline UNIQUE/PRIMARY KEY (SQLite); indeks unik
-- ekspresi dibuat terpisah — satu-satunya cara yang didukung.
CREATE UNIQUE INDEX folders_uniq
    ON folders (channel_group_id, IFNULL(parent_id, ''), name);

CREATE TABLE folder_tombstones (
    id               TEXT PRIMARY KEY,
    channel_group_id TEXT NOT NULL,
    parent_id        TEXT,
    name             TEXT NOT NULL,
    deleted_at_ms    INTEGER NOT NULL,
    deleted_by_device TEXT
);
CREATE UNIQUE INDEX folder_tombstones_uniq
    ON folder_tombstones (channel_group_id, IFNULL(parent_id, ''), name);

CREATE TABLE logical_files (
    id                  TEXT PRIMARY KEY,
    folder_id           TEXT REFERENCES folders(id) ON DELETE SET NULL,
    name                TEXT NOT NULL,
    original_mime       TEXT,
    size_bytes          INTEGER NOT NULL DEFAULT 0,
    is_encrypted        INTEGER NOT NULL DEFAULT 0,
    enc_salt_hex        TEXT,
    blake3_hash         TEXT,
    sha256_hash         TEXT,
    part_count          INTEGER NOT NULL DEFAULT 0,
    thumbnail_msg_id    INTEGER,
    thumbnail_access_hash INTEGER,
    is_trashed          INTEGER NOT NULL DEFAULT 0,
    is_hidden           INTEGER NOT NULL DEFAULT 0,
    is_favorite         INTEGER NOT NULL DEFAULT 0,
    is_offline_pinned   INTEGER NOT NULL DEFAULT 0,
    source_origin       TEXT,
    manifest_msg_id     INTEGER,
    mtime_ms            INTEGER NOT NULL
);
CREATE INDEX logical_files_folder_idx ON logical_files (folder_id, is_trashed);
CREATE INDEX logical_files_blake3_idx ON logical_files (blake3_hash);

CREATE TABLE file_parts (
    id                  TEXT PRIMARY KEY,
    logical_file_id     TEXT NOT NULL REFERENCES logical_files(id) ON DELETE CASCADE,
    part_index          INTEGER NOT NULL,
    channel_id          TEXT REFERENCES storage_channels(id),
    tg_message_id       INTEGER,
    tg_document_id      INTEGER,
    tg_access_hash      INTEGER,
    file_ref_blob       BLOB,
    part_size_bytes     INTEGER NOT NULL DEFAULT 0,
    plain_offset        INTEGER NOT NULL DEFAULT 0,
    plain_size_bytes    INTEGER NOT NULL DEFAULT 0,
    stored_name         TEXT,
    uploaded_by_worker_id TEXT REFERENCES bot_workers(id),
    UNIQUE (logical_file_id, part_index)
);
CREATE INDEX file_parts_channel_idx ON file_parts (channel_id);

CREATE TABLE transfer_jobs (
    id            TEXT PRIMARY KEY,
    kind          TEXT NOT NULL,
    state         TEXT NOT NULL,
    file_id       TEXT REFERENCES logical_files(id) ON DELETE SET NULL,
    total_bytes   INTEGER NOT NULL DEFAULT 0,
    done_bytes    INTEGER NOT NULL DEFAULT 0,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    last_error    TEXT
);

CREATE TABLE transfer_part_progress (
    job_id        TEXT NOT NULL REFERENCES transfer_jobs(id) ON DELETE CASCADE,
    part_index    INTEGER NOT NULL,
    bitmask       BLOB NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    PRIMARY KEY (job_id, part_index)
);

CREATE TABLE download_tasks (
    id              TEXT PRIMARY KEY,
    source_kind     TEXT NOT NULL,
    url             TEXT NOT NULL,
    info_hash       TEXT,
    selected_files  TEXT,
    etag            TEXT,
    last_modified   TEXT,
    state           TEXT NOT NULL,
    total_bytes     INTEGER NOT NULL DEFAULT 0,
    checksum_sha256 TEXT,
    seed_policy     TEXT,
    created_at_ms   INTEGER NOT NULL,
    updated_at_ms   INTEGER NOT NULL
);

CREATE TABLE download_segments (
    task_id       TEXT NOT NULL REFERENCES download_tasks(id) ON DELETE CASCADE,
    segment_index INTEGER NOT NULL,
    offset_bytes  INTEGER NOT NULL,
    size_bytes    INTEGER NOT NULL,
    state         TEXT NOT NULL,
    checksum      TEXT,
    PRIMARY KEY (task_id, segment_index)
);

CREATE TABLE backup_rules (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    source_path     TEXT NOT NULL,
    dest_channel_id TEXT REFERENCES storage_channels(id),
    schedule        TEXT,
    is_enabled      INTEGER NOT NULL DEFAULT 1,
    last_run_ms     INTEGER
);

CREATE TABLE backup_exclusions (
    id      TEXT PRIMARY KEY,
    rule_id TEXT NOT NULL REFERENCES backup_rules(id) ON DELETE CASCADE,
    pattern TEXT NOT NULL
);

CREATE TABLE backup_records (
    id          TEXT PRIMARY KEY,
    rule_id     TEXT REFERENCES backup_rules(id) ON DELETE SET NULL,
    file_id     TEXT REFERENCES logical_files(id) ON DELETE SET NULL,
    state       TEXT NOT NULL,
    started_ms  INTEGER NOT NULL,
    finished_ms INTEGER,
    error       TEXT
);

CREATE TABLE cache_entries (
    cache_key        TEXT PRIMARY KEY,
    category         TEXT NOT NULL,
    ref_path         TEXT,
    size_bytes       INTEGER NOT NULL,
    last_accessed_ms INTEGER NOT NULL,
    is_pinned        INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX cache_lru_idx ON cache_entries (is_pinned, last_accessed_ms);

CREATE TABLE proxies (
    id            TEXT PRIMARY KEY,
    kind          TEXT NOT NULL,
    host          TEXT NOT NULL,
    port          INTEGER NOT NULL,
    username      TEXT,
    secret_sealed BLOB,
    is_active     INTEGER NOT NULL DEFAULT 0,
    latency_ms    INTEGER
);

CREATE TABLE pending_deletes (
    id           TEXT PRIMARY KEY,
    kind         TEXT NOT NULL,
    ref_id       TEXT NOT NULL,
    scheduled_ms INTEGER NOT NULL,
    attempts     INTEGER NOT NULL DEFAULT 0,
    last_error   TEXT
);

CREATE TABLE sync_state (
    key        TEXT PRIMARY KEY,
    value      TEXT NOT NULL,
    updated_ms INTEGER NOT NULL
);

CREATE TABLE app_settings (
    key        TEXT PRIMARY KEY,
    value      TEXT NOT NULL,
    updated_ms INTEGER NOT NULL
);
";

/// Postcondition v1: dua tabel inti benar-benar ada.
pub const V1_POST: &str = "
SELECT CASE WHEN EXISTS (SELECT 1 FROM sqlite_master WHERE name = 'logical_files')
              AND EXISTS (SELECT 1 FROM sqlite_master WHERE name = 'file_parts')
            THEN 1 ELSE 0 END
";

/// Migrasi v2 — FTS5 + trigger sinkron (tabel ke-23).
pub const V2_SQL: &str = "
CREATE VIRTUAL TABLE files_fts USING fts5(
    name,
    file_id UNINDEXED,
    tokenize = 'unicode61'
);

CREATE TRIGGER files_fts_ai AFTER INSERT ON logical_files
WHEN new.is_trashed = 0
BEGIN
    INSERT INTO files_fts (name, file_id) VALUES (new.name, new.id);
END;

CREATE TRIGGER files_fts_au_name AFTER UPDATE OF name ON logical_files
WHEN new.is_trashed = 0 AND new.name <> old.name
BEGIN
    UPDATE files_fts SET name = new.name WHERE file_id = old.id;
END;

CREATE TRIGGER files_fts_au_trash AFTER UPDATE OF is_trashed ON logical_files
WHEN old.is_trashed = 0 AND new.is_trashed = 1
BEGIN
    DELETE FROM files_fts WHERE file_id = old.id;
END;

CREATE TRIGGER files_fts_au_restore AFTER UPDATE OF is_trashed ON logical_files
WHEN old.is_trashed = 1 AND new.is_trashed = 0
BEGIN
    INSERT INTO files_fts (name, file_id) VALUES (new.name, new.id);
END;

CREATE TRIGGER files_fts_ad AFTER DELETE ON logical_files
BEGIN
    DELETE FROM files_fts WHERE file_id = old.id;
END;
";

/// Postcondition v2: tabel FTS + trigger kunci ada.
pub const V2_POST: &str = "
SELECT CASE WHEN EXISTS (SELECT 1 FROM sqlite_master WHERE name = 'files_fts')
              AND EXISTS (SELECT 1 FROM sqlite_master WHERE name = 'files_fts_ai')
              AND EXISTS (SELECT 1 FROM sqlite_master WHERE name = 'files_fts_ad')
            THEN 1 ELSE 0 END
";

/// Migrasi v3 — kolom baca-kembali channel (kontrak v1.0.0, issue #9):
/// judul/about/kapasitas/terpakai/ambang rollover persen.
pub const V3_SQL: &str = "
ALTER TABLE storage_channels ADD COLUMN title TEXT NOT NULL DEFAULT '';
ALTER TABLE storage_channels ADD COLUMN about TEXT NOT NULL DEFAULT '';
ALTER TABLE storage_channels ADD COLUMN capacity_bytes INTEGER NOT NULL DEFAULT 0;
ALTER TABLE storage_channels ADD COLUMN used_bytes INTEGER NOT NULL DEFAULT 0;
ALTER TABLE storage_channels ADD COLUMN rollover_threshold_pct INTEGER NOT NULL DEFAULT 80;
";

/// Postcondition v3: kelima kolom baru benar-benar ada.
pub const V3_POST: &str = "
SELECT CASE WHEN
    (SELECT COUNT(*) FROM pragma_table_info('storage_channels')
     WHERE name IN ('title', 'about', 'capacity_bytes', 'used_bytes', 'rollover_threshold_pct')) = 5
THEN 1 ELSE 0 END
";

/// Skrip migrasi v4: referensi Telegram channel (id + access hash) untuk
/// pembuatan channel nyata & sinkronisasi (M7c).
pub const V4_SQL: &str = "
ALTER TABLE storage_channels ADD COLUMN tg_channel_id INTEGER;
ALTER TABLE storage_channels ADD COLUMN tg_access_hash INTEGER;
";

/// Postcondition v4: kedua kolom baru benar-benar ada.
pub const V4_POST: &str = "
SELECT CASE WHEN
    (SELECT COUNT(*) FROM pragma_table_info('storage_channels')
     WHERE name IN ('tg_channel_id', 'tg_access_hash')) = 2
THEN 1 ELSE 0 END
";

/// Skrip migrasi v5: kolom username bot hasil verifikasi Bot API (M7e).
pub const V5_SQL: &str = "
ALTER TABLE bot_workers ADD COLUMN username TEXT;
";

/// Postcondition v5: kolom username benar-benar ada.
pub const V5_POST: &str = "
SELECT CASE WHEN
    (SELECT COUNT(*) FROM pragma_table_info('bot_workers')
     WHERE name = 'username') = 1
THEN 1 ELSE 0 END
";

/// Satu langkah migrasi (immutabel setelah rilis — §11.3).
#[derive(Debug, Clone)]
pub struct Migration {
    /// Nomor versi unik, monoton naik.
    pub version: u32,
    /// Nama pendek untuk log/audit.
    pub name: &'static str,
    /// Skrip SQL (dijalankan dalam satu transaksi).
    pub sql: &'static str,
    /// Query skalar yang wajib menghasilkan `1` setelah skrip sukses.
    pub postcondition: &'static str,
}

impl Migration {
    /// Checksum SHA-256 skrip — deteksi edit migrasi teraplikasi.
    #[must_use]
    pub fn checksum(&self) -> String {
        sha256_hex(self.sql)
    }
}

/// Seluruh migrasi build ini, terurut versi.
#[must_use]
pub fn migrations() -> Vec<Migration> {
    vec![
        Migration {
            version: 1,
            name: "baseline_22_tables",
            sql: V1_SQL,
            postcondition: V1_POST,
        },
        Migration {
            version: 2,
            name: "fts5_triggers",
            sql: V2_SQL,
            postcondition: V2_POST,
        },
        Migration {
            version: 3,
            name: "channel_readback_columns",
            sql: V3_SQL,
            postcondition: V3_POST,
        },
        Migration {
            version: 4,
            name: "channel_tg_ref",
            sql: V4_SQL,
            postcondition: V4_POST,
        },
        Migration {
            version: 5,
            name: "bot_username",
            sql: V5_SQL,
            postcondition: V5_POST,
        },
    ]
}

/// SHA-256 hex lowercase (checksum migrasi — dependensi `sha2` eksplisit).
pub fn sha256_hex(data: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data.as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push(char::from_digit(u32::from(b >> 4), 16).unwrap_or('0'));
        out.push(char::from_digit(u32::from(b & 0x0F), 16).unwrap_or('0'));
    }
    out
}
