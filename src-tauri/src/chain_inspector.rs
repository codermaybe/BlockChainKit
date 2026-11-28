//! Instant local helpers. Network reads still use durable finite Operations.
use crate::structured_to_dto;
use engine::domain::transaction_debug::DecodedReceiptLog;
use engine::interface::{
    chain_inspector::{
        self, AccountCodeDto, AccountCodeRequest, AccountQueryDto, AccountQueryRequest,
        DecodeReceiptLogRequest,
    },
    ErrorDto,
};

#[tauri::command]
pub(crate) fn decode_receipt_log(
    request: DecodeReceiptLogRequest,
) -> Result<DecodedReceiptLog, ErrorDto> {
    chain_inspector::decode_receipt_log(request).map_err(structured_to_dto)
}

#[tauri::command]
pub(crate) fn inspect_account_code(
    request: AccountCodeRequest,
) -> Result<AccountCodeDto, ErrorDto> {
    chain_inspector::inspect_account_code(request).map_err(structured_to_dto)
}

#[tauri::command]
pub(crate) fn normalize_account_query(
    request: AccountQueryRequest,
) -> Result<AccountQueryDto, ErrorDto> {
    chain_inspector::normalize_account_query(request).map_err(structured_to_dto)
}
