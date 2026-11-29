//! A replacement authorizes one new attempt; it never retries the source.
use super::*;
use crate::domain::{
    preparation::PreparationPlan,
    write::{
        ReplacementAction, SessionIdentity, TransactionPlan, TransactionReplacement, WriteIntent,
    },
};

impl Engine {
    pub(in crate::engine) async fn replacement_source(
        &self,
        id: i64,
        endpoint: &str,
        from: &str,
        network: &str,
    ) -> Result<(OperationRecord, WritePlan), StructuredError> {
        let id = OperationId(id);
        let record = self.write_record(id).await?;
        let plan = decode_write_plan(&record)?;
        if !matches!(
            record.state,
            OperationState::Submitted | OperationState::Indeterminate
        ) || plan.batch_request_id.is_some()
            || plan.transaction.revocation.is_some()
            || self
                .inner
                .store
                .batch_parent(id)
                .await
                .map_err(storage_error)?
                .is_some()
        {
            return Err(invalid_request(
                "only a submitted or indeterminate independent non-7702 transaction can be replaced",
            ));
        }
        if plan.endpoint != endpoint
            || plan.transaction.from != from
            || format!("0x{:x}", plan.transaction.chain_id) != network
        {
            return Err(invalid_request(
                "replacement must use the source connection, network and signing identity",
            ));
        }
        let hash = record
            .result
            .as_ref()
            .filter(|result| result.kind == ReadKind::Transaction)
            .map(|result| result.value.as_str())
            .ok_or_else(|| invalid_request("source has no known transaction hash"))?;
        if hash.len() != 66
            || !hash.starts_with("0x")
            || !hash[2..].bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(invalid_request("source transaction hash is invalid"));
        }
        if self
            .inner
            .store
            .nonce_owner(plan.transaction.chain_id, from, plan.transaction.nonce)
            .await
            .map_err(storage_error)?
            != Some(id)
        {
            return Err(invalid_request(
                "this transaction no longer owns its nonce; use the latest replacement operation",
            ));
        }
        Ok((record, plan))
    }

    pub(in crate::engine) async fn quote_replacement(
        &self,
        connection: &WriteConnection,
        identity: &SessionIdentity,
        draft: &PreparationPlan,
    ) -> Result<TransactionPlan, StructuredError> {
        let WriteIntent::ReplaceTransaction {
            source_operation_id,
            action,
            fee_increase_percent,
        } = &draft.intents[0]
        else {
            return Err(invalid_request("replacement intent is required"));
        };
        let (record, source) = self
            .replacement_source(
                *source_operation_id,
                &draft.endpoint,
                &identity.address,
                &draft.expected_network,
            )
            .await?;
        let replacement = TransactionReplacement {
            external_source_digest: None,
            source_operation_id: *source_operation_id,
            source_plan_digest: record.plan_digest,
            transaction_hash: record
                .result
                .ok_or_else(|| invalid_request("source hash is missing"))?
                .value,
            action: action.clone(),
            previous_fees: source.transaction.fees.clone(),
        };
        let plan = self
            .transactions()?
            .prepare_replacement(
                connection,
                identity,
                &source.transaction,
                replacement.clone(),
                fee_increase_percent,
            )
            .await?;
        verify_replacement(&plan, &source, &replacement)?;
        Ok(plan)
    }

    pub(in crate::engine) async fn validate_replacement_source(
        &self,
        plan: &WritePlan,
    ) -> Result<(), StructuredError> {
        if matches!(plan.intent, WriteIntent::ReplaceObservedTransaction { .. }) {
            return self.validate_observed_replacement(plan).await;
        }
        let Some(replacement) = &plan.transaction.replacement else {
            if matches!(plan.intent, WriteIntent::ReplaceTransaction { .. }) {
                return Err(invalid_request("replacement metadata is missing"));
            }
            return Ok(());
        };
        let WriteIntent::ReplaceTransaction {
            source_operation_id,
            action,
            ..
        } = &plan.intent
        else {
            return Err(invalid_request(
                "replacement metadata has no matching intent",
            ));
        };
        if *source_operation_id != replacement.source_operation_id || *action != replacement.action
        {
            return Err(invalid_request(
                "replacement linkage differs from the frozen intent",
            ));
        }
        let (record, source) = self
            .replacement_source(
                replacement.source_operation_id,
                &plan.endpoint,
                &plan.transaction.from,
                &format!("0x{:x}", plan.transaction.chain_id),
            )
            .await?;
        if record.plan_digest != replacement.source_plan_digest
            || record.result.as_ref().map(|result| result.value.as_str())
                != Some(replacement.transaction_hash.as_str())
        {
            return Err(invalid_request("replacement source integrity changed"));
        }
        verify_replacement(&plan.transaction, &source, replacement)
    }
}

fn verify_replacement(
    plan: &TransactionPlan,
    source: &WritePlan,
    replacement: &TransactionReplacement,
) -> Result<(), StructuredError> {
    let original = &source.transaction;
    if plan.replacement.as_ref() != Some(replacement)
        || plan.revocation.is_some()
        || plan.from != original.from
        || plan.chain_id != original.chain_id
        || plan.nonce != original.nonce
        || replacement.previous_fees != original.fees
    {
        return Err(invalid_request(
            "replacement quote does not preserve source identity and nonce",
        ));
    }
    let matches = match replacement.action {
        ReplacementAction::SpeedUp => {
            plan.to == original.to && plan.value == original.value && plan.input == original.input
        }
        ReplacementAction::Cancel => {
            plan.to == plan.from && plan.value == "0" && plan.input == "0x"
        }
    };
    if !matches {
        return Err(invalid_request(
            "replacement quote does not match the requested action",
        ));
    }
    Ok(())
}
