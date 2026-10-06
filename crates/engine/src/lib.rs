//! BlockchainKit Native Core: authoritative local operations and protocol adapters.
//!
//! Layering (see docs/plan/code-constraints.md §2):
//! - [`domain`]: pure model, no I/O, no async runtime, no SDKs.
//! - [`ports`]: consumer-owned traits the engine needs.
//! - [`adapters`]: concrete implementations of the ports.
//! - [`engine`]: orchestration through ports only.
//! - [`interface`]: versioned, transport-neutral DTO boundary.

#![forbid(unsafe_code)]

pub mod adapters;
pub mod domain;
pub mod engine;
pub mod interface;
pub mod ports;
pub mod signing;
