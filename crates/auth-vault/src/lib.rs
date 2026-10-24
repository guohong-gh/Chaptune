use chaptune_core::{
    AppError, CookieProvider, CredentialStatus, CredentialStore, ErrorCode, SecretCookie,
};

pub struct KeyringVault {
    service: String,
    user: String,
}

impl KeyringVault {
    pub fn new() -> Self {
        Self {
            service: "com.chaptune.credentials".to_string(),
            user: "bilibili-cookie".to_string(),
        }
    }

    fn entry(&self) -> Result<keyring::Entry, AppError> {
        keyring::Entry::new(&self.service, &self.user)
            .map_err(|_| AppError::new(ErrorCode::CredentialStoreError))
    }
}

impl Default for KeyringVault {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests;

impl CookieProvider for KeyringVault {
    fn cookie(&self) -> Result<Option<SecretCookie>, AppError> {
        match self.entry()?.get_password() {
            Ok(value) if !value.trim().is_empty() => Ok(Some(SecretCookie::new(value))),
            Ok(_) => Ok(None),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(AppError::new(ErrorCode::CredentialStoreError)),
        }
    }
}

impl CredentialStore for KeyringVault {
    fn status(&self) -> Result<CredentialStatus, AppError> {
        match self.entry()?.get_password() {
            Ok(value) => Ok(CredentialStatus {
                stored: !value.trim().is_empty(),
            }),
            Err(keyring::Error::NoEntry) => Ok(CredentialStatus { stored: false }),
            Err(_) => Err(AppError::new(ErrorCode::CredentialStoreError)),
        }
    }

    fn set_cookie(&self, cookie: SecretCookie) -> Result<(), AppError> {
        self.entry()?
            .set_password(cookie.expose())
            .map_err(|_| AppError::new(ErrorCode::CredentialStoreError))
    }

    fn clear(&self) -> Result<(), AppError> {
        match self.entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err(AppError::new(ErrorCode::CredentialStoreError)),
        }
    }
}
