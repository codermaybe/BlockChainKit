use super::*;
use crate::domain::contract_target::ContractTarget;
pub(super) async fn list(
    store: &SqliteStore,
    chain_id: String,
    endpoint: String,
) -> Result<Vec<ContractTarget>, StorageError> {
    let conn = store.conn.clone();
    run_blocking(move || {
        let guard = conn.blocking_lock();
        let mut statement = guard.prepare("SELECT snapshot_json FROM contract_target WHERE id LIKE 'bookmark-v1:%' AND chain_id=?1 AND endpoint_fingerprint=?2 ORDER BY id LIMIT 65").map_err(sqlite_err)?;
        let rows = statement.query_map(params![chain_id, endpoint], |row| row.get::<_, String>(0)).map_err(sqlite_err)?.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)?;
        if rows.len() > 64 { return Err(StorageError::Corrupt { reason: "Saved contract capacity exceeded".into() }); }
        rows.into_iter().map(|row| serde_json::from_str(&row).map_err(|_| StorageError::Corrupt { reason: "Invalid saved contract".into() })).collect()
    }).await
}
pub(super) async fn save(store: &SqliteStore, target: ContractTarget) -> Result<(), StorageError> {
    let conn = store.conn.clone();
    run_blocking(move || {
        let mut guard = conn.blocking_lock();
        let tx = guard.transaction().map_err(sqlite_err)?;
        let count: i64 = tx.query_row("SELECT count(*) FROM contract_target WHERE id LIKE 'bookmark-v1:%' AND id<>?1", [&target.id], |row| row.get(0)).map_err(sqlite_err)?;
        if count >= 64 { return Err(StorageError::InvalidData { reason: "Up to 64 contracts can be saved".into() }); }
        let snapshot = serde_json::to_string(&target).map_err(|_| StorageError::InvalidData { reason: "Cannot encode saved contract".into() })?;
        tx.execute("INSERT INTO contract_target(id,chain_id,endpoint_fingerprint,summary_json,snapshot_json) VALUES(?1,?2,?3,'{}',?4) ON CONFLICT(id) DO UPDATE SET snapshot_json=excluded.snapshot_json", params![target.id,target.chain_id,target.endpoint_fingerprint,snapshot]).map_err(sqlite_err)?;
        tx.commit().map_err(sqlite_err)
    }).await
}
pub(super) async fn delete(store: &SqliteStore, id: String) -> Result<(), StorageError> {
    let conn = store.conn.clone();
    run_blocking(move || {
        conn.blocking_lock()
            .execute("DELETE FROM contract_target WHERE id=?1", [id])
            .map_err(sqlite_err)?;
        Ok(())
    })
    .await
}
