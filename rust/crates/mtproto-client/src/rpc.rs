//! Builder + parser TL untuk alur auth inti (M7) — subset `auth.*` /
//! `account.getPassword` per `schemas/api.tl` + `schemas/mtproto.tl`.
//! Magic number disalin persis dari definisi skema (CRC ctor); layout
//! field mengikuti urutan definisi, termasuk `flags` opsional.
//!
//! Yang BELUM dicakup (pekerjaan lanjutan): QR (`exportLoginToken` masih
//! perlu alur migrate-keeper), `help.getConfig` parse penuh, updates.
//! Wireformat dibangun/dibaca dengan [`tl_codegen::codec`] — tidak ada
//! dependensi pada tipe hasil codegen (subset kecil, ditulis tangan).

use tl_codegen::codec::{CodecError, Reader, Writer};

use crate::error::ClientError;

/// Layer TL yang dinyatakan ke server lewat `invokeWithLayer`.
pub const TELEGRAM_LAYER: i32 = 181;

const INVOKE_WITH_LAYER: u32 = 0xda9b_0d0d;
const INIT_CONNECTION: u32 = 0xc1cd_5ea9;
const PING: u32 = 0x7abe_77ec;
const AUTH_SEND_CODE: u32 = 0xa677_244f;
const AUTH_SIGN_IN: u32 = 0x8d52_a951;
const AUTH_RESEND_CODE: u32 = 0xcae4_7523;
const AUTH_CANCEL_CODE: u32 = 0x1f04_0578;
const AUTH_LOG_OUT: u32 = 0x3e72_ba19;
const AUTH_CHECK_PASSWORD: u32 = 0xd18b_4d16;
const ACCOUNT_GET_PASSWORD: u32 = 0x548a_30f5;
const AUTH_EXPORT_LOGIN_TOKEN: u32 = 0xb7e0_85fe;
const AUTH_IMPORT_LOGIN_TOKEN: u32 = 0x95ac_5ce4;
const AUTH_LOGIN_TOKEN: u32 = 0x629f_1980;
const VECTOR_LONG: u32 = 0x1cb5_c415;
const CODE_SETTINGS: u32 = 0xad25_3d78;
const INPUT_CHECK_PASSWORD_SRP: u32 = 0xd27f_f082;

const AUTH_SENT_CODE: u32 = 0x5e00_2502;
const AUTH_SENT_CODE_SUCCESS: u32 = 0x2390_fe44;
const AUTH_AUTHORIZATION: u32 = 0x2ea2_c0d4;
const AUTH_AUTHORIZATION_SIGNUP_REQUIRED: u32 = 0x4474_7e9a;
const USER_CTOR: u32 = 0x3177_4388;
const USER_EMPTY: u32 = 0xd3bc_4b7a;
const ACCOUNT_PASSWORD: u32 = 0x957b_50fb;
const KDF_ALGO_UNKNOWN: u32 = 0xd45a_b096;
const KDF_ALGO_SHA256_PBKDF2_MODPOW: u32 = 0x3a91_2d4a;

fn tl_err(e: CodecError) -> ClientError {
    ClientError::UnexpectedObject(format!("codec TL: {e}"))
}

/// Parameter `initConnection` (definisi `initConnection#c1cd5ea9`).
pub struct InitConnectionParams<'a> {
    /// `api_id` aplikasi.
    pub api_id: i32,
    /// `device_model` (dari DriveConfig.device_name).
    pub device_name: &'a str,
    /// `system_version` yang dilaporkan ke server.
    pub system_version: &'a str,
    /// `app_version` (dari DriveConfig.app_version).
    pub app_version: &'a str,
    /// Kode bahasa sistem.
    pub system_lang_code: &'a str,
    /// Paket bahasa (kosong = bawaan).
    pub lang_pack: &'a str,
    /// Kode bahasa UI klien.
    pub lang_code: &'a str,
}

/// Bungkus query dalam `invokeWithLayer(layer, initConnection(...))` —
/// bentuk yang wajib untuk RPC pertama pada sesi baru.
pub fn invoke_with_init(
    params: &InitConnectionParams<'_>,
    query: &[u8],
) -> Result<Vec<u8>, ClientError> {
    let mut inner = Writer::new();
    inner.write_u32(INIT_CONNECTION).map_err(tl_err)?;
    inner.write_u32(0).map_err(tl_err)?; // flags: tanpa proxy/params
    inner.write_u32(params.api_id as u32).map_err(tl_err)?;
    inner.write_string(params.device_name).map_err(tl_err)?;
    inner.write_string(params.system_version).map_err(tl_err)?;
    inner.write_string(params.app_version).map_err(tl_err)?;
    inner
        .write_string(params.system_lang_code)
        .map_err(tl_err)?;
    inner.write_string(params.lang_pack).map_err(tl_err)?;
    inner.write_string(params.lang_code).map_err(tl_err)?;
    let mut body = inner.into_vec();
    body.extend_from_slice(query);

    let mut outer = Writer::new();
    outer.write_u32(INVOKE_WITH_LAYER).map_err(tl_err)?;
    outer.write_u32(TELEGRAM_LAYER as u32).map_err(tl_err)?;
    let mut out = outer.into_vec();
    out.extend_from_slice(&body);
    Ok(out)
}

/// `ping#7abe77ec ping_id:long = Pong;`
pub fn ping_body(ping_id: i64) -> Result<Vec<u8>, ClientError> {
    let mut w = Writer::new();
    w.write_u32(PING).map_err(tl_err)?;
    w.write_u64(ping_id as u64).map_err(tl_err)?;
    Ok(w.into_vec())
}

/// `auth.sendCode` dengan `CodeSettings` kosong (ctor terkotak flags=0).
pub fn auth_send_code_body(
    phone_number: &str,
    api_id: i32,
    api_hash: &str,
) -> Result<Vec<u8>, ClientError> {
    let mut w = Writer::new();
    w.write_u32(AUTH_SEND_CODE).map_err(tl_err)?;
    w.write_string(phone_number).map_err(tl_err)?;
    w.write_u32(api_id as u32).map_err(tl_err)?;
    w.write_string(api_hash).map_err(tl_err)?;
    w.write_u32(CODE_SETTINGS).map_err(tl_err)?;
    w.write_u32(0).map_err(tl_err)?; // CodeSettings.flags
    Ok(w.into_vec())
}

/// `auth.signIn` dengan kode telepon (flags bit0 = phone_code hadir).
pub fn auth_sign_in_body(
    phone_number: &str,
    phone_code_hash: &str,
    phone_code: &str,
) -> Result<Vec<u8>, ClientError> {
    let mut w = Writer::new();
    w.write_u32(AUTH_SIGN_IN).map_err(tl_err)?;
    w.write_u32(1).map_err(tl_err)?; // flags: phone_code hadir
    w.write_string(phone_number).map_err(tl_err)?;
    w.write_string(phone_code_hash).map_err(tl_err)?;
    w.write_string(phone_code).map_err(tl_err)?;
    Ok(w.into_vec())
}

/// `auth.resendCode` tanpa `reason`.
pub fn auth_resend_code_body(
    phone_number: &str,
    phone_code_hash: &str,
) -> Result<Vec<u8>, ClientError> {
    let mut w = Writer::new();
    w.write_u32(AUTH_RESEND_CODE).map_err(tl_err)?;
    w.write_u32(0).map_err(tl_err)?; // flags
    w.write_string(phone_number).map_err(tl_err)?;
    w.write_string(phone_code_hash).map_err(tl_err)?;
    Ok(w.into_vec())
}

/// `auth.cancelCode`.
pub fn auth_cancel_code_body(
    phone_number: &str,
    phone_code_hash: &str,
) -> Result<Vec<u8>, ClientError> {
    let mut w = Writer::new();
    w.write_u32(AUTH_CANCEL_CODE).map_err(tl_err)?;
    w.write_string(phone_number).map_err(tl_err)?;
    w.write_string(phone_code_hash).map_err(tl_err)?;
    Ok(w.into_vec())
}

/// `account.getPassword` (mulai alur SRP 2FA).
pub fn account_get_password_body() -> Result<Vec<u8>, ClientError> {
    let mut w = Writer::new();
    w.write_u32(ACCOUNT_GET_PASSWORD).map_err(tl_err)?;
    Ok(w.into_vec())
}

/// `auth.checkPassword` dengan `InputCheckPasswordSRP`.
pub fn auth_check_password_body(srp_id: i64, a: &[u8], m1: &[u8]) -> Result<Vec<u8>, ClientError> {
    let mut w = Writer::new();
    w.write_u32(AUTH_CHECK_PASSWORD).map_err(tl_err)?;
    w.write_u32(INPUT_CHECK_PASSWORD_SRP).map_err(tl_err)?;
    w.write_u64(srp_id as u64).map_err(tl_err)?;
    w.write_bytes(a).map_err(tl_err)?;
    w.write_bytes(m1).map_err(tl_err)?;
    Ok(w.into_vec())
}

/// `auth.logOut` (akhiri sesi server; hasil `auth.LoggedOut` diabaikan
/// pemanggil — cukup tahu RPC selesai).
pub fn auth_log_out_body() -> Result<Vec<u8>, ClientError> {
    let mut w = Writer::new();
    w.write_u32(AUTH_LOG_OUT).map_err(tl_err)?;
    Ok(w.into_vec())
}

/// `auth.exportLoginToken` (mulai login QR; `except_ids` kosong).
pub fn auth_export_login_token_body(api_id: i32, api_hash: &str) -> Result<Vec<u8>, ClientError> {
    let mut w = Writer::new();
    w.write_u32(AUTH_EXPORT_LOGIN_TOKEN).map_err(tl_err)?;
    w.write_u32(api_id as u32).map_err(tl_err)?;
    w.write_string(api_hash).map_err(tl_err)?;
    w.write_u32(VECTOR_LONG).map_err(tl_err)?;
    w.write_u32(0).map_err(tl_err)?; // except_ids kosong
    Ok(w.into_vec())
}

/// `auth.importLoginToken` (poll status QR).
pub fn auth_import_login_token_body(token: &[u8]) -> Result<Vec<u8>, ClientError> {
    let mut w = Writer::new();
    w.write_u32(AUTH_IMPORT_LOGIN_TOKEN).map_err(tl_err)?;
    w.write_bytes(token).map_err(tl_err)?;
    Ok(w.into_vec())
}

/// Token login QR dari `auth.loginToken`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginTokenData {
    /// Kedaluwarsa (unix detik).
    pub expires: i32,
    /// Token mentah (di-URL-kan pemanggil sebagai base64url).
    pub token: Vec<u8>,
}

/// Hasil parse respons `auth.importLoginToken`: masih `Pending`
/// (server mengembalikan `auth.loginToken` baru) atau terautentikasi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportLoginTokenParsed {
    /// Belum discan/disetujui — token + kedaluwarsa baru.
    Pending(LoginTokenData),
    /// Terautentikasi.
    Authorized(AuthorizedUser),
}

/// Parse body `auth.loginToken`.
pub fn parse_login_token(body: &[u8]) -> Result<LoginTokenData, ClientError> {
    let mut r = Reader::new(body).map_err(tl_err)?;
    parse_login_token_at(&mut r)
}

fn parse_login_token_at(r: &mut Reader<'_>) -> Result<LoginTokenData, ClientError> {
    let magic = r.read_u32().map_err(tl_err)?;
    if magic != AUTH_LOGIN_TOKEN {
        return Err(ClientError::UnexpectedObject(format!(
            "loginToken {magic:#010x}"
        )));
    }
    let expires = r.read_u32().map_err(tl_err)? as i32;
    let token = r.read_bytes().map_err(tl_err)?.to_vec();
    Ok(LoginTokenData { expires, token })
}

/// Parse body hasil `auth.importLoginToken` (dua kemungkinan ctor).
pub fn parse_import_login_token(body: &[u8]) -> Result<ImportLoginTokenParsed, ClientError> {
    let mut r = Reader::new(body).map_err(tl_err)?;
    let magic = r.read_u32().map_err(tl_err)?;
    if magic == AUTH_LOGIN_TOKEN {
        let expires = r.read_u32().map_err(tl_err)? as i32;
        let token = r.read_bytes().map_err(tl_err)?.to_vec();
        return Ok(ImportLoginTokenParsed::Pending(LoginTokenData {
            expires,
            token,
        }));
    }
    // Selain loginToken: authorization (parse ulang dari awal body).
    let mut fresh = Reader::new(body).map_err(tl_err)?;
    let user = parse_authorization(&mut fresh)?;
    Ok(ImportLoginTokenParsed::Authorized(user))
}

/// Hasil parse `auth.SentCode` biasa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentCodeData {
    /// Hash kode untuk `signIn`/`resendCode` berikutnya.
    pub phone_code_hash: String,
    /// Jenis pengiriman: `sms|call|flashcall|missedcall|app|fragment_sms|
    /// emailcode|setupemail|firebase|sms_word|sms_phrase`.
    pub code_type: String,
    /// Jenis pengiriman ulang terdekat bila ada.
    pub next_type: Option<String>,
    /// Timeout kode (detik) bila server memberitahukannya.
    pub timeout: Option<i32>,
}

/// Hasil parse `auth.SentCode` (termasuk varian sukses langsung).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SentCodeParsed {
    /// Kode dikirim; lanjutkan ke `signIn`.
    Code(SentCodeData),
    /// Server langsung mengotorisasi (sesi lama masih valid).
    Success {
        /// Id user yang terotorisasi.
        user_id: i64,
    },
}

/// User hasil otorisasi (parse minimal dari objek `User`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthorizedUser {
    /// Id user Telegram.
    pub user_id: i64,
    /// Jumlah sesi sementara yang dilaporkan server bila ada.
    pub tmp_sessions: Option<i32>,
}

/// Info password 2FA untuk derivasi SRP klien.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasswordInfo {
    /// Adakah password 2FA terpasang?
    pub has_password: bool,
    /// `srp_id` dari `account.Password` (hanya bila has_password).
    pub srp_id: Option<i64>,
    /// `srp_B` server (hanya bila has_password).
    pub current_b: Option<Vec<u8>>,
    /// Algoritma KDF server (hanya bila has_password).
    pub algo: Option<PasswordAlgo>,
}

/// Keluarga `PasswordKdfAlgo` yang dipahami parser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PasswordAlgo {
    /// Algo tak dikenal server — SRP tidak dapat dijalankan.
    Unknown,
    /// `passwordKdfAlgoSHA256SHA256PBKDF2HMACSHA512iter100000SHA256ModPow`.
    Sha256Pbkdf2ModPow {
        /// Salt1.
        salt1: Vec<u8>,
        /// Salt2.
        salt2: Vec<u8>,
        /// Generator SRP.
        g: u32,
        /// Prima aman 2048-bit.
        p: Vec<u8>,
    },
}

/// Baca satu objek `auth.SentCodeType`, kembalikan nama kanoniknya sambil
/// mengonsumsi field-nya persis per definisi skema.
fn read_sent_code_type(r: &mut Reader<'_>) -> Result<String, ClientError> {
    let magic = r.read_u32().map_err(tl_err)?;
    let name = match magic {
        0x3dbb_5986 => {
            r.read_u32().map_err(tl_err)?;
            "app"
        }
        0xc000_bba2 => {
            r.read_u32().map_err(tl_err)?;
            "sms"
        }
        0x5353_e5a7 => {
            r.read_u32().map_err(tl_err)?;
            "call"
        }
        0xab03_c6d9 => {
            r.read_string().map_err(tl_err)?;
            "flashcall"
        }
        0x8200_6484 => {
            r.read_string().map_err(tl_err)?;
            r.read_u32().map_err(tl_err)?;
            "missedcall"
        }
        0xf450_f59b => {
            let flags = r.read_u32().map_err(tl_err)?;
            if flags & 1 != 0 {
                r.read_u32().map_err(tl_err)?; // apple_signin_allowed (true)
            }
            if flags & 2 != 0 {
                r.read_u32().map_err(tl_err)?; // google_signin_allowed (true)
            }
            r.read_string().map_err(tl_err)?; // email_pattern
            r.read_u32().map_err(tl_err)?; // length
            if flags & 8 != 0 {
                r.read_u32().map_err(tl_err)?; // reset_available_period
            }
            if flags & 16 != 0 {
                r.read_u32().map_err(tl_err)?; // reset_pending_date
            }
            "emailcode"
        }
        0xa549_1dea => {
            let flags = r.read_u32().map_err(tl_err)?;
            if flags & 1 != 0 {
                r.read_u32().map_err(tl_err)?;
            }
            if flags & 2 != 0 {
                r.read_u32().map_err(tl_err)?;
            }
            "setupemail"
        }
        0xd956_5c39 => {
            r.read_string().map_err(tl_err)?;
            "fragment_sms"
        }
        0x009f_d736 => {
            let flags = r.read_u32().map_err(tl_err)?;
            if flags & 1 != 0 {
                r.read_bytes().map_err(tl_err)?; // nonce
            }
            if flags & 4 != 0 {
                r.read_u64().map_err(tl_err)?; // play_integrity_project_id
                r.read_bytes().map_err(tl_err)?; // play_integrity_nonce
            }
            if flags & 2 != 0 {
                r.read_string().map_err(tl_err)?; // receipt
                r.read_u32().map_err(tl_err)?; // push_timeout
            }
            r.read_u32().map_err(tl_err)?; // length (selalu)
            "firebase"
        }
        0xa416_ac81 => {
            let flags = r.read_u32().map_err(tl_err)?;
            if flags & 1 != 0 {
                r.read_string().map_err(tl_err)?; // beginning
            }
            "sms_word"
        }
        0xb377_94af => {
            let flags = r.read_u32().map_err(tl_err)?;
            if flags & 1 != 0 {
                r.read_string().map_err(tl_err)?; // beginning
            }
            "sms_phrase"
        }
        other => {
            return Err(ClientError::UnexpectedObject(format!(
                "sentCodeType {other:#010x}"
            )));
        }
    };
    Ok(name.to_string())
}

/// Parse objek `auth.Authorization` dari posisi baca saat ini.
pub fn parse_authorization(r: &mut Reader<'_>) -> Result<AuthorizedUser, ClientError> {
    let magic = r.read_u32().map_err(tl_err)?;
    if magic == AUTH_AUTHORIZATION_SIGNUP_REQUIRED {
        return Err(ClientError::UnexpectedObject(
            "auth.authorizationSignUpRequired".to_string(),
        ));
    }
    if magic != AUTH_AUTHORIZATION {
        return Err(ClientError::UnexpectedObject(format!(
            "authorization {magic:#010x}"
        )));
    }
    let flags = r.read_u32().map_err(tl_err)?;
    if flags & 2 != 0 {
        r.read_u32().map_err(tl_err)?; // otherwise_relogin_days
    }
    let tmp_sessions = if flags & 1 != 0 {
        Some(r.read_u32().map_err(tl_err)? as i32)
    } else {
        None
    };
    if flags & 4 != 0 {
        r.read_bytes().map_err(tl_err)?; // future_auth_token
    }
    let user_magic = r.read_u32().map_err(tl_err)?;
    if user_magic == USER_EMPTY {
        return Err(ClientError::UnexpectedObject("user kosong".to_string()));
    }
    if user_magic != USER_CTOR {
        return Err(ClientError::UnexpectedObject(format!(
            "user {user_magic:#010x}"
        )));
    }
    r.read_u32().map_err(tl_err)?; // flags
    r.read_u32().map_err(tl_err)?; // flags2
    let user_id = r.read_u64().map_err(tl_err)? as i64;
    Ok(AuthorizedUser {
        user_id,
        tmp_sessions,
    })
}

/// Parse body hasil RPC langsung sebagai `auth.Authorization`.
pub fn parse_authorization_body(body: &[u8]) -> Result<AuthorizedUser, ClientError> {
    let mut r = Reader::new(body).map_err(tl_err)?;
    parse_authorization(&mut r)
}

/// Parse body hasil RPC menjadi [`SentCodeParsed`].
pub fn parse_sent_code(body: &[u8]) -> Result<SentCodeParsed, ClientError> {
    let mut r = Reader::new(body).map_err(tl_err)?;
    match r.read_u32().map_err(tl_err)? {
        AUTH_SENT_CODE => {
            let flags = r.read_u32().map_err(tl_err)?;
            let code_type = read_sent_code_type(&mut r)?;
            let phone_code_hash = r.read_string().map_err(tl_err)?;
            let next_type = if flags & 2 != 0 {
                Some(read_sent_code_type(&mut r)?)
            } else {
                None
            };
            let timeout = if flags & 4 != 0 {
                Some(r.read_u32().map_err(tl_err)? as i32)
            } else {
                None
            };
            Ok(SentCodeParsed::Code(SentCodeData {
                phone_code_hash,
                code_type,
                timeout,
                next_type,
            }))
        }
        AUTH_SENT_CODE_SUCCESS => {
            let user = parse_authorization(&mut r)?;
            Ok(SentCodeParsed::Success {
                user_id: user.user_id,
            })
        }
        other => Err(ClientError::UnexpectedObject(format!(
            "auth.SentCode {other:#010x}"
        ))),
    }
}

fn read_kdf_algo(r: &mut Reader<'_>) -> Result<PasswordAlgo, ClientError> {
    match r.read_u32().map_err(tl_err)? {
        KDF_ALGO_UNKNOWN => Ok(PasswordAlgo::Unknown),
        KDF_ALGO_SHA256_PBKDF2_MODPOW => {
            let salt1 = r.read_bytes().map_err(tl_err)?;
            let salt2 = r.read_bytes().map_err(tl_err)?;
            let g = r.read_u32().map_err(tl_err)?;
            let p = r.read_bytes().map_err(tl_err)?;
            Ok(PasswordAlgo::Sha256Pbkdf2ModPow { salt1, salt2, g, p })
        }
        other => Err(ClientError::UnexpectedObject(format!(
            "passwordKdfAlgo {other:#010x}"
        ))),
    }
}

/// Parse body `account.Password` — berhenti setelah field SRP (field
/// sesudahnya tidak dibutuhkan klien untuk `checkPassword`).
pub fn parse_password(body: &[u8]) -> Result<PasswordInfo, ClientError> {
    let mut r = Reader::new(body).map_err(tl_err)?;
    let magic = r.read_u32().map_err(tl_err)?;
    if magic != ACCOUNT_PASSWORD {
        return Err(ClientError::UnexpectedObject(format!(
            "account.Password {magic:#010x}"
        )));
    }
    let flags = r.read_u32().map_err(tl_err)?;
    let has_password = flags & 4 != 0;
    if !has_password {
        return Ok(PasswordInfo {
            has_password: false,
            srp_id: None,
            current_b: None,
            algo: None,
        });
    }
    let algo = read_kdf_algo(&mut r)?;
    let current_b = r.read_bytes().map_err(tl_err)?;
    let srp_id = r.read_u64().map_err(tl_err)? as i64;
    Ok(PasswordInfo {
        has_password: true,
        srp_id: Some(srp_id),
        current_b: Some(current_b),
        algo: Some(algo),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w_u32(w: &mut Writer, v: u32) {
        w.write_u32(v).expect("tulis u32");
    }

    #[test]
    fn sent_code_roundtrip() {
        let mut w = Writer::new();
        w_u32(&mut w, AUTH_SENT_CODE);
        w_u32(&mut w, 0b110); // next_type + timeout
        w_u32(&mut w, 0xc000_bba2); // sms
        w_u32(&mut w, 5); // length
        w.write_string("hashabc").expect("tulis string");
        w_u32(&mut w, 0x5353_e5a7); // call (next)
        w_u32(&mut w, 6);
        w_u32(&mut w, 120);
        let parsed = parse_sent_code(&w.into_vec()).expect("parse");
        match parsed {
            SentCodeParsed::Code(d) => {
                assert_eq!(d.phone_code_hash, "hashabc");
                assert_eq!(d.code_type, "sms");
                assert_eq!(d.next_type.as_deref(), Some("call"));
                assert_eq!(d.timeout, Some(120));
            }
            other => panic!("tak disangka: {other:?}"),
        }
    }

    #[test]
    fn authorization_roundtrip() {
        let mut w = Writer::new();
        w_u32(&mut w, AUTH_AUTHORIZATION);
        w_u32(&mut w, 0); // flags polos
        w_u32(&mut w, USER_CTOR);
        w_u32(&mut w, 0); // user.flags
        w_u32(&mut w, 0); // user.flags2
        w.write_u64(424_242).expect("tulis id");
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes).expect("reader");
        let user = parse_authorization(&mut r).expect("parse authorization");
        assert_eq!(user.user_id, 424_242);
        assert_eq!(user.tmp_sessions, None);
    }

    #[test]
    fn password_roundtrip() {
        let mut w = Writer::new();
        w_u32(&mut w, ACCOUNT_PASSWORD);
        w_u32(&mut w, 4); // has_password
        w_u32(&mut w, KDF_ALGO_SHA256_PBKDF2_MODPOW);
        w.write_bytes(&[1, 2, 3]).expect("salt1");
        w.write_bytes(&[4, 5]).expect("salt2");
        w_u32(&mut w, 2); // g
        w.write_bytes(&[9; 8]).expect("p");
        w.write_bytes(&[7; 16]).expect("srp_B");
        w.write_u64(777).expect("srp_id");
        let info = parse_password(&w.into_vec()).expect("parse password");
        assert!(info.has_password);
        assert_eq!(info.srp_id, Some(777));
        assert_eq!(info.current_b.as_deref(), Some([7u8; 16].as_slice()));
        match info.algo {
            Some(PasswordAlgo::Sha256Pbkdf2ModPow { salt1, salt2, g, p }) => {
                assert_eq!(salt1, vec![1, 2, 3]);
                assert_eq!(salt2, vec![4, 5]);
                assert_eq!(g, 2);
                assert_eq!(p.len(), 8);
            }
            other => panic!("algo tak disangka: {other:?}"),
        }
    }

    #[test]
    fn builder_send_code_layout() {
        let body = auth_send_code_body("+62000", 12345, "0123456789abcdef").expect("build");
        let mut r = Reader::new(&body).expect("reader");
        assert_eq!(r.read_u32().expect("magic"), AUTH_SEND_CODE);
        assert_eq!(r.read_string().expect("phone"), "+62000");
        assert_eq!(r.read_u32().expect("api_id"), 12345);
        assert_eq!(r.read_string().expect("hash"), "0123456789abcdef");
        assert_eq!(r.read_u32().expect("settings"), CODE_SETTINGS);
        assert_eq!(r.read_u32().expect("flags"), 0);
    }
}
