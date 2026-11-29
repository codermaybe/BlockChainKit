use super::*;
use crate::domain::address_book::AddressLabel;
pub(super) async fn list(store: &SqliteStore) -> Result<Vec<AddressLabel>, StorageError> {
    let conn = store.conn.clone();
    run_blocking(move || {
        let guard = conn.blocking_lock();
        let mut statement = guard.prepare("SELECT chain_id,address,label FROM address_label ORDER BY label,chain_id,address LIMIT 257").map_err(sqlite_err)?;
        let labels = statement.query_map([], |row| Ok(AddressLabel { chain_id: row.get(0)?, address: row.get(1)?, label: row.get(2)? })).map_err(sqlite_err)?.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)?;
        if labels.len() > 256 { return Err(StorageError::Corrupt { reason: "Address label capacity exceeded".into() }); }
        Ok(labels)
    }).await
}
pub(super) async fn save(store: &SqliteStore, label: AddressLabel) -> Result<(), StorageError> {
    let conn = store.conn.clone();
    run_blocking(move || {
        let mut guard = conn.blocking_lock();
        let tx = guard.transaction().map_err(sqlite_err)?;
        let count: i64 = tx.query_row("SELECT count(*) FROM address_label WHERE NOT(chain_id=?1 AND address=?2)", params![label.chain_id,label.address], |row| row.get(0)).map_err(sqlite_err)?;
        if count >= 256 { return Err(StorageError::InvalidData { reason: "The address book is limited to 256 labels".into() }); }
        tx.execute("INSERT INTO address_label(chain_id,address,label) VALUES(?1,?2,?3) ON CONFLICT(chain_id,address) DO UPDATE SET label=excluded.label", params![label.chain_id,label.address,label.label]).map_err(sqlite_err)?;
        tx.commit().map_err(sqlite_err)
    }).await
}
pub(super) async fn delete(
    store: &SqliteStore,
    chain_id: String,
    address: String,
) -> Result<(), StorageError> {
    let conn = store.conn.clone();
    run_blocking(move || {
        conn.blocking_lock()
            .execute(
                "DELETE FROM address_label WHERE chain_id=?1 AND address=?2",
                params![chain_id, address],
            )
            .map_err(sqlite_err)?;
        Ok(())
    })
    .await
}
