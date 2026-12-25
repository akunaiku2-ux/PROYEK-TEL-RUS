//! Engine sesi MTProto sans-IO: handshake DH, record layer, RPC korelasi,
//! resync jam (`bad_msg_notification` 16/17), ganti salt (`bad_server_salt`),
//! klasifikasi `FLOOD_WAIT_X` dan migrasi DC — tanpa socket dan tanpa Tokio
//! (Master Prompt §9; transport adalah penanggung jawab pemanggil).
//!
//! Framing transport intermediate (`u32` panjang little-endian lalu paket
//! mentah hasil [`record`](mtproto_core::record)) — di luar batas engine ini,
//! dipenuhi [`crate::transport`].

use std::collections::{HashMap, VecDeque};
use std::fmt;

use mtproto_core::CoreError;
use mtproto_core::binary::ByteReader;
use mtproto_core::handshake::{AuthKey, Handshake};
use mtproto_core::kdf::Direction;
use mtproto_core::msg_id::{
    MAX_FUTURE_SECS, MAX_PAST_SECS, check_parity, check_time_window, msg_id_time,
    next_client_msg_id,
};
use mtproto_core::record::{RecordLayer, SealParams};
use mtproto_core::rsa::Keyring;

use crate::error::ClientError;

/// `rpc_result#f35c6d01`.
const RPC_RESULT: u32 = 0xf35c_6d01;
/// `rpc_error#2144ca19`.
const RPC_ERROR: u32 = 0x2144_ca19;
/// `bad_msg_notification#a7eff811`.
const BAD_MSG_NOTIFICATION: u32 = 0xa7ef_f811;
/// `bad_server_salt#edab447b`.
const BAD_SERVER_SALT: u32 = 0xedab_447b;

/// Sumber acak deterministik untuk handshake + record layer. Produksi wajib
/// mengisi `random` dari CSPRNG; nilai Debug disamarkan.
#[derive(Clone)]
pub struct Entropy {
    /// `nonce` handshake (16 byte).
    pub nonce: [u8; 16],
    /// `new_nonce` handshake (32 byte).
    pub new_nonce: [u8; 32],
    /// Rahasia `b` klien untuk DH (1..=32 byte wajar).
    pub dh_secret: [u8; 32],
    /// Pool byte acak: RSA_PAD, padding record, dan keperluan lain.
    pub random: Vec<u8>,
    /// `session_id` awal sesi (setelah handshake).
    pub session_id: u64,
}

impl fmt::Debug for Entropy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Entropy")
            .field("nonce", &self.nonce)
            .field("new_nonce", &"[redacted]")
            .field("dh_secret", &"[redacted]")
            .field("random", &format_args!("[{} byte]", self.random.len()))
            .field("session_id", &self.session_id)
            .finish()
    }
}

/// Jenis migrasi DC pada pesan `*_MIGRATE_X`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MigrateKind {
    /// `FILE_MIGRATE_X` — pindah ke DC lain untuk konten file.
    File,
    /// `PHONE_MIGRATE_X` — nomor terdaftar di DC lain.
    Phone,
    /// `USER_MIGRATE_X` — user terdaftar di DC lain.
    User,
    /// `NETWORK_MIGRATE_X` — alamat IP berubah jaringan.
    Network,
}

/// Peristiwa keluaran engine (bukan error — lihat [`ClientError`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Handshake selesai; sesi `Ready` dengan `server_time` pilihan server.
    HandshakeComplete {
        /// Waktu server (Unix) yang diumumkan saat handshake.
        server_time: i64,
    },
    /// Hasil RPC sukses (objek TL mentah; objek error sudah diklasifikasi).
    RpcResult {
        /// `req_msg_id` yang dicocokkan.
        req_msg_id: u64,
        /// Isi `result` TL.
        body: Vec<u8>,
    },
    /// `rpc_error` yang bukan flood wait maupun migrasi.
    RpcError {
        /// `req_msg_id` yang dicocokkan.
        req_msg_id: u64,
        /// Kode error Telegram.
        code: i32,
        /// Pesan error mentah.
        message: String,
    },
    /// `FLOOD_WAIT_X` / `FLOOD_PREMIUM_WAIT_X` terstruktur.
    FloodWait {
        /// `req_msg_id` yang dicocokkan.
        req_msg_id: u64,
        /// Detik cooldown.
        seconds: u64,
        /// True bila varian `FLOOD_PREMIUM_WAIT_X`.
        premium: bool,
    },
    /// `*_MIGRATE_X` terstruktur — pemanggil memutuskan pindah DC.
    Migrate {
        /// `req_msg_id` yang dicocokkan.
        req_msg_id: u64,
        /// Jenis migrasi.
        kind: MigrateKind,
        /// DC tujuan.
        dc: i32,
    },
    /// `bad_msg_notification` 16/17 — offset jam disesuaikan.
    TimeResync {
        /// Pesan yang ditolak server.
        bad_msg_id: u64,
        /// Offset baru (detik) terhadap jam lokal.
        time_offset: i64,
    },
    /// `bad_server_salt` — salt sesi diperbarui.
    ServerSaltUpdated {
        /// Pesan yang ditolak server.
        bad_msg_id: u64,
        /// Salt baru (8 byte).
        server_salt: [u8; 8],
    },
    /// Pesan RPC dikirim ulang dengan `msg_id` baru.
    MessageResent {
        /// `msg_id` lama yang ditolak.
        old_msg_id: u64,
        /// `msg_id` pengganti.
        new_msg_id: u64,
    },
}

/// Fase state machine koneksi (§9.2 — tanpa I/O).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// `req_pq_multi` terkirim, menunggu `resPQ`.
    WaitResPq,
    /// `req_DH_params` terkirim, menunggu `server_DH_params_ok`.
    WaitServerDh,
    /// `set_client_DH_params` terkirim, menunggu `dh_gen_ok`.
    WaitDhGen,
    /// Auth key terbentuk; siap melayani RPC.
    Ready,
}

/// Permintaan RPC yang sedang berjalan (untuk kirim ulang saat ditolak).
struct Pending {
    /// Isi pesan RPC (body TL) untuk disegel ulang.
    body: Vec<u8>,
    /// `seq_no` konten terkait yang sama dipakai ulang saat kirim ulang.
    seq_no: u32,
}

/// Snapshot sesi terautentikasi untuk persistensi + resume. Material
/// `auth_key` wajib disimpan terenkripsi oleh pemanggil (DB SQLCipher).
#[derive(Clone, PartialEq, Eq)]
pub struct StoredSession {
    /// DC pemilik sesi.
    pub dc: i32,
    /// Auth key 256 byte.
    pub auth_key: [u8; 256],
    /// Fingerprint auth key.
    pub auth_key_id: i64,
    /// Salt server terakhir diketahui.
    pub server_salt: [u8; 8],
    /// Id sesi.
    pub session_id: u64,
    /// Offset jam terpelajar (detik, server - lokal).
    pub time_offset: i64,
}

impl fmt::Debug for StoredSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StoredSession")
            .field("dc", &self.dc)
            .field("auth_key", &"[redacted]")
            .field("auth_key_id", &self.auth_key_id)
            .field("server_salt", &self.server_salt)
            .field("session_id", &self.session_id)
            .field("time_offset", &self.time_offset)
            .finish()
    }
}

/// Mesin sesi MTProto sans-IO: satu instance = satu koneksi DC.
pub struct Engine {
    keyring: Keyring,
    dc: i32,
    handshake: Handshake,
    phase: Phase,
    record: Option<RecordLayer>,
    server_salt: [u8; 8],
    session_id: u64,
    auth_key_id: i64,
    content_count: u32,
    time_offset: i64,
    now_unix: i64,
    last_msg_id: u64,
    outbox: VecDeque<Vec<u8>>,
    in_flight: HashMap<u64, Pending>,
    random: Vec<u8>,
    random_cursor: usize,
}

impl Engine {
    /// Mulai handshake ke `dc` dengan entropy pemanggil dan jam lokal
    /// `now_unix`. Paket pertama (`req_pq_multi`) menunggu di [`poll`](Self::poll).
    pub fn new(
        keyring: Keyring,
        dc: i32,
        entropy: Entropy,
        now_unix: i64,
    ) -> Result<Self, ClientError> {
        let handshake = Handshake::new(entropy.nonce, entropy.new_nonce, &entropy.dh_secret, dc)?;
        let first_msg_id = next_client_msg_id(0, now_unix);
        let packet = handshake.make_req_pq(first_msg_id)?;
        let mut outbox = VecDeque::new();
        outbox.push_back(packet);
        Ok(Self {
            keyring,
            dc,
            handshake,
            phase: Phase::WaitResPq,
            record: None,
            server_salt: [0u8; 8],
            session_id: entropy.session_id,
            auth_key_id: 0,
            content_count: 0,
            time_offset: 0,
            now_unix,
            last_msg_id: first_msg_id,
            outbox,
            in_flight: HashMap::new(),
            random: entropy.random,
            random_cursor: 0,
        })
    }

    /// Benarkah sesi sudah terautentikasi dan siap menerima [`request`](Self::request).
    pub fn is_ready(&self) -> bool {
        self.phase == Phase::Ready
    }

    /// `auth_key_id` sesi (setelah handshake); `None` bila belum siap.
    pub fn auth_key_id(&self) -> Option<i64> {
        (self.phase == Phase::Ready).then_some(self.auth_key_id)
    }

    /// DC tujuan sesi ini.
    pub fn dc(&self) -> i32 {
        self.dc
    }

    /// Pulihkan sesi yang sudah terautentikasi (auth key + salt + session_id
    /// tersimpan) langsung ke fase Ready — tanpa handshake baru. `random`
    /// adalah pool entropi baru untuk padding pesan keluar.
    pub fn restore(
        keyring: Keyring,
        dc: i32,
        auth_key: &[u8; 256],
        server_salt: [u8; 8],
        session_id: u64,
        time_offset: i64,
        random: Vec<u8>,
    ) -> Result<Self, ClientError> {
        let record = RecordLayer::new(auth_key)?;
        let auth_key_id = record.auth_key_id()?;
        Ok(Self {
            keyring,
            dc,
            handshake: Handshake::restored(dc),
            phase: Phase::Ready,
            record: Some(record),
            server_salt,
            session_id,
            auth_key_id,
            content_count: 0,
            time_offset,
            now_unix: 0,
            last_msg_id: 0,
            outbox: VecDeque::new(),
            in_flight: HashMap::new(),
            random,
            random_cursor: 0,
        })
    }

    /// Snapshot sesi siap-persistensi (hanya pada fase Ready).
    #[must_use]
    pub fn stored_session(&self) -> Option<StoredSession> {
        let record = self.record.as_ref()?;
        Some(StoredSession {
            dc: self.dc,
            auth_key: record.auth_key(),
            auth_key_id: self.auth_key_id,
            server_salt: self.server_salt,
            session_id: self.session_id,
            time_offset: self.time_offset,
        })
    }

    /// Ambil paket berikutnya yang wajib dikirim ke transport (`None` = kosong).
    pub fn poll(&mut self) -> Option<Vec<u8>> {
        self.outbox.pop_front()
    }

    /// Ajukan RPC dengan body TL fungsi mentah (mis. `help.getConfig`) pada
    /// jam `now_unix`; mengembalikan `msg_id` untuk mencocokkan hasilnya.
    pub fn request(&mut self, body: Vec<u8>, now_unix: i64) -> Result<u64, ClientError> {
        self.now_unix = now_unix;
        if self.phase != Phase::Ready {
            return Err(ClientError::NotReady);
        }
        let seq_no = self.next_content_seq();
        let msg_id = self.next_msg_id();
        let packet = self.seal_out(&body, seq_no, msg_id)?;
        self.in_flight.insert(msg_id, Pending { body, seq_no });
        self.outbox.push_back(packet);
        Ok(msg_id)
    }

    /// Proses satu paket dari server pada jam `now_unix` → daftar peristiwa
    /// (hasil RPC, resync, kirim ulang, dst.).
    pub fn handle_packet(
        &mut self,
        packet: &[u8],
        now_unix: i64,
    ) -> Result<Vec<Event>, ClientError> {
        self.now_unix = now_unix;
        match self.phase {
            Phase::WaitResPq => {
                self.handshake.handle_res_pq(packet, &self.keyring)?;
                let msg_id = self.next_msg_id();
                let random = self.take_random(256)?;
                let packet = self.handshake.make_req_dh_params(msg_id, &random)?;
                self.outbox.push_back(packet);
                self.phase = Phase::WaitServerDh;
                Ok(Vec::new())
            }
            Phase::WaitServerDh => {
                self.handshake.handle_server_dh_params(packet)?;
                let server_time = self
                    .handshake
                    .server_dh()
                    .ok_or(ClientError::Phase("server DH hilang"))?
                    .server_time;
                self.time_offset = server_time - self.now_unix;
                let msg_id = self.next_msg_id();
                let random = self.take_random(64)?;
                let packet = self.handshake.make_set_client_dh_params(msg_id, &random)?;
                self.outbox.push_back(packet);
                self.phase = Phase::WaitDhGen;
                Ok(Vec::new())
            }
            Phase::WaitDhGen => {
                let auth: AuthKey = self.handshake.handle_dh_gen(packet)?;
                self.record = Some(RecordLayer::new(&auth.key)?);
                self.server_salt = auth.server_salt;
                self.auth_key_id = auth.auth_key_id;
                self.phase = Phase::Ready;
                let server_time = self
                    .handshake
                    .server_dh()
                    .ok_or(ClientError::Phase("server DH hilang"))?
                    .server_time;
                Ok(vec![Event::HandshakeComplete { server_time }])
            }
            Phase::Ready => {
                let outer = {
                    let record = self
                        .record
                        .as_ref()
                        .ok_or(ClientError::Phase("record layer hilang"))?;
                    record.open(Direction::ServerToClient, packet)?
                };
                check_parity(outer.msg_id, false)?;
                check_time_window(outer.msg_id, self.now_unix + self.time_offset)?;
                if outer.session_id != self.session_id {
                    return Err(ClientError::Session("session id masuk berbeda"));
                }
                if outer.server_salt != self.server_salt {
                    return Err(ClientError::Session("server salt masuk berbeda"));
                }
                self.process_server_body(&outer.body)
            }
        }
    }

    /// Dispatch body pesan terenkripsi dari server.
    fn process_server_body(&mut self, body: &[u8]) -> Result<Vec<Event>, ClientError> {
        let mut reader = ByteReader::new(body);
        let ctor = reader.read_u32()?;
        match ctor {
            RPC_RESULT => {
                let req_msg_id = reader.read_u64()?;
                let start = reader.position();
                self.in_flight.remove(&req_msg_id);
                Ok(vec![classify_rpc_result(req_msg_id, &body[start..])?])
            }
            BAD_MSG_NOTIFICATION => {
                let bad_msg_id = reader.read_u64()?;
                let _seqno = reader.read_u32()?;
                let code = reader.read_u32()? as i32;
                reader.finish()?;
                self.resync_clock(bad_msg_id, code)
            }
            BAD_SERVER_SALT => {
                let bad_msg_id = reader.read_u64()?;
                let _seqno = reader.read_u32()?;
                let _code = reader.read_u32()? as i32;
                let new_salt = reader.read_u64()?;
                reader.finish()?;
                self.server_salt = new_salt.to_le_bytes();
                let mut events = vec![Event::ServerSaltUpdated {
                    bad_msg_id,
                    server_salt: self.server_salt,
                }];
                events.extend(self.resend(bad_msg_id)?);
                Ok(events)
            }
            other => Err(CoreError::UnexpectedConstructor(other).into()),
        }
    }

    /// `bad_msg_notification` 16/17: geser jam ke batas jendela lalu kirim
    /// ulang. Kode lain di luar cakupan M1 → error terkunci.
    fn resync_clock(&mut self, bad_msg_id: u64, code: i32) -> Result<Vec<Event>, ClientError> {
        let target = match code {
            16 => msg_id_time(bad_msg_id) + MAX_PAST_SECS + 10,
            17 => msg_id_time(bad_msg_id) - MAX_FUTURE_SECS - 10,
            other => return Err(ClientError::BadMsgCode(other)),
        };
        self.time_offset = target - self.now_unix;
        // Basis waktu berpindah — buang monotonitas lama agar msg_id baru
        // memakai detik hasil resync (terutama untuk kode 17 yang mundur).
        self.last_msg_id = 0;
        let mut events = vec![Event::TimeResync {
            bad_msg_id,
            time_offset: self.time_offset,
        }];
        events.extend(self.resend(bad_msg_id)?);
        Ok(events)
    }

    /// Segel ulang permintaan yang ditolak server dengan `msg_id` baru.
    fn resend(&mut self, old_msg_id: u64) -> Result<Vec<Event>, ClientError> {
        let Some(pending) = self.in_flight.remove(&old_msg_id) else {
            return Err(ClientError::Session("pesan ditolak tidak di antrean"));
        };
        let new_msg_id = self.next_msg_id();
        let packet = self.seal_out(&pending.body, pending.seq_no, new_msg_id)?;
        self.in_flight.insert(new_msg_id, pending);
        self.outbox.push_back(packet);
        Ok(vec![Event::MessageResent {
            old_msg_id,
            new_msg_id,
        }])
    }

    /// `seq_no` untuk pesan konten-terkait: `2n+1`.
    fn next_content_seq(&mut self) -> u32 {
        let seq = self.content_count * 2 + 1;
        self.content_count += 1;
        seq
    }

    /// `msg_id` klien berikutnya (genap, monotonik, dari jam efektif).
    fn next_msg_id(&mut self) -> u64 {
        let id = next_client_msg_id(self.last_msg_id, self.now_unix + self.time_offset);
        self.last_msg_id = id;
        id
    }

    /// Segel body keluar dengan param sesi saat ini.
    fn seal_out(&mut self, body: &[u8], seq_no: u32, msg_id: u64) -> Result<Vec<u8>, ClientError> {
        let padding = self.take_random(32)?;
        let record = self
            .record
            .as_ref()
            .ok_or(ClientError::Phase("record layer hilang"))?;
        let packet = record.seal(&SealParams {
            direction: Direction::ClientToServer,
            server_salt: self.server_salt,
            session_id: self.session_id,
            msg_id,
            seq_no,
            body,
            padding: &padding,
        })?;
        Ok(packet)
    }

    /// Ambil `n` byte dari pool entropy (cursor maju; gagal bila habis).
    fn take_random(&mut self, n: usize) -> Result<Vec<u8>, ClientError> {
        let end = self
            .random_cursor
            .checked_add(n)
            .filter(|end| *end <= self.random.len())
            .ok_or(ClientError::EntropyExhausted)?;
        let start = self.random_cursor;
        self.random_cursor = end;
        Ok(self.random[start..end].to_vec())
    }
}

/// Klasifikasi isi `rpc_result`: error terstruktur vs hasil sukses.
fn classify_rpc_result(req_msg_id: u64, result: &[u8]) -> Result<Event, ClientError> {
    let mut reader = ByteReader::new(result);
    if reader.read_u32()? != RPC_ERROR {
        return Ok(Event::RpcResult {
            req_msg_id,
            body: result.to_vec(),
        });
    }
    let code = reader.read_u32()? as i32;
    let message_bytes = reader.read_tl_bytes()?.to_vec();
    reader.align4()?;
    reader.finish()?;
    let message = String::from_utf8(message_bytes)
        .map_err(|_| ClientError::Session("pesan rpc_error bukan UTF-8"))?;
    if let Some(seconds) = flood_seconds(&message, "FLOOD_PREMIUM_WAIT_") {
        return Ok(Event::FloodWait {
            req_msg_id,
            seconds,
            premium: true,
        });
    }
    if let Some(seconds) = flood_seconds(&message, "FLOOD_WAIT_") {
        return Ok(Event::FloodWait {
            req_msg_id,
            seconds,
            premium: false,
        });
    }
    if let Some((kind, dc)) = migrate_target(&message) {
        return Ok(Event::Migrate {
            req_msg_id,
            kind,
            dc,
        });
    }
    Ok(Event::RpcError {
        req_msg_id,
        code,
        message,
    })
}

/// Detik `X` dari pesan `PREFIX_X` bila cocok dan numerik.
fn flood_seconds(message: &str, prefix: &str) -> Option<u64> {
    message.strip_prefix(prefix)?.parse().ok()
}

/// Bentuk `KIND_MIGRATE_DC` → jenis + DC tujuan.
fn migrate_target(message: &str) -> Option<(MigrateKind, i32)> {
    let variants = [
        ("FILE_MIGRATE_", MigrateKind::File),
        ("PHONE_MIGRATE_", MigrateKind::Phone),
        ("USER_MIGRATE_", MigrateKind::User),
        ("NETWORK_MIGRATE_", MigrateKind::Network),
    ];
    for (prefix, kind) in variants {
        if let Some(rest) = message.strip_prefix(prefix)
            && let Ok(dc) = rest.parse::<i32>()
        {
            return Some((kind, dc));
        }
    }
    None
}
