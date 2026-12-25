//! State machine handshake `auth_key` MTProto 2.0 (dokumen resmi
//! `core.telegram.org/mtproto/auth_key`).
//!
//! Sans-IO: seluruh entropi (`nonce`, `new_nonce`, `b`, padding RSA) dan
//! pemanggilan jaringan dilakukan pemanggil. Urutan resmi:
//! `req_pq_multi → resPQ → req_DH_params (RSA_PAD) → server_DH_params_ok →
//! set_client_DH_params → dh_gen_ok | dh_gen_retry | dh_gen_fail`.

use num_bigint::BigUint;
use sha1::{Digest, Sha1};
use subtle::ConstantTimeEq;

use crate::CoreError;
use crate::binary::{ByteReader, ByteWriter};
use crate::dh;
use crate::ige;
use crate::kdf;
use crate::pq;
use crate::record;
use crate::rsa;
use crate::rsa::Keyring;
use crate::rsa::RsaKey;

const REQ_PQ_MULTI: u32 = 0xBE7E_8EF1;
const RES_PQ: u32 = 0x0516_2463;
const P_Q_INNER_DATA_DC: u32 = 0xA9F5_5F95;
const REQ_DH_PARAMS: u32 = 0xD712_E4BE;
const SERVER_DH_PARAMS_OK: u32 = 0xD0E8_075C;
const SERVER_DH_INNER_DATA: u32 = 0xB589_0DBA;
const CLIENT_DH_INNER_DATA: u32 = 0x6643_B654;
const SET_CLIENT_DH_PARAMS: u32 = 0xF504_5F1F;
const DH_GEN_OK: u32 = 0x3BCB_F734;
const DH_GEN_RETRY: u32 = 0x46DC_1FB9;
const DH_GEN_FAIL: u32 = 0xA69D_AE02;
const VECTOR_LONG: u32 = 0x1CB5_C415;
/// Batas jumlah fingerprint yang diterima dari server.
const FINGERPRINT_MAX: usize = 64;
/// Panjang auth_key (byte).
const AUTH_KEY_LEN: usize = 256;

/// Parameter server DH hasil dekripsi `server_DH_params_ok` (untuk verifikasi).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerDhParams {
    /// Generator `g`.
    pub g: BigUint,
    /// Prima `dh_prime`.
    pub dh_prime: BigUint,
    /// Eksponen publik server `g_a`.
    pub g_a: BigUint,
    /// Waktu server saat itu (Unix).
    pub server_time: i64,
}

/// Hasil handshake: auth_key + parameter sesi turunan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthKey {
    /// `auth_key` 2048-bit (256 byte big-endian, zeroize saat drop tidak
    /// diterapkan — pemanggil bertanggung jawab atas lifecycle-nya).
    pub key: Vec<u8>,
    /// `server_salt = new_nonce[0..8] XOR server_nonce[0..8]`.
    pub server_salt: [u8; 8],
    /// `auth_key_id = SHA1(auth_key)[8..16]` (int64 little-endian).
    pub auth_key_id: i64,
}

/// Handshake sekali jalan; buat baru untuk setiap percobaan kunci.
#[derive(Debug, Clone)]
pub struct Handshake {
    nonce: [u8; 16],
    new_nonce: [u8; 32],
    b: BigUint,
    dc: i32,
    server_nonce: Option<[u8; 16]>,
    pq_bytes: Option<Vec<u8>>,
    p: Option<BigUint>,
    q: Option<BigUint>,
    key: Option<RsaKey>,
    g: Option<BigUint>,
    dh_prime: Option<BigUint>,
    g_a: Option<BigUint>,
    server_time: Option<i64>,
}

impl Handshake {
    /// Mulai handshake dengan entropi pemanggil: `nonce` (16B),
    /// `new_nonce` (32B), rahasia `b` (1..=256B), dan `dc` tujuan.
    pub fn new(nonce: [u8; 16], new_nonce: [u8; 32], b: &[u8], dc: i32) -> Result<Self, CoreError> {
        if b.is_empty() || b.len() > AUTH_KEY_LEN {
            return Err(CoreError::InvalidLength(b.len()));
        }
        Ok(Self {
            nonce,
            new_nonce,
            b: BigUint::from_bytes_be(b),
            dc,
            server_nonce: None,
            pq_bytes: None,
            p: None,
            q: None,
            key: None,
            g: None,
            dh_prime: None,
            g_a: None,
            server_time: None,
        })
    }

    /// Langkah 1: `req_pq_multi(nonce)` sebagai pesan tak terenkripsi.
    pub fn make_req_pq(&self, msg_id: u64) -> Result<Vec<u8>, CoreError> {
        let mut body = ByteWriter::with_capacity(20);
        body.write_u32(REQ_PQ_MULTI);
        body.write_bytes(&self.nonce);
        record::seal_unencrypted(msg_id, body.as_slice())
    }

    /// Handshake "disulan" untuk sesi yang dipulihkan (tanpa entropi —
    /// fase handshake tidak akan pernah dipakai pada mode restore).
    #[must_use]
    pub fn restored(dc: i32) -> Self {
        Self {
            nonce: [0u8; 16],
            new_nonce: [0u8; 32],
            b: BigUint::default(),
            dc,
            server_nonce: None,
            pq_bytes: None,
            p: None,
            q: None,
            key: None,
            g: None,
            dh_prime: None,
            g_a: None,
            server_time: None,
        }
    }

    /// Langkah 2: proses `resPQ` — cocokkan nonce, pilih kunci RSA yang
    /// ditawarkan server, faktorisasi `pq`.
    pub fn handle_res_pq(&mut self, packet: &[u8], keyring: &Keyring) -> Result<(), CoreError> {
        let message = record::open_unencrypted(packet)?;
        let mut reader = ByteReader::new(&message.body);
        let ctor = reader.read_u32()?;
        if ctor != RES_PQ {
            return Err(CoreError::UnexpectedConstructor(ctor));
        }
        let mut nonce = [0u8; 16];
        nonce.copy_from_slice(reader.read_bytes(16)?);
        if nonce != self.nonce {
            return Err(CoreError::HandshakeNonceMismatch);
        }
        let mut server_nonce = [0u8; 16];
        server_nonce.copy_from_slice(reader.read_bytes(16)?);
        let pq_field = reader.read_tl_bytes()?;
        reader.align4()?;
        if pq_field.is_empty() || pq_field.len() > 16 {
            return Err(CoreError::InvalidLength(pq_field.len()));
        }
        let mut pq_buf = [0u8; 16];
        pq_buf[16 - pq_field.len()..].copy_from_slice(pq_field);
        let pq_value = u128::from_be_bytes(pq_buf);
        let vector_ctor = reader.read_u32()?;
        if vector_ctor != VECTOR_LONG {
            return Err(CoreError::UnexpectedConstructor(vector_ctor));
        }
        let count = reader.read_u32()? as usize;
        if count > FINGERPRINT_MAX {
            return Err(CoreError::SizeLimit {
                got: count,
                max: FINGERPRINT_MAX,
            });
        }
        let mut offered = Vec::with_capacity(count);
        for _ in 0..count {
            offered.push(reader.read_i64()?);
        }
        reader.finish()?;
        let selected = keyring.select(&offered);
        let key = match selected {
            Some(key) => key.clone(),
            None => {
                let fingerprint = offered.first().copied().unwrap_or(0);
                return Err(CoreError::UnknownRsaKey { fingerprint });
            }
        };
        let (lo, hi) = pq::factor_pq(pq_value)?;
        self.server_nonce = Some(server_nonce);
        self.pq_bytes = Some(pq_field.to_vec());
        self.p = Some(BigUint::from(lo));
        self.q = Some(BigUint::from(hi));
        self.key = Some(key);
        Ok(())
    }

    /// Langkah 3: `req_DH_params` — inner `p_q_inner_data_dc` di-RSA_PAD.
    pub fn make_req_dh_params(&self, msg_id: u64, random: &[u8]) -> Result<Vec<u8>, CoreError> {
        let Some(server_nonce) = self.server_nonce else {
            return Err(CoreError::HandshakePhase("resPQ belum diproses"));
        };
        let Some(pq_bytes) = self.pq_bytes.as_ref() else {
            return Err(CoreError::HandshakePhase("resPQ belum diproses"));
        };
        let Some(p) = self.p.as_ref() else {
            return Err(CoreError::HandshakePhase("resPQ belum diproses"));
        };
        let Some(q) = self.q.as_ref() else {
            return Err(CoreError::HandshakePhase("resPQ belum diproses"));
        };
        let Some(key) = self.key.as_ref() else {
            return Err(CoreError::HandshakePhase("kunci RSA belum dipilih"));
        };
        let p_bytes = p.to_bytes_be();
        let q_bytes = q.to_bytes_be();
        let mut inner = ByteWriter::with_capacity(104);
        inner.write_u32(P_Q_INNER_DATA_DC);
        write_bytes_aligned(&mut inner, pq_bytes)?;
        write_bytes_aligned(&mut inner, &p_bytes)?;
        write_bytes_aligned(&mut inner, &q_bytes)?;
        inner.write_bytes(&self.nonce);
        inner.write_bytes(&server_nonce);
        inner.write_bytes(&self.new_nonce);
        inner.write_i32(self.dc);
        let inner = inner.into_vec();
        let encrypted = rsa::rsa_pad(key, &inner, random)?;
        let mut body = ByteWriter::with_capacity(320);
        body.write_u32(REQ_DH_PARAMS);
        body.write_bytes(&self.nonce);
        body.write_bytes(&server_nonce);
        write_bytes_aligned(&mut body, &p_bytes)?;
        write_bytes_aligned(&mut body, &q_bytes)?;
        body.write_i64(key.fingerprint);
        write_bytes_aligned(&mut body, &encrypted)?;
        record::seal_unencrypted(msg_id, body.as_slice())
    }

    /// Langkah 4: dekripsi `server_DH_params_ok` dengan kunci sementara,
    /// verifikasi SHA-1 `answer`, validasi `dh_prime`/`g`/`g_a` resmi.
    pub fn handle_server_dh_params(&mut self, packet: &[u8]) -> Result<(), CoreError> {
        let Some(server_nonce) = self.server_nonce else {
            return Err(CoreError::HandshakePhase("resPQ belum diproses"));
        };
        let message = record::open_unencrypted(packet)?;
        let mut reader = ByteReader::new(&message.body);
        let ctor = reader.read_u32()?;
        if ctor != SERVER_DH_PARAMS_OK {
            return Err(CoreError::UnexpectedConstructor(ctor));
        }
        let mut nonce = [0u8; 16];
        nonce.copy_from_slice(reader.read_bytes(16)?);
        if nonce != self.nonce {
            return Err(CoreError::HandshakeNonceMismatch);
        }
        let mut reply_nonce = [0u8; 16];
        reply_nonce.copy_from_slice(reader.read_bytes(16)?);
        if reply_nonce != server_nonce {
            return Err(CoreError::HandshakeNonceMismatch);
        }
        let encrypted_answer = reader.read_tl_bytes()?.to_vec();
        reader.align4()?;
        reader.finish()?;
        let (tmp_key, tmp_iv) = tmp_aes_keys(&self.new_nonce, &server_nonce);
        let mut answer = encrypted_answer;
        ige::decrypt(&tmp_key, &tmp_iv, &mut answer)?;
        if answer.len() < 20 {
            return Err(CoreError::InvalidLength(answer.len()));
        }
        let mut inner = ByteReader::new(&answer[20..]);
        let inner_ctor = inner.read_u32()?;
        if inner_ctor != SERVER_DH_INNER_DATA {
            return Err(CoreError::UnexpectedConstructor(inner_ctor));
        }
        let mut nonce = [0u8; 16];
        nonce.copy_from_slice(inner.read_bytes(16)?);
        if nonce != self.nonce {
            return Err(CoreError::HandshakeNonceMismatch);
        }
        let mut reply_nonce = [0u8; 16];
        reply_nonce.copy_from_slice(inner.read_bytes(16)?);
        if reply_nonce != server_nonce {
            return Err(CoreError::HandshakeNonceMismatch);
        }
        let g_value = inner.read_u32()?;
        let prime_field = inner.read_tl_bytes()?.to_vec();
        inner.align4()?;
        let ga_field = inner.read_tl_bytes()?.to_vec();
        inner.align4()?;
        let server_time = i64::from(inner.read_u32()? as i32);
        let answer_len = 20 + inner.position();
        let expected_sha = Sha1::digest(&answer[20..answer_len]);
        if expected_sha[..].ct_eq(&answer[..20]).unwrap_u8() != 1 {
            return Err(CoreError::AnswerHashMismatch);
        }
        let pad_len = answer.len() - answer_len;
        if pad_len > 15 || !answer.len().is_multiple_of(16) {
            return Err(CoreError::InvalidPadding("server answer"));
        }
        let dh_prime = BigUint::from_bytes_be(&prime_field);
        let g_a = BigUint::from_bytes_be(&ga_field);
        dh::validate_dh(&dh_prime, g_value)?;
        dh::check_public_bounds(&g_a, &dh_prime)?;
        self.g = Some(BigUint::from(g_value));
        self.dh_prime = Some(dh_prime);
        self.g_a = Some(g_a);
        self.server_time = Some(server_time);
        Ok(())
    }

    /// Langkah 7: `set_client_DH_params` — `g_b = g^b mod dh_prime`,
    /// `data_with_hash = SHA1(data)‖data‖padding` dienkripsi tmp AES-IGE.
    pub fn make_set_client_dh_params(
        &self,
        msg_id: u64,
        random: &[u8],
    ) -> Result<Vec<u8>, CoreError> {
        let Some(server_nonce) = self.server_nonce else {
            return Err(CoreError::HandshakePhase("resPQ belum diproses"));
        };
        let Some(g) = self.g.as_ref() else {
            return Err(CoreError::HandshakePhase("server DH belum diproses"));
        };
        let Some(dh_prime) = self.dh_prime.as_ref() else {
            return Err(CoreError::HandshakePhase("server DH belum diproses"));
        };
        let g_b = g.modpow(&self.b, dh_prime);
        let mut data = ByteWriter::with_capacity(304);
        data.write_u32(CLIENT_DH_INNER_DATA);
        data.write_bytes(&self.nonce);
        data.write_bytes(&server_nonce);
        data.write_u64(0);
        write_bytes_aligned(&mut data, &g_b.to_bytes_be())?;
        let data = data.into_vec();
        let mut hasher = Sha1::new();
        hasher.update(&data);
        let sha = hasher.finalize();
        let pad_len = (16 - ((20 + data.len()) % 16)) % 16;
        if random.len() < pad_len {
            return Err(CoreError::Truncated {
                needed: pad_len,
                available: random.len(),
            });
        }
        let mut plain = Vec::with_capacity(20 + data.len() + pad_len);
        plain.extend_from_slice(&sha);
        plain.extend_from_slice(&data);
        plain.extend_from_slice(&random[..pad_len]);
        let (tmp_key, tmp_iv) = tmp_aes_keys(&self.new_nonce, &server_nonce);
        ige::encrypt(&tmp_key, &tmp_iv, &mut plain)?;
        let mut body = ByteWriter::with_capacity(376);
        body.write_u32(SET_CLIENT_DH_PARAMS);
        body.write_bytes(&self.nonce);
        body.write_bytes(&server_nonce);
        write_bytes_aligned(&mut body, &plain)?;
        record::seal_unencrypted(msg_id, body.as_slice())
    }

    /// Langkah 8: verifikasi `dh_gen_ok` (hash1) atau laporkan retry/fail.
    pub fn handle_dh_gen(&mut self, packet: &[u8]) -> Result<AuthKey, CoreError> {
        let Some(server_nonce) = self.server_nonce else {
            return Err(CoreError::HandshakePhase("resPQ belum diproses"));
        };
        let Some(g_a) = self.g_a.as_ref() else {
            return Err(CoreError::HandshakePhase("server DH belum diproses"));
        };
        let Some(dh_prime) = self.dh_prime.as_ref() else {
            return Err(CoreError::HandshakePhase("server DH belum diproses"));
        };
        let message = record::open_unencrypted(packet)?;
        let mut reader = ByteReader::new(&message.body);
        let ctor = reader.read_u32()?;
        let hash_index = match ctor {
            DH_GEN_OK => 1u8,
            DH_GEN_RETRY => 2u8,
            DH_GEN_FAIL => 3u8,
            other => return Err(CoreError::UnexpectedConstructor(other)),
        };
        let mut nonce = [0u8; 16];
        nonce.copy_from_slice(reader.read_bytes(16)?);
        if nonce != self.nonce {
            return Err(CoreError::HandshakeNonceMismatch);
        }
        let mut reply_nonce = [0u8; 16];
        reply_nonce.copy_from_slice(reader.read_bytes(16)?);
        if reply_nonce != server_nonce {
            return Err(CoreError::HandshakeNonceMismatch);
        }
        let mut hash = [0u8; 16];
        hash.copy_from_slice(reader.read_bytes(16)?);
        reader.finish()?;
        let shared = g_a.modpow(&self.b, dh_prime);
        let mut key_bytes = shared.to_bytes_be();
        if key_bytes.len() > AUTH_KEY_LEN {
            return Err(CoreError::SizeLimit {
                got: key_bytes.len(),
                max: AUTH_KEY_LEN,
            });
        }
        while key_bytes.len() < AUTH_KEY_LEN {
            key_bytes.insert(0, 0);
        }
        let aux_full = Sha1::digest(&key_bytes);
        let mut hasher = Sha1::new();
        hasher.update(self.new_nonce);
        hasher.update([hash_index]);
        hasher.update(&aux_full[..8]);
        let expected = hasher.finalize();
        if expected[4..20].ct_eq(&hash[..]).unwrap_u8() != 1 {
            return Err(CoreError::NewNonceHashMismatch { index: hash_index });
        }
        if ctor == DH_GEN_RETRY {
            return Err(CoreError::DhGenRetry);
        }
        if ctor == DH_GEN_FAIL {
            return Err(CoreError::DhGenFail);
        }
        let mut server_salt = [0u8; 8];
        for i in 0..8 {
            server_salt[i] = self.new_nonce[i] ^ server_nonce[i];
        }
        let auth_key_id = kdf::auth_key_id(&key_bytes)?;
        Ok(AuthKey {
            key: key_bytes,
            server_salt,
            auth_key_id,
        })
    }

    /// Parameter server DH terakhir (untuk verifikasi/inspeksi).
    pub fn server_dh(&self) -> Option<ServerDhParams> {
        let g = self.g.clone()?;
        let dh_prime = self.dh_prime.clone()?;
        let g_a = self.g_a.clone()?;
        let server_time = self.server_time?;
        Some(ServerDhParams {
            g,
            dh_prime,
            g_a,
            server_time,
        })
    }

    /// Fingerprint kunci RSA yang dipilih (setelah `handle_res_pq`).
    pub fn selected_fingerprint(&self) -> Option<i64> {
        self.key.as_ref().map(|key| key.fingerprint)
    }
}

/// `tmp_aes_key = SHA1(nn+sn) ‖ SHA1(sn+nn)[0..12]`,
/// `tmp_aes_iv = SHA1(sn+nn)[12..20] ‖ SHA1(nn+nn) ‖ nn[0..4]`.
fn tmp_aes_keys(new_nonce: &[u8], server_nonce: &[u8]) -> ([u8; 32], [u8; 32]) {
    let h_ns = sha1_two(new_nonce, server_nonce);
    let h_sn = sha1_two(server_nonce, new_nonce);
    let h_nn = sha1_two(new_nonce, new_nonce);
    let mut key = [0u8; 32];
    key[..20].copy_from_slice(&h_ns);
    key[20..].copy_from_slice(&h_sn[..12]);
    let mut iv = [0u8; 32];
    iv[..8].copy_from_slice(&h_sn[12..20]);
    iv[8..28].copy_from_slice(&h_nn[..20]);
    iv[28..].copy_from_slice(&new_nonce[..4]);
    (key, iv)
}

fn sha1_two(a: &[u8], b: &[u8]) -> [u8; 20] {
    let mut hasher = Sha1::new();
    hasher.update(a);
    hasher.update(b);
    let out = hasher.finalize();
    let mut result = [0u8; 20];
    result.copy_from_slice(&out);
    result
}

/// Tulis field TL `bytes` lalu selaraskan posisi ke kelipatan 4.
fn write_bytes_aligned(writer: &mut ByteWriter, data: &[u8]) -> Result<(), CoreError> {
    let before = writer.len();
    writer.write_tl_bytes(data)?;
    let written = writer.len() - before;
    let pad = (4 - (written % 4)) % 4;
    for _ in 0..pad {
        writer.write_u8(0);
    }
    Ok(())
}
