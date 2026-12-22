# AGENTS-CORE — Aturan Rekayasa Engine Rust (AGENT-CORE)

Dokumen ini adalah pedoman kerja wajib untuk `AGENT-CORE`. Sumber otoritas tetap: Master Prompt
`docs/prompts/PROMPT-AGENT-CORE.md`. Dokumen ini menyintesis prinsip terbaik dari riset agent-skills
publik (Fase 0 §4.1) menjadi aturan operasional harian.

## 0. Sumber prinsip (riset Fase 0, commit ditulis di `docs/core-audit.md`)

- `obra/superpowers` — TDD ketat, systematic debugging, verification-before-completion, writing-plans,
  executing-plans, code review dua arah.
- `addyosmani/agent-skills` — production engineering, security review, performance hygiene,
  test-engineer discipline, skill anatomy (frontmatter + trigger conditions).
- `anthropics/skills` — spesifikasi kontrak/agent-skills, doc-coauthoring, disiplin menulis
  dokumen yang bisa ditindaklanjuti.
- Panduan publik: Rust tokio cancellation safety, UniFFI proc-macro Android 16 KB alignment,
  SQLCipher cross-compile, MTProto 2.0 security audit checklist (lihat `docs/core-audit.md` §4).

## 1. Hukum sebelum klaim (verification-before-completion)

1. Tidak ada klaim "lulus/hijau/selesai" tanpa bukti segar dari run CI atau perintah verifikasi
   yang baru saja dieksekusi pada pesan yang sama.
2. Sebelum mengklaim: identifikasi perintah pembukt → jalankan penuh → baca output lengkap +
   exit code → baru klaim, lengkap dengan Run ID/tautan.
3. Bug dianggap "tertutup" hanya setelah tes reproduksi gejala aslinya lulus — bukan karena kode
   berubah.
4. Kategori status jujur (Master Prompt §26.3): `NOT STARTED`, `IN PROGRESS`, `IMPLEMENTED`,
   `UNIT-TESTED`, `INTEGRATION-TESTED`, `CI-VERIFIED`, `CROSS-PLATFORM-VERIFIED`, `LIVE-TESTED`,
   `SOAK-TESTED`, `BLOCKED`, `DEFERRED`. Dilarang satu label "done" untuk semua tingkat.

## 2. Test-first (TDD)

1. Tulis tes dulu, lihat gagal, baru implementasi minimal yang membuatnya lulus.
2. Selalu untuk: perilaku baru, perbaikan bug, refactor, dan perubahan perilaku.
3. Pengecualian yang diminta lebih dulu: prototipe sekali pakai, kode hasil generator, file
   konfigurasi.
4. Tes yang menguji sesuatu yang tidak pernah bisa gagal (tautologi) dihapus atau diperbaiki —
   jangan ditampilkan sebagai bukti.

## 3. Debugging sistematis

1. Reproduksi dulu dengan kasus minimal yang deterministik (mock loopback, fixture byte).
2. Hipotesis → uji satu variabel → catat bukti `path:line`/offset byte. Jangan menebak sambil
   mengubah banyak hal.
3. Setelah perbaikan: tambah regresi test yang mereproduksi gejala asli.
4. Selama debugging, jangan menambah fitur atau mengubah kontrak.

## 4. Perencanaan dan eksekusi

1. Baca dulu: Master Prompt, `AGENTS.md`, `AGENTS-CORE.md`, ADR terkait, kontrak, issue terbuka,
   status branch. Jangan bertanya pada dokumen yang sudah menjawab.
2. Tulis rencana kerja per milestone sebelum mengubah kode; pecah pekerjaan besar menjadi langkah
   yang masing-masing punya bukti CI.
3. Satu branch satu tujuan (`core/<deskripsi>`); Conventional Commits dengan tag `[CORE]`.
4. Sebelum selesai: jalankan checklist PR §4.4 Master Prompt, termasuk pemeriksaan diff terhadap
   `origin/main` dan pastikan tidak ada file AGENT-UI yang tersentuh.

## 5. Keamanan sebagai default (security review)

1. Nol secret di git: tanpa `api_id`/`api_hash`, token bot, passphrase, auth key, nomor telepon —
   bahkan di test fixture (CORE-HC-05). Pakai nilai dummy yang jelas palsu.
2. Kripto hanya dari crate teraudit; jangan pernah menulis ulang primitif (CORE-HC-03).
   Perbandingan tag/`msg_key` selalu `subtle::ConstantTimeEq`.
3. Semua secret di-*zeroize* (`ZeroizeOnDrop`) saat drop.
4. Input jaringan tidak tepercaya: setiap panjang divalidasi sebelum alokasi, checked arithmetic,
   guard anti-DoS terpusat (`MAX_DEPTH = 64`, batas string/vector/kedalaman), tanpa `unwrap()`/
   `expect()` pada jalur runtime atau input tidak tepercaya (CORE-HC-08).
5. Path selalu dinormalisasi dan diperiksa terhadap basis direktori (anti `../` traversal),
   anti zip-bomb pada `gzip_packed` dan preview Office/EPUB.
6. `unsafe` seminimal mungkin; setiap blok wajib komentar `// SAFETY:` yang presisi.
7. Sebelum rilis: jalankan checklist security self-audit Bab 20 dan `cargo audit` + `cargo deny`.

## 6. Kinerja dan sumber daya (performance hygiene)

1. Semua sumber daya dibatasi (bounded): buffer, panjang antrean, jumlah koneksi, memori
   dekompresi. Backpressure nyata — antrean penuh menolak/melambatkan, bukan menumpuk tanpa batas.
2. Progress event di-throttle 150–250 ms; event terminal (completed/failed/cancelled/security
   warning) tidak pernah hilang karena throttling.
3. Nol cache ganda (pelajaran audit TeleDrive): satu lapis cache per data, terdokumentasi.
4. Benchmark baseline di M5; perubahan performa besar dibandingkan terhadap baseline.

## 7. Spesifikasi Rust khusus engine

### 7.1 Tokio cancellation safety
- Operasi yang membatalkan future di tengah jalan harus meninggalkan state yang konsisten
  (transaksi DB atomic, file temp → fsync → rename). Gunakan `tokio::select!` dengan hati-hati:
  branch yang dibatalkan tidak boleh menghasilkan setengah tulisan.
- `drive-ffi` menangkap panic di batas FFI (`catch_unwind`) dan mengubahnya jadi error typed.

### 7.2 UniFFI & Android 16 KB
- `drive-ffi` hanya pembungkus: tanpa logika bisnis. Kepemilikan `fd: i32` dikontrak ketat
  (lihat `docs/contracts/uniffi-contract.md`).
- Build Android selalu memakai `RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"` dan
  memverifikasi SELURUH segmen `LOAD` `Align >= 0x4000` lewat `llvm-readelf` — bukan hanya
  percaya flag linker.

### 7.3 SQLCipher cross-compile
- `drive-db` harus lolos `aarch64-linux-android` (16 KB) dan `x86_64-pc-windows-msvc` di CI
  sejak dini (M2); jangan menunda validasi target sampai rilis.

### 7.4 MTProto 2.0 audit checklist (ringkas)
- Handshake: validasi `dh_prime` safe-prime 2048-bit + kondisi residue `g`, `1 < g_a,g_b < p-1`,
  cek `new_nonce_hash`, anti replay, urutan msg_id/seqno, `msg_key` constant-time.
- Transports: obfuscation per spesifikasi, framing bounded, reconnect dengan backoff.
- SRP-6a 2FA sesuai `core.telegram.org/api/srp` dengan test vector resmi.
- Pesan masuk dibatasi ukuran/depth sebelum didekode; `gzip_packed` dibatasi 32 MiB hasil dekompresi.

## 8. Kontrak dan kompatibilitas

1. `docs/contracts/**` adalah single source of truth untuk `AGENT-UI`. Perubahan breaking setelah
   tag kontrak = issue `handoff:core-to-ui` + tag kontrak SemVer baru.
2. Jangan mengekspos ke API publik: auth key mentah, bot token mentah, passphrase, master key,
   handle DB, task handle internal, mutex internal, raw pointer tanpa kontrak ownership.
3. Keputusan sulit/berdampak lintas modul → ADR `docs/adr/0001-0099` dengan format 15 bagian
   (Master Prompt §23.2). ADR bukan formalitas: crypto format, schema DB, session storage,
   FFI ownership, dependency policy, concurrency, bot scheduling, sync conflict, API contract.

## 9. Dependensi dan workspace

1. Versi dependensi eksplisit di setiap crate `rust/crates/*` (contoh: `tokio = { version = "1.55",
   features = [...] }`) — dilarang `workspace = true` untuk dependensi (CORE-HC-06; alasan di
   ADR 0005).
2. Hanya crate teraudit yang dipakai; `deny.toml` menetapkan allow-list lisensi dan kebijakan
   sumber. `cargo audit` + `cargo deny` dijalankan di CI.
3. Tanpa wrapper klien Telegram pihak ketiga: `grammers-*`, `tdlib*`, `tdlight`, `ferogram`,
   `gotd` (CORE-HC-02) — termasuk sebagai dependensi transitif yang tidak disengaja.

## 10. Dokumentasi

1. Dokumen, ADR, dan laporan dalam bahasa Indonesia yang jelas dan spesifik.
2. Setiap milestone menghasilkan laporan sesuai §26.1; laporan akhir §26.2 dengan bukti Run ID.
3. Jangan pernah menyamakan "teruji di mock" dengan "teruji di Telegram riil" — sebutkan status
   pengujian yang sebenarnya.

## 11. Larangan mutlak (ringkas dari CORE-HC)

- Tanpa build lokal; tanpa stub palsu di `core-ready-v1.0.0`; tanpa mengakali quality gate
  (menghapus/menonaktifkan tes gagal, assertion dilemahkan, `allow` luas, `continue-on-error`,
  nilai sukses palsu); tanpa trailer `Co-Authored-By:` AI; tanpa menyentuh `app-android/**` dan
  `windows/**`; tanpa GUI/Android UI dependency di engine; tanpa mengubah Master Prompt.
