//! Zip archives with **stored** (uncompressed) entries and ZIP64, written and read by hand.
//!
//! Used for the livery-pack export (`roster::livery_packs`): some 24 GB of `.dds` textures in a
//! few thousand files. The textures are block-compressed already, so deflate would save little
//! and cost a crate and a lot of time; storing them keeps this to headers and a CRC. ZIP64 is
//! what lets one archive pass 4 GB, and is read by Windows Explorer, 7-Zip and every common tool.
//!
//! Each entry's CRC is not known until its bytes have been read, so the writer leaves it zero in
//! the local header and seeks back to fill it in. No data descriptors are written, so readers that
//! stream an archive without its central directory read it too. The reader takes only what such an
//! archive holds: stored entries, no encryption, one disk.

use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::SystemTime;

const LOCAL_SIG: u32 = 0x0403_4b50;
const CENTRAL_SIG: u32 = 0x0201_4b50;
const EOCD_SIG: u32 = 0x0605_4b50;
const ZIP64_EOCD_SIG: u32 = 0x0606_4b50;
const ZIP64_LOCATOR_SIG: u32 = 0x0706_4b50;
/// General-purpose flag 11: the name is UTF-8.
const UTF8_NAME: u16 = 1 << 11;
/// A 32-bit field that says "see the ZIP64 extra field".
const MAX32: u64 = 0xFFFF_FFFF;
/// The ZIP64 extended-information extra field's id.
const ZIP64_EXTRA: u16 = 0x0001;
/// "Version needed to extract": 2.0 for a plain stored entry, 4.5 once ZIP64 is involved.
const VERSION: u16 = 20;
const VERSION_ZIP64: u16 = 45;
/// Bytes copied at a time.
const BLOCK: usize = 1 << 20;

const fn crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
}
const CRC_TABLE: [u32; 256] = crc_table();

/// CRC-32 (IEEE), the one zip and PNG use, a block at a time.
#[derive(Clone, Copy)]
pub struct Crc32(u32);

impl Default for Crc32 {
    fn default() -> Self {
        Self(0xFFFF_FFFF)
    }
}

impl Crc32 {
    pub fn update(&mut self, data: &[u8]) {
        for &b in data {
            self.0 = CRC_TABLE[((self.0 ^ b as u32) & 0xFF) as usize] ^ (self.0 >> 8);
        }
    }

    pub fn finish(self) -> u32 {
        !self.0
    }
}

/// CRC-32 of one buffer.
pub fn crc32(data: &[u8]) -> u32 {
    let mut c = Crc32::default();
    c.update(data);
    c.finish()
}

/// A moment as an MS-DOS time and date, in local time as zip tools show it. Before 1980, or
/// unknown, it is 1980-01-01 00:00 — the earliest a DOS date can say.
fn dos_time(modified: Option<SystemTime>) -> (u16, u16) {
    let secs = modified
        .and_then(|m| m.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64);
    let t = crate::format::local(secs);
    if t.year < 1980 {
        return (0, (1 << 5) | 1);
    }
    let time = (t.hour << 11) | (t.minute << 5) | (t.second / 2);
    let date = (((t.year - 1980).min(127) as u32) << 9) | (t.month << 5) | t.day;
    (time as u16, date as u16)
}

struct Written {
    name: String,
    crc: u32,
    size: u64,
    offset: u64,
    time: u16,
    date: u16,
}

/// Writes an archive, one entry at a time, then its central directory ([`Writer::finish`]).
pub struct Writer {
    out: BufWriter<File>,
    at: u64,
    entries: Vec<Written>,
    /// From which value a size or offset goes into a ZIP64 field: [`MAX32`], except in the
    /// tests, which cannot write 4 GB to prove the ZIP64 records are read back.
    limit: u64,
    /// From how many entries the count goes into the ZIP64 end record.
    count_limit: u64,
}

fn put16(b: &mut Vec<u8>, v: u16) {
    b.extend_from_slice(&v.to_le_bytes());
}
fn put32(b: &mut Vec<u8>, v: u32) {
    b.extend_from_slice(&v.to_le_bytes());
}
fn put64(b: &mut Vec<u8>, v: u64) {
    b.extend_from_slice(&v.to_le_bytes());
}
impl Writer {
    /// Creates (or truncates) the archive file.
    pub fn create(path: &Path) -> io::Result<Self> {
        Ok(Self {
            out: BufWriter::with_capacity(BLOCK, File::create(path)?),
            at: 0,
            entries: Vec::new(),
            limit: MAX32,
            count_limit: 0xFFFF,
        })
    }

    /// A writer that puts sizes and offsets from `limit` and counts from `count_limit` into
    /// ZIP64 fields — which a reader takes the same way, since it goes by the 32-bit field
    /// saying so.
    #[cfg(test)]
    pub(crate) fn create_with_limits(path: &Path, limit: u64, count_limit: u64) -> io::Result<Self> {
        Ok(Self { limit, count_limit, ..Self::create(path)? })
    }

    /// A 32-bit field: the value, or "see ZIP64" from the limit on.
    fn field32(&self, v: u64) -> u32 {
        if v >= self.limit {
            MAX32 as u32
        } else {
            v as u32
        }
    }

    /// Adds `len` bytes read from `data` as the entry `name` (`/`-separated). Fails if `data` ends
    /// early or runs on, so a file changing while it is read is never stored wrong.
    pub fn add(&mut self, name: &str, modified: Option<SystemTime>, data: &mut impl Read, len: u64) -> io::Result<()> {
        let (time, date) = dos_time(modified);
        let offset = self.at;
        let big = len >= self.limit;
        let mut h = Vec::with_capacity(30 + name.len() + 20);
        put32(&mut h, LOCAL_SIG);
        put16(&mut h, if big || offset >= self.limit { VERSION_ZIP64 } else { VERSION });
        put16(&mut h, UTF8_NAME);
        put16(&mut h, 0); // stored
        put16(&mut h, time);
        put16(&mut h, date);
        put32(&mut h, 0); // the CRC, filled in below
        put32(&mut h, if big { MAX32 as u32 } else { len as u32 });
        put32(&mut h, if big { MAX32 as u32 } else { len as u32 });
        put16(&mut h, name.len() as u16);
        put16(&mut h, if big { 20 } else { 0 });
        h.extend_from_slice(name.as_bytes());
        if big {
            put16(&mut h, ZIP64_EXTRA);
            put16(&mut h, 16);
            put64(&mut h, len);
            put64(&mut h, len);
        }
        self.out.write_all(&h)?;

        let mut crc = Crc32::default();
        let mut buf = vec![0u8; BLOCK];
        let mut copied = 0u64;
        loop {
            let n = data.read(&mut buf)?;
            if n == 0 {
                break;
            }
            copied += n as u64;
            if copied > len {
                break;
            }
            crc.update(&buf[..n]);
            self.out.write_all(&buf[..n])?;
        }
        if copied != len {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{name} changed size while it was being read"),
            ));
        }
        let crc = crc.finish();
        self.out.seek(SeekFrom::Start(offset + 14))?;
        self.out.write_all(&crc.to_le_bytes())?;
        self.out.seek(SeekFrom::End(0))?;
        self.at = offset + h.len() as u64 + len;
        self.entries.push(Written { name: name.to_string(), crc, size: len, offset, time, date });
        Ok(())
    }

    /// Writes the central directory and its end records, and flushes the file to disk.
    pub fn finish(mut self) -> io::Result<()> {
        let start = self.at;
        let mut cd = Vec::new();
        for e in &self.entries {
            let mut extra = Vec::new();
            if e.size >= self.limit {
                put64(&mut extra, e.size);
                put64(&mut extra, e.size);
            }
            if e.offset >= self.limit {
                put64(&mut extra, e.offset);
            }
            put32(&mut cd, CENTRAL_SIG);
            put16(&mut cd, VERSION_ZIP64); // made by: 4.5, MS-DOS attributes
            put16(&mut cd, if extra.is_empty() { VERSION } else { VERSION_ZIP64 });
            put16(&mut cd, UTF8_NAME);
            put16(&mut cd, 0);
            put16(&mut cd, e.time);
            put16(&mut cd, e.date);
            put32(&mut cd, e.crc);
            put32(&mut cd, self.field32(e.size));
            put32(&mut cd, self.field32(e.size));
            put16(&mut cd, e.name.len() as u16);
            put16(&mut cd, if extra.is_empty() { 0 } else { extra.len() as u16 + 4 });
            put16(&mut cd, 0); // comment
            put16(&mut cd, 0); // disk
            put16(&mut cd, 0); // internal attributes
            put32(&mut cd, 0); // external attributes
            put32(&mut cd, self.field32(e.offset));
            cd.extend_from_slice(e.name.as_bytes());
            if !extra.is_empty() {
                put16(&mut cd, ZIP64_EXTRA);
                put16(&mut cd, extra.len() as u16);
                cd.extend_from_slice(&extra);
            }
        }
        let size = cd.len() as u64;
        let count = self.entries.len() as u64;
        let mut end = Vec::new();
        let zip64 = count >= self.count_limit || start >= self.limit || size >= self.limit;
        let count16 = if zip64 && count >= self.count_limit { 0xFFFF } else { count as u16 };
        if zip64 {
            let record_at = start + size;
            put32(&mut end, ZIP64_EOCD_SIG);
            put64(&mut end, 44); // the record's size after this field
            put16(&mut end, VERSION_ZIP64);
            put16(&mut end, VERSION_ZIP64);
            put32(&mut end, 0);
            put32(&mut end, 0);
            put64(&mut end, count);
            put64(&mut end, count);
            put64(&mut end, size);
            put64(&mut end, start);
            put32(&mut end, ZIP64_LOCATOR_SIG);
            put32(&mut end, 0);
            put64(&mut end, record_at);
            put32(&mut end, 1);
        }
        put32(&mut end, EOCD_SIG);
        put16(&mut end, 0);
        put16(&mut end, 0);
        put16(&mut end, count16);
        put16(&mut end, count16);
        put32(&mut end, self.field32(size));
        put32(&mut end, self.field32(start));
        put16(&mut end, 0);
        self.out.write_all(&cd)?;
        self.out.write_all(&end)?;
        let file = self.out.into_inner().map_err(|e| e.into_error())?;
        file.sync_all()
    }
}

/// One entry of an archive being read.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// As the archive spells it, `/`-separated; a folder ends in `/`.
    pub name: String,
    pub size: u64,
    pub crc: u32,
    method: u16,
    flags: u16,
    offset: u64,
}

impl Entry {
    pub fn is_dir(&self) -> bool {
        self.name.ends_with('/')
    }
}

/// An archive open for reading: its central directory, and the file to read entries from.
pub struct Archive {
    file: BufReader<File>,
    pub entries: Vec<Entry>,
}

fn invalid(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("not a zip file this app can read: {what}"))
}

fn le16(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}
fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}
fn le64(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

impl Archive {
    pub fn open(path: &Path) -> io::Result<Self> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        // The end record is 22 bytes plus a comment of at most 65535; the ZIP64 locator sits
        // right before it.
        let tail_len = len.min(22 + 65_535 + 20);
        let tail_at = len - tail_len;
        let mut tail = vec![0u8; tail_len as usize];
        file.seek(SeekFrom::Start(tail_at))?;
        file.read_exact(&mut tail)?;
        let eocd = (0..tail.len().saturating_sub(21))
            .rev()
            .find(|&i| le32(&tail, i) == EOCD_SIG && i + 22 + le16(&tail, i + 20) as usize == tail.len())
            .ok_or_else(|| invalid("no end of central directory"))?;
        let mut count = le16(&tail, eocd + 10) as u64;
        let mut size = le32(&tail, eocd + 12) as u64;
        let mut start = le32(&tail, eocd + 16) as u64;
        if eocd >= 20 && le32(&tail, eocd - 20) == ZIP64_LOCATOR_SIG {
            let record_at = le64(&tail, eocd - 20 + 8);
            let mut rec = [0u8; 56];
            file.seek(SeekFrom::Start(record_at))?;
            file.read_exact(&mut rec)?;
            if le32(&rec, 0) != ZIP64_EOCD_SIG {
                return Err(invalid("a broken ZIP64 end record"));
            }
            count = le64(&rec, 32);
            size = le64(&rec, 40);
            start = le64(&rec, 48);
        }
        if start.checked_add(size).is_none_or(|end| end > len) || size > 1 << 28 {
            return Err(invalid("a central directory outside the file"));
        }
        let mut cd = vec![0u8; size as usize];
        file.seek(SeekFrom::Start(start))?;
        file.read_exact(&mut cd)?;
        let mut entries = Vec::with_capacity(count.min(1 << 20) as usize);
        let mut at = 0usize;
        while entries.len() as u64 != count {
            if at + 46 > cd.len() || le32(&cd, at) != CENTRAL_SIG {
                return Err(invalid("a broken central directory"));
            }
            let flags = le16(&cd, at + 8);
            let method = le16(&cd, at + 10);
            let crc = le32(&cd, at + 16);
            let mut packed = le32(&cd, at + 20) as u64;
            let mut size = le32(&cd, at + 24) as u64;
            let name_len = le16(&cd, at + 28) as usize;
            let extra_len = le16(&cd, at + 30) as usize;
            let comment_len = le16(&cd, at + 32) as usize;
            let mut offset = le32(&cd, at + 42) as u64;
            let name_at = at + 46;
            let extra_at = name_at + name_len;
            let next = extra_at + extra_len + comment_len;
            if next > cd.len() {
                return Err(invalid("a broken central directory"));
            }
            let name = String::from_utf8_lossy(&cd[name_at..extra_at]).into_owned();
            let mut x = extra_at;
            while x + 4 <= extra_at + extra_len {
                let (id, n) = (le16(&cd, x), le16(&cd, x + 2) as usize);
                let body = x + 4;
                if body + n > extra_at + extra_len {
                    break;
                }
                if id == ZIP64_EXTRA {
                    let mut f = body;
                    for field in [&mut size, &mut packed, &mut offset] {
                        if *field == MAX32 && f + 8 <= body + n {
                            *field = le64(&cd, f);
                            f += 8;
                        }
                    }
                }
                x = body + n;
            }
            if method == 0 && packed != size {
                return Err(invalid("a stored entry whose sizes disagree"));
            }
            entries.push(Entry { name, size, crc, method, flags, offset });
            at = next;
        }
        Ok(Self { file: BufReader::with_capacity(BLOCK, file), entries })
    }

    /// The entry named `name`, if the archive has one.
    pub fn find(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.name == name)
    }

    /// A reader of one entry's bytes, which fails at its end if they do not match its CRC.
    /// A compressed or encrypted entry is [`io::ErrorKind::Unsupported`].
    pub fn read(&mut self, e: &Entry) -> io::Result<EntryReader<'_>> {
        if e.flags & 1 != 0 {
            return Err(io::Error::new(io::ErrorKind::Unsupported, format!("{} is encrypted", e.name)));
        }
        if e.method != 0 {
            return Err(io::Error::new(io::ErrorKind::Unsupported, format!("{} is compressed", e.name)));
        }
        let mut h = [0u8; 30];
        self.file.seek(SeekFrom::Start(e.offset))?;
        self.file.read_exact(&mut h)?;
        if le32(&h, 0) != LOCAL_SIG {
            return Err(invalid("a broken local header"));
        }
        let skip = le16(&h, 26) as i64 + le16(&h, 28) as i64;
        self.file.seek_relative(skip)?;
        Ok(EntryReader { inner: (&mut self.file).take(e.size), crc: Crc32::default(), want: e.crc, name: e.name.clone(), checked: false })
    }
}

/// One entry's bytes — see [`Archive::read`].
pub struct EntryReader<'a> {
    inner: io::Take<&'a mut BufReader<File>>,
    crc: Crc32,
    want: u32,
    name: String,
    checked: bool,
}

impl Read for EntryReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.inner.limit();
        let n = self.inner.read(buf)?;
        self.crc.update(&buf[..n]);
        if n == 0 && left > 0 && !buf.is_empty() {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, format!("{} is cut short", self.name)));
        }
        if n as u64 == left && !self.checked {
            self.checked = true;
            if self.crc.finish() != self.want {
                return Err(io::Error::new(io::ErrorKind::InvalidData, format!("{} is damaged (CRC)", self.name)));
            }
        }
        Ok(n)
    }
}

#[cfg(test)]
#[path = "tests/zip.rs"]
mod tests;
