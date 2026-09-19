//! Diagnostic Trace ordering, paging, and completeness.

mod common;

use common::*;
use foundation::domain::plan::RawMethod;

#[tokio::test(start_paused = true)]
async fn trace_pages_cover_every_entry_exactly_once_in_order() {
    let dir = TempDir::new("trace-paging");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store, fast_config()).await;

    let record = engine
        .start_account_inspection(fake_request(
            "p1",
            success_scenario("0x1", "0x1", 0),
            RawMethod::ChainId,
        ))
        .await
        .expect("start");
    until_terminal(&engine, record.id).await;

    let full = engine
        .trace_page(record.id, None, 500)
        .await
        .expect("trace")
        .expect("page");
    assert!(
        full.entries.len() >= 6,
        "expected a meaningful trace, got {} entries",
        full.entries.len()
    );
    let total = full.entries.len();
    assert!(
        full.next_after.is_none(),
        "a large-enough limit returns the whole trace"
    );

    // Walk in pages of 3.
    let mut collected = Vec::new();
    let mut cursor: Option<i64> = None;
    for _ in 0..10 {
        let page = engine
            .trace_page(record.id, cursor, 3)
            .await
            .expect("trace")
            .expect("page");
        if page.entries.is_empty() {
            break;
        }
        collected.extend(
            page.entries
                .iter()
                .map(|entry| (entry.seq, entry.kind.as_str().to_string())),
        );
        cursor = page.next_after;
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!(
        collected.len(),
        total,
        "paging must lose and duplicate nothing"
    );
    let sequences: Vec<i64> = collected.iter().map(|(seq, _)| *seq).collect();
    let mut sorted = sequences.clone();
    sorted.sort_unstable();
    assert_eq!(
        sequences, sorted,
        "entries must be returned in ascending order"
    );
    let expected: Vec<i64> = (1..=total as i64).collect();
    assert_eq!(
        sequences, expected,
        "sequence numbers are strictly increasing from 1"
    );

    // Cursor past the end returns an empty page.
    let tail = engine
        .trace_page(record.id, Some(total as i64), 3)
        .await
        .expect("trace")
        .expect("page");
    assert!(tail.entries.is_empty());
}

#[tokio::test(start_paused = true)]
async fn trace_of_unknown_operation_is_none() {
    let dir = TempDir::new("trace-unknown");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store, fast_config()).await;
    let page = engine
        .trace_page(foundation::domain::operation::OperationId(42), None, 10)
        .await
        .expect("trace");
    assert!(page.is_none());
}
