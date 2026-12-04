//! Startup diagnostics for the terminal. Keep the engine's IPC error contract
//! unchanged, but include its sanitized source chain when setup cannot finish.

use std::path::Path;

use engine::domain::error::StructuredError;

pub(super) fn diagnostic(data_dir: &Path, error: &StructuredError) -> String {
    let mut message = format!(
        "Could not initialize local records at {}: {error}",
        data_dir.display()
    );
    for source in &error.sources {
        message.push_str("\n  ");
        message.push_str(&source.origin);
        message.push_str(": ");
        message.push_str(&source.text);
    }
    match error.detail.get("kind").and_then(|kind| kind.as_str()) {
        Some("locked") => message.push_str(
            "\nClose other BlockchainKit instances using this directory, then try again. Do not delete the database or its WAL files.",
        ),
        Some("schema_too_new") => message.push_str(
            "\nOpen this directory with a newer BlockchainKit version. Do not downgrade or delete the database.",
        ),
        _ => {}
    }
    message
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::domain::error::ErrorCode;
    use engine::engine::storage_error;
    use engine::ports::records::StorageError;

    #[test]
    fn locked_directory_reports_the_cause_and_safe_remedy() {
        let message = diagnostic(
            Path::new("app-data/records"),
            &storage_error(StorageError::Locked),
        );
        assert!(message.contains("app-data/records"));
        assert!(message.contains("data directory is locked by another writer"));
        assert!(message.contains("Close other BlockchainKit instances"));
        assert!(message.contains("Do not delete the database or its WAL files"));
    }

    #[test]
    fn newer_schema_reports_both_versions_without_suggesting_a_reset() {
        let message = diagnostic(
            Path::new("app-data/records"),
            &storage_error(StorageError::SchemaTooNew {
                found: 99,
                supported: 21,
            }),
        );
        assert!(message.contains("schema version 99 is newer than supported 21"));
        assert!(message.contains("newer BlockchainKit version"));
        assert!(message.contains("Do not downgrade or delete the database"));
    }

    #[test]
    fn sqlite_and_io_failures_retain_the_underlying_reason() {
        for error in [
            StorageError::Sqlite {
                message: "unable to open database file".into(),
            },
            StorageError::Io {
                message: "Permission denied (os error 13)".into(),
            },
            StorageError::Corrupt {
                reason: "integrity check rejected a page".into(),
            },
            StorageError::InvalidData {
                reason: "result row invalid".into(),
            },
        ] {
            let cause = error.to_string();
            let message = diagnostic(Path::new("app-data/records"), &storage_error(error));
            assert!(message.contains("app-data/records"));
            assert!(message.contains(&cause));
        }
    }

    #[test]
    fn recovery_failures_without_sources_still_report_the_engine_message() {
        let error = StructuredError::new(
            ErrorCode::Storage,
            "observation continuation source missing",
        )
        .with_detail(serde_json::json!({ "internal_snapshot": "not-a-terminal-diagnostic" }));
        let message = diagnostic(Path::new("app-data/records"), &error);
        assert!(message.contains("observation continuation source missing"));
        assert!(!message.contains("not-a-terminal-diagnostic"));
    }
}
