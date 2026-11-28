use engine::interface::read_draft_text;

#[test]
fn draft_import_is_utf8_bounded_and_does_not_change_the_file() {
    let dir = std::env::temp_dir().join(format!("bk-draft-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&dir).unwrap();
    let file = dir.join("rows.csv");
    std::fs::write(&file, "\u{feff}address,amount\r\n0xabc,1\r\n").unwrap();
    assert_eq!(
        read_draft_text(file.to_str().unwrap()).unwrap(),
        "address,amount\n0xabc,1\n"
    );
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .starts_with('\u{feff}')
    );
    std::fs::write(&file, [0xff, 0xfe]).unwrap();
    assert!(read_draft_text(file.to_str().unwrap()).is_err());
    std::fs::write(&file, vec![b'x'; 256 * 1024 + 1]).unwrap();
    assert!(read_draft_text(file.to_str().unwrap()).is_err());
    assert!(read_draft_text("relative.csv").is_err());
    assert!(read_draft_text(dir.to_str().unwrap()).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}
