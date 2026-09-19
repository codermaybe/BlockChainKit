use async_trait::async_trait;
use zeroize::Zeroizing;

/// Secret-bearing value returned only to an operation-bound adapter setup.
/// It is intentionally neither serializable nor debug-printable.
pub struct CredentialMaterial(Zeroizing<String>);

impl CredentialMaterial {
    pub fn new(secret: String) -> Self {
        Self(Zeroizing::new(secret))
    }

    pub fn expose(&self) -> &str {
        self.0.as_str()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum CredentialError {
    #[error("credential must not be empty")]
    Empty,
    #[error("credential exceeds the session byte limit")]
    TooLarge,
    #[error("session credential capacity reached")]
    Capacity,
    #[error("credential reference is unknown or expired")]
    Unknown,
}

/// Consumer-owned secret seam. Engine knows only opaque references and
/// short-lived material; storage policy belongs to the injected Adapter.
#[async_trait]
pub trait CredentialVault: Send + Sync {
    async fn import(&self, credential: String) -> Result<String, CredentialError>;
    async fn resolve(&self, reference: &str) -> Result<CredentialMaterial, CredentialError>;
    async fn revoke(&self, reference: &str) -> Result<(), CredentialError>;
}
