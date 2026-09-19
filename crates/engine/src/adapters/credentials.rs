use std::collections::HashMap;

use async_trait::async_trait;
use tokio::sync::Mutex;
use zeroize::Zeroizing;

use crate::ports::credentials::{CredentialError, CredentialMaterial, CredentialVault};

/// Bounded, process-session-only credential Adapter. The UI revokes each
/// imported reference after an Operation has captured its runtime endpoint;
/// any abandoned entries are zeroized when this Adapter drops at process end.
pub struct SessionCredentialVault {
    entries: Mutex<HashMap<String, Zeroizing<String>>>,
    capacity: usize,
    max_credential_bytes: usize,
}

impl SessionCredentialVault {
    pub fn bounded(capacity: usize, max_credential_bytes: usize) -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            capacity: capacity.max(1),
            max_credential_bytes: max_credential_bytes.max(1),
        }
    }
}

#[async_trait]
impl CredentialVault for SessionCredentialVault {
    async fn import(&self, credential: String) -> Result<String, CredentialError> {
        if credential.is_empty() {
            return Err(CredentialError::Empty);
        }
        if credential.len() > self.max_credential_bytes {
            return Err(CredentialError::TooLarge);
        }
        let mut entries = self.entries.lock().await;
        if entries.len() >= self.capacity {
            return Err(CredentialError::Capacity);
        }
        let reference = uuid::Uuid::new_v4().to_string();
        entries.insert(reference.clone(), Zeroizing::new(credential));
        Ok(reference)
    }

    async fn resolve(&self, reference: &str) -> Result<CredentialMaterial, CredentialError> {
        self.entries
            .lock()
            .await
            .get(reference)
            .map(|secret| CredentialMaterial::new(secret.to_string()))
            .ok_or(CredentialError::Unknown)
    }

    async fn revoke(&self, reference: &str) -> Result<(), CredentialError> {
        self.entries
            .lock()
            .await
            .remove(reference)
            .map(|_| ())
            .ok_or(CredentialError::Unknown)
    }
}
