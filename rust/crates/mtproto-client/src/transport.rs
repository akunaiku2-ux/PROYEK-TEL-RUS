//! Driver TCP async di atas mesin sans-IO [`Engine`](crate::Engine) (M7):
//! satu tugas per koneksi DC yang memompa paket dua arah dan mencocokkan
//! hasil RPC berdasarkan `msg_id`. Engine sans-IO sengaja tanpa socket —
//! driver inilah yang memenuhi tanggung jawab transport untuk konsumen
//! tokio (`drive-core`).
//!
//! Framing kabel: intermediate standar Telegram — panjang `u32`
//! little-endian diikuti paket mentah (termasuk padding di dalam panjang).

use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use mtproto_core::rsa::Keyring;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, oneshot};
use tokio::time::timeout;

use crate::engine::StoredSession;
use crate::error::ClientError;
use crate::{Engine, Entropy, Event};

/// Batas ukuran satu paket dari kabel (paranoid terhadap framing rusak).
const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;
/// Timeout RPC default per panggilan (detik).
const DEFAULT_RPC_TIMEOUT_SECS: u64 = 30;

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Isi buffer dari CSPRNG (`getrandom`).
pub fn csprng_bytes(n: usize) -> Result<Vec<u8>, ClientError> {
    let mut buf = vec![0u8; n];
    getrandom::fill(&mut buf)
        .map_err(|e| ClientError::Transport(format!("entropi CSPRNG gagal: {e}")))?;
    Ok(buf)
}

/// Entropi handshake baru dari CSPRNG (produksi). Pool `random` 64 KiB
/// cukup untuk padding pesan dalam waktu lama antar-restore.
pub fn entropy_from_csprng() -> Result<Entropy, ClientError> {
    let mut nonce = [0u8; 16];
    let mut new_nonce = [0u8; 32];
    let mut dh_secret = [0u8; 32];
    let mut sid = [0u8; 8];
    for target in [
        &mut nonce[..],
        &mut new_nonce[..],
        &mut dh_secret[..],
        &mut sid[..],
    ] {
        getrandom::fill(target)
            .map_err(|e| ClientError::Transport(format!("entropi CSPRNG gagal: {e}")))?;
    }
    Ok(Entropy {
        nonce,
        new_nonce,
        dh_secret,
        random: csprng_bytes(64 * 1024)?,
        session_id: u64::from_le_bytes(sid),
    })
}

/// Alamat DC produksi bawaan yang diketahui publik (port 443, framing
/// intermediate). Pemilihan DC rumah yang benar mengikuti
/// `help.getConfig` — pekerjaan lanjutan; pemanggil dapat meng-override
/// alamat ini sepenuhnya (tes memakai loopback).
#[must_use]
pub fn default_dc_addr(dc_id: i32) -> Option<SocketAddr> {
    let ip: &str = match dc_id {
        1 => "149.154.175.50",
        2 => "149.154.167.51",
        3 => "149.154.175.100",
        4 => "149.154.163.50",
        5 => "149.154.171.5",
        _ => return None,
    };
    format!("{ip}:443").parse().ok()
}

async fn write_frame<W: AsyncWriteExt + Unpin>(
    w: &mut W,
    packet: &[u8],
) -> Result<(), ClientError> {
    let header = (packet.len() as u32).to_le_bytes();
    w.write_all(&header)
        .await
        .map_err(|e| ClientError::Transport(format!("tulis header paket: {e}")))?;
    w.write_all(packet)
        .await
        .map_err(|e| ClientError::Transport(format!("tulis paket: {e}")))?;
    w.flush()
        .await
        .map_err(|e| ClientError::Transport(format!("flush paket: {e}")))?;
    Ok(())
}

async fn read_frame<R: AsyncReadExt + Unpin>(r: &mut R) -> Result<Vec<u8>, ClientError> {
    let mut header = [0u8; 4];
    r.read_exact(&mut header)
        .await
        .map_err(|e| ClientError::Transport(format!("baca header paket: {e}")))?;
    let len = u32::from_le_bytes(header) as usize;
    if len == 0 || len > MAX_FRAME_BYTES {
        return Err(ClientError::Transport(format!(
            "panjang paket tidak wajar: {len}"
        )));
    }
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf)
        .await
        .map_err(|e| ClientError::Transport(format!("baca paket: {e}")))?;
    Ok(buf)
}

/// Perintah ke tugas pengendali koneksi.
enum Cmd {
    /// Ajukan satu RPC (body TL mentah) dan jawab hasilnya.
    Call {
        /// Body TL fungsi yang dipanggil.
        body: Vec<u8>,
        /// Kanal jawaban.
        resp: oneshot::Sender<Result<Vec<u8>, ClientError>>,
    },
    /// Minta snapshot sesi siap-persistensi.
    Info {
        /// Kanal jawaban (`None` bila belum Ready).
        resp: oneshot::Sender<Option<StoredSession>>,
    },
}

/// Pesan dari tugas pembaca kabel.
enum PacketMsg {
    /// Satu paket masuk utuh.
    Packet(Vec<u8>),
    /// Pembacaan gagal permanen (EOF/rusak).
    Failed(ClientError),
}

/// Parameter `initConnection` milik driver (string milik sendiri).
#[derive(Debug, Clone)]
pub struct InitParams {
    /// `api_id` aplikasi.
    pub api_id: i32,
    /// `device_model`.
    pub device_model: String,
    /// `system_version`.
    pub system_version: String,
    /// `app_version`.
    pub app_version: String,
}

impl InitParams {
    fn as_rpc(&self) -> crate::rpc::InitConnectionParams<'_> {
        crate::rpc::InitConnectionParams {
            api_id: self.api_id,
            device_name: &self.device_model,
            system_version: &self.system_version,
            app_version: &self.app_version,
            system_lang_code: "en",
            lang_pack: "",
            lang_code: "en",
        }
    }
}

/// Handle satu koneksi DC hidup. Bungkus dalam `Arc` di pemanggil untuk
/// dipakai dari banyak tugas; `call` aman dipanggil konkuren.
pub struct DcDriver {
    cmd_tx: mpsc::Sender<Cmd>,
    dc: i32,
    rpc_timeout: Duration,
    init: InitParams,
    inited: std::sync::atomic::AtomicBool,
}

impl DcDriver {
    /// Sambungkan ke DC baru: handshake DH penuh sampai sesi Ready.
    /// `addr` bebas (produksi: [`default_dc_addr`]; tes: loopback mock).
    pub async fn connect(
        addr: SocketAddr,
        dc: i32,
        keyring: Keyring,
        entropy: Entropy,
        init: InitParams,
    ) -> Result<Self, ClientError> {
        let engine = Engine::new(keyring, dc, entropy, now_unix())?;
        Self::spawn(addr, dc, engine, init).await
    }

    /// Sambungkan ulang dengan sesi tersimpan (tanpa handshake baru);
    /// entropi padding baru digenerate dari CSPRNG.
    pub async fn restore(
        addr: SocketAddr,
        dc: i32,
        stored: &StoredSession,
        keyring: Keyring,
        init: InitParams,
    ) -> Result<Self, ClientError> {
        let engine = Engine::restore(
            keyring,
            dc,
            &stored.auth_key,
            stored.server_salt,
            stored.session_id,
            stored.time_offset,
            csprng_bytes(64 * 1024)?,
        )?;
        Self::spawn(addr, dc, engine, init).await
    }

    async fn spawn(
        addr: SocketAddr,
        dc: i32,
        engine: Engine,
        init: InitParams,
    ) -> Result<Self, ClientError> {
        let stream = timeout(
            Duration::from_secs(crate::DEFAULT_CONNECT_TIMEOUT_SECS),
            TcpStream::connect(addr),
        )
        .await
        .map_err(|_| ClientError::Transport("timeout koneksi DC".to_string()))?
        .map_err(|e| ClientError::Transport(format!("koneksi DC gagal: {e}")))?;
        let (cmd_tx, cmd_rx) = mpsc::channel::<Cmd>(64);
        let (ready_tx, ready_rx) = oneshot::channel();
        tokio::spawn(run_actor(engine, stream, cmd_rx, Some(ready_tx)));
        let driver = Self {
            cmd_tx,
            dc,
            rpc_timeout: Duration::from_secs(DEFAULT_RPC_TIMEOUT_SECS),
            init,
            inited: std::sync::atomic::AtomicBool::new(false),
        };
        timeout(
            Duration::from_secs(crate::DEFAULT_CONNECT_TIMEOUT_SECS),
            ready_rx,
        )
        .await
        .map_err(|_| ClientError::Transport("timeout handshake DC".to_string()))?
        .map_err(|_| ClientError::Transport("pengendali DC berhenti".to_string()))??;
        Ok(driver)
    }

    /// Panggil satu RPC dan tunggu hasilnya (timeout
    /// [`DEFAULT_RPC_TIMEOUT_SECS`]). Error server terpetakan:
    /// `Rpc` / `FloodWait` / `Migrate`.
    pub async fn call(&self, body: Vec<u8>) -> Result<Vec<u8>, ClientError> {
        // RPC api pertama pada koneksi baru wajib dibungkus
        // invokeWithLayer(initConnection(query)) — server menolak
        // selain itu (CONNECTION_NOT_INITED).
        let body = if self.inited.swap(true, std::sync::atomic::Ordering::SeqCst) {
            body
        } else {
            crate::rpc::invoke_with_init(&self.init.as_rpc(), &body)?
        };
        self.send_raw(body).await
    }

    async fn send_raw(&self, body: Vec<u8>) -> Result<Vec<u8>, ClientError> {
        let (resp_tx, resp_rx) = oneshot::channel();
        self.cmd_tx
            .send(Cmd::Call {
                body,
                resp: resp_tx,
            })
            .await
            .map_err(|_| ClientError::Transport("pengendali DC berhenti".to_string()))?;
        timeout(self.rpc_timeout, resp_rx)
            .await
            .map_err(|_| ClientError::Timeout(DEFAULT_RPC_TIMEOUT_SECS))?
            .map_err(|_| ClientError::Transport("pengendali DC berhenti".to_string()))?
    }

    /// Snapshot sesi untuk persistensi (`None` bila belum Ready).
    pub async fn session(&self) -> Result<Option<StoredSession>, ClientError> {
        let (resp_tx, resp_rx) = oneshot::channel();
        self.cmd_tx
            .send(Cmd::Info { resp: resp_tx })
            .await
            .map_err(|_| ClientError::Transport("pengendali DC berhenti".to_string()))?;
        resp_rx
            .await
            .map_err(|_| ClientError::Transport("pengendali DC berhenti".to_string()))
    }

    /// DC pemilik koneksi ini.
    #[must_use]
    pub fn dc(&self) -> i32 {
        self.dc
    }

    /// `ping`/`pong` sebagai pemeriksaan hidup koneksi.
    pub async fn ping(&self) -> Result<(), ClientError> {
        self.send_raw(crate::rpc::ping_body(now_unix())?).await?;
        Ok(())
    }
}

type PendingMap = HashMap<u64, oneshot::Sender<Result<Vec<u8>, ClientError>>>;

fn fail_all(pending: &mut PendingMap, make_err: impl Fn() -> ClientError) {
    for (_, sender) in pending.drain() {
        let _ = sender.send(Err(make_err()));
    }
}

fn dispatch(
    ev: Event,
    pending: &mut PendingMap,
    ready: &mut Option<oneshot::Sender<Result<(), ClientError>>>,
) {
    match ev {
        Event::HandshakeComplete { .. } => {
            if let Some(r) = ready.take() {
                let _ = r.send(Ok(()));
            }
        }
        // Engine mengirim ulang dengan msg_id baru — pindahkan sender
        // pending ke kunci baru agar respons akhir terkorelasi.
        Event::MessageResent {
            old_msg_id,
            new_msg_id,
        } => {
            if let Some(sender) = pending.remove(&old_msg_id) {
                pending.insert(new_msg_id, sender);
            }
        }
        Event::RpcResult { req_msg_id, body } => {
            if let Some(sender) = pending.remove(&req_msg_id) {
                let _ = sender.send(Ok(body));
            }
        }
        Event::RpcError {
            req_msg_id,
            code,
            message,
        } => {
            if let Some(sender) = pending.remove(&req_msg_id) {
                let _ = sender.send(Err(ClientError::Rpc { code, message }));
            }
        }
        Event::FloodWait {
            req_msg_id,
            seconds,
            premium,
        } => {
            if let Some(sender) = pending.remove(&req_msg_id) {
                let _ = sender.send(Err(ClientError::FloodWait { seconds, premium }));
            }
        }
        Event::Migrate {
            req_msg_id,
            kind,
            dc,
        } => {
            if let Some(sender) = pending.remove(&req_msg_id) {
                let _ = sender.send(Err(ClientError::Migrate { kind, dc }));
            }
        }
        Event::TimeResync { .. }
        | Event::ServerSaltUpdated { .. }
        | Event::MessageResent { .. } => {}
    }
}

async fn run_actor(
    mut engine: Engine,
    stream: TcpStream,
    mut cmd_rx: mpsc::Receiver<Cmd>,
    mut ready: Option<oneshot::Sender<Result<(), ClientError>>>,
) {
    let already_ready = engine.is_ready();
    let (mut rd, mut wr) = tokio::io::split(stream);
    // Tugas pembaca terpisah: membaca frame tidak boleh dibatalkan
    // `select!` di tengah jalan (byte header yang sudah terbaca akan
    // hilang dan framing rusak permanen).
    let (pkt_tx, mut pkt_rx) = mpsc::channel::<PacketMsg>(64);
    tokio::spawn(async move {
        loop {
            match read_frame(&mut rd).await {
                Ok(packet) => {
                    if pkt_tx.send(PacketMsg::Packet(packet)).await.is_err() {
                        return;
                    }
                }
                Err(e) => {
                    let _ = pkt_tx.send(PacketMsg::Failed(e)).await;
                    return;
                }
            }
        }
    });

    let mut pending: PendingMap = HashMap::new();
    if already_ready && let Some(r) = ready.take() {
        let _ = r.send(Ok(()));
    }

    loop {
        // Siram outbox engine ke kabel sebelum menunggu apa pun.
        let mut write_failed = false;
        while let Some(packet) = engine.poll() {
            if write_frame(&mut wr, &packet).await.is_err() {
                write_failed = true;
                break;
            }
        }
        if write_failed {
            fail_all(&mut pending, || {
                ClientError::Transport("tulis ke DC gagal".to_string())
            });
            if let Some(r) = ready.take() {
                let _ = r.send(Err(ClientError::Transport("tulis ke DC gagal".to_string())));
            }
            return;
        }

        tokio::select! {
            cmd = cmd_rx.recv() => match cmd {
                None => {
                    fail_all(&mut pending, || {
                        ClientError::Transport("pengendali DC ditutup".to_string())
                    });
                    return;
                }
                Some(Cmd::Call { body, resp }) => {
                    match engine.request(body, now_unix()) {
                        Ok(id) => {
                            pending.insert(id, resp);
                        }
                        Err(e) => {
                            let _ = resp.send(Err(e));
                        }
                    }
                }
                Some(Cmd::Info { resp }) => {
                    let _ = resp.send(engine.stored_session());
                }
            },
            msg = pkt_rx.recv() => match msg {
                Some(PacketMsg::Packet(packet)) => {
                    match engine.handle_packet(&packet, now_unix()) {
                        Ok(events) => {
                            for ev in events {
                                dispatch(ev, &mut pending, &mut ready);
                            }
                        }
                        Err(e) => {
                            fail_all(&mut pending, || {
                                ClientError::Transport("mesin protokol berhenti".to_string())
                            });
                            if let Some(r) = ready.take() {
                                let _ = r.send(Err(e));
                            }
                            return;
                        }
                    }
                }
                Some(PacketMsg::Failed(e)) => {
                    fail_all(&mut pending, || {
                        ClientError::Transport("koneksi DC putus".to_string())
                    });
                    if let Some(r) = ready.take() {
                        let _ = r.send(Err(e));
                    }
                    return;
                }
                None => {
                    fail_all(&mut pending, || {
                        ClientError::Transport("koneksi DC putus".to_string())
                    });
                    if let Some(r) = ready.take() {
                        let _ = r.send(Err(ClientError::Transport(
                            "pembaca DC berhenti".to_string(),
                        )));
                    }
                    return;
                }
            },
        }
    }
}
