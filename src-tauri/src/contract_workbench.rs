use crate::structured_to_dto;
use engine::domain::{evm_tools::AbiCodecResult, transaction_debug::DecodeItem};
use engine::interface::{
    contract_workbench::{
        self, ContractCalldataRequest, ContractOutputRequest, ContractRevertRequest,
        ContractSimulationDto, ContractSimulationRequest,
    },
    ErrorDto,
};

#[tauri::command]
pub(crate) fn encode_contract_calldata(
    request: ContractCalldataRequest,
) -> Result<AbiCodecResult, ErrorDto> {
    contract_workbench::encode_contract_calldata(request).map_err(structured_to_dto)
}
#[tauri::command]
pub(crate) fn prepare_contract_simulation(
    request: ContractSimulationRequest,
) -> Result<ContractSimulationDto, ErrorDto> {
    contract_workbench::prepare_contract_simulation(request).map_err(structured_to_dto)
}
#[tauri::command]
pub(crate) fn decode_contract_output(
    request: ContractOutputRequest,
) -> Result<AbiCodecResult, ErrorDto> {
    contract_workbench::decode_contract_output(request).map_err(structured_to_dto)
}
#[tauri::command]
pub(crate) fn decode_contract_revert(
    request: ContractRevertRequest,
) -> Result<Option<DecodeItem>, ErrorDto> {
    contract_workbench::decode_contract_revert(request).map_err(structured_to_dto)
}
