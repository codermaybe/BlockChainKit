//! Pure local contract preparation; protocol types remain adapter-owned.
pub use crate::adapters::transaction_debug::simulation::{
    ContractCalldataRequest, ContractOutputRequest, ContractRevertRequest, ContractSimulationDto,
    ContractSimulationRequest, decode_contract_output, decode_contract_revert,
    encode_contract_calldata, prepare_contract_simulation,
};
