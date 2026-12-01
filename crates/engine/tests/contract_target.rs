mod common;
use common::*;
use engine::domain::contract_target::{SaveContractTarget, TargetContext};

#[tokio::test]
async fn saved_contracts_survive_restart_and_keep_connection_context() {
    let dir = TempDir::new("saved-contracts");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store.clone(), fast_config()).await;
    let request = |name: &str| SaveContractTarget {
        chain_id: "0x1".into(),
        endpoint: "http://localhost:8545".into(),
        address: "0x1111111111111111111111111111111111111111".into(),
        name: name.into(),
        abi: r#"["function balanceOf(address) view returns (uint256)"]"#.into(),
    };
    let context = || TargetContext {
        chain_id: "0x1".into(),
        endpoint: "http://localhost:8545".into(),
    };
    assert!(engine.save_contract_target(request(" ")).await.is_err());
    let mut invalid = request("Invalid");
    invalid.abi = "not ABI".into();
    assert!(engine.save_contract_target(invalid).await.is_err());
    let saved = engine.save_contract_target(request("Token")).await.unwrap();
    engine
        .save_contract_target(request("Token updated"))
        .await
        .unwrap();
    let targets = engine.contract_targets(context()).await.unwrap();
    assert_eq!(targets.len(), 1);
    assert_eq!(targets[0].name, "Token updated");
    assert!(targets[0].abi.source.is_none());
    assert!(
        engine
            .contract_targets(TargetContext {
                chain_id: "0x2".into(),
                ..context()
            })
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        engine
            .contract_targets(TargetContext {
                endpoint: "http://localhost:9545".into(),
                ..context()
            })
            .await
            .unwrap()
            .is_empty()
    );
    drop(engine);
    drop(store);
    let reopened = open_engine(open_store(dir.path()).await, fast_config()).await;
    let targets = reopened.contract_targets(context()).await.unwrap();
    assert_eq!(targets[0].abi.abi, request("Token").abi);
    reopened.delete_contract_target(saved.id).await.unwrap();
    assert!(
        reopened
            .contract_targets(context())
            .await
            .unwrap()
            .is_empty()
    );
}
