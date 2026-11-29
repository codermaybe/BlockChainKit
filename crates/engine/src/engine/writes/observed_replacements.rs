//! Adopts verified public transaction evidence without manufacturing a prior write.
use super::*;
use crate::domain::{
    preparation::PreparationPlan,
    transaction_rescue::{
        RescuePreview, TransactionRescue, TransactionSource, same_unsigned, verify_candidate,
    },
    write::{TransactionPlan, TransactionReplacement, WriteIntent},
};
impl Engine {
    async fn observed_preview(
        &self,
        intent: &WriteIntent,
        endpoint: &str,
        network: &str,
    ) -> Result<(RescuePreview, OperationRecord, TransactionSource), StructuredError> {
        let WriteIntent::ReplaceObservedTransaction {
            preview_operation_id,
            preview_digest,
        } = intent
        else {
            return Err(invalid_request("observed replacement intent required"));
        };
        let (_, result) = self
            .rescue_result(*preview_operation_id, endpoint, network)
            .await?;
        let TransactionRescue::Preview { preview } = result else {
            return Err(invalid_request("replacement requires a simulation preview"));
        };
        if preview.digest != *preview_digest
            || !preview.ready
            || !preview.call.success
            || !preview.estimate.success
            || preview.validation_error.is_some()
        {
            return Err(invalid_request(
                "replacement preview is incomplete or does not match the requested digest",
            ));
        }
        if now_ms().saturating_sub(preview.observed_at_ms) > 300_000
            || preview.observed_at_ms > now_ms() + 1000
        {
            return Err(invalid_request(
                "replacement preview expired; inspect and simulate again",
            ));
        }
        let (source_record, result) = self
            .rescue_result(preview.source_operation_id, endpoint, network)
            .await?;
        let TransactionRescue::Source { source } = result else {
            return Err(invalid_request("replacement source record is invalid"));
        };
        if source.digest != preview.source_digest || source.hash != preview.source_hash {
            return Err(invalid_request("replacement preview source changed"));
        }
        crate::adapters::transaction_rescue::verify_source_signature(
            &source.hash,
            &source.transaction,
            &source.signature,
        )?;
        verify_candidate(&source.transaction, &preview.transaction, &preview.action)?;
        Ok((*preview, source_record, *source))
    }
    pub(in crate::engine) async fn quote_observed_replacement(
        &self,
        connection: &WriteConnection,
        identity: &SessionIdentity,
        draft: &PreparationPlan,
    ) -> Result<TransactionPlan, StructuredError> {
        let (preview, source_record, source) = self
            .observed_preview(&draft.intents[0], &draft.endpoint, &draft.expected_network)
            .await?;
        if identity.address != source.transaction.from {
            return Err(invalid_request(
                "session identity differs from the source sender",
            ));
        }
        let owner = self
            .inner
            .store
            .nonce_owner(
                source.transaction.chain_id,
                &source.transaction.from,
                source.transaction.nonce,
            )
            .await
            .map_err(storage_error)?;
        let (source_operation_id, source_plan_digest, external_source_digest) = if let Some(owner) =
            owner
        {
            let (record, local) = self
                .replacement_source(
                    owner.0,
                    &draft.endpoint,
                    &identity.address,
                    &draft.expected_network,
                )
                .await?;
            if record.result.as_ref().map(|r| r.value.as_str()) != Some(&source.hash)
                || !same_unsigned(&local.transaction, &source.transaction)
            {
                return Err(invalid_request(
                    "this nonce belongs to a different local transaction; inspect its current hash",
                ));
            }
            (owner.0, record.plan_digest, None)
        } else {
            (
                source_record.id.0,
                source_record.plan_digest,
                Some(source.digest.clone()),
            )
        };
        let mut candidate = preview.transaction;
        candidate.replacement = Some(TransactionReplacement {
            source_operation_id,
            source_plan_digest,
            external_source_digest,
            transaction_hash: source.hash,
            action: preview.action,
            previous_fees: source.transaction.fees,
        });
        self.transactions()?
            .validate(connection, &candidate)
            .await?;
        Ok(candidate)
    }
    pub(super) async fn validate_observed_replacement(
        &self,
        plan: &WritePlan,
    ) -> Result<(), StructuredError> {
        let network = format!("0x{:x}", plan.transaction.chain_id);
        let (preview, source_record, source) = self
            .observed_preview(&plan.intent, &plan.endpoint, &network)
            .await?;
        let metadata = plan
            .transaction
            .replacement
            .as_ref()
            .ok_or_else(|| invalid_request("replacement metadata missing"))?;
        let mut candidate = plan.transaction.clone();
        candidate.replacement = None;
        if candidate != preview.transaction
            || metadata.transaction_hash != source.hash
            || metadata.action != preview.action
            || metadata.previous_fees != source.transaction.fees
        {
            return Err(invalid_request(
                "replacement differs from the reviewed simulation",
            ));
        }
        if let Some(digest) = &metadata.external_source_digest {
            if digest != &source.digest
                || metadata.source_operation_id != source_record.id.0
                || metadata.source_plan_digest != source_record.plan_digest
            {
                return Err(invalid_request("external transaction evidence changed"));
            }
            if self
                .inner
                .store
                .nonce_owner(candidate.chain_id, &candidate.from, candidate.nonce)
                .await
                .map_err(storage_error)?
                .is_some()
            {
                return Err(invalid_request(
                    "source nonce was claimed by another local operation",
                ));
            }
        } else {
            let (record, local) = self
                .replacement_source(
                    metadata.source_operation_id,
                    &plan.endpoint,
                    &candidate.from,
                    &network,
                )
                .await?;
            if record.plan_digest != metadata.source_plan_digest
                || record.result.as_ref().map(|r| r.value.as_str()) != Some(&source.hash)
                || !same_unsigned(&local.transaction, &source.transaction)
            {
                return Err(invalid_request(
                    "local source differs from the observed transaction",
                ));
            }
        }
        Ok(())
    }
}
