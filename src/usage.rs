//! Plan usage for each profile, the same numbers claude.ai shows under
//! Settings › Usage: the 5-hour session window, the weekly window, the
//! weekly windows per model and, when it is turned on, the monthly
//! extra-usage spend. Each comes with the moment it starts again.
//!
//! Claude Desktop does not keep these numbers on disk, so they are asked of
//! claude.ai with the profile's own sign-in: the `sessionKey` cookie in the
//! profile's cookie store, decrypted the way Chromium encrypts cookies.
//! claude.ai does not document this request. Any failure only hides the
//! bars; nothing else in the app depends on it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use chrono::{DateTime, Local, TimeZone, Utc};
use serde_json::Value;

/// How often the numbers are asked again.
pub const REFRESH: Duration = Duration::from_secs(5 * 60);

/// One limit: how much of it is used and when it starts again.
#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    /// Stable name from claude.ai, such as `five_hour` or `seven_day`.
    pub key: String,
    /// What the person reads, such as "Session" or "Week".
    pub label: String,
    /// 0 to 100, can go past 100 when a limit is overrun.
    pub percent: f32,
    pub resets_at: Option<DateTime<Local>>,
}

impl Window {
    /// The session and the week: the two bars shown everywhere.
    pub fn is_main(&self) -> bool {
        self.key == "five_hour" || self.key == "seven_day"
    }

    /// "resets 15:20", "resets Fri 09:00" or "resets 12 Jan", read against
    /// `now`.
    pub fn reset_text(&self, now: DateTime<Local>) -> String {
        let Some(at) = self.resets_at else {
            return String::new();
        };
        if at <= now {
            return "resets now".into();
        }
        let left = at - now;
        let when = if at.date_naive() == now.date_naive() {
            at.format("%H:%M").to_string()
        } else if left.num_days() < 6 {
            at.format("%a %H:%M").to_string()
        } else {
            at.format("%-d %b").to_string()
        };
        format!("resets {when} ({})", short_duration(left))
    }
}

/// "2 h 14 min", "3 d 4 h", "12 min".
pub fn short_duration(d: chrono::TimeDelta) -> String {
    let mins = d.num_minutes().max(0);
    let (days, hours, mins) = (mins / 1440, (mins / 60) % 24, mins % 60);
    if days > 0 {
        format!("{days} d {hours} h")
    } else if hours > 0 {
        format!("{hours} h {mins} min")
    } else {
        format!("{mins} min")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Usage {
    pub windows: Vec<Window>,
    /// claude.ai's own thresholds for "getting close" and "almost out".
    pub warning: f32,
    pub critical: f32,
    pub fetched: DateTime<Local>,
}

impl Usage {
    pub fn get(&self, key: &str) -> Option<&Window> {
        self.windows.iter().find(|w| w.key == key)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Reading {
    Usage(Usage),
    /// The profile has never been signed in, or has signed out.
    SignedOut,
    /// Claude is running and its cookie store is closed to other programs,
    /// and no sign-in was kept from before it started.
    Locked,
    /// Something on the way failed; the text is for diagnostics only.
    Failed(String),
}

// ------------------------------------------------------------ reading

/// A profile's claude.ai sign-in. Kept in memory; on Windows also kept in
/// a file only the same Windows account can unlock (see [`save_sign_ins`]).
#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SignIn {
    pub org: String,
    session: String,
}

impl std::fmt::Debug for SignIn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SignIn {{ org: {}, session: <hidden> }}", self.org)
    }
}

/// What the profile's cookie store says about its sign-in.
#[derive(Debug)]
pub enum Found {
    SignIn(SignIn),
    SignedOut,
    /// On Windows a running Claude keeps its cookie store closed to
    /// everyone else.
    Locked,
    Failed(String),
}

/// Read a profile's sign-in from its cookie store.
pub fn sign_in(data_dir: &Path) -> Found {
    let cookies = match session_cookies(data_dir) {
        Ok(c) => c,
        Err(CookieError::Locked) => return Found::Locked,
        Err(CookieError::Other(e)) => return Found::Failed(e),
    };
    let Some(session) = cookies.get("sessionKey").cloned() else {
        return Found::SignedOut;
    };
    let org = org_id(data_dir).or_else(|| {
        cookies
            .get("lastActiveOrg")
            .filter(|o| valid_uuid(o))
            .cloned()
    });
    match org {
        Some(org) => Found::SignIn(SignIn { org, session }),
        None => Found::Failed("no organisation found for this sign-in".into()),
    }
}

/// One profile to ask about: its id, data folder and the sign-in kept from
/// an earlier read, if any.
pub type Job = (String, PathBuf, Option<SignIn>);
/// The answer for one profile, with the sign-in worth keeping for next
/// time (none when claude.ai refused it).
pub type Answer = (String, Option<SignIn>, Reading);

/// Ask claude.ai for the usage of every profile given, on a thread of its
/// own. The answers arrive as one list.
pub fn spawn(jobs: Vec<Job>) -> Receiver<Vec<Answer>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let results = jobs
            .into_iter()
            .map(|(id, dir, kept)| {
                let (sign, reading) = read(&dir, kept);
                (id, sign, reading)
            })
            .collect();
        let _ = tx.send(results);
    });
    rx
}

/// Everything for one profile: sign-in (fresh from disk when it can be
/// read, else the one kept), request, answer.
pub fn read(data_dir: &Path, kept: Option<SignIn>) -> (Option<SignIn>, Reading) {
    let sign = match sign_in(data_dir) {
        Found::SignIn(s) => s,
        Found::SignedOut => return (None, Reading::SignedOut),
        Found::Locked => match kept {
            Some(s) => s,
            None => return (None, Reading::Locked),
        },
        Found::Failed(e) => match kept {
            Some(s) => s,
            None => return (None, Reading::Failed(e)),
        },
    };
    match fetch(&sign.org, &sign.session) {
        Ok(u) => (Some(sign), Reading::Usage(u)),
        Err(FetchError::Refused(e)) => (None, Reading::Failed(e)),
        Err(FetchError::Other(e)) => (Some(sign), Reading::Failed(e)),
    }
}

/// The organisation Claude Desktop last used, from its own settings file.
fn org_id(data_dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(data_dir.join("config.json")).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    let id = v.get("lastActiveOrgUuid")?.as_str()?.trim().to_string();
    valid_uuid(&id).then_some(id)
}

/// Only letters, digits and dashes go into the address.
fn valid_uuid(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

enum FetchError {
    /// claude.ai no longer accepts this sign-in.
    Refused(String),
    Other(String),
}

fn fetch(org: &str, session: &str) -> Result<Usage, FetchError> {
    let body = fetch_body(org, session)?;
    parse(&body, Local::now()).map_err(FetchError::Other)
}

fn fetch_body(org: &str, session: &str) -> Result<String, FetchError> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .http_status_as_error(false)
        .build()
        .into();
    let url = format!("https://claude.ai/api/organizations/{org}/usage");
    let mut resp = agent
        .get(&url)
        .header("Cookie", &format!("sessionKey={session}"))
        .header("Accept", "application/json")
        .header("anthropic-client-platform", "web_claude_ai")
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36",
        )
        .call()
        .map_err(|e| FetchError::Other(format!("request failed: {e}")))?;
    let status = resp.status().as_u16();
    let body = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| FetchError::Other(format!("answer unreadable: {e}")))?;
    match status {
        200 => Ok(body),
        401 => Err(FetchError::Refused(
            "claude.ai no longer accepts this sign-in (HTTP 401)".into(),
        )),
        _ => Err(FetchError::Other(format!("claude.ai answered HTTP {status}"))),
    }
}

/// Turn claude.ai's answer into windows. The `limits` list is read when it
/// is there: it is the only place that names the per-model weekly limits
/// such as Fable's. Older answers only have one field per window. Unknown
/// fields are skipped, and windows claude.ai leaves empty are left out.
pub fn parse(body: &str, now: DateTime<Local>) -> Result<Usage, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| format!("answer is not JSON: {e}"))?;
    let obj = v.as_object().ok_or("answer is not an object")?;
    let mut windows = match obj.get("limits").and_then(Value::as_array) {
        Some(list) if !list.is_empty() => list.iter().filter_map(limit_entry).collect(),
        _ => legacy_windows(obj),
    };
    if let Some(w) = obj.get("extra_usage").and_then(extra_usage) {
        windows.push(w);
    }
    if windows.is_empty() {
        return Err("no usage windows in the answer".into());
    }
    windows.sort_by_key(|w| order(&w.key));
    let meter = obj.get("meter");
    let pick = |name: &str, default: f32| {
        meter
            .and_then(|m| m.get(name))
            .and_then(Value::as_f64)
            .map(|x| x as f32)
            .filter(|x| *x > 0.0 && *x <= 100.0)
            .unwrap_or(default)
    };
    Ok(Usage {
        windows,
        warning: pick("warning", 75.0),
        critical: pick("critical", 90.0),
        fetched: now,
    })
}

/// One entry of the `limits` list.
fn limit_entry(e: &Value) -> Option<Window> {
    let percent = e
        .get("percent_precise")
        .and_then(Value::as_f64)
        .or_else(|| e.get("percent").and_then(Value::as_f64))?;
    let kind = e.get("kind").and_then(Value::as_str).unwrap_or("");
    let group = e.get("group").and_then(Value::as_str).unwrap_or("");
    let scope = e.get("scope").filter(|s| !s.is_null()).and_then(|s| {
        ["model", "surface"].iter().find_map(|k| {
            s.get(*k)
                .and_then(|m| m.get("display_name"))
                .and_then(Value::as_str)
                .map(str::to_string)
        })
    });
    let (key, label) = match (kind, scope) {
        ("session", _) => ("five_hour".to_string(), "Session".to_string()),
        ("weekly_all", _) => ("seven_day".to_string(), "Week".to_string()),
        (_, Some(name)) => {
            let base = if group == "session" { "Session" } else { "Week" };
            (
                format!("{}_{}", if group == "session" { "five_hour" } else { "seven_day" }, name.to_lowercase().replace(' ', "_")),
                format!("{base} · {name}"),
            )
        }
        (k, None) if !k.is_empty() => (k.to_string(), humanise(k)),
        _ => return None,
    };
    Some(Window {
        key,
        label,
        percent: percent as f32,
        resets_at: e.get("resets_at").and_then(timestamp),
    })
}

/// Answers without `limits`: one field per window.
fn legacy_windows(obj: &serde_json::Map<String, Value>) -> Vec<Window> {
    let mut windows = Vec::new();
    for (key, val) in obj {
        if !(key.starts_with("five_hour") || key.starts_with("seven_day")) {
            continue;
        }
        let Some(percent) = val.get("utilization").and_then(Value::as_f64) else {
            continue;
        };
        windows.push(Window {
            key: key.clone(),
            label: label_for(key),
            percent: percent as f32,
            resets_at: val.get("resets_at").and_then(timestamp),
        });
    }
    windows
}

fn humanise(s: &str) -> String {
    let name = s.replace('_', " ");
    match name.get(0..1) {
        Some(first) => first.to_uppercase() + &name[1..],
        None => name,
    }
}

/// The monthly spend beyond the plan, when it is turned on.
fn extra_usage(val: &Value) -> Option<Window> {
    if val.get("is_enabled").and_then(Value::as_bool) != Some(true) {
        return None;
    }
    let percent = match val.get("utilization").and_then(Value::as_f64) {
        Some(p) => p,
        None => {
            let used = val.get("used_credits").and_then(Value::as_f64)?;
            let limit = val.get("monthly_limit").and_then(Value::as_f64)?;
            if limit <= 0.0 {
                return None;
            }
            used / limit * 100.0
        }
    };
    Some(Window {
        key: "extra_usage".into(),
        label: "Month (extra usage)".into(),
        percent: percent as f32,
        resets_at: val.get("resets_at").and_then(timestamp),
    })
}

fn label_for(key: &str) -> String {
    match key {
        "five_hour" => "Session".into(),
        "seven_day" => "Week".into(),
        _ => {
            let rest = key
                .trim_start_matches("seven_day")
                .trim_start_matches("five_hour")
                .trim_matches('_');
            let name = humanise(rest);
            let base = if key.starts_with("five_hour") { "Session" } else { "Week" };
            if name.is_empty() {
                base.into()
            } else {
                format!("{base} · {name}")
            }
        }
    }
}

fn order(key: &str) -> u8 {
    match key {
        "five_hour" => 0,
        "seven_day" => 1,
        "extra_usage" => 3,
        _ => 2,
    }
}

/// claude.ai has sent both ISO 8601 text and Unix seconds here.
fn timestamp(v: &Value) -> Option<DateTime<Local>> {
    if let Some(s) = v.as_str() {
        if s.trim().is_empty() {
            return None;
        }
        return DateTime::parse_from_rfc3339(s)
            .ok()
            .map(|d| d.with_timezone(&Local));
    }
    let n = v.as_f64()?;
    // Milliseconds when the number is too big to be seconds.
    let secs = if n > 1e11 { n / 1000.0 } else { n };
    Utc.timestamp_opt(secs as i64, 0)
        .single()
        .map(|d| d.with_timezone(&Local))
}

// ------------------------------------------------------------ cookies

/// The claude.ai cookies this app needs, decrypted.
enum CookieError {
    Locked,
    Other(String),
}

fn session_cookies(data_dir: &Path) -> Result<HashMap<String, String>, CookieError> {
    let db = data_dir.join("Network").join("Cookies");
    if !db.exists() {
        return Ok(HashMap::new());
    }
    // A copy is read, so this app never holds Claude's own file open. The
    // copy lives only for the moment it takes to read two cookies.
    let tmp = std::env::temp_dir().join(format!(
        "claudeswitcher-cookies-{}-{}.db",
        std::process::id(),
        crate::model::new_id()
    ));
    if let Err(e) = std::fs::copy(&db, &tmp) {
        let _ = std::fs::remove_file(&tmp);
        // 32 and 33: the file is in use by another program (Windows).
        return Err(match e.raw_os_error() {
            Some(32) | Some(33) => CookieError::Locked,
            _ => CookieError::Other(format!("cookie store unreadable: {e}")),
        });
    }
    let result = rusqlite::Connection::open_with_flags(&tmp, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("cookie store unreadable: {e}"))
        .and_then(|c| read_cookies(&c, data_dir))
        .map_err(CookieError::Other);
    let _ = std::fs::remove_file(&tmp);
    result
}

fn read_cookies(
    conn: &rusqlite::Connection,
    data_dir: &Path,
) -> Result<HashMap<String, String>, String> {
    // From version 24 on, Chromium puts a 32-byte hash of the site in front
    // of each decrypted value.
    let version: i64 = conn
        .query_row("SELECT value FROM meta WHERE key = 'version'", [], |r| {
            r.get::<_, String>(0)
        })
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut stmt = conn
        .prepare(
            "SELECT name, value, encrypted_value FROM cookies \
             WHERE host_key IN ('.claude.ai', 'claude.ai') \
             AND name IN ('sessionKey', 'lastActiveOrg')",
        )
        .map_err(|e| format!("cookie store unreadable: {e}"))?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Vec<u8>>(2)?,
            ))
        })
        .map_err(|e| format!("cookie store unreadable: {e}"))?;
    let mut key: Option<Vec<u8>> = None;
    let mut out = HashMap::new();
    for row in rows.flatten() {
        let (name, plain, enc) = row;
        let value = if !plain.is_empty() || enc.is_empty() {
            plain
        } else {
            if key.is_none() {
                key = Some(os_key(data_dir)?);
            }
            let mut bytes = decrypt(key.as_deref().unwrap_or_default(), &enc)?;
            if version >= 24 && bytes.len() >= 32 {
                bytes.drain(..32);
            }
            String::from_utf8(bytes).map_err(|_| "cookie is not text".to_string())?
        };
        if !value.is_empty() {
            out.insert(name, value);
        }
    }
    Ok(out)
}

/// Windows: the key in `Local State`, protected with the person's Windows
/// account (DPAPI). Only the same account can unlock it.
#[cfg(windows)]
fn os_key(data_dir: &Path) -> Result<Vec<u8>, String> {
    use base64::Engine;
    let text = std::fs::read_to_string(data_dir.join("Local State"))
        .map_err(|e| format!("Local State unreadable: {e}"))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("Local State: {e}"))?;
    let b64 = v
        .pointer("/os_crypt/encrypted_key")
        .and_then(Value::as_str)
        .ok_or("no cookie key in Local State")?;
    let raw = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| format!("cookie key: {e}"))?;
    let blob = raw.strip_prefix(b"DPAPI").ok_or("cookie key is not DPAPI")?;
    dpapi_unprotect(blob)
}

/// Windows: a running Claude keeps its cookie store shut, so a sign-in
/// read once is kept for the next start, locked with DPAPI to the person's
/// Windows account, the same protection Claude gives its own cookies.
#[cfg(windows)]
fn sign_ins_path() -> PathBuf {
    crate::model::store_dir().join("usage-sign-ins.bin")
}

#[cfg(windows)]
pub fn load_sign_ins() -> HashMap<String, SignIn> {
    std::fs::read(sign_ins_path())
        .ok()
        .and_then(|blob| dpapi_unprotect(&blob).ok())
        .and_then(|json| serde_json::from_slice(&json).ok())
        .unwrap_or_default()
}

#[cfg(windows)]
pub fn save_sign_ins(map: &HashMap<String, SignIn>) {
    let path = sign_ins_path();
    if map.is_empty() {
        let _ = std::fs::remove_file(path);
        return;
    }
    let Ok(json) = serde_json::to_vec(map) else {
        return;
    };
    if let Ok(blob) = dpapi_protect(&json) {
        let _ = std::fs::create_dir_all(crate::model::store_dir());
        let _ = std::fs::write(path, blob);
    }
}

/// macOS reads the cookie store at any time, so nothing is kept on disk.
#[cfg(not(windows))]
pub fn load_sign_ins() -> HashMap<String, SignIn> {
    HashMap::new()
}

#[cfg(not(windows))]
pub fn save_sign_ins(_map: &HashMap<String, SignIn>) {}

#[cfg(windows)]
fn dpapi_protect(data: &[u8]) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CryptProtectData, CRYPT_INTEGER_BLOB};
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    // SAFETY: as in `dpapi_unprotect`.
    unsafe {
        let ok = CryptProtectData(
            &input,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            &mut output,
        );
        if ok == 0 || output.pbData.is_null() {
            return Err("Windows would not lock the data".into());
        }
        let blob = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData as _);
        Ok(blob)
    }
}

#[cfg(windows)]
fn dpapi_unprotect(blob: &[u8]) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CryptUnprotectData, CRYPT_INTEGER_BLOB};
    let input = CRYPT_INTEGER_BLOB {
        cbData: blob.len() as u32,
        pbData: blob.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    // SAFETY: both blobs are valid for the call; the output buffer is
    // allocated by Windows and freed with LocalFree once copied.
    unsafe {
        let ok = CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            &mut output,
        );
        if ok == 0 || output.pbData.is_null() {
            return Err("Windows would not unlock the cookie key".into());
        }
        let key = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData as _);
        Ok(key)
    }
}

/// Windows: AES-256-GCM, `v10` + 12-byte nonce + ciphertext and tag.
#[cfg(windows)]
fn decrypt(key: &[u8], enc: &[u8]) -> Result<Vec<u8>, String> {
    use aes_gcm::aead::Aead;
    use aes_gcm::{Aes256Gcm, KeyInit};
    let body = enc
        .strip_prefix(b"v10")
        .or_else(|| enc.strip_prefix(b"v11"))
        .ok_or("cookie uses an unknown encryption")?;
    if body.len() < 12 + 16 {
        return Err("cookie too short".into());
    }
    let (nonce, data) = body.split_at(12);
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| "cookie key has the wrong size")?;
    let nonce = aes_gcm::aead::Nonce::<Aes256Gcm>::try_from(nonce)
        .map_err(|_| "cookie nonce has the wrong size")?;
    cipher
        .decrypt(&nonce, data)
        .map_err(|_| "cookie could not be decrypted".into())
}

/// macOS: the password Claude keeps in the login Keychain. macOS asks the
/// person once whether ClaudeSwitcher may read it. Asked once per run.
#[cfg(target_os = "macos")]
fn os_key(_data_dir: &Path) -> Result<Vec<u8>, String> {
    use std::sync::OnceLock;
    static KEY: OnceLock<Result<Vec<u8>, String>> = OnceLock::new();
    KEY.get_or_init(|| {
        let out = std::process::Command::new("/usr/bin/security")
            .args(["find-generic-password", "-w", "-s", "Claude Safe Storage"])
            .output()
            .map_err(|e| format!("Keychain: {e}"))?;
        if !out.status.success() {
            return Err("the Keychain did not give the cookie key".into());
        }
        let password = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let mut key = [0u8; 16];
        pbkdf2::pbkdf2_hmac::<sha1::Sha1>(password.as_bytes(), b"saltysalt", 1003, &mut key);
        Ok(key.to_vec())
    })
    .clone()
}

/// macOS: AES-128-CBC with a fixed IV of spaces, `v10` + ciphertext.
#[cfg(target_os = "macos")]
fn decrypt(key: &[u8], enc: &[u8]) -> Result<Vec<u8>, String> {
    use cbc::cipher::block_padding::Pkcs7;
    use cbc::cipher::{BlockModeDecrypt, KeyIvInit};
    let body = enc
        .strip_prefix(b"v10")
        .ok_or("cookie uses an unknown encryption")?;
    let mut buf = body.to_vec();
    let dec = cbc::Decryptor::<aes::Aes128>::new_from_slices(key, &[b' '; 16])
        .map_err(|_| "cookie key has the wrong size")?;
    let plain = dec
        .decrypt_padded::<Pkcs7>(&mut buf)
        .map_err(|_| "cookie could not be decrypted")?;
    Ok(plain.to_vec())
}

/// Linux keeps the key in the desktop's secret store; not supported here.
#[cfg(not(any(windows, target_os = "macos")))]
fn os_key(_data_dir: &Path) -> Result<Vec<u8>, String> {
    Err("usage is shown on Windows and macOS only".into())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn decrypt(_key: &[u8], _enc: &[u8]) -> Result<Vec<u8>, String> {
    Err("usage is shown on Windows and macOS only".into())
}

// ------------------------------------------------------------ warnings

impl Usage {
    /// How close a window is to its end: 0 fine, 1 past claude.ai's
    /// warning, 2 past its critical mark, 3 used up.
    pub fn level(&self, percent: f32) -> u8 {
        if percent >= 100.0 {
            3
        } else if percent >= self.critical {
            2
        } else if percent >= self.warning {
            1
        } else {
            0
        }
    }
}

/// Show a system notification, off the drawing thread.
pub fn notify(title: String, body: String) {
    std::thread::spawn(move || show_notification(&title, &body));
}

/// The identity Windows shows on this app's notifications.
#[cfg(windows)]
pub const APP_ID: &str = "jpcsousa12.ClaudeSwitcher";

/// Tell Windows, for this user only, the name and picture that go with
/// [`APP_ID`]. Without it the notifications are labelled "Windows
/// PowerShell". Writes `HKCU\Software\Classes\AppUserModelId\<APP_ID>` and
/// the logo beside the profiles file; both are rewritten at every start.
#[cfg(windows)]
pub fn register_notifications() {
    let icon = crate::model::store_dir().join("notification-icon.png");
    if let Some(rgba) = crate::theme::logo_rgba(128) {
        let _ = std::fs::create_dir_all(crate::model::store_dir());
        let _ = image::save_buffer(&icon, &rgba, 128, 128, image::ExtendedColorType::Rgba8);
    }
    let key = format!(r"HKCU\Software\Classes\AppUserModelId\{APP_ID}");
    let mut values = vec![("DisplayName", crate::APP_TITLE.to_string())];
    if icon.exists() {
        values.push(("IconUri", icon.display().to_string()));
    }
    for (name, data) in values {
        let _ = crate::launcher::quiet(&mut std::process::Command::new("reg"))
            .args(["add", &key, "/v", name, "/t", "REG_SZ", "/d", &data, "/f"])
            .output();
    }
}

#[cfg(not(windows))]
pub fn register_notifications() {}

#[cfg(windows)]
fn show_notification(title: &str, body: &str) {
    let _ = notify_rust::Notification::new()
        .summary(title)
        .body(body)
        .app_id(APP_ID)
        .show();
}

/// macOS: through AppleScript, which every Mac has. The text travels as
/// arguments, so nothing in it is read as script.
#[cfg(target_os = "macos")]
fn show_notification(title: &str, body: &str) {
    let _ = std::process::Command::new("/usr/bin/osascript")
        .args([
            "-e",
            "on run argv",
            "-e",
            "display notification (item 2 of argv) with title (item 1 of argv)",
            "-e",
            "end run",
            title,
            body,
        ])
        .output();
}

#[cfg(not(any(windows, target_os = "macos")))]
fn show_notification(_title: &str, _body: &str) {}

/// Made-up numbers for screenshots.
pub fn demo(now: DateTime<Local>, session: f32, week: f32, fable: Option<f32>) -> Usage {
    let mut u = demo_two(now, session, week);
    if let Some(f) = fable {
        u.windows.push(Window {
            key: "seven_day_fable".into(),
            label: "Week · Fable".into(),
            percent: f,
            resets_at: Some(now + chrono::TimeDelta::hours(77)),
        });
    }
    u
}

fn demo_two(now: DateTime<Local>, session: f32, week: f32) -> Usage {
    Usage {
        windows: vec![
            Window {
                key: "five_hour".into(),
                label: "Session".into(),
                percent: session,
                resets_at: Some(now + chrono::TimeDelta::minutes(134)),
            },
            Window {
                key: "seven_day".into(),
                label: "Week".into(),
                percent: week,
                resets_at: Some(now + chrono::TimeDelta::hours(77)),
            },
        ],
        warning: 75.0,
        critical: 90.0,
        fetched: now,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answer_is_parsed() {
        let body = r#"{
            "five_hour": {"utilization": 42.0, "resets_at": "2026-12-11T15:20:00.123456+00:00"},
            "seven_day": {"utilization": 12, "resets_at": "2026-12-14T09:00:00Z"},
            "seven_day_opus": {"utilization": 3.5, "resets_at": null},
            "seven_day_oauth_apps": null,
            "extra_usage": {"is_enabled": true, "monthly_limit": 5000, "used_credits": 1250, "utilization": null},
            "something_new": {"utilization": 9}
        }"#;
        let u = parse(body, Local::now()).unwrap();
        let keys: Vec<&str> = u.windows.iter().map(|w| w.key.as_str()).collect();
        assert_eq!(keys, ["five_hour", "seven_day", "seven_day_opus", "extra_usage"]);
        assert_eq!(u.get("five_hour").unwrap().percent, 42.0);
        assert!(u.get("five_hour").unwrap().resets_at.is_some());
        assert!(u.get("seven_day_opus").unwrap().resets_at.is_none());
        assert_eq!(u.get("seven_day_opus").unwrap().label, "Week · Opus");
        assert_eq!(u.get("extra_usage").unwrap().percent, 25.0);
    }

    #[test]
    fn limits_list_names_the_fable_limit() {
        let body = r#"{
            "five_hour": {"utilization": 13.0, "resets_at": "2026-12-11T12:40:00Z"},
            "seven_day_opus": null,
            "extra_usage": {"is_enabled": false},
            "limits": [
                {"kind": "session", "group": "session", "percent": 13, "percent_precise": 12.5, "resets_at": "2026-12-11T12:40:00.659940+00:00", "scope": null},
                {"kind": "weekly_all", "group": "weekly", "percent": 17, "resets_at": "2026-12-16T08:00:00Z", "scope": null},
                {"kind": "weekly_scoped", "group": "weekly", "percent": 7, "resets_at": "2026-12-16T07:59:59Z",
                 "scope": {"model": {"id": null, "display_name": "Fable"}, "surface": null}}
            ],
            "meter": {"show_from": 70.0, "warning": 75.0, "critical": 90.0}
        }"#;
        let u = parse(body, Local::now()).unwrap();
        let labels: Vec<&str> = u.windows.iter().map(|w| w.label.as_str()).collect();
        assert_eq!(labels, ["Session", "Week", "Week · Fable"]);
        assert_eq!(u.get("five_hour").unwrap().percent, 12.5);
        assert_eq!(u.get("seven_day_fable").unwrap().percent, 7.0);
        assert_eq!((u.warning, u.critical), (75.0, 90.0));
    }

    #[test]
    fn empty_or_odd_answers_fail() {
        assert!(parse("{}", Local::now()).is_err());
        assert!(parse("<html>", Local::now()).is_err());
        assert!(parse(r#"{"five_hour": null}"#, Local::now()).is_err());
    }

    #[test]
    fn timestamps_in_both_forms() {
        let a = timestamp(&Value::from("2026-12-11T15:20:00Z")).unwrap();
        let b = timestamp(&Value::from(1_797_002_400.0)).unwrap();
        let c = timestamp(&Value::from(1_797_002_400_000.0)).unwrap();
        assert_eq!(a, b);
        assert_eq!(b, c);
        assert!(timestamp(&Value::from("")).is_none());
    }

    #[test]
    fn reset_text_reads_well() {
        let now = Local.with_ymd_and_hms(2026, 12, 11, 13, 6, 0).unwrap();
        let w = |mins| Window {
            key: "five_hour".into(),
            label: "Session".into(),
            percent: 10.0,
            resets_at: Some(now + chrono::TimeDelta::minutes(mins)),
        };
        assert_eq!(w(134).reset_text(now), "resets 15:20 (2 h 14 min)");
        assert_eq!(w(12).reset_text(now), "resets 13:18 (12 min)");
        assert!(w(3 * 1440).reset_text(now).starts_with("resets Mon "));
    }

    #[test]
    fn levels() {
        let u = demo(Local::now(), 0.0, 0.0, None);
        assert_eq!(u.level(10.0), 0);
        assert_eq!(u.level(75.0), 1);
        assert_eq!(u.level(90.0), 2);
        assert_eq!(u.level(100.0), 3);
    }

    #[test]
    fn only_safe_org_ids() {
        assert!(valid_uuid("3de543c1-9978-4537-b36a-8a01b7c53d11"));
        assert!(!valid_uuid("../x"));
        assert!(!valid_uuid(""));
    }

    /// Reads the real usage of every profile on this computer and prints
    /// only the percentages. `cargo test real_usage -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_usage() {
        let store = crate::model::load_store();
        for p in &store.profiles {
            if let Found::SignIn(s) = sign_in(&p.user_data_dir()) {
                if let Ok(body) = fetch_body(&s.org, &s.session) {
                    println!("{} raw: {body}", p.name);
                }
            }
            match read(&p.user_data_dir(), None).1 {
                Reading::Usage(u) => {
                    for w in &u.windows {
                        println!(
                            "{}: {} {:.0}% {}",
                            p.name,
                            w.label,
                            w.percent,
                            w.reset_text(Local::now())
                        );
                    }
                }
                other => println!("{}: {:?}", p.name, other),
            }
        }
    }
}

#[cfg(test)]
mod notify_tests {
    /// Shows one real notification. `cargo test real_notification -- --ignored`
    #[test]
    #[ignore]
    fn real_notification() {
        super::register_notifications();
        #[cfg(windows)]
        notify_rust::Notification::new()
            .app_id(super::APP_ID)
            .summary("ClaudeSwitcher")
            .body("Test: usage notifications work.")
            .show()
            .expect("Windows refused the notification");
        #[cfg(not(windows))]
        super::show_notification("ClaudeSwitcher", "Test: usage notifications work.");
    }
}

#[cfg(all(test, windows))]
mod dpapi_tests {
    #[test]
    fn dpapi_round_trip() {
        let data = br#"{"a":{"org":"x","session":"y"}}"#;
        let blob = super::dpapi_protect(data).unwrap();
        assert_ne!(&blob[..], &data[..]);
        assert_eq!(super::dpapi_unprotect(&blob).unwrap(), data);
    }
}
