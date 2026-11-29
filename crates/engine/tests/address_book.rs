mod common;
use common::*;
use engine::domain::address_book::{AddressLabel, DeleteAddressLabelRequest};
#[tokio::test]
async fn labels_persist_by_chain_and_reject_invalid_drafts() {
    let dir = TempDir::new("address-labels");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store.clone(), fast_config()).await;
    let address = "0x00000000000000000000000000000000000000aA";
    let label = |chain: &str, name: &str| AddressLabel {
        chain_id: chain.into(),
        address: address.into(),
        label: name.into(),
    };
    assert!(engine.save_address_label(label("0x1", " ")).await.is_err());
    assert!(
        engine
            .save_address_label(label("0x1", "line\nnext"))
            .await
            .is_err()
    );
    assert!(
        engine
            .save_address_label(AddressLabel {
                address: "0x1".into(),
                ..label("0x1", "Invalid")
            })
            .await
            .is_err()
    );
    assert!(
        engine
            .save_address_label(label("0x1", &"a".repeat(65)))
            .await
            .is_err()
    );
    engine
        .save_address_label(label("0x1", " Treasury "))
        .await
        .unwrap();
    engine
        .save_address_label(label("0x7a69", "Anvil test"))
        .await
        .unwrap();
    engine
        .save_address_label(label("0x1", "Treasury v2"))
        .await
        .unwrap();
    let labels = engine.address_labels().await.unwrap();
    assert_eq!(labels.len(), 2);
    assert!(
        labels
            .iter()
            .any(|row| row.chain_id == "0x1" && row.label == "Treasury v2")
    );
    assert!(
        labels
            .iter()
            .all(|row| row.address == address.to_lowercase())
    );
    drop(engine);
    let reopened = open_engine(store, fast_config()).await;
    assert_eq!(reopened.address_labels().await.unwrap().len(), 2);
    reopened
        .delete_address_label(DeleteAddressLabelRequest {
            chain_id: "0x1".into(),
            address: address.into(),
        })
        .await
        .unwrap();
    let remaining = reopened.address_labels().await.unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].chain_id, "0x7a69");
}

#[tokio::test]
async fn capacity_limits_new_entries_but_allows_updates_and_deletions() {
    let dir = TempDir::new("address-label-capacity");
    let engine = open_engine(open_store(dir.path()).await, fast_config()).await;
    let label = |index| AddressLabel {
        chain_id: "0x1".into(),
        address: format!("0x{index:040x}"),
        label: format!("Test {index}"),
    };
    for index in 0..256 {
        engine.save_address_label(label(index)).await.unwrap();
    }
    assert!(engine.save_address_label(label(256)).await.is_err());
    let mut changed = label(0);
    changed.label = "Changed".into();
    engine.save_address_label(changed).await.unwrap();
    engine
        .delete_address_label(DeleteAddressLabelRequest {
            chain_id: "0x1".into(),
            address: label(1).address,
        })
        .await
        .unwrap();
    engine.save_address_label(label(256)).await.unwrap();
    let labels = engine.address_labels().await.unwrap();
    assert_eq!(labels.len(), 256);
    assert!(labels.iter().any(|row| row.label == "Changed"));
    drop(engine);
    let reopened = open_engine(open_store(dir.path()).await, fast_config()).await;
    assert_eq!(reopened.address_labels().await.unwrap().len(), 256);
}
