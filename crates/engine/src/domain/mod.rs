//! Pure domain model: entities, state machines, plans, traces, and the
//! structured error vocabulary. No I/O and no async runtime may appear here.

pub mod batch;
pub mod error;
pub mod operation;
pub mod plan;
pub mod read_batch;
pub mod trace;
pub mod write;

pub mod observation;

pub mod preparation;

pub mod abi_directory;
pub mod connection;
pub mod explorer;

pub mod solana;
pub mod solana_inspection;

pub mod evm_tools;

pub mod delegation;
pub mod diagnostics;
pub mod local_tools;
pub mod rpc_console;
pub mod scratchpad;
pub mod signatures;

pub mod pending;
pub mod transaction_debug;
pub mod transaction_inspection;
pub mod transaction_rescue;

pub mod address_book;
pub mod contract_target;
pub mod debug_simulation;
pub mod power_tools;
