//! Mock server MTProto loopback (test-only): memerankan sisi server
//! Telegram di atas `mtproto-core` — handshake DH dengan prima resmi,
//! RSA_PAD dekripsi privat, record layer, dan skenario respons RPC.
//!
//! Bukan tes terhadap layanan Telegram nyata (Master Prompt §0.4 butir 12):
//! seluruh percakapan terjadi di `127.0.0.1` dengan kunci RSA mock.

// Item skenario dipakai bergantian antar binary test (mock_loopback,
// transport_driver, auth_flow): yang tak dipakai satu binary bukan
// dead code di binary lain.
#![allow(dead_code)]

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use mtproto_core::binary::{ByteReader, ByteWriter};
use mtproto_core::kdf::{Direction, auth_key_id};
use mtproto_core::msg_id::msg_id_time;
use mtproto_core::record::{RecordLayer, SealParams, open_unencrypted, seal_unencrypted};
use mtproto_core::rsa::{rsa_decrypt_private, rsa_unpad};
use mtproto_core::{CoreError, ige};
use pbkdf2::pbkdf2_hmac;
use serde::Deserialize;
use sha1::{Digest, Sha1};
use sha2::{Sha256, Sha512};

/// Jam dasar seluruh mock (Unix detik; muat dalam `i32` TL `server_time`).
pub const TEST_TIME: i64 = 1_800_000_000;

/// Salt pengganti yang dipakai skenario `BadServerSalt`.
pub const REPLACEMENT_SALT: [u8; 8] = [0x11; 8];

/// Skenario respons RPC setelah handshake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scenario {
    /// `rpc_result` sukses langsung.
    Plain,
    /// `bad_server_salt` lalu hasil pada kirim ulang.
    BadServerSalt,
    /// `bad_msg_notification` kode 16 (terlalu tua) + lompatan jam server.
    ClockResync,
    /// `rpc_error` `FLOOD_WAIT_5`.
    FloodWait,
    /// `rpc_error` `FILE_MIGRATE_2`.
    Migrate,
    /// Alur auth penuh: sendCode → signIn (salah, lalu benar→2FA) →
    /// getPassword + checkPassword SRP (salah, lalu benar).
    AuthFlow,
    /// Login QR: exportLoginToken → import (pending) → import (authorized).
    QrLogin,
    /// Login QR kedaluwarsa: import → rpc_error LOGIN_TOKEN_EXPIRED.
    QrLoginExpired,
    /// sendCode (hash-1) → resendCode (hash-2) → signIn(hash-2) sukses.
    ResendFlow,
    /// Channel nyata: createChannel → sendMessage → getHistory berulang.
    ChannelCreate,
}

/// Berkas kunci RSA mock (format `Keyring::from_json` + `d_hex` privat).
const FIXTURE_JSON: &str = include_str!("../fixtures/mock_rsa_key.json");
/// Prima DH resmi Telegram (dari fixture handshake `mtproto-core`).
const DH_PRIME_HEX: &str = include_str!("../fixtures/dh_prime.txt");

/// `req_pq_multi#be7e8ef1`.
const REQ_PQ_MULTI: u32 = 0xbe7e_8ef1;
/// `resPQ#05162463`.
const RES_PQ: u32 = 0x0516_2463;
/// `req_DH_params#d712e4be`.
const REQ_DH_PARAMS: u32 = 0xd712_e4be;
/// `server_DH_params_ok#d0e8075c`.
const SERVER_DH_PARAMS_OK: u32 = 0xd0e8_075c;
/// `server_DH_inner_data#b5890dba`.
const SERVER_DH_INNER_DATA: u32 = 0xb589_0dba;
/// `set_client_DH_params#f5045f1f`.
const SET_CLIENT_DH_PARAMS: u32 = 0xf504_5f1f;
/// `client_DH_inner_data#6643b654`.
const CLIENT_DH_INNER_DATA: u32 = 0x6643_b654;
/// `dh_gen_ok#3bcbf734`.
const DH_GEN_OK: u32 = 0x3bcb_f734;
/// `p_q_inner_data_dc#a9f55f95`.
const P_Q_INNER_DATA_DC: u32 = 0xa9f5_5f95;
/// `rpc_result#f35c6d01`.
const RPC_RESULT: u32 = 0xf35c_6d01;
/// `rpc_error#2144ca19`.
const RPC_ERROR: u32 = 0x2144_ca19;
/// `bad_msg_notification#a7eff811`.
const BAD_MSG_NOTIFICATION: u32 = 0xa7ef_f811;
/// `bad_server_salt#edab447b`.
const BAD_SERVER_SALT: u32 = 0xedab_447b;
/// `vector#1cb5c415` (peti `Vector<long>`).
const VECTOR_LONG: u32 = 0x1cb5_c415;
/// `help.getConfig#c4f9186b`.
pub const HELP_GET_CONFIG: u32 = 0xc4f9_186b;
/// Ctor `channels.createChannel` (skenario `ChannelCreate`).
const CHANNELS_CREATE_CHANNEL: u32 = 0x9100_6707;
/// Ctor `messages.sendMessage`.
const MESSAGES_SEND_MESSAGE: u32 = 0x545c_d15a;
/// Ctor `messages.getHistory`.
const MESSAGES_GET_HISTORY: u32 = 0x4423_e6c5;
/// Ctor `inputPeerChannel`.
const INPUT_PEER_CHANNEL: u32 = 0x27bc_bbfc;
/// Ctor `peerChannel`.
const PEER_CHANNEL: u32 = 0xa2a5_371e;
/// Ctor `updates.Updates`.
const UPDATES_CTOR: u32 = 0x74ae_4240;
/// Ctor `updateChannelTooLong`.
const UPDATE_CHANNEL_TOO_LONG: u32 = 0x108d_941f;
/// Ctor `updateNewChannelMessage`.
const UPDATE_NEW_CHANNEL_MESSAGE: u32 = 0x62ba_04d9;
/// Ctor `message`.
const MESSAGE_CTOR_MOCK: u32 = 0x95ef_6f2b;
/// Ctor `messages.messages`.
const MESSAGES_MESSAGES_MOCK: u32 = 0x1d73_e7ea;
/// Ctor `channel`.
const CHANNEL_CTOR_MOCK: u32 = 0x1c32_b11c;
/// Id channel Telegram mock (skenario `ChannelCreate`).
pub const MOCK_CHANNEL_ID: i64 = 777001;
/// Access hash channel mock.
pub const MOCK_ACCESS_HASH: i64 = 555000111;
/// `invokeWithLayer#da9b0d0d` — pembungkus wajib RPC pertama.
const INVOKE_WITH_LAYER: u32 = 0xda9b_0d0d;
/// `initConnection#c1cd5ea9`.
const INIT_CONNECTION: u32 = 0xc1cd_5ea9;
/// `boolTrue#997275b5` — objek hasil semu untuk `rpc_result`.
const BOOL_TRUE: u32 = 0x9972_75b5;
/// `auth.sendCode#a677244f` (schemas/api.tl).
const AUTH_SEND_CODE: u32 = 0xa677_244f;
/// `auth.signIn#8d52a951`.
const AUTH_SIGN_IN: u32 = 0x8d52_a951;
/// `auth.checkPassword#d18b4d16`.
const AUTH_CHECK_PASSWORD: u32 = 0xd18b_4d16;
/// `auth.resendCode#cae47523`.
const AUTH_RESEND_CODE: u32 = 0xcae4_7523;
/// `account.getPassword#548a30f5`.
const ACCOUNT_GET_PASSWORD: u32 = 0x548a_30f5;
/// `codeSettings#ad253d78`.
const CODE_SETTINGS_CTOR: u32 = 0xad25_3d78;
/// `auth.sentCode#5e002502`.
const AUTH_SENT_CODE: u32 = 0x5e00_2502;
/// `auth.sentCodeTypeSms#c000bba2`.
const SENT_CODE_TYPE_SMS: u32 = 0xc000_bba2;
/// `auth.authorization#2ea2c0d4`.
const AUTH_AUTHORIZATION: u32 = 0x2ea2_c0d4;
/// `user#31774388`.
const USER_CTOR: u32 = 0x3177_4388;
/// `account.password#957b50fb`.
const ACCOUNT_PASSWORD: u32 = 0x957b_50fb;
/// `passwordKdfAlgoSHA256...ModPow#3a912d4a`.
const KDF_ALGO_SHA256_PBKDF2: u32 = 0x3a91_2d4a;
/// `inputCheckPasswordSRP#d27ff082`.
const INPUT_CHECK_PASSWORD_SRP: u32 = 0xd27f_f082;
/// `auth.exportLoginToken#b7e085fe`.
const AUTH_EXPORT_LOGIN_TOKEN: u32 = 0xb7e0_85fe;
/// `auth.importLoginToken#95ac5ce4`.
const AUTH_IMPORT_LOGIN_TOKEN: u32 = 0x95ac_5ce4;
/// `auth.loginToken#629f1980`.
const AUTH_LOGIN_TOKEN: u32 = 0x629f_1980;
/// `vector#1cb5c415` untuk `except_ids`.
const VECTOR_LONG_CTOR: u32 = 0x1cb5_c415;
/// Token QR tetap skenario QrLogin.
pub const QR_TOKEN: [u8; 32] = [0xAB; 32];
/// User id hasil otorisasi QR mock.
pub const QR_USER_ID: i64 = 888;

/// Kode telepon benar pada skenario `AuthFlow`.
pub const AUTH_FLOW_PHONE_CODE_OK: &str = "12345";
/// Password 2FA benar pada skenario `AuthFlow`.
pub const AUTH_FLOW_PASSWORD: &str = "secret2fa";
/// `phone_code_hash` yang dikembalikan mock pada `AuthFlow`.
pub const AUTH_FLOW_PHONE_CODE_HASH: &str = "test-hash-1";
/// Id user pada `auth.Authorization` mock.
pub const AUTH_FLOW_USER_ID: i64 = 777;

/// Salt SRP tetap skenario AuthFlow (deterministik).
const SRP_SALT1: [u8; 16] = [0xA1; 16];
/// Salt SRP kedua.
const SRP_SALT2: [u8; 16] = [0xB2; 16];
/// Rahasia `b` server tetap (`B = g^b mod p`).
const SRP_B_SECRET: [u8; 32] = [0x33; 32];
/// Generator SRP skenario AuthFlow. Dipilih valid untuk prima fixture
/// (`p % 3 == 2` → g=3 residu kuadratik per `validate_dh` mtproto-core;
/// g=2 tidak valid untuk prima ini karena `p % 8 == 3`).
const SRP_G: u32 = 3;
/// `srp_id` tetap skenario AuthFlow.
const SRP_ID: i64 = 424_242;

/// Prima `p` dan `q` mock (keduanya prima ganjil; `pq ≤ u64::MAX` agar
/// faktorisasi Brent di `mtproto-core` menerimanya).
const MOCK_P: u64 = 2_147_483_647; // 2^31 − 1 (Mersenne)
const MOCK_Q: u64 = 4_294_967_291; // 2^32 − 5
/// Generator DH mock (`g ∈ {2..7}`).
const MOCK_G: u32 = 3;
/// Rahasia DH server mock (deterministik untuk test reproduktif).
const MOCK_DH_SECRET: [u8; 32] = [0x42; 32];

/// Fixture `mock_rsa_key.json` (kunci publik + eksponen privat test).
#[derive(Deserialize)]
struct Fixture {
    keys: Vec<KeyEntry>,
}

/// Satu entri kunci mock.
#[derive(Deserialize)]
struct KeyEntry {
    /// Modulus hex.
    n_hex: String,
    /// Eksponen privat hex (hanya untuk dekripsi sisi server).
    d_hex: String,
    /// Fingerprint hex 8 byte.
    fingerprint_hex: String,
}

/// Jalankan mock di loopback; mengembalikan alamat + handle yang pada
/// akhirnya menghasilkan `auth_key_id` server (dibandingkan dengan klien).
pub fn spawn_mock(
    scenario: Scenario,
    time_jump_secs: i64,
) -> (SocketAddr, JoinHandle<Result<i64, String>>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind mock loopback");
    let addr = listener.local_addr().expect("alamat mock");
    let handle = thread::spawn(move || {
        let (stream, _) = listener.accept().expect("terima koneksi");
        let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(60)));
        let result = serve(stream, scenario, time_jump_secs);
        if let Err(e) = &result {
            eprintln!("mock: serve berakhir error: {e}");
        }
        result
    });
    (addr, handle)
}

/// Baca satu paket framing `u32` panjang little-endian (intermediate).
pub fn read_packet(stream: &mut TcpStream) -> Result<Vec<u8>, String> {
    let mut len_bytes = [0u8; 4];
    stream
        .read_exact(&mut len_bytes)
        .map_err(|e| format!("baca panjang: {e}"))?;
    let len = u32::from_le_bytes(len_bytes) as usize;
    if len > 16 * 1024 * 1024 {
        return Err(format!("panjang paket tidak wajar: {len}"));
    }
    let mut buf = vec![0u8; len];
    stream
        .read_exact(&mut buf)
        .map_err(|e| format!("baca isi paket: {e}"))?;
    Ok(buf)
}

/// Tulis satu paket dengan framing panjang.
pub fn write_packet(stream: &mut TcpStream, packet: &[u8]) -> Result<(), String> {
    let len = (packet.len() as u32).to_le_bytes();
    stream
        .write_all(&len)
        .map_err(|e| format!("tulis panjang: {e}"))?;
    stream
        .write_all(packet)
        .map_err(|e| format!("tulis isi: {e}"))?;
    stream.flush().map_err(|e| format!("flush: {e}"))
}

/// Sisi server: handshake penuh lalu skenario RPC.
fn serve(mut stream: TcpStream, scenario: Scenario, jump: i64) -> Result<i64, String> {
    let fixture: Fixture = serde_json::from_str(FIXTURE_JSON).map_err(|e| format!("{e}"))?;
    let key = fixture.keys.first().ok_or("fixture tanpa kunci")?;
    let modulus = num_bigint::BigUint::from_bytes_be(&hex(&key.n_hex)?);
    let private = num_bigint::BigUint::from_bytes_be(&hex(&key.d_hex)?);
    let fingerprint = i64::from_le_bytes(hex8(&key.fingerprint_hex)?);

    let prime = num_bigint::BigUint::from_bytes_be(&hex(DH_PRIME_HEX)?);
    let generator = num_bigint::BigUint::from(MOCK_G);
    let secret = num_bigint::BigUint::from_bytes_be(&MOCK_DH_SECRET);
    let authority_now = TEST_TIME + jump;

    // ---- langkah 1: req_pq_multi → resPQ
    eprintln!("mock: menunggu req_pq_multi");
    let packet = read_packet(&mut stream)?;
    eprintln!("mock: req_pq_multi diterima");
    let message = open_unencrypted(&packet).map_err(err_core)?;
    let mut reader = ByteReader::new(&message.body);
    if reader.read_u32().map_err(err_core)? != REQ_PQ_MULTI {
        return Err("bukan req_pq_multi".into());
    }
    let nonce = read_arr16(&mut reader)?;
    let server_nonce = [0x66u8; 16];
    let pq_value = MOCK_P * MOCK_Q;
    let mut body = ByteWriter::new();
    body.write_u32(RES_PQ);
    body.write_bytes(&nonce);
    body.write_bytes(&server_nonce);
    write_tl_aligned(&mut body, &pq_value.to_be_bytes())?;
    body.write_u32(VECTOR_LONG);
    body.write_u32(1);
    body.write_i64(fingerprint);
    let mut counter = 1u64;
    let reply = seal_unencrypted(server_msg_id(&mut counter, TEST_TIME), body.as_slice())
        .map_err(err_core)?;
    write_packet(&mut stream, &reply)?;
    eprintln!("mock: resPQ terkirim");

    // ---- langkah 2: req_DH_params → server_DH_params_ok
    eprintln!("mock: menunggu req_DH_params");
    let packet = read_packet(&mut stream)?;
    eprintln!("mock: req_DH_params diterima");
    let message = open_unencrypted(&packet).map_err(err_core)?;
    let mut reader = ByteReader::new(&message.body);
    if reader.read_u32().map_err(err_core)? != REQ_DH_PARAMS {
        return Err("bukan req_DH_params".into());
    }
    if read_arr16(&mut reader)? != nonce {
        return Err("nonce req_DH tidak cocok".into());
    }
    if read_arr16(&mut reader)? != server_nonce {
        return Err("server_nonce req_DH tidak cocok".into());
    }
    let p_field = reader.read_tl_bytes().map_err(err_core)?.to_vec();
    reader.align4().map_err(err_core)?;
    let q_field = reader.read_tl_bytes().map_err(err_core)?.to_vec();
    reader.align4().map_err(err_core)?;
    if p_field[..] != MOCK_P.to_be_bytes()[4..] || q_field[..] != MOCK_Q.to_be_bytes()[4..] {
        return Err(format!(
            "p/q tidak sesuai: p_field={p_field:02x?} q_field={q_field:02x?} pos={}",
            reader.position()
        ));
    }
    if reader.read_i64().map_err(err_core)? != fingerprint {
        return Err("fingerprint berbeda".into());
    }
    let encrypted = reader.read_tl_bytes().map_err(err_core)?.to_vec();
    reader.align4().map_err(err_core)?;
    let key_aes = rsa_decrypt_private(&modulus, &private, &encrypted).map_err(err_core)?;
    let data_with_padding = rsa_unpad(&key_aes).map_err(err_core)?;
    let mut inner_reader = ByteReader::new(&data_with_padding);
    if inner_reader.read_u32().map_err(err_core)? != P_Q_INNER_DATA_DC {
        return Err("bukan p_q_inner_data_dc".into());
    }
    if read_tl_vec(&mut inner_reader)? != pq_value.to_be_bytes() {
        return Err("pq inner tidak sama dengan resPQ".into());
    }
    if read_tl_vec(&mut inner_reader)?[..] != MOCK_P.to_be_bytes()[4..] {
        return Err("p inner tidak sama".into());
    }
    if read_tl_vec(&mut inner_reader)?[..] != MOCK_Q.to_be_bytes()[4..] {
        return Err("q inner tidak sama".into());
    }
    if read_arr16(&mut inner_reader)? != nonce {
        return Err("nonce inner tidak cocok".into());
    }
    if read_arr16(&mut inner_reader)? != server_nonce {
        return Err("server_nonce inner tidak cocok".into());
    }
    let mut new_nonce = [0u8; 32];
    new_nonce.copy_from_slice(inner_reader.read_bytes(32).map_err(err_core)?);
    let _dc = inner_reader.read_u32().map_err(err_core)?;

    let g_a = generator.modpow(&secret, &prime);
    let mut dh_inner = ByteWriter::new();
    dh_inner.write_u32(SERVER_DH_INNER_DATA);
    dh_inner.write_bytes(&nonce);
    dh_inner.write_bytes(&server_nonce);
    dh_inner.write_u32(MOCK_G);
    write_tl_aligned(&mut dh_inner, &prime.to_bytes_be())?;
    write_tl_aligned(&mut dh_inner, &g_a.to_bytes_be())?;
    dh_inner.write_u32(TEST_TIME as u32);
    let dh_inner = dh_inner.into_vec();
    let mut answer = sha1(&dh_inner).to_vec();
    answer.extend_from_slice(&dh_inner);
    let pad = (16 - answer.len() % 16) % 16;
    answer.extend(std::iter::repeat_n(0u8, pad));
    let (tmp_key, tmp_iv) = tmp_aes_keys(&new_nonce, &server_nonce);
    eprintln!("mock: inner tervalidasi, bangun server_DH_inner");
    ige::encrypt(&tmp_key, &tmp_iv, &mut answer).map_err(err_core)?;
    let mut body = ByteWriter::new();
    body.write_u32(SERVER_DH_PARAMS_OK);
    body.write_bytes(&nonce);
    body.write_bytes(&server_nonce);
    write_tl_aligned(&mut body, &answer)?;
    let reply = seal_unencrypted(server_msg_id(&mut counter, TEST_TIME), body.as_slice())
        .map_err(err_core)?;
    write_packet(&mut stream, &reply)?;
    eprintln!("mock: server_DH_params_ok terkirim");

    // ---- langkah 3: set_client_DH_params → dh_gen_ok
    eprintln!("mock: menunggu set_client_DH_params");
    let packet = read_packet(&mut stream)?;
    eprintln!("mock: set_client_DH_params diterima");
    let message = open_unencrypted(&packet).map_err(err_core)?;
    let mut reader = ByteReader::new(&message.body);
    if reader.read_u32().map_err(err_core)? != SET_CLIENT_DH_PARAMS {
        return Err("bukan set_client_DH_params".into());
    }
    if read_arr16(&mut reader)? != nonce {
        return Err("nonce set_client tidak cocok".into());
    }
    if read_arr16(&mut reader)? != server_nonce {
        return Err("server_nonce set_client tidak cocok".into());
    }
    let plain_field = reader.read_tl_bytes().map_err(err_core)?.to_vec();
    reader.align4().map_err(err_core)?;
    let mut plain = plain_field;
    ige::decrypt(&tmp_key, &tmp_iv, &mut plain).map_err(err_core)?;
    if plain.len() < 20 {
        return Err("jawaban client_DH terlalu pendek".into());
    }
    let mut data_reader = ByteReader::new(&plain[20..]);
    if data_reader.read_u32().map_err(err_core)? != CLIENT_DH_INNER_DATA {
        return Err("bukan client_DH_inner_data".into());
    }
    if read_arr16(&mut data_reader)? != nonce {
        return Err("nonce client inner tidak cocok".into());
    }
    if read_arr16(&mut data_reader)? != server_nonce {
        return Err("server_nonce client inner tidak cocok".into());
    }
    let _retry = data_reader.read_u64().map_err(err_core)?;
    let g_b_field = read_tl_vec(&mut data_reader)?;
    let data_len = data_reader.position();
    if plain[..20] != sha1(&plain[20..20 + data_len]) {
        return Err("hash client_DH tidak cocok".into());
    }
    let g_b = num_bigint::BigUint::from_bytes_be(&g_b_field);
    let mut auth_key = g_b.modpow(&secret, &prime).to_bytes_be();
    if auth_key.len() > 256 {
        return Err("auth_key terlalu panjang".into());
    }
    while auth_key.len() < 256 {
        auth_key.insert(0, 0);
    }
    let aux = sha1(&auth_key);
    let mut hasher = Sha1::new();
    hasher.update(new_nonce);
    hasher.update([1u8]);
    hasher.update(&aux[..8]);
    let digest = hasher.finalize();
    let mut hash1 = [0u8; 16];
    hash1.copy_from_slice(&digest[4..20]);
    let mut body = ByteWriter::new();
    body.write_u32(DH_GEN_OK);
    body.write_bytes(&nonce);
    body.write_bytes(&server_nonce);
    body.write_bytes(&hash1);
    let reply = seal_unencrypted(server_msg_id(&mut counter, TEST_TIME), body.as_slice())
        .map_err(err_core)?;
    write_packet(&mut stream, &reply)?;
    eprintln!("mock: dh_gen_ok terkirim, masuk fase RPC");

    let record = RecordLayer::new(&auth_key).map_err(err_core)?;
    let server_auth_key_id = auth_key_id(&auth_key).map_err(err_core)?;
    let mut server_salt = [0u8; 8];
    for i in 0..8 {
        server_salt[i] = new_nonce[i] ^ server_nonce[i];
    }
    let mut side = ServerSide {
        record,
        salt: server_salt,
        session_id: None,
        basis: TEST_TIME,
        msg_counter: counter,
        seq: 0,
    };

    // ---- fase RPC
    match scenario {
        Scenario::Plain => {
            let request = side.read_request(&mut stream)?;
            side.basis = msg_id_time(request.msg_id);
            let result = rpc_result_body(request.msg_id, &BOOL_TRUE.to_le_bytes())?;
            side.send(&mut stream, &result)?;
        }
        Scenario::BadServerSalt => {
            eprintln!("mock: badsalt menunggu request pertama");
            let request = side.read_request(&mut stream)?;
            eprintln!("mock: badsalt request pertama diterima, kirim notifikasi");
            side.basis = msg_id_time(request.msg_id);
            let note = bad_server_salt_body(request.msg_id, request.seq_no, REPLACEMENT_SALT)?;
            side.send(&mut stream, &note)?;
            side.salt = REPLACEMENT_SALT;
            eprintln!("mock: badsalt menunggu kirim ulang");
            let resent = side.read_request(&mut stream)?;
            eprintln!("mock: badsalt kirim ulang diterima");
            side.basis = msg_id_time(resent.msg_id);
            if resent.body != request.body {
                return Err("kirim ulang membawa body berbeda".into());
            }
            let result = rpc_result_body(resent.msg_id, &BOOL_TRUE.to_le_bytes())?;
            side.send(&mut stream, &result)?;
        }
        Scenario::ClockResync => {
            eprintln!("mock: resync menunggu request pertama");
            let request = side.read_request(&mut stream)?;
            eprintln!("mock: resync request pertama diterima");
            side.basis = msg_id_time(request.msg_id);
            if request.msg_id_time >= authority_now - 300 {
                return Err("msg_id klien seharusnya terlalu tua".into());
            }
            let notification = bad_msg_notification_body(request.msg_id, request.seq_no, 16)?;
            side.send(&mut stream, &notification)?;
            eprintln!("mock: resync menunggu kirim ulang");
            let resent = side.read_request(&mut stream)?;
            eprintln!("mock: resync kirim ulang diterima");
            side.basis = msg_id_time(resent.msg_id);
            if resent.msg_id_time < authority_now - 300 {
                return Err("kirim ulang masih terlalu tua setelah resync".into());
            }
            let result = rpc_result_body(resent.msg_id, &BOOL_TRUE.to_le_bytes())?;
            side.send(&mut stream, &result)?;
        }
        Scenario::FloodWait => {
            let request = side.read_request(&mut stream)?;
            side.basis = msg_id_time(request.msg_id);
            let error = rpc_error_body(420, "FLOOD_WAIT_5")?;
            let result = rpc_result_body(request.msg_id, &error)?;
            side.send(&mut stream, &result)?;
        }
        Scenario::Migrate => {
            let request = side.read_request(&mut stream)?;
            side.basis = msg_id_time(request.msg_id);
            let error = rpc_error_body(303, "FILE_MIGRATE_2")?;
            let result = rpc_result_body(request.msg_id, &error)?;
            side.send(&mut stream, &result)?;
        }
        Scenario::AuthFlow => {
            // 1) auth.sendCode → auth.SentCode (sms, timeout hadir).
            let request = side.read_request_query(&mut stream)?;
            side.basis = msg_id_time(request.msg_id);
            validate_send_code(&request.body)?;
            let result = rpc_result_body(request.msg_id, &sent_code_body()?)?;
            side.send(&mut stream, &result)?;
            // 2) auth.signIn dua kali: kode salah → PHONE_CODE_INVALID,
            //    kode benar → SESSION_PASSWORD_NEEDED (2FA terpasang).
            for _ in 0..2 {
                let request = side.read_request_query(&mut stream)?;
                side.basis = msg_id_time(request.msg_id);
                let code = parse_sign_in_code(&request.body)?;
                let (ecode, emsg) = if code == AUTH_FLOW_PHONE_CODE_OK {
                    (401, "SESSION_PASSWORD_NEEDED")
                } else {
                    (400, "PHONE_CODE_INVALID")
                };
                let error = rpc_error_body(ecode, emsg)?;
                let result = rpc_result_body(request.msg_id, &error)?;
                side.send(&mut stream, &result)?;
            }
            // 3) Dua putaran account.getPassword + auth.checkPassword.
            //    M1 diverifikasi kriptografis sisi server: putaran dengan
            //    password keliru gagal alami (PASSWORD_HASH_INVALID).
            for _ in 0..2 {
                let request = side.read_request_query(&mut stream)?;
                side.basis = msg_id_time(request.msg_id);
                if request.body.len() < 4
                    || u32::from_le_bytes(request.body[..4].try_into().map_err(|_| "body pendek")?)
                        != ACCOUNT_GET_PASSWORD
                {
                    return Err("bukan account.getPassword".into());
                }
                let result = rpc_result_body(request.msg_id, &srp_password_body(&prime)?)?;
                side.send(&mut stream, &result)?;
                let request = side.read_request_query(&mut stream)?;
                side.basis = msg_id_time(request.msg_id);
                let (a_bytes, m1) = parse_check_password(&request.body)?;
                let ok = srp_expected_m1(&a_bytes, &prime)? == m1.as_slice();
                let result_obj = if ok {
                    authorization_body()
                } else {
                    rpc_error_body(401, "PASSWORD_HASH_INVALID")?
                };
                let result = rpc_result_body(request.msg_id, &result_obj)?;
                side.send(&mut stream, &result)?;
            }
        }
        Scenario::QrLogin | Scenario::QrLoginExpired => {
            let expired = scenario == Scenario::QrLoginExpired;
            // 1) auth.exportLoginToken → auth.loginToken.
            let request = side.read_request_query(&mut stream)?;
            side.basis = msg_id_time(request.msg_id);
            validate_export_login_token(&request.body)?;
            let result = rpc_result_body(request.msg_id, &login_token_body())?;
            side.send(&mut stream, &result)?;
            for round in 0..2 {
                let request = side.read_request_query(&mut stream)?;
                side.basis = msg_id_time(request.msg_id);
                let token = parse_import_login_token(&request.body)?;
                if token != QR_TOKEN.as_slice() {
                    return Err("token QR import tidak cocok".into());
                }
                let result_obj = if expired {
                    rpc_error_body(401, "LOGIN_TOKEN_EXPIRED")?
                } else if round == 0 {
                    login_token_body()
                } else {
                    authorization_body_for(QR_USER_ID)
                };
                let result = rpc_result_body(request.msg_id, &result_obj)?;
                side.send(&mut stream, &result)?;
                if expired {
                    break;
                }
            }
        }
        Scenario::ResendFlow => {
            // 1) sendCode → SentCode(hash-1).
            let request = side.read_request_query(&mut stream)?;
            side.basis = msg_id_time(request.msg_id);
            validate_send_code(&request.body)?;
            let result = rpc_result_body(request.msg_id, &sent_code_body()?)?;
            side.send(&mut stream, &result)?;
            // 2) resendCode → SentCode(hash-2).
            let request = side.read_request_query(&mut stream)?;
            side.basis = msg_id_time(request.msg_id);
            validate_resend_code(&request.body)?;
            let result = rpc_result_body(request.msg_id, &sent_code_body_for(RESEND_HASH_2)?)?;
            side.send(&mut stream, &result)?;
            // 3) signIn wajib memakai hash-2 (hash-1 basi ditolak mock).
            let request = side.read_request_query(&mut stream)?;
            side.basis = msg_id_time(request.msg_id);
            let (hash, code) = parse_sign_in_full(&request.body)?;
            if hash != RESEND_HASH_2 {
                return Err(format!("signIn memakai hash basi: {hash}"));
            }
            let result_obj = if code == AUTH_FLOW_PHONE_CODE_OK {
                authorization_body_for(RESEND_USER_ID)
            } else {
                rpc_error_body(400, "PHONE_CODE_INVALID")?
            };
            let result = rpc_result_body(request.msg_id, &result_obj)?;
            side.send(&mut stream, &result)?;
        }
        Scenario::ChannelCreate => {
            // Loop bebas: createChannel → sendMessage… → getHistory…
            let mut stored: Vec<(i32, String)> = Vec::new();
            let mut next_id: i32 = 1000;
            while let Ok(request) = side.read_request_query(&mut stream) {
                side.basis = msg_id_time(request.msg_id);
                let mut rd = ByteReader::new(&request.body);
                let ctor = rd.read_u32().map_err(err_core)?;
                let result_obj = match ctor {
                    CHANNELS_CREATE_CHANNEL => {
                        rd.read_u32().map_err(err_core)?; // flags
                        rd.read_tl_bytes().map_err(err_core)?; // title
                        rd.read_tl_bytes().map_err(err_core)?; // about
                        mock_create_channel_updates()
                    }
                    MESSAGES_SEND_MESSAGE => {
                        rd.read_u32().map_err(err_core)?; // flags
                        let pctor = rd.read_u32().map_err(err_core)?;
                        let pid = rd.read_i64().map_err(err_core)?;
                        rd.read_i64().map_err(err_core)?; // access_hash
                        if pctor != INPUT_PEER_CHANNEL || pid != MOCK_CHANNEL_ID {
                            return Err("sendMessage ke peer salah".into());
                        }
                        let text = rd.read_tl_bytes().map_err(err_core)?;
                        let text = String::from_utf8_lossy(text).into_owned();
                        rd.read_i64().map_err(err_core)?; // random_id
                        next_id += 1;
                        stored.push((next_id, text.clone()));
                        mock_send_message_updates(next_id, &text)
                    }
                    MESSAGES_GET_HISTORY => {
                        let pctor = rd.read_u32().map_err(err_core)?;
                        let pid = rd.read_i64().map_err(err_core)?;
                        rd.read_i64().map_err(err_core)?; // access_hash
                        if pctor != INPUT_PEER_CHANNEL || pid != MOCK_CHANNEL_ID {
                            return Err("getHistory ke peer salah".into());
                        }
                        let mut limit: Option<u32> = None;
                        for i in 0..6 {
                            let v = rd.read_u32().map_err(err_core)?;
                            if i == 3 {
                                limit = Some(v);
                            }
                        }
                        rd.read_i64().map_err(err_core)?; // hash
                        mock_history_messages(&stored, limit.unwrap_or(100))
                    }
                    other => {
                        return Err(format!("ctor tak dikenal di ChannelCreate: {other:#010x}"));
                    }
                };
                let result = rpc_result_body(request.msg_id, &result_obj?)?;
                side.send(&mut stream, &result)?;
            }
        }
    }
    // Tahan koneksi sampai klien menutup (server nyata tidak menutup
    // mendadak setelah RPC terakhir) — mencegah race dengan panggilan
    // pasca-auth klien seperti persist_session di drive-core.
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    while read_packet(&mut stream).is_ok() {
        // buang paket ekstra sampai klien menutup/timeout
    }
    Ok(server_auth_key_id)
}

/// Satu permintaan RPC terbuka dari klien.
struct RpcRequest {
    /// `msg_id` permintaan (basis waktu respons).
    msg_id: u64,
    /// Waktu yang tertanam di `msg_id`.
    msg_id_time: i64,
    /// `seq_no` konten-terkait.
    seq_no: u32,
    /// Body TL mentah.
    body: Vec<u8>,
}

/// State kripto sisi server setelah handshake.
struct ServerSide {
    /// Lapisan record sesi.
    record: RecordLayer,
    /// Salt berlaku (diperbarui oleh `bad_server_salt`).
    salt: [u8; 8],
    /// `session_id` klien (dipantulkan pada respons; `None` sebelum RPC pertama).
    session_id: Option<u64>,
    /// Basis waktu `msg_id` respons (waktu klien terakhir).
    basis: i64,
    /// Penghitung `msg_id` ganjil server.
    msg_counter: u64,
    /// Penghitung `seq_no` konten server.
    seq: u32,
}

impl ServerSide {
    /// Terima satu paket RPC klien dan validasi header sesi + ctor
    /// `help.getConfig` (skenario lama).
    fn read_request(&mut self, stream: &mut TcpStream) -> Result<RpcRequest, String> {
        let request = self.read_request_query(stream)?;
        let mut reader = ByteReader::new(&request.body);
        if reader.read_u32().map_err(err_core)? != HELP_GET_CONFIG {
            return Err("bukan help.getConfig".into());
        }
        reader.finish().map_err(err_core)?;
        Ok(request)
    }

    /// Terima satu paket RPC klien, buka `invokeWithLayer(initConnection)``
    /// bila ada, dan kembalikan query TL mentah di `body`.
    fn read_request_query(&mut self, stream: &mut TcpStream) -> Result<RpcRequest, String> {
        let packet = read_packet(stream)?;
        let outer = self
            .record
            .open(Direction::ClientToServer, &packet)
            .map_err(err_core)?;
        if outer.server_salt != self.salt {
            return Err("salt permintaan tidak cocok".into());
        }
        match self.session_id {
            None => self.session_id = Some(outer.session_id),
            Some(expected) if expected != outer.session_id => {
                return Err("session_id permintaan berbeda".into());
            }
            Some(_) => {}
        }
        let mut reader = ByteReader::new(&outer.body);
        let first = reader.read_u32().map_err(err_core)?;
        let body = if first == INVOKE_WITH_LAYER {
            reader.read_u32().map_err(err_core)?; // layer
            if reader.read_u32().map_err(err_core)? != INIT_CONNECTION {
                return Err("bukan initConnection".into());
            }
            reader.read_u32().map_err(err_core)?; // flags
            reader.read_u32().map_err(err_core)?; // api_id
            for _ in 0..6 {
                read_tl_vec(&mut reader)?; // device_model..lang_code
            }
            outer.body[reader.position()..].to_vec()
        } else {
            outer.body.clone()
        };
        Ok(RpcRequest {
            msg_id: outer.msg_id,
            msg_id_time: msg_id_time(outer.msg_id),
            seq_no: outer.seq_no,
            body,
        })
    }

    /// Segel dan kirim body server (msg_id ganjil, basis waktu klien).
    fn send(&mut self, stream: &mut TcpStream, body: &[u8]) -> Result<(), String> {
        self.msg_counter += 2;
        let msg_id = ((self.basis as u64) << 32) | self.msg_counter;
        let session_id = self.session_id.ok_or("session_id belum diketahui")?;
        let seq_no = self.seq * 2 + 1;
        self.seq += 1;
        let padding = [0u8; 32];
        let params = SealParams {
            direction: Direction::ServerToClient,
            server_salt: self.salt,
            session_id,
            msg_id,
            seq_no,
            body,
            padding: &padding,
        };
        let packet = self.record.seal(&params).map_err(err_core)?;
        write_packet(stream, &packet)
    }
}

/// `msg_id` server: basis waktu << 32 | penghitung ganjil.
fn server_msg_id(counter: &mut u64, basis: i64) -> u64 {
    *counter += 2;
    ((basis as u64) << 32) | *counter
}

/// Tulis field `bytes` TL lalu pad ke kelipatan 4 — `ByteWriter` tidak
/// mempadding sendiri dan pembaca (`align4`) menuntutnya.
fn write_tl_aligned(body: &mut ByteWriter, data: &[u8]) -> Result<(), String> {
    body.write_tl_bytes(data).map_err(err_core)?;
    let rem = body.len() % 4;
    if rem != 0 {
        body.write_bytes(&[0u8, 0u8, 0u8, 0u8][..4 - rem]);
    }
    Ok(())
}

/// Body `rpc_result` dengan objek hasil mentah.
fn rpc_result_body(req_msg_id: u64, result: &[u8]) -> Result<Vec<u8>, String> {
    let mut body = ByteWriter::new();
    body.write_u32(RPC_RESULT);
    body.write_u64(req_msg_id);
    body.write_bytes(result);
    Ok(body.into_vec())
}

/// Validasi body `auth.sendCode` persis layout builder klien.
fn validate_send_code(body: &[u8]) -> Result<(), String> {
    let mut reader = ByteReader::new(body);
    if reader.read_u32().map_err(err_core)? != AUTH_SEND_CODE {
        return Err("bukan auth.sendCode".into());
    }
    let _phone = read_tl_vec(&mut reader)?;
    reader.read_u32().map_err(err_core)?; // api_id
    let _api_hash = read_tl_vec(&mut reader)?;
    if reader.read_u32().map_err(err_core)? != CODE_SETTINGS_CTOR {
        return Err("bukan codeSettings".into());
    }
    reader.read_u32().map_err(err_core)?; // CodeSettings.flags
    reader.finish().map_err(err_core)?;
    Ok(())
}

/// Validasi body `auth.resendCode` (ctor AUTH_RESEND_CODE, flags, string ×2).
fn validate_resend_code(body: &[u8]) -> Result<(), String> {
    let mut reader = ByteReader::new(body);
    if reader.read_u32().map_err(err_core)? != AUTH_RESEND_CODE {
        return Err("bukan auth.resendCode".into());
    }
    reader.read_u32().map_err(err_core)?; // flags
    let _phone = read_tl_vec(&mut reader)?;
    let _hash = read_tl_vec(&mut reader)?;
    reader.finish().map_err(err_core)?;
    Ok(())
}

/// Ambil `phone_code` dari body `auth.signIn` (flags bit0 selalu terisi
/// pada builder klien).
fn parse_sign_in_code(body: &[u8]) -> Result<String, String> {
    let mut reader = ByteReader::new(body);
    if reader.read_u32().map_err(err_core)? != AUTH_SIGN_IN {
        return Err("bukan auth.signIn".into());
    }
    reader.read_u32().map_err(err_core)?; // flags
    let _phone = read_tl_vec(&mut reader)?;
    let _hash = read_tl_vec(&mut reader)?;
    let code = read_tl_vec(&mut reader)?;
    reader.finish().map_err(err_core)?;
    Ok(String::from_utf8_lossy(&code).into_owned())
}

/// Ambil `(phone_code_hash, phone_code)` dari body `auth.signIn`.
fn parse_sign_in_full(body: &[u8]) -> Result<(String, String), String> {
    let mut reader = ByteReader::new(body);
    if reader.read_u32().map_err(err_core)? != AUTH_SIGN_IN {
        return Err("bukan auth.signIn".into());
    }
    reader.read_u32().map_err(err_core)?; // flags
    let _phone = read_tl_vec(&mut reader)?;
    let hash = read_tl_vec(&mut reader)?;
    let code = read_tl_vec(&mut reader)?;
    reader.finish().map_err(err_core)?;
    Ok((
        String::from_utf8_lossy(&hash).into_owned(),
        String::from_utf8_lossy(&code).into_owned(),
    ))
}

/// Ambil `(A, M1)` dari body `auth.checkPassword` + validasi srp_id.
fn parse_check_password(body: &[u8]) -> Result<(Vec<u8>, Vec<u8>), String> {
    let mut reader = ByteReader::new(body);
    if reader.read_u32().map_err(err_core)? != AUTH_CHECK_PASSWORD {
        return Err("bukan auth.checkPassword".into());
    }
    if reader.read_u32().map_err(err_core)? != INPUT_CHECK_PASSWORD_SRP {
        return Err("bukan inputCheckPasswordSRP".into());
    }
    if reader.read_i64().map_err(err_core)? != SRP_ID {
        return Err("srp_id tidak cocok".into());
    }
    let a_bytes = read_tl_vec(&mut reader)?;
    let m1 = read_tl_vec(&mut reader)?;
    reader.finish().map_err(err_core)?;
    Ok((a_bytes, m1))
}

/// Body `auth.sentCode` (type sms, timeout 60 hadir).
/// Ctor vektor terkotak TL (`Vector<T>` di wire selalu terkotak).
const VECTOR_CTOR_MOCK: u32 = 0x1cb5_c415;

/// Tulis header vektor terkotak (ctor + jumlah).
fn write_vec_len(body: &mut ByteWriter, count: u32) {
    body.write_u32(VECTOR_CTOR_MOCK);
    body.write_u32(count);
}

/// Body `message` teks-polos untuk channel mock.
fn mock_message_body(id: i32, text: &str) -> Result<Vec<u8>, String> {
    let mut body = ByteWriter::new();
    body.write_u32(MESSAGE_CTOR_MOCK);
    body.write_u32(0); // flags
    body.write_u32(0); // flags2
    body.write_i32(id);
    body.write_u32(PEER_CHANNEL);
    body.write_i64(MOCK_CHANNEL_ID);
    body.write_u32(TEST_TIME as u32); // date
    write_tl_aligned(&mut body, text.as_bytes())?;
    Ok(body.into_vec())
}

/// Respons `updates` untuk `channels.createChannel`: updateChannelTooLong
/// + channel di vektor chats (bentuk nyata layer 181).
fn mock_create_channel_updates() -> Result<Vec<u8>, String> {
    let mut body = ByteWriter::new();
    body.write_u32(UPDATES_CTOR);
    write_vec_len(&mut body, 1); // updates
    body.write_u32(UPDATE_CHANNEL_TOO_LONG);
    body.write_u32(1); // flags: pts hadir
    body.write_i64(MOCK_CHANNEL_ID);
    body.write_u32(7); // pts
    write_vec_len(&mut body, 0); // users
    write_vec_len(&mut body, 1); // chats
    body.write_u32(CHANNEL_CTOR_MOCK);
    body.write_u32(0x2001); // flags: creator + access_hash (bit13)
    body.write_u32(0); // flags2
    body.write_i64(MOCK_CHANNEL_ID);
    body.write_i64(MOCK_ACCESS_HASH);
    body.write_u32(TEST_TIME as u32); // date
    body.write_u32(0); // seq
    Ok(body.into_vec())
}

/// Respons `updates` untuk `messages.sendMessage` (satu pesan channel baru).
fn mock_send_message_updates(id: i32, text: &str) -> Result<Vec<u8>, String> {
    let mut body = ByteWriter::new();
    body.write_u32(UPDATES_CTOR);
    write_vec_len(&mut body, 1); // updates
    body.write_u32(UPDATE_NEW_CHANNEL_MESSAGE);
    body.write_bytes(&mock_message_body(id, text)?);
    body.write_i32(100 + id); // pts
    body.write_i32(1); // pts_count
    write_vec_len(&mut body, 0); // users
    write_vec_len(&mut body, 0); // chats
    body.write_u32(TEST_TIME as u32); // date
    body.write_u32(0); // seq
    Ok(body.into_vec())
}

/// Respons `messages.messages` dari pesan tersimpan (terbaru lebih dulu).
fn mock_history_messages(stored: &[(i32, String)], limit: u32) -> Result<Vec<u8>, String> {
    let take = limit.min(stored.len() as u32) as usize;
    let mut body = ByteWriter::new();
    body.write_u32(MESSAGES_MESSAGES_MOCK);
    write_vec_len(&mut body, take as u32);
    for (id, text) in stored.iter().rev().take(take) {
        body.write_bytes(&mock_message_body(*id, text)?);
    }
    write_vec_len(&mut body, 0); // topics
    write_vec_len(&mut body, 0); // chats
    write_vec_len(&mut body, 0); // users
    Ok(body.into_vec())
}

fn sent_code_body() -> Result<Vec<u8>, String> {
    sent_code_body_for(AUTH_FLOW_PHONE_CODE_HASH)
}

/// Body `auth.sentCode` dengan hash tertentu (alur resend).
fn sent_code_body_for(phone_code_hash: &str) -> Result<Vec<u8>, String> {
    let mut body = ByteWriter::new();
    body.write_u32(AUTH_SENT_CODE);
    body.write_u32(4); // flags: timeout hadir (bit2)
    body.write_u32(SENT_CODE_TYPE_SMS);
    body.write_u32(6); // length
    write_tl_aligned(&mut body, phone_code_hash.as_bytes())?;
    body.write_i32(60); // timeout
    Ok(body.into_vec())
}

/// Hash kedua pada alur resend mock.
pub const RESEND_HASH_2: &str = "test-hash-2";
/// User id hasil signIn sukses pada alur resend mock.
pub const RESEND_USER_ID: i64 = 999;

/// Body `auth.authorization` minimal (flags=0, user id tetap).
fn authorization_body() -> Vec<u8> {
    authorization_body_for(AUTH_FLOW_USER_ID)
}

/// Body `auth.authorization` minimal untuk user tertentu.
fn authorization_body_for(user_id: i64) -> Vec<u8> {
    let mut body = ByteWriter::new();
    body.write_u32(AUTH_AUTHORIZATION);
    body.write_u32(0); // flags
    body.write_u32(USER_CTOR);
    body.write_u32(0); // flags
    body.write_u32(0); // flags2
    body.write_i64(user_id);
    body.into_vec()
}

/// Body `auth.loginToken` tetap skenario QR (expires = TEST_TIME+600).
fn login_token_body() -> Vec<u8> {
    let mut body = ByteWriter::new();
    body.write_u32(AUTH_LOGIN_TOKEN);
    body.write_i32((TEST_TIME + 600) as i32);
    write_tl_aligned(&mut body, &QR_TOKEN).expect("token aligned");
    body.into_vec()
}

/// Validasi body `auth.exportLoginToken` layout builder klien.
fn validate_export_login_token(body: &[u8]) -> Result<(), String> {
    let mut reader = ByteReader::new(body);
    if reader.read_u32().map_err(err_core)? != AUTH_EXPORT_LOGIN_TOKEN {
        return Err("bukan auth.exportLoginToken".into());
    }
    reader.read_u32().map_err(err_core)?; // api_id
    let _api_hash = read_tl_vec(&mut reader)?;
    if reader.read_u32().map_err(err_core)? != VECTOR_LONG_CTOR {
        return Err("bukan vector<long> except_ids".into());
    }
    if reader.read_u32().map_err(err_core)? != 0 {
        return Err("except_ids harus kosong di mock".into());
    }
    reader.finish().map_err(err_core)?;
    Ok(())
}

/// Ambil token dari body `auth.importLoginToken`.
fn parse_import_login_token(body: &[u8]) -> Result<Vec<u8>, String> {
    let mut reader = ByteReader::new(body);
    if reader.read_u32().map_err(err_core)? != AUTH_IMPORT_LOGIN_TOKEN {
        return Err("bukan auth.importLoginToken".into());
    }
    let token = read_tl_vec(&mut reader)?;
    reader.finish().map_err(err_core)?;
    Ok(token)
}

/// `x` sisi server dari password yang diketahui server (identik rumus
/// klien: `x = SH(PBKDF2(PH1, salt1, 100000), salt2)`).
fn srp_server_x() -> num_bigint::BigUint {
    let inner = sh_srp(AUTH_FLOW_PASSWORD.as_bytes(), &SRP_SALT1);
    let ph1 = sh_srp(&inner, &SRP_SALT2);
    let mut rehashed = [0u8; 64];
    pbkdf2_hmac::<Sha512>(&ph1, &SRP_SALT1, 100_000, &mut rehashed);
    let x = sh_srp(&rehashed, &SRP_SALT2);
    num_bigint::BigUint::from_bytes_be(&x)
}

/// `srp_B = (k*v + g^b) mod p` dengan `k = H(p | g)` — bentuk resmi
/// yang dikirim server (core.telegram.org/api/srp; diverifikasi pada
/// `srp_server_side_g_b_reconstructs` di mtproto-core).
fn srp_big_b(prime: &num_bigint::BigUint) -> num_bigint::BigUint {
    let g = num_bigint::BigUint::from(SRP_G);
    let v = g.modpow(&srp_server_x(), prime);
    let mut k_hasher = Sha256::new();
    k_hasher.update(num256(prime));
    k_hasher.update(num256(&g));
    let k: [u8; 32] = k_hasher.finalize().into();
    let k_int = num_bigint::BigUint::from_bytes_be(&k);
    let g_b = g.modpow(&num_bigint::BigUint::from_bytes_be(&SRP_B_SECRET), prime);
    (k_int * v + g_b) % prime
}

/// Body `account.password` dengan algo SRP tetap skenario AuthFlow.
fn srp_password_body(prime: &num_bigint::BigUint) -> Result<Vec<u8>, String> {
    let big_b = srp_big_b(prime);
    let mut body = ByteWriter::new();
    body.write_u32(ACCOUNT_PASSWORD);
    body.write_u32(4); // flags: has_password (bit2)
    body.write_u32(KDF_ALGO_SHA256_PBKDF2);
    write_tl_aligned(&mut body, &SRP_SALT1)?;
    write_tl_aligned(&mut body, &SRP_SALT2)?;
    body.write_u32(SRP_G);
    write_tl_aligned(&mut body, &prime.to_bytes_be())?;
    write_tl_aligned(&mut body, &num256(&big_b))?;
    body.write_i64(SRP_ID);
    Ok(body.into_vec())
}

/// Pad angka big-endian ke 256 byte (aturan `number_bytes` SRP klien).
fn num256(value: &num_bigint::BigUint) -> Vec<u8> {
    let raw = value.to_bytes_be();
    if raw.len() >= 256 {
        return raw;
    }
    let mut out = vec![0u8; 256 - raw.len()];
    out.extend_from_slice(&raw);
    out
}

fn sha256_of(data: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finalize().into()
}

/// `SH(data, salt) = SHA256(salt | data | salt)` — sama seperti klien.
fn sh_srp(data: &[u8], salt: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(salt);
    hasher.update(data);
    hasher.update(salt);
    hasher.finalize().into()
}

/// Hitung `M1` yang diharapkan server untuk `A` klien, memakai password
/// yang diketahui server (`AUTH_FLOW_PASSWORD`) — verifikasi independen
/// terhadap derivasi klien di `mtproto_core::srp`.
fn srp_expected_m1(a_bytes: &[u8], prime: &num_bigint::BigUint) -> Result<[u8; 32], String> {
    let g = num_bigint::BigUint::from(SRP_G);
    let big_b = srp_big_b(prime);
    let a_int = num_bigint::BigUint::from_bytes_be(a_bytes);
    if a_int == num_bigint::BigUint::from(0u32) || a_int >= *prime {
        return Err("A SRP di luar rentang".into());
    }
    let x_int = srp_server_x();
    let v = g.modpow(&x_int, prime);
    let mut u_hasher = Sha256::new();
    u_hasher.update(num256(&a_int));
    u_hasher.update(num256(&big_b));
    let u: [u8; 32] = u_hasher.finalize().into();
    let u_int = num_bigint::BigUint::from_bytes_be(&u);
    // S = A^b * v^(u*b) mod p — bentuk server yang setara dengan
    // S klien (B-k*v)^(a+u*x) untuk B = k*v + g^b (terverifikasi).
    let b_int = num_bigint::BigUint::from_bytes_be(&SRP_B_SECRET);
    let s_int = (a_int.modpow(&b_int, prime) * v.modpow(&(&u_int * &b_int), prime)) % prime;
    let session_key = sha256_of(&num256(&s_int));
    let mut head = sha256_of(&num256(prime));
    let g_hash = sha256_of(&num256(&g));
    for (byte, g_byte) in head.iter_mut().zip(g_hash.iter()) {
        *byte ^= *g_byte;
    }
    let mut hasher = Sha256::new();
    hasher.update(head);
    hasher.update(sha256_of(&SRP_SALT1));
    hasher.update(sha256_of(&SRP_SALT2));
    hasher.update(num256(&a_int));
    hasher.update(num256(&big_b));
    hasher.update(session_key);
    Ok(hasher.finalize().into())
}

/// Body `rpc_error` di dalam `rpc_result`.
fn rpc_error_body(code: i32, message: &str) -> Result<Vec<u8>, String> {
    let mut body = ByteWriter::new();
    body.write_u32(RPC_ERROR);
    body.write_i32(code);
    write_tl_aligned(&mut body, message.as_bytes())?;
    Ok(body.into_vec())
}

/// Body `bad_server_salt` (salt baru little-endian sebagai `long`).
fn bad_server_salt_body(
    bad_msg_id: u64,
    seq_no: u32,
    new_salt: [u8; 8],
) -> Result<Vec<u8>, String> {
    let mut body = ByteWriter::new();
    body.write_u32(BAD_SERVER_SALT);
    body.write_u64(bad_msg_id);
    body.write_u32(seq_no);
    body.write_u32(0);
    body.write_u64(u64::from_le_bytes(new_salt));
    Ok(body.into_vec())
}

/// Body `bad_msg_notification` dengan kode resync jam.
fn bad_msg_notification_body(bad_msg_id: u64, seq_no: u32, code: i32) -> Result<Vec<u8>, String> {
    let mut body = ByteWriter::new();
    body.write_u32(BAD_MSG_NOTIFICATION);
    body.write_u64(bad_msg_id);
    body.write_u32(seq_no);
    body.write_u32(code as u32);
    Ok(body.into_vec())
}

/// `tmp_aes_key = SHA1(nn‖sn) ‖ SHA1(sn‖nn)[0..12]`,
/// `tmp_aes_iv = SHA1(sn‖nn)[12..20] ‖ SHA1(nn‖nn) ‖ nn[0..4]`.
fn tmp_aes_keys(new_nonce: &[u8], server_nonce: &[u8]) -> ([u8; 32], [u8; 32]) {
    let h_ns = sha1_two(new_nonce, server_nonce);
    let h_sn = sha1_two(server_nonce, new_nonce);
    let h_nn = sha1_two(new_nonce, new_nonce);
    let mut key = [0u8; 32];
    key[..20].copy_from_slice(&h_ns);
    key[20..].copy_from_slice(&h_sn[..12]);
    let mut iv = [0u8; 32];
    iv[..8].copy_from_slice(&h_sn[12..20]);
    iv[8..28].copy_from_slice(&h_nn);
    iv[28..].copy_from_slice(&new_nonce[..4]);
    (key, iv)
}

/// SHA1 dua berkas digabung.
fn sha1_two(first: &[u8], second: &[u8]) -> [u8; 20] {
    let mut hasher = Sha1::new();
    hasher.update(first);
    hasher.update(second);
    let digest = hasher.finalize();
    let mut out = [0u8; 20];
    out.copy_from_slice(&digest);
    out
}

/// SHA1 satu berkas.
fn sha1(data: &[u8]) -> [u8; 20] {
    let digest = Sha1::digest(data);
    let mut out = [0u8; 20];
    out.copy_from_slice(&digest);
    out
}

/// Baca field `int128` (16 byte) dari reader.
fn read_arr16(reader: &mut ByteReader<'_>) -> Result<[u8; 16], String> {
    let mut buf = [0u8; 16];
    buf.copy_from_slice(reader.read_bytes(16).map_err(err_core)?);
    Ok(buf)
}

/// Baca field `bytes` (TL) utuh.
fn read_tl_vec(reader: &mut ByteReader<'_>) -> Result<Vec<u8>, String> {
    let field = reader.read_tl_bytes().map_err(err_core)?.to_vec();
    reader.align4().map_err(err_core)?;
    Ok(field)
}

/// Dekode hex (boleh ada whitespace).
fn hex(text: &str) -> Result<Vec<u8>, String> {
    let cleaned: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    if !cleaned.len().is_multiple_of(2) {
        return Err("panjang hex ganjil".into());
    }
    cleaned
        .as_bytes()
        .chunks(2)
        .map(|pair| {
            let chunk = std::str::from_utf8(pair).map_err(|e| format!("hex: {e}"))?;
            u8::from_str_radix(chunk, 16).map_err(|e| format!("hex: {e}"))
        })
        .collect()
}

/// Dekode tepat 8 byte hex.
fn hex8(text: &str) -> Result<[u8; 8], String> {
    let bytes = hex(text)?;
    let len = bytes.len();
    bytes
        .try_into()
        .map_err(|_| format!("hex panjang {len}, diharapkan 8 byte"))
}

/// Petakan error inti ke string mock.
fn err_core(error: CoreError) -> String {
    format!("mtproto-core: {error}")
}
