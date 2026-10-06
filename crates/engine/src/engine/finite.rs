//! Common guarded Finite lifecycle; protocol work remains with each executor.
use super::{Engine, now_ms, storage_error};
use crate::{
    domain::{
        error::{StructuredError, invalid_request},
        operation::{OperationId, OperationState, Transition, advance},
        trace::TraceKind,
    },
    ports::records::{NewEntry, RecordPatchFields},
};
use serde_json::json;
impl Engine {
    pub(super) async fn finite_transition(
        &self,
        op: OperationId,
        transition: Transition,
        fields: RecordPatchFields,
        entries: Vec<NewEntry>,
    ) -> Result<bool, StructuredError> {
        for _ in 0..4 {
            let current = self
                .inner
                .store
                .get_record(op)
                .await
                .map_err(storage_error)?
                .ok_or_else(|| invalid_request("Finite operation disappeared"))?;
            if current.state.is_terminal() {
                return Ok(false);
            }
            if transition == Transition::Start && current.state != OperationState::Prepared {
                return Ok(false);
            }
            let target = advance(current.state, transition)?;
            let mut entries = entries.clone();
            if current.state == OperationState::CancelRequested
                && matches!(transition, Transition::Succeed | Transition::Fail)
            {
                entries.push(NewEntry::new(
                    now_ms(),
                    TraceKind::CancelRace,
                    json!({"note":"definite Finite outcome wins pending cancellation"}),
                ));
            }
            entries.push(NewEntry::new(
                now_ms(),
                TraceKind::StateChanged,
                json!({"from":current.state.as_str(),"to":target.as_str()}),
            ));
            let receipt = self
                .inner
                .store
                .commit_transition(op, current.state, target, fields.clone(), entries)
                .await
                .map_err(storage_error)?;
            if receipt.applied {
                self.publish(op, receipt.last_seq, target);
                return Ok(true);
            }
        }
        Err(invalid_request("Finite state guard changed repeatedly"))
    }
}
