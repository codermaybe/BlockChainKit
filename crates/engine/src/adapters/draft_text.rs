//! Read an explicitly selected, bounded text file into an ephemeral draft.
use crate::domain::error::{StructuredError, invalid_request};
use std::{fs::File, io::Read, path::Path};

pub fn read(path: &str) -> Result<String, StructuredError> {
    const LIMIT: u64 = 256 * 1024;
    if path.len() > 4096 || path.chars().any(char::is_control) || !Path::new(path).is_absolute() {
        return Err(invalid_request("select an absolute CSV or TXT file path"));
    }
    if !Path::new(path)
        .extension()
        .and_then(|value| value.to_str())
        .is_some_and(|value| value.eq_ignore_ascii_case("txt") || value.eq_ignore_ascii_case("csv"))
    {
        return Err(invalid_request(
            "only CSV and TXT draft files are supported",
        ));
    }
    let metadata =
        std::fs::metadata(path).map_err(|_| invalid_request("cannot read the selected file"))?;
    if !metadata.is_file() || metadata.len() > LIMIT {
        return Err(invalid_request(
            "select a regular text file no larger than 256 KiB",
        ));
    }
    let file = File::open(path).map_err(|_| invalid_request("cannot open the selected file"))?;
    if !file
        .metadata()
        .map_err(|_| invalid_request("cannot inspect the selected file"))?
        .is_file()
    {
        return Err(invalid_request("select a regular text file"));
    }
    let mut bytes = Vec::new();
    file.take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| invalid_request("cannot read the selected file"))?;
    if bytes.len() as u64 > LIMIT {
        return Err(invalid_request("draft file exceeds 256 KiB"));
    }
    let text = String::from_utf8(bytes)
        .map_err(|_| invalid_request("draft file must use UTF-8 encoding"))?;
    if text.contains('\0') {
        return Err(invalid_request("draft file contains binary data"));
    }
    Ok(text
        .strip_prefix('\u{feff}')
        .unwrap_or(&text)
        .replace("\r\n", "\n"))
}
