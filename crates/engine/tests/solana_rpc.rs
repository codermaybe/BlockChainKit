//! Real adapter against loopback only: quantities, program/owner validation and credential scans.
mod common;
use common::*;
use engine::{
    adapters::{
        credentials::SessionCredentialVault, factory::DefaultChainFactory,
        solana::HttpSolanaFactory,
    },
    domain::{
        connection::{BindConnectionCredentialRequest, ConnectionFamily, ConnectionProfile},
        error::ErrorCode,
        operation::OperationState,
        solana::{SolanaAsset, StartSolanaBatchRequest, TOKEN_2022_PROGRAM, TOKEN_PROGRAM},
    },
    engine::{Engine, ExternalServices},
};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
const GENESIS: &str = "EtWTRABZaYq6iMfeYKouRu166VU2xqa1wcaWoxPkrZBG";
const SECRET: &str = "fixture-solana-connection-secret";
fn key(n: u8) -> String {
    bs58::encode([n; 32]).into_string()
}
struct Stub {
    url: String,
    requests: Arc<Mutex<Vec<(String, Value)>>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Stub {
    fn new(reply: impl Fn(&Value) -> String + Send + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(vec![]));
        let stop = Arc::new(AtomicBool::new(false));
        let (seen, stopped) = (requests.clone(), stop.clone());
        let thread = std::thread::spawn(move || {
            while !stopped.load(Ordering::SeqCst) {
                let Ok((mut socket, _)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(1));
                    continue;
                };
                socket
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut bytes = vec![];
                let (path, request) = loop {
                    let mut chunk = [0; 4096];
                    let n = socket.read(&mut chunk).unwrap();
                    assert!(n > 0 && bytes.len() < 2 * 1024 * 1024);
                    bytes.extend_from_slice(&chunk[..n]);
                    if let Some(at) = bytes.windows(4).position(|p| p == b"\r\n\r\n") {
                        let header = String::from_utf8_lossy(&bytes[..at]);
                        let length = header
                            .lines()
                            .find_map(|line| {
                                line.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap())
                            })
                            .unwrap();
                        if bytes.len() >= at + 4 + length {
                            break (
                                header
                                    .lines()
                                    .next()
                                    .unwrap()
                                    .split_whitespace()
                                    .nth(1)
                                    .unwrap()
                                    .to_string(),
                                serde_json::from_slice::<Value>(&bytes[at + 4..at + 4 + length])
                                    .unwrap(),
                            );
                        }
                    }
                };
                seen.lock().unwrap().push((path, request.clone()));
                let body = reply(&request);
                let _ = write!(
                    socket,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
            }
        });
        Self {
            url,
            requests,
            stop,
            thread: Some(thread),
        }
    }
}
impl Drop for Stub {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.thread.take().unwrap().join().unwrap();
    }
}
fn success(result: Value) -> String {
    json!({"jsonrpc":"2.0","id":1,"result":result}).to_string()
}
fn mint(program: &str) -> Value {
    json!({"context":{"slot":50},"value":{"executable":false,"owner":program,"data":{"program":if program==TOKEN_2022_PROGRAM {"spl-token-2022"}else{"spl-token"},"parsed":{"type":"mint","info":{"decimals":6,"isInitialized":true}}}}})
}
fn tokens(program: &str) -> Value {
    json!({"context":{"slot":51},"value":[{"pubkey":key(5),"account":{"executable":false,"owner":program,"data":{"program":if program==TOKEN_2022_PROGRAM {"spl-token-2022"}else{"spl-token"},"parsed":{"type":"account","info":{"mint":key(9),"owner":key(1),"state":"initialized","tokenAmount":{"amount":"18446744073709551615","decimals":6,"uiAmount":0.0}}}}}}]})
}
fn request(id: &str, url: &str, asset: SolanaAsset) -> StartSolanaBatchRequest {
    StartSolanaBatchRequest {
        request_id: id.into(),
        endpoint: url.into(),
        expected_genesis_hash: GENESIS.into(),
        addresses: vec![key(1)],
        asset,
        concurrency: 1,
    }
}
async fn open(dir: &TempDir, limit: u64) -> Arc<Engine> {
    let mut config = config_with(64, Duration::from_secs(3));
    config.max_response_bytes = limit;
    Engine::open_with_services(
        open_store(dir.path()).await,
        Arc::new(DefaultChainFactory),
        Arc::new(SessionCredentialVault::bounded(128, 16384)),
        ExternalServices {
            abi_files: None,
            transactions: None,
            explorer: None,
            solana: Some(Arc::new(HttpSolanaFactory)),
        },
        config,
    )
    .await
    .unwrap()
}
#[tokio::test]
async fn exact_u64_lamports_and_slots_are_strings_and_replay_does_not_touch_http() {
    let stub = Stub::new(|request| {
        success(if request["method"] == "getGenesisHash" {
            json!(GENESIS)
        } else {
            json!({"context":{"slot":18446744073709551615_u64},"value":18446744073709551615_u64})
        })
    });
    let dir = TempDir::new("solana-u64");
    let engine = open(&dir, 1048576).await;
    let batch = engine
        .start_solana_batch(request("exact", &stub.url, SolanaAsset::Sol))
        .await
        .unwrap();
    let done = until_terminal(&engine, batch.operation.id).await;
    assert_eq!(done.state, OperationState::Succeeded);
    let batch = engine.get_solana_batch(done.id).await.unwrap();
    let dto = engine::interface::solana_batch_dto(&batch).unwrap();
    assert_eq!(
        dto.rows[0].raw_value.as_deref(),
        Some("18446744073709551615")
    );
    assert_eq!(dto.rows[0].slot.as_deref(), Some("18446744073709551615"));
    assert_eq!(
        dto.rows[0].display_value.as_deref(),
        Some("18446744073.709551615")
    );
    assert!(
        batch.children[0]
            .result
            .as_ref()
            .unwrap()
            .artifact
            .is_some()
    );
    let trace = engine
        .trace_page(batch.children[0].id, None, 100)
        .await
        .unwrap()
        .unwrap();
    assert!(
        trace
            .entries
            .iter()
            .any(|entry| entry.detail["observed_genesis_hash"] == GENESIS)
    );
    assert!(
        trace
            .entries
            .iter()
            .any(|entry| entry.detail["method"] == "getBalance"
                && entry.detail["params"][1]["commitment"] == "confirmed")
    );
    engine.wait_for_idle().await.unwrap();
    drop(engine);
    let engine = open(&dir, 1048576).await;
    assert_eq!(
        engine
            .start_solana_batch(request("exact", &stub.url, SolanaAsset::Sol))
            .await
            .unwrap()
            .operation,
        done
    );
    assert_eq!(stub.requests.lock().unwrap().len(), 2);
}
#[tokio::test]
async fn supports_both_token_programs_with_verified_mint_and_minimum_context_slot() {
    for program in [TOKEN_PROGRAM, TOKEN_2022_PROGRAM] {
        let stub = Stub::new(move |request| match request["method"].as_str().unwrap() {
            "getGenesisHash" => success(json!(GENESIS)),
            "getAccountInfo" => success(mint(program)),
            "getTokenAccountsByOwner" => {
                let mut result = tokens(program);
                let mut second = result["value"][0].clone();
                second["pubkey"] = json!(key(6));
                result["value"].as_array_mut().unwrap().push(second);
                success(result)
            }
            method => panic!("unexpected {method}"),
        });
        let dir = TempDir::new("solana-token");
        let engine = open(&dir, 1048576).await;
        let batch = engine
            .start_solana_batch(request(
                "token",
                &stub.url,
                SolanaAsset::Spl { mint: key(9) },
            ))
            .await
            .unwrap();
        let done = until_terminal(&engine, batch.operation.id).await;
        assert_eq!(done.state, OperationState::Succeeded);
        let dto =
            engine::interface::solana_batch_dto(&engine.get_solana_batch(done.id).await.unwrap())
                .unwrap();
        assert_eq!(
            dto.rows[0].raw_value.as_deref(),
            Some("36893488147419103230")
        );
        assert_eq!(
            dto.rows[0].display_value.as_deref(),
            Some("36893488147419.10323")
        );
        assert_eq!(dto.rows[0].account_count, Some(2));
        {
            let queries = stub.requests.lock().unwrap();
            assert_eq!(queries.len(), 4);
            assert_eq!(queries[3].1["params"][2]["minContextSlot"], 50);
            assert_eq!(queries[3].1["params"][1]["mint"], key(9));
        }
        engine.wait_for_idle().await.unwrap();
    }
}
#[tokio::test]
async fn rejects_foreign_duplicate_unparsed_stale_and_mismatched_token_accounts() {
    for label in [
        "foreign-owner",
        "foreign-mint",
        "program",
        "decimals",
        "duplicate",
        "stale",
        "unparsed",
        "overflow",
        "missing-amount",
        "too-many",
    ] {
        let stub = Stub::new(move |request| match request["method"].as_str().unwrap() {
            "getGenesisHash" => success(json!(GENESIS)),
            "getAccountInfo" => success(mint(TOKEN_PROGRAM)),
            _ => {
                let mut value = tokens(TOKEN_PROGRAM);
                match label {
                    "foreign-owner" => {
                        value["value"][0]["account"]["data"]["parsed"]["info"]["owner"] =
                            json!(key(2))
                    }
                    "foreign-mint" => {
                        value["value"][0]["account"]["data"]["parsed"]["info"]["mint"] =
                            json!(key(2))
                    }
                    "program" => value["value"][0]["account"]["owner"] = json!(TOKEN_2022_PROGRAM),
                    "decimals" => {
                        value["value"][0]["account"]["data"]["parsed"]["info"]["tokenAmount"]["decimals"] =
                            json!(18)
                    }
                    "duplicate" => {
                        let second = value["value"][0].clone();
                        value["value"].as_array_mut().unwrap().push(second);
                    }
                    "stale" => value["context"]["slot"] = json!(49),
                    "unparsed" => {
                        value["value"][0]["account"]["data"] = json!(["ignored-base64", "base64"])
                    }
                    "overflow" => {
                        value["value"][0]["account"]["data"]["parsed"]["info"]["tokenAmount"]["amount"] =
                            json!("18446744073709551616")
                    }
                    "missing-amount" => {
                        value["value"][0]["account"]["data"]["parsed"]["info"]["tokenAmount"]
                            .as_object_mut()
                            .unwrap()
                            .remove("amount");
                    }
                    "too-many" => value["value"] = json!(vec![value["value"][0].clone(); 1001]),
                    _ => panic!(),
                };
                success(value)
            }
        });
        let dir = TempDir::new(label);
        let engine = open(&dir, 1048576).await;
        let batch = engine
            .start_solana_batch(request(label, &stub.url, SolanaAsset::Spl { mint: key(9) }))
            .await
            .unwrap();
        let done = until_terminal(&engine, batch.operation.id).await;
        assert_eq!(done.state, OperationState::Failed, "{label}");
        assert_eq!(
            done.error.unwrap().code,
            if label == "too-many" {
                ErrorCode::ResponseTooLarge
            } else {
                ErrorCode::MalformedResponse
            }
        );
        let dto =
            engine::interface::solana_batch_dto(&engine.get_solana_batch(done.id).await.unwrap())
                .unwrap();
        assert_eq!(dto.rows[0].raw_value, None);
        engine.wait_for_idle().await.unwrap();
    }
}
#[tokio::test]
async fn missing_decimals_unknown_program_and_wrong_genesis_stop_before_balance_requests() {
    for label in ["decimals", "program", "genesis"] {
        let stub = Stub::new(move |request| match request["method"].as_str().unwrap() {
            "getGenesisHash" => success(json!(if label == "genesis" {
                key(7)
            } else {
                GENESIS.into()
            })),
            "getAccountInfo" => {
                let mut value = mint(TOKEN_PROGRAM);
                if label == "program" {
                    value["value"]["owner"] = json!(key(7));
                } else {
                    value["value"]["data"]["parsed"]["info"]
                        .as_object_mut()
                        .unwrap()
                        .remove("decimals");
                }
                success(value)
            }
            _ => panic!("balance request after failed validation"),
        });
        let dir = TempDir::new(label);
        let engine = open(&dir, 1048576).await;
        let batch = engine
            .start_solana_batch(request(label, &stub.url, SolanaAsset::Spl { mint: key(9) }))
            .await
            .unwrap();
        let done = until_terminal(&engine, batch.operation.id).await;
        assert_eq!(done.state, OperationState::Failed);
        let dto =
            engine::interface::solana_batch_dto(&engine.get_solana_batch(done.id).await.unwrap())
                .unwrap();
        assert!(dto.metadata.is_none());
        assert!(dto.rows.iter().all(|row| row.raw_value.is_none()));
        engine.wait_for_idle().await.unwrap();
    }
}
fn scan(root: &std::path::Path, secret: &str) {
    for entry in std::fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            scan(&path, secret);
        } else {
            let bytes = std::fs::read(&path).unwrap();
            for denied in [
                secret.to_string(),
                hex::encode(secret),
                bs58::encode(secret).into_string(),
            ] {
                assert!(
                    !bytes
                        .windows(denied.len())
                        .any(|part| part == denied.as_bytes())
                );
            }
        }
    }
}
#[tokio::test]
async fn session_credentials_are_family_scoped_and_echoes_never_enter_db_trace_or_artifacts() {
    for label in ["plain", "base58", "number", "error"] {
        let secret = if label == "number" {
            "00018446744073709551615"
        } else {
            SECRET
        };
        let encoded = bs58::encode(secret.as_bytes()).into_string();
        let stub = Stub::new(move |request| {
            if label == "error" {
                return json!({"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":SECRET,"data":encoded}}).to_string();
            }
            if request["method"] == "getGenesisHash" {
                if label == "base58" {
                    return success(json!(encoded));
                }
                return success(json!(GENESIS));
            }
            success(
                json!({"context":{"slot":42},"value":if label=="number" {json!(18446744073709551615_u64)}else{json!(SECRET)}}),
            )
        });
        let endpoint = format!("{}/{{credential}}", stub.url);
        let dir = TempDir::new(label);
        let engine = open(&dir, 1048576).await;
        engine
            .bind_connection_credential(BindConnectionCredentialRequest {
                profile: ConnectionProfile {
                    family: ConnectionFamily::SolanaRpc,
                    endpoint: endpoint.clone(),
                },
                credential: secret.into(),
            })
            .await
            .unwrap();
        let batch = engine
            .start_solana_batch(request(label, &endpoint, SolanaAsset::Sol))
            .await
            .unwrap();
        assert_eq!(
            until_terminal(&engine, batch.operation.id).await.state,
            OperationState::Failed
        );
        assert!(
            stub.requests
                .lock()
                .unwrap()
                .iter()
                .all(|(path, _)| path.ends_with(secret))
        );
        let trace = engine
            .trace_page(batch.children[0].id, None, 100)
            .await
            .unwrap()
            .unwrap();
        assert!(!serde_json::to_string(&trace).unwrap().contains(secret));
        engine
            .forget_connection_credential(ConnectionProfile {
                family: ConnectionFamily::SolanaRpc,
                endpoint: endpoint.clone(),
            })
            .await
            .unwrap();
        let count = stub.requests.lock().unwrap().len();
        assert_eq!(
            engine
                .start_solana_batch(request(label, &endpoint, SolanaAsset::Sol))
                .await
                .unwrap()
                .operation
                .id,
            batch.operation.id
        );
        assert_eq!(stub.requests.lock().unwrap().len(), count);
        engine.wait_for_idle().await.unwrap();
        drop(engine);
        scan(dir.path(), secret);
    }
}
#[tokio::test]
async fn no_accounts_is_zero_but_rpc_rejection_malformed_body_and_limits_are_failures() {
    for label in ["empty", "rpc", "malformed", "limit"] {
        let stub = Stub::new(move |request| {
            if label == "malformed" {
                return "not-json".into();
            }
            if label == "limit" {
                return "x".repeat(1025);
            }
            match request["method"].as_str().unwrap() {
                "getGenesisHash" => success(json!(GENESIS)),
                "getAccountInfo" => success(mint(TOKEN_PROGRAM)),
                _ => {
                    if label == "rpc" {
                        json!({"jsonrpc":"2.0","id":1,"error":{"code":-32005,"message":"node unhealthy"}}).to_string()
                    } else {
                        success(json!({"context":{"slot":51},"value":[]}))
                    }
                }
            }
        });
        let dir = TempDir::new(label);
        let engine = open(&dir, 1024).await;
        let batch = engine
            .start_solana_batch(request(label, &stub.url, SolanaAsset::Spl { mint: key(9) }))
            .await
            .unwrap();
        let done = until_terminal(&engine, batch.operation.id).await;
        assert_eq!(
            done.state,
            if label == "empty" {
                OperationState::Succeeded
            } else {
                OperationState::Failed
            }
        );
        if label == "empty" {
            let dto = engine::interface::solana_batch_dto(
                &engine.get_solana_batch(done.id).await.unwrap(),
            )
            .unwrap();
            assert_eq!(dto.rows[0].raw_value.as_deref(), Some("0"));
            assert_eq!(dto.rows[0].account_count, Some(0));
        } else {
            assert_eq!(
                done.error.unwrap().code,
                match label {
                    "rpc" => ErrorCode::RpcRejected,
                    "limit" => ErrorCode::ResponseTooLarge,
                    _ => ErrorCode::MalformedResponse,
                }
            );
        }
        engine.wait_for_idle().await.unwrap();
    }
}

#[tokio::test]
async fn encoded_credential_in_a_public_address_is_rejected_before_claim_or_http() {
    let stub = Stub::new(|_| panic!("unsafe input must not reach HTTP"));
    let dir = TempDir::new("solana-public-secret");
    let engine = open(&dir, 1048576).await;
    let endpoint = format!("{}/{{credential}}", stub.url);
    engine
        .bind_connection_credential(BindConnectionCredentialRequest {
            profile: ConnectionProfile {
                family: ConnectionFamily::SolanaRpc,
                endpoint: endpoint.clone(),
            },
            credential: SECRET.into(),
        })
        .await
        .unwrap();
    let mut bytes = SECRET.as_bytes().to_vec();
    bytes.resize(32, 0);
    let mut request = request("public-secret", &endpoint, SolanaAsset::Sol);
    request.addresses = vec![bs58::encode(bytes).into_string()];
    assert!(engine.start_solana_batch(request).await.is_err());
    assert!(engine.list_operations(None, 50).await.unwrap().is_empty());
    assert!(stub.requests.lock().unwrap().is_empty());
    engine.wait_for_idle().await.unwrap();
    drop(engine);
    scan(dir.path(), SECRET);
}

fn inspection(
    id: &str,
    url: &str,
    query: engine::domain::solana_inspection::SolanaInspectionQuery,
) -> engine::domain::solana_inspection::StartSolanaInspectionRequest {
    engine::domain::solana_inspection::StartSolanaInspectionRequest {
        request_id: id.into(),
        endpoint: url.into(),
        expected_genesis_hash: GENESIS.into(),
        query,
    }
}

#[tokio::test]
async fn account_inspection_preserves_large_lamports_and_has_no_replay_rpc() {
    use engine::domain::solana_inspection::SolanaInspectionQuery;
    let stub = Stub::new(|request| {
        success(if request["method"] == "getGenesisHash" {
            json!(GENESIS)
        } else {
            assert_eq!(request["method"], "getAccountInfo");
            assert_eq!(request["params"][1]["encoding"], "base64");
            json!({"context":{"slot":18446744073709551615_u64},"value":{"lamports":18446744073709551615_u64,"owner":key(3),"executable":true,"data":["AQID","base64"],"space":3}})
        })
    });
    let dir = TempDir::new("account-inspector");
    let engine = open(&dir, 1048576).await;
    let query = SolanaInspectionQuery::Account { pubkey: key(1) };
    let record = engine
        .start_solana_inspection(inspection("inspect", &stub.url, query.clone()))
        .await
        .unwrap();
    let done = until_terminal(&engine, record.id).await;
    assert_eq!(done.state, OperationState::Succeeded, "{:?}", done.error);
    let value: Value = serde_json::from_str(&done.result.unwrap().value).unwrap();
    assert_eq!(value["lamports"], "18446744073709551615");
    assert_eq!(value["data_length"], "3");
    assert_eq!(value["executable"], true);
    assert_eq!(
        engine
            .start_solana_inspection(inspection("inspect", &stub.url, query))
            .await
            .unwrap()
            .id,
        record.id
    );
    assert_eq!(stub.requests.lock().unwrap().len(), 2);
    engine.wait_for_idle().await.unwrap();
}

#[tokio::test]
async fn transaction_inspection_separates_confirmation_execution_and_missing_history() {
    use engine::domain::solana_inspection::SolanaInspectionQuery;
    for missing in [false, true] {
        let sig = bs58::encode([9u8; 64]).into_string();
        let expected = sig.clone();
        let stub = Stub::new(move |request| {
            success(match request["method"].as_str().unwrap() {
                "getGenesisHash" => json!(GENESIS),
                "getSignatureStatuses" => {
                    json!({"context":{"slot":100},"value":[{"slot":99,"confirmationStatus":"finalized","err":{"InstructionError":[0,"InvalidArgument"]}}]})
                }
                "getTransaction" => {
                    assert_eq!(request["params"][1]["maxSupportedTransactionVersion"], 0);
                    if missing {
                        Value::Null
                    } else {
                        json!({"slot":99,"transaction":{"signatures":[expected]},"meta":{"fee":5000,"err":{"InstructionError":[0,"InvalidArgument"]},"logMessages":["Program log: failure"],"computeUnitsConsumed":123}})
                    }
                }
                _ => panic!("unexpected RPC"),
            })
        });
        let dir = TempDir::new("transaction-inspector");
        let engine = open(&dir, 1048576).await;
        let op = engine
            .start_solana_inspection(inspection(
                "transaction",
                &stub.url,
                SolanaInspectionQuery::Transaction { signature: sig },
            ))
            .await
            .unwrap();
        let done = until_terminal(&engine, op.id).await;
        assert_eq!(done.state, OperationState::Succeeded, "{:?}", done.error);
        let value: Value = serde_json::from_str(&done.result.unwrap().value).unwrap();
        assert_eq!(value["status"]["confirmation_status"], "finalized");
        assert_eq!(value["available"], !missing);
        if !missing {
            assert_eq!(value["execution_success"], false);
            assert_eq!(value["fee_lamports"], "5000");
            assert_eq!(value["logs"][0], "Program log: failure");
        }
        engine.wait_for_idle().await.unwrap();
    }
}

#[tokio::test]
async fn inspection_rejects_wrong_network_and_invalid_signature_before_querying() {
    use engine::domain::solana_inspection::SolanaInspectionQuery;
    let stub = Stub::new(|request| {
        assert_eq!(request["method"], "getGenesisHash");
        success(json!(key(4)))
    });
    let dir = TempDir::new("inspection-network");
    let engine = open(&dir, 1048576).await;
    assert!(
        engine
            .start_solana_inspection(inspection(
                "invalid",
                &stub.url,
                SolanaInspectionQuery::Transaction {
                    signature: "not-a-signature".into()
                }
            ))
            .await
            .is_err()
    );
    assert!(stub.requests.lock().unwrap().is_empty());
    let op = engine
        .start_solana_inspection(inspection(
            "network",
            &stub.url,
            SolanaInspectionQuery::Account { pubkey: key(1) },
        ))
        .await
        .unwrap();
    let done = until_terminal(&engine, op.id).await;
    assert_eq!(done.error.unwrap().code, ErrorCode::IdentityMismatch);
    assert_eq!(stub.requests.lock().unwrap().len(), 1);
    engine.wait_for_idle().await.unwrap();
}
