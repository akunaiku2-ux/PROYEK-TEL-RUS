//! Tes loopback `mtproto-client`: mock server TCP di `127.0.0.1` melayani
//! handshake DH penuh lalu skenario `bad_server_salt`, resync jam
//! `bad_msg_notification` (16), `FLOOD_WAIT_5`, dan `FILE_MIGRATE_2`.
//!
//! Ini tes MOCK — bukan tes terhadap layanan Telegram nyata (Master Prompt
//! §0.4 butir 12).

mod common;

use std::net::TcpStream;
use std::thread::JoinHandle;
use std::time::Duration;

use common::{
    HELP_GET_CONFIG, REPLACEMENT_SALT, Scenario, TEST_TIME, read_packet, spawn_mock, write_packet,
};
use mtproto_client::{ClientError, Engine, Entropy, Event, MigrateKind};
use mtproto_core::msg_id::msg_id_time;
use mtproto_core::rsa::Keyring;

/// Berkas kunci RSA mock — format `Keyring::from_json`.
const KEYRING_JSON: &str = include_str!("fixtures/mock_rsa_key.json");

/// Keyring mock yang tervalidasi fingerprint.
fn keyring() -> Keyring {
    Keyring::from_json(KEYRING_JSON).expect("keyring mock valid")
}

/// Entropy deterministik test (bukan rahasia produksi).
fn entropy() -> Entropy {
    Entropy {
        nonce: [0x11; 16],
        new_nonce: [0x22; 32],
        dh_secret: [0x33; 32],
        random: (0..4096).map(|i| i as u8).collect(),
        session_id: 0xDEAD_BEEF_CAFE_F00D,
    }
}

/// Konek ke mock yang baru di-spawn (timeout pembacaan sebagai jaring pengaman).
fn connect(scenario: Scenario, jump: i64) -> (TcpStream, JoinHandle<Result<i64, String>>) {
    let (addr, handle) = spawn_mock(scenario, jump);
    let stream = TcpStream::connect(addr).expect("koneksi mock loopback");
    let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(60)));
    (stream, handle)
}

/// Kirim semua paket yang menunggu di outbox engine.
fn drain(engine: &mut Engine, stream: &mut TcpStream) -> Result<(), String> {
    while let Some(packet) = engine.poll() {
        write_packet(stream, &packet)?;
    }
    Ok(())
}

/// Terima satu paket dari mock dan teruskan ke engine.
fn receive(
    engine: &mut Engine,
    stream: &mut TcpStream,
    events: &mut Vec<Event>,
) -> Result<(), String> {
    let packet = read_packet(stream)?;
    let incoming = engine
        .handle_packet(&packet, TEST_TIME)
        .map_err(|e| e.to_string())?;
    events.extend(incoming);
    Ok(())
}

/// Jalankan handshake tiga langkah sampai `Ready`.
fn pump_handshake(
    engine: &mut Engine,
    stream: &mut TcpStream,
    events: &mut Vec<Event>,
) -> Result<(), String> {
    for round in 0..3 {
        drain(engine, stream).map_err(|e| format!("drain r{round}: {e}"))?;
        receive(engine, stream, events).map_err(|e| format!("receive r{round}: {e}"))?;
    }
    drain(engine, stream)?;
    Ok(())
}

/// Gabungkan handle mock: gagal bila sisi server mengembalikan error.
fn finish(handle: JoinHandle<Result<i64, String>>) -> i64 {
    match handle.join() {
        Ok(Ok(id)) => id,
        Ok(Err(e)) => panic!("mock server: {e}"),
        Err(_) => panic!("mock server panic"),
    }
}

/// Body RPC: `help.getConfig#c4f9186b` tanpa parameter.
fn get_config_body() -> Vec<u8> {
    HELP_GET_CONFIG.to_le_bytes().to_vec()
}

/// Handshake + satu permintaan RPC + `rounds` respons server → semua event.
fn run_scenario(scenario: Scenario, jump: i64, rounds: usize) -> Vec<Event> {
    let (mut stream, handle) = connect(scenario, jump);
    let mut engine = Engine::new(keyring(), 2, entropy(), TEST_TIME).expect("engine baru");
    let mut events = Vec::new();
    if let Err(e) = pump_handshake(&mut engine, &mut stream, &mut events) {
        let mock = match handle.join() {
            Ok(Ok(_)) => "selesai tanpa error".to_string(),
            Ok(Err(me)) => me,
            Err(_) => "thread mock panic".to_string(),
        };
        panic!("handshake: {e} | mock: {mock}");
    }
    engine
        .request(get_config_body(), TEST_TIME)
        .expect("ajukan rpc");
    for _ in 0..rounds {
        drain(&mut engine, &mut stream).expect("kirim paket");
        receive(&mut engine, &mut stream, &mut events).expect("terima respons");
    }
    drain(&mut engine, &mut stream).expect("kirim sisa");
    finish(handle);
    events
}

#[test]
fn handshake_loopback_establishes_auth_key() {
    let (mut stream, handle) = connect(Scenario::Plain, 0);
    let mut engine = Engine::new(keyring(), 2, entropy(), TEST_TIME).expect("engine baru");
    let mut events = Vec::new();
    if let Err(e) = pump_handshake(&mut engine, &mut stream, &mut events) {
        let mock = match handle.join() {
            Ok(Ok(_)) => "selesai tanpa error".to_string(),
            Ok(Err(me)) => me,
            Err(_) => "thread mock panic".to_string(),
        };
        panic!("handshake: {e} | mock: {mock}");
    }
    assert!(engine.is_ready(), "sesi harus Ready setelah dh_gen_ok");
    let completed = events
        .iter()
        .any(|e| matches!(e, Event::HandshakeComplete { .. }));
    assert!(completed, "HandshakeComplete terbit: {events:?}");
    engine
        .request(get_config_body(), TEST_TIME)
        .expect("ajukan rpc");
    drain(&mut engine, &mut stream).expect("kirim paket");
    receive(&mut engine, &mut stream, &mut events).expect("terima respons");
    let got = events
        .iter()
        .any(|e| matches!(e, Event::RpcResult { .. }));
    assert!(got, "boolTrue diterima: {events:?}");
    let server_auth_key_id = finish(handle);
    assert_eq!(
        engine.auth_key_id(),
        Some(server_auth_key_id),
        "auth_key_id klien dan mock server identik"
    );
}

#[test]
fn request_before_handshake_is_rejected() {
    let mut engine = Engine::new(keyring(), 2, entropy(), TEST_TIME).expect("engine baru");
    let error = engine
        .request(get_config_body(), TEST_TIME)
        .expect_err("rpc sebelum Ready harus ditolak");
    assert!(matches!(error, ClientError::NotReady), "{error:?}");
    assert!(!engine.is_ready(), "tetap tidak siap");
}

#[test]
fn bad_server_salt_updates_salt_and_resends() {
    let events = run_scenario(Scenario::BadServerSalt, 0, 2);
    let salt = events.iter().find_map(|e| match e {
        Event::ServerSaltUpdated { server_salt, .. } => Some(*server_salt),
        _ => None,
    });
    assert_eq!(salt, Some(REPLACEMENT_SALT), "salt diperbarui: {events:?}");
    let resent = events
        .iter()
        .any(|e| matches!(e, Event::MessageResent { .. }));
    assert!(resent, "pesan dikirim ulang: {events:?}");
    let done = events.iter().any(|e| matches!(e, Event::RpcResult { .. }));
    assert!(done, "hasil akhir tiba: {events:?}");
}

#[test]
fn bad_msg_notification_resyncs_clock_and_resends() {
    let events = run_scenario(Scenario::ClockResync, 400, 2);
    let resynced = events.iter().any(|e| matches!(e, Event::TimeResync { .. }));
    assert!(resynced, "TimeResync terbit: {events:?}");
    let resent = events.iter().find_map(|e| match e {
        Event::MessageResent { new_msg_id, .. } => Some(*new_msg_id),
        _ => None,
    });
    let resent_time = msg_id_time(resent.expect("MessageResent terbit"));
    assert!(
        resent_time >= TEST_TIME + 100,
        "msg_id ulang {resent_time} harus masuk jendela server"
    );
    let done = events.iter().any(|e| matches!(e, Event::RpcResult { .. }));
    assert!(done, "hasil akhir tiba: {events:?}");
}

#[test]
fn flood_wait_is_structured() {
    let events = run_scenario(Scenario::FloodWait, 0, 1);
    let flooded = events.iter().any(|e| {
        matches!(
            e,
            Event::FloodWait {
                seconds: 5,
                premium: false,
                ..
            }
        )
    });
    assert!(flooded, "FloodWait(5) terstruktur: {events:?}");
    let success = events.iter().any(|e| matches!(e, Event::RpcResult { .. }));
    assert!(!success, "bukan hasil sukses: {events:?}");
}

#[test]
fn dc_migration_is_structured() {
    let events = run_scenario(Scenario::Migrate, 0, 1);
    let migrated = events.iter().any(|e| {
        matches!(
            e,
            Event::Migrate {
                kind: MigrateKind::File,
                dc: 2,
                ..
            }
        )
    });
    assert!(migrated, "Migrate(File, 2) terstruktur: {events:?}");
    let success = events.iter().any(|e| matches!(e, Event::RpcResult { .. }));
    assert!(!success, "bukan hasil sukses: {events:?}");
}
