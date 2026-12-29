use super::*;

fn temp(tag: &str) -> std::path::PathBuf {
    let ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("ams2_zip_{tag}_{ns}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

const FILES: &[(&str, &[u8])] = &[
    ("livery_packs.json", b"{\"format\":1}"),
    ("Overrides/m/m.xml", b"<USER_OVERRIDES/>"),
    ("Overrides/m/empty.txt", b""),
    ("Overrides/m/Season/body1.dds", b"DDS \x00\x01\x02 paint, not compressed"),
];

fn write(path: &Path, mut w: Writer) {
    for (name, data) in FILES {
        w.add(name, Some(SystemTime::now()), &mut &data[..], data.len() as u64).unwrap();
    }
    w.finish().unwrap();
    assert!(path.is_file());
}

fn read_back(path: &Path) {
    let mut a = Archive::open(path).unwrap();
    let names: Vec<String> = a.entries.iter().map(|e| e.name.clone()).collect();
    assert_eq!(names, FILES.iter().map(|(n, _)| n.to_string()).collect::<Vec<_>>());
    for (name, data) in FILES {
        let e = a.find(name).unwrap().clone();
        assert_eq!(e.size, data.len() as u64);
        let mut got = Vec::new();
        a.read(&e).unwrap().read_to_end(&mut got).unwrap();
        assert_eq!(&got, data, "{name}");
    }
}

#[test]
fn test_the_crc_is_the_standard_one() {
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    assert_eq!(crc32(b""), 0);
    let mut c = Crc32::default();
    c.update(b"1234");
    c.update(b"56789");
    assert_eq!(c.finish(), 0xCBF4_3926);
}

#[test]
fn test_an_archive_reads_back_what_was_written() {
    let dir = temp("plain");
    let path = dir.join("a.zip");
    write(&path, Writer::create(&path).unwrap());
    read_back(&path);
    // Stored: the archive is the files plus their headers, nothing squeezed.
    let total: usize = FILES.iter().map(|(_, d)| d.len()).sum();
    assert!(std::fs::metadata(&path).unwrap().len() as usize > total);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn test_the_zip64_records_are_written_and_read_back() {
    // Every size, offset and count past its limit, as a 30 GB export of 70,000 files would be.
    let dir = temp("zip64");
    let path = dir.join("a.zip");
    write(&path, Writer::create_with_limits(&path, 0, 0).unwrap());
    let bytes = std::fs::read(&path).unwrap();
    assert!(bytes.windows(4).any(|w| w == ZIP64_EOCD_SIG.to_le_bytes()));
    assert!(bytes.windows(4).any(|w| w == ZIP64_LOCATOR_SIG.to_le_bytes()));
    read_back(&path);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn test_a_damaged_entry_fails_its_crc() {
    let dir = temp("damaged");
    let path = dir.join("a.zip");
    write(&path, Writer::create(&path).unwrap());
    let mut bytes = std::fs::read(&path).unwrap();
    let at = bytes.windows(5).position(|w| w == b"paint").unwrap();
    bytes[at] = b'P';
    std::fs::write(&path, &bytes).unwrap();
    let mut a = Archive::open(&path).unwrap();
    let e = a.find("Overrides/m/Season/body1.dds").unwrap().clone();
    let err = a.read(&e).unwrap().read_to_end(&mut Vec::new()).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn test_a_source_that_changes_size_is_refused() {
    let dir = temp("short");
    let path = dir.join("a.zip");
    let mut w = Writer::create(&path).unwrap();
    assert!(w.add("x", None, &mut &b"abc"[..], 4).is_err());
    let mut w = Writer::create(&path).unwrap();
    assert!(w.add("x", None, &mut &b"abcde"[..], 4).is_err());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn test_what_is_not_a_zip_or_not_stored_is_refused() {
    let dir = temp("refused");
    let path = dir.join("a.zip");
    std::fs::write(&path, b"not a zip at all").unwrap();
    assert_eq!(Archive::open(&path).err().unwrap().kind(), io::ErrorKind::InvalidData);
    write(&path, Writer::create(&path).unwrap());
    let mut a = Archive::open(&path).unwrap();
    let mut e = a.entries[1].clone();
    e.method = 8; // deflate, as another tool would pack it
    assert_eq!(a.read(&e).err().unwrap().kind(), io::ErrorKind::Unsupported);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn test_dos_times_are_local_and_start_in_1980() {
    assert_eq!(dos_time(None), (0, (1 << 5) | 1));
    let (_, date) = dos_time(Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_766_000_000)));
    assert_eq!(1980 + (date >> 9), 2025);
}
