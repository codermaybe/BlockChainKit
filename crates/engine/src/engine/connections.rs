//! Native session binding is authoritative. No credential enters durable settings.
use super::{Engine, credential_error};
use crate::{
    domain::{
        connection::{
            BindConnectionCredentialRequest, ConnectionFamily, ConnectionProfile, ConnectionStatus,
            canonical_profile,
        },
        error::{StructuredError, invalid_request},
        plan::{PreparedEndpoint, digest_hex, prepare_endpoint},
    },
    ports::credentials::{CredentialError, CredentialMaterial},
};
use zeroize::Zeroizing;
#[derive(Clone)]
pub(super) struct SessionBinding {
    pub reference: String,
    pub fingerprint: String,
}
impl Engine {
    pub async fn connection_status(
        &self,
        profile: ConnectionProfile,
    ) -> Result<ConnectionStatus, StructuredError> {
        let profile = canonical_profile(&profile)?;
        let bindings = self.inner.connection_bindings.lock().await;
        let binding = bindings.get(&(profile.family, profile.endpoint.clone()));
        Ok(ConnectionStatus {
            revision: self
                .inner
                .connection_revision
                .load(std::sync::atomic::Ordering::SeqCst),
            profile,
            has_credential: binding.is_some(),
            fingerprint: binding.map(|value| value.fingerprint.clone()),
        })
    }
    pub async fn bind_connection_credential(
        &self,
        request: BindConnectionCredentialRequest,
    ) -> Result<ConnectionStatus, StructuredError> {
        let secret = Zeroizing::new(request.credential);
        if secret.is_empty() || secret.len() > 16 * 1024 {
            return Err(invalid_request(
                "connection credential must be 1..=16384 bytes",
            ));
        }
        let profile = canonical_profile(&request.profile)?;
        if profile.family != ConnectionFamily::Explorer
            && profile.endpoint.matches("{credential}").count() != 1
        {
            return Err(invalid_request(
                "authenticated RPC profiles need exactly one {credential} placeholder",
            ));
        }
        let encoded = url::form_urlencoded::byte_serialize(secret.as_bytes()).collect::<String>();
        if profile.endpoint.contains(secret.as_str()) || profile.endpoint.contains(&encoded) {
            return Err(invalid_request(
                "public profile conflicts with credential material",
            ));
        }
        let mut bindings = self.inner.connection_bindings.lock().await;
        let key = (profile.family, profile.endpoint.clone());
        if bindings.len() >= 128 && !bindings.contains_key(&key) {
            return Err(invalid_request(
                "connection profile session capacity reached",
            ));
        }
        let reference = self
            .inner
            .credentials
            .import(secret.to_string())
            .await
            .map_err(credential_error)?;
        let fingerprint = format!("sha256:{}", &digest_hex(&secret)[..10]);
        let previous = bindings.insert(
            key,
            SessionBinding {
                reference,
                fingerprint: fingerprint.clone(),
            },
        );
        if let Some(previous) = previous {
            match self.inner.credentials.revoke(&previous.reference).await {
                Ok(()) | Err(CredentialError::Unknown) => {}
                Err(error) => return Err(credential_error(error)),
            }
        }
        let revision = self
            .inner
            .connection_revision
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            + 1;
        Ok(ConnectionStatus {
            revision,
            profile,
            has_credential: true,
            fingerprint: Some(fingerprint),
        })
    }
    pub async fn forget_connection_credential(
        &self,
        profile: ConnectionProfile,
    ) -> Result<ConnectionStatus, StructuredError> {
        let profile = canonical_profile(&profile)?;
        let mut bindings = self.inner.connection_bindings.lock().await;
        if let Some(binding) = bindings.remove(&(profile.family, profile.endpoint.clone())) {
            match self.inner.credentials.revoke(&binding.reference).await {
                Ok(()) | Err(CredentialError::Unknown) => {}
                Err(error) => return Err(credential_error(error)),
            }
        }
        let revision = self
            .inner
            .connection_revision
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            + 1;
        Ok(ConnectionStatus {
            revision,
            profile,
            has_credential: false,
            fingerprint: None,
        })
    }
    pub(super) async fn profile_credential(
        &self,
        family: ConnectionFamily,
        endpoint: &str,
        reference: Option<&str>,
    ) -> Result<Option<CredentialMaterial>, StructuredError> {
        if let Some(reference) = reference {
            if reference.len() > 128 {
                return Err(invalid_request("credential reference exceeds limits"));
            }
            return self
                .inner
                .credentials
                .resolve(reference)
                .await
                .map(Some)
                .map_err(credential_error);
        }
        let profile = canonical_profile(&ConnectionProfile {
            family,
            endpoint: endpoint.into(),
        })?;
        let bindings = self.inner.connection_bindings.lock().await;
        match bindings.get(&(family, profile.endpoint)) {
            Some(binding) => self
                .inner
                .credentials
                .resolve(&binding.reference)
                .await
                .map(Some)
                .map_err(credential_error),
            None => Ok(None),
        }
    }
    pub(super) async fn connection_endpoint(
        &self,
        family: ConnectionFamily,
        endpoint: &str,
        reference: Option<&str>,
    ) -> Result<PreparedEndpoint, StructuredError> {
        let credential = self.profile_credential(family, endpoint, reference).await?;
        prepare_endpoint(
            endpoint,
            credential.as_ref().map(CredentialMaterial::expose),
        )
    }
}
