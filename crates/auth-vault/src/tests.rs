use std::time::{SystemTime, UNIX_EPOCH};

use chaptune_core::{CookieProvider, CredentialStore, SecretCookie};

use super::*;

#[cfg(windows)]
#[test]
fn windows_credential_manager_roundtrip_uses_a_private_sentinel() {
    let suffix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let vault = KeyringVault {
        service: format!("com.chaptune.test.{}.{}", std::process::id(), suffix),
        user: "bilibili-cookie-sentinel".to_string(),
    };
    let _ = vault.clear();

    assert!(!vault.status().expect("status").stored);
    assert!(vault.cookie().expect("cookie").is_none());

    vault
        .set_cookie(SecretCookie::new("SESSDATA=test-sentinel".to_string()))
        .expect("set cookie");
    assert!(vault.status().expect("status").stored);
    let cookie = vault.cookie().expect("cookie").expect("stored cookie");
    assert_eq!(cookie.expose(), "SESSDATA=test-sentinel");
    assert!(!format!("{cookie:?}").contains("test-sentinel"));

    vault
        .set_cookie(SecretCookie::new("SESSDATA=replacement".to_string()))
        .expect("replace cookie");
    assert_eq!(
        vault
            .cookie()
            .expect("cookie")
            .expect("stored cookie")
            .expose(),
        "SESSDATA=replacement"
    );

    vault.clear().expect("clear");
    assert!(!vault.status().expect("status").stored);
    assert!(vault.cookie().expect("cookie").is_none());
}

#[test]
fn default_uses_the_application_credential_namespace() {
    let vault = KeyringVault::default();
    assert_eq!(vault.service, "com.chaptune.credentials");
    assert_eq!(vault.user, "bilibili-cookie");
}
