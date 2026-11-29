use super::{Engine, storage_error};
use crate::domain::{
    address_book::AddressLabel,
    error::{StructuredError, invalid_request},
    plan::{Address, normalize_network},
};
impl Engine {
    pub async fn address_labels(&self) -> Result<Vec<AddressLabel>, StructuredError> {
        self.inner
            .store
            .address_labels()
            .await
            .map_err(storage_error)
    }
    pub async fn save_address_label(
        &self,
        mut label: AddressLabel,
    ) -> Result<AddressLabel, StructuredError> {
        label.chain_id = normalize_network(&label.chain_id)?;
        label.address = Address::parse(&label.address)?.as_str().into();
        label.label = label.label.trim().into();
        if label.label.is_empty()
            || label.label.chars().count() > 64
            || label.label.chars().any(char::is_control)
        {
            return Err(invalid_request(
                "An address label must contain 1 to 64 visible characters",
            ));
        }
        self.inner
            .store
            .save_address_label(label.clone())
            .await
            .map_err(storage_error)?;
        Ok(label)
    }
    pub async fn delete_address_label(
        &self,
        request: crate::domain::address_book::DeleteAddressLabelRequest,
    ) -> Result<(), StructuredError> {
        self.inner
            .store
            .delete_address_label(
                normalize_network(&request.chain_id)?,
                Address::parse(&request.address)?.as_str().into(),
            )
            .await
            .map_err(storage_error)
    }
}
