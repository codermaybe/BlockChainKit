//! Non-secret address labels scoped to an explicit network identity.
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddressLabel {
    pub chain_id: String,
    pub address: String,
    pub label: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeleteAddressLabelRequest {
    pub chain_id: String,
    pub address: String,
}
