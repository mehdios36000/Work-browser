use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
pub struct BitwardenState {
    pub session: Arc<Mutex<Option<String>>>,
    pub last_access_ms: Arc<AtomicU64>,
}

impl BitwardenState {
    pub fn touch(&self) {
        self.last_access_ms
            .store(crate::tabs::now_ms(), Ordering::Relaxed);
    }

    /// Clears the in-memory CLI session if unlocked and idle longer than `max_idle_ms`.
    /// Returns `true` if a session was cleared.
    pub fn auto_lock_if_idle(&self, now_ms: u64, max_idle_ms: u64) -> bool {
        let last = self.last_access_ms.load(Ordering::Relaxed);
        if last == 0 || now_ms.saturating_sub(last) < max_idle_ms {
            return false;
        }
        let mut g = crate::sync_util::lock_or_recover(&self.session);
        if g.is_some() {
            *g = None;
            let _ = run_bw(&["lock"], None, &[]);
            true
        } else {
            false
        }
    }
}

const KEYCHAIN_SERVICE: &str = "com.mework.workbrowser.bitwarden";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BwStatus {
    pub cli_installed: bool,
    pub cli_path: Option<String>,
    pub status: String, // "missing" | "unauthenticated" | "locked" | "unlocked"
    pub user_email: Option<String>,
    pub server_url: Option<String>,
    pub touch_id_available: bool,
    pub touch_id_saved: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BwLoginItem {
    pub id: String,
    pub name: String,
    pub username: String,
    pub has_password: bool,
    pub has_totp: bool,
    pub uris: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct RawBwStatus {
    #[serde(default)]
    status: String,
    #[serde(rename = "userEmail")]
    user_email: Option<String>,
    #[serde(rename = "serverUrl")]
    server_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawBwUri {
    uri: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawBwLogin {
    username: Option<String>,
    password: Option<String>,
    totp: Option<String>,
    #[serde(default)]
    uris: Vec<RawBwUri>,
}

#[derive(Debug, Deserialize)]
struct RawBwItem {
    id: String,
    #[serde(rename = "type")]
    item_type: u8,
    #[serde(default)]
    name: String,
    login: Option<RawBwLogin>,
}

/// Locates the Bitwarden CLI (`bw`) binary, checking common macOS Homebrew & user paths
/// because bundled `.app` processes do not inherit shell PATH.
pub fn find_bw_binary() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = vec![
        PathBuf::from("/opt/homebrew/bin/bw"),
        PathBuf::from("/usr/local/bin/bw"),
        PathBuf::from("/opt/local/bin/bw"),
    ];

    if let Ok(home) = std::env::var("HOME") {
        let h = PathBuf::from(home);
        candidates.push(h.join(".local/bin/bw"));
        candidates.push(h.join(".npm-global/bin/bw"));
        candidates.push(h.join(".volta/bin/bw"));
        candidates.push(h.join(".asdf/shims/bw"));
    }

    for path in candidates {
        if path.is_file() {
            return Some(path);
        }
    }

    if let Ok(path_env) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_env) {
            let candidate = dir.join("bw");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

fn run_bw(
    args: &[&str],
    session: Option<&str>,
    extra_env: &[(&str, &str)],
) -> Result<String, String> {
    let bin = find_bw_binary().ok_or_else(|| {
        "Bitwarden CLI (bw) not found. Install it with: brew install bitwarden-cli".to_string()
    })?;

    let mut cmd = Command::new(&bin);
    cmd.args(args);
    cmd.env("BITWARDENCLI_APPDATA_DIR", bw_appdata_hint());
    if let Some(tok) = session {
        if !tok.is_empty() {
            cmd.env("BW_SESSION", tok);
        }
    }
    for (k, v) in extra_env {
        cmd.env(k, v);
    }

    // Ensure node / homebrew helpers are discoverable if bw is a wrapper script
    if let Ok(current_path) = std::env::var("PATH") {
        cmd.env(
            "PATH",
            format!("/opt/homebrew/bin:/usr/local/bin:{current_path}"),
        );
    } else {
        cmd.env("PATH", "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin");
    }

    let output = cmd
        .output()
        .map_err(|e| format!("Failed to execute Bitwarden CLI: {e}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

    if output.status.success() {
        Ok(stdout)
    } else {
        let msg = if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            format!("Bitwarden CLI exited with status {}", output.status)
        };
        Err(msg)
    }
}

fn bw_appdata_hint() -> String {
    if let Ok(existing) = std::env::var("BITWARDENCLI_APPDATA_DIR") {
        if !existing.is_empty() {
            return existing;
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        return format!("{home}/Library/Application Support/Bitwarden CLI");
    }
    String::new()
}

pub fn get_status(bw_state: &BitwardenState) -> BwStatus {
    let touch_id_available = is_touch_id_available();
    let touch_id_saved = has_touch_id_session();
    let Some(bin) = find_bw_binary() else {
        return BwStatus {
            cli_installed: false,
            cli_path: None,
            status: "missing".to_string(),
            user_email: None,
            server_url: None,
            touch_id_available,
            touch_id_saved,
        };
    };

    let session = crate::sync_util::lock_or_recover(&bw_state.session).clone();
    match run_bw(&["status"], session.as_deref(), &[]) {
        Ok(raw) => {
            if let Ok(parsed) = serde_json::from_str::<RawBwStatus>(&raw) {
                BwStatus {
                    cli_installed: true,
                    cli_path: Some(bin.to_string_lossy().to_string()),
                    status: if parsed.status.is_empty() {
                        "locked".to_string()
                    } else {
                        parsed.status
                    },
                    user_email: parsed.user_email,
                    server_url: parsed.server_url,
                    touch_id_available,
                    touch_id_saved,
                }
            } else {
                BwStatus {
                    cli_installed: true,
                    cli_path: Some(bin.to_string_lossy().to_string()),
                    status: "locked".to_string(),
                    user_email: None,
                    server_url: None,
                    touch_id_available,
                    touch_id_saved,
                }
            }
        }
        Err(_) => BwStatus {
            cli_installed: true,
            cli_path: Some(bin.to_string_lossy().to_string()),
            status: "unauthenticated".to_string(),
            user_email: None,
            server_url: None,
            touch_id_available,
            touch_id_saved,
        },
    }
}

// ─── Native macOS Touch ID (LAContext) + macOS Keychain Session Bridge ───

pub fn is_touch_id_available() -> bool {
    #[cfg(target_os = "macos")]
    unsafe {
        use objc2::runtime::{AnyClass, AnyObject, Bool};
        use objc2::{class, msg_send};

        let cls: &AnyClass = class!(LAContext);
        let ctx: *mut AnyObject = msg_send![cls, new];
        if ctx.is_null() {
            return false;
        }
        // LAPolicyDeviceOwnerAuthentication = 2 (Touch ID + Mac passcode fallback)
        let policy: isize = 2;
        let can: Bool = msg_send![ctx, canEvaluatePolicy: policy, error: std::ptr::null_mut::<*mut AnyObject>()];
        let _: () = msg_send![ctx, release];
        can.as_bool()
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

#[cfg(target_os = "macos")]
fn prompt_macos_touch_id(reason: &str) -> Result<(), String> {
    use block2::RcBlock;
    use objc2::runtime::{AnyClass, AnyObject, Bool};
    use objc2::{class, msg_send};
    use objc2_foundation::NSString;
    use std::sync::mpsc;

    let (tx, rx) = mpsc::sync_channel::<Result<(), String>>(1);
    let tx_clone = tx.clone();

    unsafe {
        let cls: &AnyClass = class!(LAContext);
        let ctx: *mut AnyObject = msg_send![cls, new];
        if ctx.is_null() {
            return Err("Touch ID / LocalAuthentication unavailable on this Mac.".to_string());
        }
        let policy: isize = 2; // LAPolicyDeviceOwnerAuthentication
        let can: Bool =
            msg_send![ctx, canEvaluatePolicy: policy, error: std::ptr::null_mut::<*mut AnyObject>()];
        if !can.as_bool() {
            let _: () = msg_send![ctx, release];
            return Err("Touch ID / device authentication is not configured on this Mac.".to_string());
        }

        let ns_reason = NSString::from_str(reason);
        let block = RcBlock::new(move |success: Bool, _err: *mut AnyObject| {
            let res = if success.as_bool() {
                Ok(())
            } else {
                Err("Touch ID authentication was cancelled or failed.".to_string())
            };
            let _ = tx_clone.send(res);
        });

        let _: () = msg_send![
            ctx,
            evaluatePolicy: policy,
            localizedReason: &*ns_reason,
            reply: &*block
        ];
        let _: () = msg_send![ctx, release];
    }

    rx.recv()
        .unwrap_or_else(|_| Err("Touch ID prompt interrupted.".to_string()))
}

#[cfg(target_os = "macos")]
mod keychain {
    use std::ffi::c_void;
    use std::ptr;

    type OSStatus = i32;
    type CFTypeRef = *const c_void;
    type CFDictionaryRef = *const c_void;
    type CFMutableDictionaryRef = *mut c_void;
    type CFStringRef = *const c_void;
    type CFDataRef = *const c_void;
    type CFAllocatorRef = *const c_void;
    type CFIndex = isize;
    type SecAccessControlRef = *mut c_void;

    const ERR_SEC_SUCCESS: OSStatus = 0;
    const ERR_SEC_MISSING_ENTITLEMENT: OSStatus = -34018;
    const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
    const K_SEC_ACCESS_CONTROL_USER_PRESENCE: usize = 1 << 0;
    const K_SEC_ATTR_ACCESSIBLE_WHEN_PASSCODE_SET_THIS_DEVICE_ONLY: u8 = 1;

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFAllocatorDefault: CFAllocatorRef;
        static kCFBooleanTrue: CFTypeRef;
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;

        fn CFDictionaryCreateMutable(
            allocator: CFAllocatorRef,
            capacity: CFIndex,
            key_callbacks: *const c_void,
            value_callbacks: *const c_void,
        ) -> CFMutableDictionaryRef;
        fn CFDictionarySetValue(
            the_dict: CFMutableDictionaryRef,
            key: CFTypeRef,
            value: CFTypeRef,
        );
        fn CFStringCreateWithBytes(
            alloc: CFAllocatorRef,
            bytes: *const u8,
            num_bytes: CFIndex,
            encoding: u32,
            is_external_representation: u8,
        ) -> CFStringRef;
        fn CFDataCreate(alloc: CFAllocatorRef, bytes: *const u8, length: CFIndex) -> CFDataRef;
        fn CFDataGetLength(the_data: CFDataRef) -> CFIndex;
        fn CFDataGetBytePtr(the_data: CFDataRef) -> *const u8;
        fn CFRelease(cf: CFTypeRef);
    }

    #[link(name = "Security", kind = "framework")]
    extern "C" {
        static kSecClass: CFStringRef;
        static kSecClassGenericPassword: CFStringRef;
        static kSecAttrService: CFStringRef;
        static kSecAttrAccount: CFStringRef;
        static kSecAttrAccessControl: CFStringRef;
        static kSecAttrAccessible: CFStringRef;
        static kSecAttrAccessibleWhenPasscodeSetThisDeviceOnly: CFTypeRef;
        static kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly: CFTypeRef;
        static kSecValueData: CFStringRef;
        static kSecReturnData: CFStringRef;
        static kSecMatchLimit: CFStringRef;
        static kSecMatchLimitOne: CFTypeRef;

        fn SecAccessControlCreateWithFlags(
            allocator: CFAllocatorRef,
            protection: CFTypeRef,
            flags: usize,
            error: *mut CFTypeRef,
        ) -> SecAccessControlRef;
        fn SecItemAdd(attributes: CFDictionaryRef, result: *mut CFTypeRef) -> OSStatus;
        fn SecItemCopyMatching(query: CFDictionaryRef, result: *mut CFTypeRef) -> OSStatus;
        fn SecItemDelete(query: CFDictionaryRef) -> OSStatus;
    }

    unsafe fn cf_string(s: &str) -> CFStringRef {
        CFStringCreateWithBytes(
            kCFAllocatorDefault,
            s.as_ptr(),
            s.len() as CFIndex,
            K_CF_STRING_ENCODING_UTF8,
            0,
        )
    }

    unsafe fn new_dict() -> CFMutableDictionaryRef {
        CFDictionaryCreateMutable(
            kCFAllocatorDefault,
            0,
            &kCFTypeDictionaryKeyCallBacks,
            &kCFTypeDictionaryValueCallBacks,
        )
    }

    pub fn has_item(service: &str) -> bool {
        unsafe {
            let dict = new_dict();
            let svc = cf_string(service);
            CFDictionarySetValue(dict, kSecClass.cast(), kSecClassGenericPassword.cast());
            CFDictionarySetValue(dict, kSecAttrService.cast(), svc);
            CFDictionarySetValue(dict, kSecMatchLimit.cast(), kSecMatchLimitOne);
            let status = SecItemCopyMatching(dict.cast(), ptr::null_mut());
            CFRelease(svc);
            CFRelease(dict.cast());
            status == ERR_SEC_SUCCESS
        }
    }

    pub fn delete_item(service: &str) {
        unsafe {
            let dict = new_dict();
            let svc = cf_string(service);
            CFDictionarySetValue(dict, kSecClass.cast(), kSecClassGenericPassword.cast());
            CFDictionarySetValue(dict, kSecAttrService.cast(), svc);
            let _ = SecItemDelete(dict.cast());
            CFRelease(svc);
            CFRelease(dict.cast());
        }
    }

    pub fn save_item(service: &str, account: &str, secret: &str) -> Result<(), String> {
        let _ = K_SEC_ATTR_ACCESSIBLE_WHEN_PASSCODE_SET_THIS_DEVICE_ONLY;
        delete_item(service);
        unsafe {
            let svc = cf_string(service);
            let acc = cf_string(account);
            let data = CFDataCreate(kCFAllocatorDefault, secret.as_ptr(), secret.len() as CFIndex);

            // First try hardware-gated UserPresence ACL (requires signed/entitled app).
            let acl = SecAccessControlCreateWithFlags(
                kCFAllocatorDefault,
                kSecAttrAccessibleWhenPasscodeSetThisDeviceOnly,
                K_SEC_ACCESS_CONTROL_USER_PRESENCE,
                ptr::null_mut(),
            );
            let mut status: OSStatus = ERR_SEC_MISSING_ENTITLEMENT;
            if !acl.is_null() {
                let dict = new_dict();
                CFDictionarySetValue(dict, kSecClass.cast(), kSecClassGenericPassword.cast());
                CFDictionarySetValue(dict, kSecAttrService.cast(), svc);
                CFDictionarySetValue(dict, kSecAttrAccount.cast(), acc);
                CFDictionarySetValue(dict, kSecValueData.cast(), data);
                CFDictionarySetValue(dict, kSecAttrAccessControl.cast(), acl.cast());
                status = SecItemAdd(dict.cast(), ptr::null_mut());
                CFRelease(dict.cast());
                CFRelease(acl.cast());
            }

            // Fallback for unsigned/ad-hoc local builds: still in-process (never in argv).
            if status == ERR_SEC_MISSING_ENTITLEMENT {
                let dict = new_dict();
                CFDictionarySetValue(dict, kSecClass.cast(), kSecClassGenericPassword.cast());
                CFDictionarySetValue(dict, kSecAttrService.cast(), svc);
                CFDictionarySetValue(dict, kSecAttrAccount.cast(), acc);
                CFDictionarySetValue(dict, kSecValueData.cast(), data);
                CFDictionarySetValue(
                    dict,
                    kSecAttrAccessible.cast(),
                    kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
                );
                status = SecItemAdd(dict.cast(), ptr::null_mut());
                CFRelease(dict.cast());
            }

            CFRelease(data);
            CFRelease(acc);
            CFRelease(svc);

            if status == ERR_SEC_SUCCESS {
                Ok(())
            } else {
                Err(format!("Keychain error (OSStatus {status})"))
            }
        }
    }

    pub fn read_item(service: &str) -> Result<String, String> {
        unsafe {
            let dict = new_dict();
            let svc = cf_string(service);
            CFDictionarySetValue(dict, kSecClass.cast(), kSecClassGenericPassword.cast());
            CFDictionarySetValue(dict, kSecAttrService.cast(), svc);
            CFDictionarySetValue(dict, kSecReturnData.cast(), kCFBooleanTrue);
            CFDictionarySetValue(dict, kSecMatchLimit.cast(), kSecMatchLimitOne);

            let mut result: CFTypeRef = ptr::null();
            let status = SecItemCopyMatching(dict.cast(), &mut result);
            CFRelease(svc);
            CFRelease(dict.cast());

            if status != ERR_SEC_SUCCESS || result.is_null() {
                return Err(format!(
                    "Could not retrieve saved Bitwarden session from macOS Keychain (OSStatus {status})."
                ));
            }
            let len = CFDataGetLength(result);
            let ptr = CFDataGetBytePtr(result);
            let bytes = if len > 0 && !ptr.is_null() {
                std::slice::from_raw_parts(ptr, len as usize).to_vec()
            } else {
                Vec::new()
            };
            CFRelease(result);
            String::from_utf8(bytes)
                .map_err(|_| "Saved Keychain session is not valid UTF-8.".to_string())
        }
    }
}

pub fn has_touch_id_session() -> bool {
    #[cfg(target_os = "macos")]
    {
        keychain::has_item(KEYCHAIN_SERVICE)
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

pub fn save_session_for_touch_id(bw_state: &BitwardenState) -> Result<BwStatus, String> {
    let session = crate::sync_util::lock_or_recover(&bw_state.session).clone();
    let Some(tok) = session.filter(|s| !s.is_empty()) else {
        return Err("Unlock Bitwarden with your master password first to enable Touch ID.".to_string());
    };
    let status = get_status(bw_state);
    let account = status
        .user_email
        .clone()
        .unwrap_or_else(|| "work-browser".to_string());

    #[cfg(target_os = "macos")]
    {
        keychain::save_item(KEYCHAIN_SERVICE, &account, &tok)?;
        bw_state.touch();
        Ok(get_status(bw_state))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (tok, account);
        Err("Touch ID Keychain unlock is only available on macOS.".to_string())
    }
}

pub fn clear_touch_id_session(bw_state: &BitwardenState) -> Result<BwStatus, String> {
    #[cfg(target_os = "macos")]
    {
        keychain::delete_item(KEYCHAIN_SERVICE);
    }
    Ok(get_status(bw_state))
}

pub fn unlock_with_touch_id(bw_state: &BitwardenState) -> Result<BwStatus, String> {
    #[cfg(not(target_os = "macos"))]
    {
        let _ = bw_state;
        return Err("Touch ID unlock is only available on macOS.".to_string());
    }
    #[cfg(target_os = "macos")]
    {
        if !has_touch_id_session() {
            return Err("No Touch ID session saved yet. Unlock once with your master password and click 'Enable Touch ID'.".to_string());
        }
        prompt_macos_touch_id("Unlock your Bitwarden vault in Work Browser")?;

        let session_key = keychain::read_item(KEYCHAIN_SERVICE)?.trim().to_string();
        if session_key.is_empty() {
            return Err("Saved Keychain session is empty.".to_string());
        }
        {
            let mut g = crate::sync_util::lock_or_recover(&bw_state.session);
            *g = Some(session_key);
        }
        bw_state.touch();
        let st = get_status(bw_state);
        if st.status != "unlocked" {
            let mut g = crate::sync_util::lock_or_recover(&bw_state.session);
            *g = None;
            return Err(
                "Saved Bitwarden session expired. Unlock once with your master password to refresh Touch ID."
                    .to_string(),
            );
        }
        Ok(st)
    }
}

pub fn unlock_vault(bw_state: &BitwardenState, master_password: &str) -> Result<BwStatus, String> {
    if master_password.is_empty() {
        return Err("Enter your Bitwarden master password.".to_string());
    }
    let session_key = run_bw(
        &["unlock", "--raw", "--passwordenv", "WB_BW_MASTER"],
        None,
        &[("WB_BW_MASTER", master_password)],
    )?;
    if session_key.is_empty() {
        return Err("Bitwarden did not return a session key.".to_string());
    }
    {
        let mut g = crate::sync_util::lock_or_recover(&bw_state.session);
        *g = Some(session_key);
    }
    bw_state.touch();
    Ok(get_status(bw_state))
}

pub fn login_vault(
    bw_state: &BitwardenState,
    email: &str,
    master_password: &str,
    two_factor_code: Option<&str>,
    server_url: Option<&str>,
) -> Result<BwStatus, String> {
    let clean_email = email.trim();
    if clean_email.is_empty() || master_password.is_empty() {
        return Err("Email and master password are required.".to_string());
    }

    if let Some(srv) = server_url {
        let trimmed = srv.trim();
        if !trimmed.is_empty() {
            let _ = run_bw(&["config", "server", trimmed], None, &[]);
        }
    }

    let mut args: Vec<&str> = vec![
        "login",
        clean_email,
        "--raw",
        "--passwordenv",
        "WB_BW_MASTER",
    ];
    let code_owned = two_factor_code.unwrap_or("").trim().to_string();
    if !code_owned.is_empty() {
        args.push("--method");
        args.push("0");
        args.push("--code");
        args.push(&code_owned);
    }

    let session_key = run_bw(&args, None, &[("WB_BW_MASTER", master_password)])?;
    if !session_key.is_empty() {
        let mut g = crate::sync_util::lock_or_recover(&bw_state.session);
        *g = Some(session_key);
        bw_state.touch();
    }
    Ok(get_status(bw_state))
}

pub fn lock_vault(bw_state: &BitwardenState) -> BwStatus {
    {
        let mut g = crate::sync_util::lock_or_recover(&bw_state.session);
        *g = None;
    }
    let _ = run_bw(&["lock"], None, &[]);
    get_status(bw_state)
}

pub fn sync_vault(bw_state: &BitwardenState) -> Result<(), String> {
    let session = crate::sync_util::lock_or_recover(&bw_state.session).clone();
    let Some(tok) = session else {
        return Err("Vault is locked.".to_string());
    };
    let _ = run_bw(&["sync"], Some(&tok), &[])?;
    Ok(())
}

pub fn list_login_items(
    bw_state: &BitwardenState,
    url_filter: Option<&str>,
    search: Option<&str>,
) -> Result<Vec<BwLoginItem>, String> {
    let session = crate::sync_util::lock_or_recover(&bw_state.session).clone();
    let Some(tok) = session else {
        return Err("Vault is locked. Unlock Bitwarden first.".to_string());
    };

    let search_clean = search.unwrap_or("").trim();
    let url_clean = url_filter.unwrap_or("").trim();

    let raw = if !search_clean.is_empty() {
        run_bw(&["list", "items", "--search", search_clean], Some(&tok), &[])?
    } else if url_clean.starts_with("http://") || url_clean.starts_with("https://") {
        run_bw(&["list", "items", "--url", url_clean], Some(&tok), &[])?
    } else {
        run_bw(&["list", "items"], Some(&tok), &[])?
    };

    let parsed: Vec<RawBwItem> =
        serde_json::from_str(&raw).map_err(|e| format!("Failed to parse Bitwarden items: {e}"))?;

    let items = parsed
        .into_iter()
        .filter(|it| it.item_type == 1)
        .take(40)
        .map(|it| {
            let login = it.login;
            let username = login
                .as_ref()
                .and_then(|l| l.username.clone())
                .unwrap_or_default();
            let has_password = login
                .as_ref()
                .and_then(|l| l.password.as_ref())
                .is_some_and(|p| !p.is_empty());
            let has_totp = login
                .as_ref()
                .and_then(|l| l.totp.as_ref())
                .is_some_and(|t| !t.is_empty());
            let uris = login
                .map(|l| l.uris.into_iter().filter_map(|u| u.uri).collect())
                .unwrap_or_default();
            BwLoginItem {
                id: it.id,
                name: it.name,
                username,
                has_password,
                has_totp,
                uris,
            }
        })
        .collect();

    Ok(items)
}

pub fn fetch_credentials(
    bw_state: &BitwardenState,
    item_id: &str,
) -> Result<(String, String), String> {
    let session = crate::sync_util::lock_or_recover(&bw_state.session).clone();
    let Some(tok) = session else {
        return Err("Vault is locked.".to_string());
    };
    let raw = run_bw(&["get", "item", item_id], Some(&tok), &[])?;
    let parsed: RawBwItem =
        serde_json::from_str(&raw).map_err(|e| format!("Failed to parse item: {e}"))?;
    let login = parsed
        .login
        .ok_or_else(|| "Selected item does not contain login credentials.".to_string())?;
    Ok((
        login.username.unwrap_or_default(),
        login.password.unwrap_or_default(),
    ))
}

pub fn copy_field_to_clipboard(
    bw_state: &BitwardenState,
    item_id: &str,
    field: &str,
) -> Result<(), String> {
    let session = crate::sync_util::lock_or_recover(&bw_state.session).clone();
    let Some(tok) = session else {
        return Err("Vault is locked.".to_string());
    };

    let value = match field {
        "username" => run_bw(&["get", "username", item_id], Some(&tok), &[])?,
        "password" => run_bw(&["get", "password", item_id], Some(&tok), &[])?,
        "totp" => run_bw(&["get", "totp", item_id], Some(&tok), &[])?,
        _ => return Err(format!("Unsupported field: {field}")),
    };
    bw_state.touch();
    let is_secret = matches!(field, "password" | "totp");
    copy_to_macos_clipboard(&value, is_secret)
}

fn copy_to_macos_clipboard(text: &str, is_secret: bool) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        use objc2::runtime::{AnyClass, AnyObject};
        use objc2::{class, msg_send};
        use objc2_foundation::NSString;

        let change_count: isize = unsafe {
            let pb_cls: &AnyClass = class!(NSPasteboard);
            let pb: *mut AnyObject = msg_send![pb_cls, generalPasteboard];
            if pb.is_null() {
                return Err("macOS pasteboard unavailable.".to_string());
            }
            let _: isize = msg_send![pb, clearContents];
            let ns_text = NSString::from_str(text);
            let ns_type_str = NSString::from_str("public.utf8-plain-text");
            let _: bool = msg_send![pb, setString: &*ns_text, forType: &*ns_type_str];

            if is_secret {
                // Mark as concealed & transient so clipboard managers skip it.
                let empty_data: *mut AnyObject = msg_send![class!(NSData), data];
                let concealed = NSString::from_str("org.nspasteboard.ConcealedType");
                let transient = NSString::from_str("org.nspasteboard.TransientType");
                let _: bool = msg_send![pb, setData: empty_data, forType: &*concealed];
                let _: bool = msg_send![pb, setData: empty_data, forType: &*transient];
            }
            msg_send![pb, changeCount]
        };

        if is_secret {
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(30));
                unsafe {
                    let pb: *mut AnyObject = msg_send![class!(NSPasteboard), generalPasteboard];
                    if !pb.is_null() {
                        let current: isize = msg_send![pb, changeCount];
                        if current == change_count {
                            let _: isize = msg_send![pb, clearContents];
                        }
                    }
                }
            });
        }
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (text, is_secret);
        Err("Clipboard copy is only supported on macOS.".to_string())
    }
}

/// Builds a self-contained JS snippet that fills visible login fields in the active tab
/// (supports single-step forms AND multi-step forms like Google Sign-In).
pub fn build_autofill_js(username: &str, password: &str) -> String {
    let user_json = serde_json::to_string(username).unwrap_or_else(|_| "\"\"".to_string());
    let pass_json = serde_json::to_string(password).unwrap_or_else(|_| "\"\"".to_string());

    format!(
        r#"(() => {{
  const USER = {user_json};
  const PASS = {pass_json};

  function isVisible(el) {{
    if (!el || el.disabled || el.readOnly) return false;
    const style = window.getComputedStyle(el);
    if (style.display === 'none' || style.visibility === 'hidden' || style.opacity === '0') return false;
    const rect = el.getBoundingClientRect();
    return rect.width > 4 && rect.height > 4;
  }}

  function setNativeValue(input, val) {{
    if (!input || !val) return;
    const proto = Object.getPrototypeOf(input);
    const desc = Object.getOwnPropertyDescriptor(proto, 'value')
      || Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value');
    if (desc && desc.set) {{
      desc.set.call(input, val);
    }} else {{
      input.value = val;
    }}
    input.dispatchEvent(new Event('input', {{ bubbles: true }}));
    input.dispatchEvent(new Event('change', {{ bubbles: true }}));
  }}

  const allInputs = Array.from(document.querySelectorAll('input')).filter(isVisible);
  const passInput = allInputs.find((i) => i.type === 'password');

  const userCandidate = (el) => {{
    const t = (el.type || 'text').toLowerCase();
    if (!['email', 'text', 'tel'].includes(t)) return false;
    const sig = [el.name, el.id, el.autocomplete, el.placeholder, el.getAttribute('aria-label')]
      .filter(Boolean).join(' ').toLowerCase();
    return t === 'email'
      || /user|email|login|account|identifier|phone/.test(sig);
  }};

  let userInput = allInputs.find(userCandidate);
  if (!userInput && passInput) {{
    const passIdx = allInputs.indexOf(passInput);
    for (let i = passIdx - 1; i >= 0; i--) {{
      const t = (allInputs[i].type || 'text').toLowerCase();
      if (['text', 'email', 'tel'].includes(t)) {{
        userInput = allInputs[i];
        break;
      }}
    }}
  }}

  if (userInput && USER) {{
    setNativeValue(userInput, USER);
  }}
  if (passInput && PASS) {{
    setNativeValue(passInput, PASS);
    passInput.focus();
  }} else if (userInput && USER) {{
    userInput.focus();
  }}
}})();"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autofill_js_escapes_special_characters() {
        let js = build_autofill_js("alice@example.com", "p\"a's\\s\nword");
        assert!(js.contains("\"alice@example.com\""));
        assert!(js.contains("p\\\"a's\\\\s\\nword"));
        assert!(js.contains("HTMLInputElement.prototype"));
    }
}
