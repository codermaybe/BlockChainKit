//! Public connection profiles are separate from process-session authentication.
use super::{
    error::{StructuredError, invalid_request},
    plan::prepare_endpoint,
};
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionFamily {
    EvmRpc,
    SolanaRpc,
    Explorer,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectionProfile {
    pub family: ConnectionFamily,
    pub endpoint: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BindConnectionCredentialRequest {
    pub profile: ConnectionProfile,
    pub credential: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionStatus {
    pub revision: u64,
    pub profile: ConnectionProfile,
    pub has_credential: bool,
    pub fingerprint: Option<String>,
}
pub fn canonical_profile(
    profile: &ConnectionProfile,
) -> Result<ConnectionProfile, StructuredError> {
    let endpoint = match profile.family {
        ConnectionFamily::Explorer => {
            if profile.endpoint.is_empty() || profile.endpoint.len() > 8192 {
                return Err(invalid_request("Explorer base URL exceeds limits"));
            }
            let mut url = url::Url::parse(&profile.endpoint).map_err(|_| {
                invalid_request("Explorer base must be an absolute public HTTP URL")
            })?;
            if !matches!(url.scheme(), "http" | "https")
                || url.host_str().is_none()
                || !url.username().is_empty()
                || url.password().is_some()
                || url.query().is_some()
                || profile.endpoint.contains("{credential}")
            {
                return Err(invalid_request(
                    "Explorer profile uses a public base URL without authentication or query parameters",
                ));
            }
            url.set_fragment(None);
            url.to_string()
        }
        _ => prepare_endpoint(
            &profile.endpoint,
            profile
                .endpoint
                .contains("{credential}")
                .then_some("PROFILE_VALIDATION_SENTINEL"),
        )?
        .canonical
        .replace("__bk_session_credential__", "{credential}"),
    };
    Ok(ConnectionProfile {
        family: profile.family,
        endpoint,
    })
}
