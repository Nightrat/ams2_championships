use super::*;

fn tmp_dir(tag: &str) -> PathBuf {
    let ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("ams2_written_story_{tag}_{ns}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A folder save, the only kind that can keep a written story beside itself.
fn folder_save(dir: &Path, name: &str) -> PathBuf {
    let career = crate::career::saves::save_path(dir, name);
    crate::career::saves::prepare_save_dir(&career).unwrap();
    fs::write(&career, r#"{"sessions":[],"championships":[]}"#).unwrap();
    career
}

fn piece(facts: &str, text: &str) -> WrittenPiece {
    WrittenPiece {
        facts: facts.into(),
        text: text.into(),
        model: "vendor/writer".into(),
    }
}

#[test]
fn test_a_piece_is_shown_only_while_its_facts_match() {
    let dir = tmp_dir("match");
    let career = folder_save(&dir, "career");
    assert_eq!(read(&career), WrittenStory::default(), "no file is an empty story");

    write_piece(&career, "round:s1:1", piece("aaa", "Senna took the win.")).unwrap();
    write_piece(&career, "career", piece("bbb", "A career in three seasons.")).unwrap();
    let story = read(&career);
    assert_eq!(story.text("round:s1:1", "aaa"), Some("Senna took the win."));
    assert_eq!(story.text("round:s1:1", "changed"), None, "facts changed: not shown");
    assert_eq!(story.text("career", "bbb"), Some("A career in three seasons."));

    // Written again from the new facts, the piece is replaced.
    write_piece(&career, "round:s1:1", piece("ccc", "Prost took the win.")).unwrap();
    assert_eq!(read(&career).text("round:s1:1", "ccc"), Some("Prost took the win."));
    assert_eq!(read(&career).pieces.len(), 2);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_an_unreadable_story_is_never_written_over_or_removed() {
    let dir = tmp_dir("unreadable");
    let career = folder_save(&dir, "career");
    let file = path(&career).unwrap();
    fs::write(&file, "{ not json").unwrap();
    assert_eq!(read(&career), WrittenStory::default(), "shown as no story");
    assert!(write_piece(&career, "career", piece("a", "text")).is_err());
    assert!(clear(&career).is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), "{ not json");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_a_story_with_a_byte_order_mark_still_reads() {
    let dir = tmp_dir("bom");
    let career = folder_save(&dir, "career");
    fs::write(
        path(&career).unwrap(),
        "\u{feff}{\"pieces\":{\"career\":{\"facts\":\"f\",\"text\":\"t\"}}}",
    )
    .unwrap();
    assert_eq!(read(&career).text("career", "f"), Some("t"));
    write_piece(&career, "review:s1", piece("g", "u")).unwrap();
    assert_eq!(read(&career).pieces.len(), 2);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_clearing_forgets_every_piece() {
    let dir = tmp_dir("clear");
    let career = folder_save(&dir, "career");
    assert_eq!(clear(&career), Ok(0), "nothing written yet");
    write_piece(&career, "a", piece("1", "x")).unwrap();
    write_piece(&career, "b", piece("2", "y")).unwrap();
    assert_eq!(clear(&career), Ok(2));
    assert_eq!(read(&career), WrittenStory::default());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_a_flat_save_has_no_written_story() {
    let dir = tmp_dir("flat");
    let career = dir.join("old_career.json");
    fs::write(&career, "{}").unwrap();
    assert_eq!(path(&career), None);
    assert!(write_piece(&career, "career", piece("a", "b")).is_err());
    assert_eq!(clear(&career), Ok(0));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_the_fingerprint_is_pinned() {
    // It decides whether a paid-for text is shown, so it must not move with the toolchain.
    assert_eq!(fingerprint("facts"), fingerprint("facts"));
    assert_ne!(fingerprint("facts"), fingerprint("facts."));
    assert_eq!(fingerprint(""), "af64724c8602eb6e");
}
