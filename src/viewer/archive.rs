//! Safe bounded ZIP / TAR / GZIP archive inspector & single-entry previewer.

use crate::*;
use anyhow::bail;
use std::io::{BufReader, Read, Seek};
use std::os::unix::fs::FileExt;

const MAX_ARCHIVE_ENTRIES: usize = 100_000;
const MAX_PREVIEW_BYTES: usize = 8 * 1024 * 1024;
const MAX_INSPECT_DECOMPRESS_BYTES: u64 = 64 * 1024 * 1024;
const MAX_INFLATION_RATIO: u64 = 100;
const MAX_CENTRAL_DIR_BYTES: usize = 64 * 1024 * 1024;
const MAX_PAX_HEADER_BYTES: u64 = 64 * 1024;

struct BoundedReader<R> {
    inner: R,
    read_bytes: u64,
    limit: u64,
    exceeded: bool,
}

impl<R> BoundedReader<R> {
    fn new(inner: R, limit: u64) -> Self {
        Self {
            inner,
            read_bytes: 0,
            limit,
            exceeded: false,
        }
    }
}

impl<R: Read> Read for BoundedReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.read_bytes >= self.limit {
            self.exceeded = true;
            return Ok(0);
        }
        let remaining = (self.limit - self.read_bytes) as usize;
        let max_take = buf.len().min(remaining);
        let n = self.inner.read(&mut buf[..max_take])?;
        if n == 0 {
            return Ok(0);
        }
        self.read_bytes = self.read_bytes.saturating_add(n as u64);
        Ok(n)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(dead_code)]
pub(crate) enum ArchiveKind {
    Zip,
    Tar,
    Gzip,
    TarGz,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct ArchiveEntry {
    pub(crate) path: String,
    pub(crate) is_dir: bool,
    pub(crate) compressed_size: u64,
    pub(crate) uncompressed_size: u64,
    pub(crate) encrypted: bool,
    pub(crate) unsupported_method: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct ArchiveEntryPreview {
    pub(crate) path: String,
    pub(crate) text: Option<String>,
    pub(crate) hex_preview: Option<Vec<u8>>,
    pub(crate) image_bytes: Option<(Vec<u8>, u32, u32)>,
    pub(crate) error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct ArchiveDocumentState {
    pub(crate) path: PathBuf,
    pub(crate) stamp: FileStamp,
    pub(crate) kind: ArchiveKind,
    pub(crate) entries: Vec<ArchiveEntry>,
    pub(crate) truncated: bool,
    pub(crate) error: Option<String>,
}

#[derive(Debug, Clone)]
struct ZipCdRecord {
    entry: ArchiveEntry,
    method: u16,
    local_header_offset: u64,
    is_zip64: bool,
}

fn sanitize_archive_path(raw: &str) -> String {
    let cleaned = raw.replace(['\0', '\\'], "/");
    let is_dir = cleaned.ends_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for seg in cleaned.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            parts.pop();
            continue;
        }
        parts.push(seg);
    }
    let mut joined = parts.join("/");
    if is_dir && !joined.is_empty() {
        joined.push('/');
    }
    joined
}

fn le_u16(b: &[u8], off: usize) -> Option<u16> {
    let slice = b.get(off..off + 2)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn le_u32(b: &[u8], off: usize) -> Option<u32> {
    let slice = b.get(off..off + 4)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn le_u64(b: &[u8], off: usize) -> Option<u64> {
    let slice = b.get(off..off + 8)?;
    Some(u64::from_le_bytes([
        slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
    ]))
}

fn read_exact_at(file: &fs::File, offset: u64, len: usize) -> Result<Vec<u8>> {
    let mut buf = vec![0u8; len];
    let mut filled = 0usize;
    while filled < len {
        let n = file.read_at(&mut buf[filled..], offset + filled as u64)?;
        if n == 0 {
            bail!("Unexpected EOF while reading archive");
        }
        filled += n;
    }
    Ok(buf)
}

fn detect_archive_kind(path: &Path) -> Result<ArchiveKind> {
    let file = fs::File::open(path)?;
    let mut header = [0u8; 512];
    let n = file.read_at(&mut header, 0)?;
    let head = &header[..n];

    if head.starts_with(b"PK\x03\x04")
        || head.starts_with(b"PK\x05\x06")
        || head.starts_with(b"PK\x07\x08")
    {
        return Ok(ArchiveKind::Zip);
    }
    if head.starts_with(&[0x1F, 0x8B]) {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
            return Ok(ArchiveKind::TarGz);
        }
        // Probe first 512 decompressed bytes for USTAR magic (`ustar` at 257..262).
        if let Ok(f2) = fs::File::open(path) {
            let mut gz = flate2::read::MultiGzDecoder::new(BufReader::new(f2));
            let mut probe = [0u8; 512];
            let mut read = 0usize;
            while read < probe.len() {
                match gz.read(&mut probe[read..]) {
                    Ok(0) | Err(_) => break,
                    Ok(k) => read += k,
                }
            }
            if read >= 263 && &probe[257..262] == b"ustar" {
                return Ok(ArchiveKind::TarGz);
            }
        }
        return Ok(ArchiveKind::Gzip);
    }
    if n >= 263 && &head[257..262] == b"ustar" {
        return Ok(ArchiveKind::Tar);
    }

    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        Ok(ArchiveKind::TarGz)
    } else if name.ends_with(".tar") {
        Ok(ArchiveKind::Tar)
    } else if name.ends_with(".gz") {
        Ok(ArchiveKind::Gzip)
    } else {
        Ok(ArchiveKind::Zip)
    }
}

fn parse_zip_central_directory(path: &Path) -> Result<(Vec<ZipCdRecord>, bool)> {
    let file = fs::File::open(path)?;
    let file_len = file.metadata()?.len();
    if file_len < 22 {
        bail!("File is too small to be a ZIP archive");
    }

    let tail_len = file_len.min(65_557) as usize;
    let tail_start = file_len - tail_len as u64;
    let tail = read_exact_at(&file, tail_start, tail_len)?;

    let mut eocd_pos = None;
    let mut i = tail_len.saturating_sub(22);
    loop {
        if tail[i..].starts_with(b"PK\x05\x06") {
            let comment_len = le_u16(&tail, i + 20).unwrap_or(0) as usize;
            if i + 22 + comment_len == tail_len {
                eocd_pos = Some(i);
                break;
            }
        }
        if i == 0 {
            break;
        }
        i -= 1;
    }

    let eocd_idx = eocd_pos.ok_or_else(|| anyhow!("ZIP End-of-Central-Directory not found"))?;
    let eocd = &tail[eocd_idx..];
    let cd_size_32 = le_u32(eocd, 12).ok_or_else(|| anyhow!("Invalid EOCD size"))?;
    let cd_offset_32 = le_u32(eocd, 16).ok_or_else(|| anyhow!("Invalid EOCD offset"))?;
    let total_entries_16 = le_u16(eocd, 10).ok_or_else(|| anyhow!("Invalid EOCD count"))?;

    let mut cd_offset = u64::from(cd_offset_32);
    let mut cd_size = u64::from(cd_size_32);
    let mut has_zip64_marker = false;

    if cd_offset_32 == u32::MAX || cd_size_32 == u32::MAX || total_entries_16 == u16::MAX {
        has_zip64_marker = true;
        // Try reading ZIP64 EOCD Locator immediately preceding EOCD (20 bytes).
        if eocd_idx >= 20 {
            let loc = &tail[eocd_idx - 20..eocd_idx];
            if loc.starts_with(b"PK\x06\x07") {
                if let Some(z64_off) = le_u64(loc, 8) {
                    if z64_off.checked_add(56).is_some_and(|end| end <= file_len) {
                        let z64 = read_exact_at(&file, z64_off, 56)?;
                        if z64.starts_with(b"PK\x06\x06") {
                            if let (Some(sz), Some(off)) = (le_u64(&z64, 40), le_u64(&z64, 48)) {
                                cd_size = sz;
                                cd_offset = off;
                            }
                        }
                    }
                }
            }
        }
    }

    if cd_offset > file_len || cd_offset.saturating_add(cd_size) > file_len {
        if has_zip64_marker {
            bail!("ZIP64 central directory offsets exceed file bounds");
        }
        bail!("ZIP central directory out of bounds");
    }

    let read_cd_len = (cd_size as usize).min(MAX_CENTRAL_DIR_BYTES);
    let mut truncated = cd_size as usize > MAX_CENTRAL_DIR_BYTES;
    let cd_buf = read_exact_at(&file, cd_offset, read_cd_len)?;

    let mut records = Vec::new();
    let mut pos = 0usize;
    while pos + 46 <= cd_buf.len() {
        if records.len() >= MAX_ARCHIVE_ENTRIES {
            truncated = true;
            break;
        }
        if &cd_buf[pos..pos + 4] != b"PK\x01\x02" {
            break;
        }
        let gp_flag = le_u16(&cd_buf, pos + 8).unwrap_or(0);
        let method = le_u16(&cd_buf, pos + 10).unwrap_or(0);
        let comp_32 = le_u32(&cd_buf, pos + 20).unwrap_or(0);
        let uncomp_32 = le_u32(&cd_buf, pos + 24).unwrap_or(0);
        let name_len = le_u16(&cd_buf, pos + 28).unwrap_or(0) as usize;
        let extra_len = le_u16(&cd_buf, pos + 30).unwrap_or(0) as usize;
        let comment_len = le_u16(&cd_buf, pos + 32).unwrap_or(0) as usize;
        let local_32 = le_u32(&cd_buf, pos + 42).unwrap_or(0);

        let total_rec = 46 + name_len + extra_len + comment_len;
        if pos + total_rec > cd_buf.len() {
            truncated = true;
            break;
        }
        let raw_name = String::from_utf8_lossy(&cd_buf[pos + 46..pos + 46 + name_len]);
        let path_sanitized = sanitize_archive_path(&raw_name);
        let extra = &cd_buf[pos + 46 + name_len..pos + 46 + name_len + extra_len];

        let mut compressed_size = u64::from(comp_32);
        let mut uncompressed_size = u64::from(uncomp_32);
        let mut local_header_offset = u64::from(local_32);
        let is_zip64 = comp_32 == u32::MAX || uncomp_32 == u32::MAX || local_32 == u32::MAX;

        if is_zip64 {
            let mut ep = 0usize;
            while ep + 4 <= extra.len() {
                let id = le_u16(extra, ep).unwrap_or(0);
                let sz = le_u16(extra, ep + 2).unwrap_or(0) as usize;
                let data_start = ep + 4;
                if data_start + sz > extra.len() {
                    break;
                }
                if id == 0x0001 {
                    let mut field_off = data_start;
                    if uncomp_32 == u32::MAX && field_off + 8 <= data_start + sz {
                        uncompressed_size = le_u64(extra, field_off).unwrap_or(uncompressed_size);
                        field_off += 8;
                    }
                    if comp_32 == u32::MAX && field_off + 8 <= data_start + sz {
                        compressed_size = le_u64(extra, field_off).unwrap_or(compressed_size);
                        field_off += 8;
                    }
                    if local_32 == u32::MAX && field_off + 8 <= data_start + sz {
                        local_header_offset =
                            le_u64(extra, field_off).unwrap_or(local_header_offset);
                    }
                    break;
                }
                ep = data_start + sz;
            }
        }

        let is_dir = path_sanitized.ends_with('/');
        let encrypted = (gp_flag & 0x0001) != 0;
        let unsupported_method = is_zip64 || (method != 0 && method != 8);

        if !path_sanitized.is_empty() {
            records.push(ZipCdRecord {
                entry: ArchiveEntry {
                    path: path_sanitized,
                    is_dir,
                    compressed_size,
                    uncompressed_size,
                    encrypted,
                    unsupported_method,
                },
                method,
                local_header_offset,
                is_zip64,
            });
        }
        pos += total_rec;
    }

    Ok((records, truncated))
}

fn parse_tar_octal(field: &[u8]) -> u64 {
    if field.first().is_some_and(|&b| (b & 0x80) != 0) {
        // GNU base-256 big-endian integer (unsigned positive sizes only).
        let mut val = u64::from(field[0] & 0x7F);
        for &b in &field[1..] {
            val = val.saturating_mul(256).saturating_add(u64::from(b));
        }
        return val;
    }
    let s = std::str::from_utf8(field)
        .unwrap_or("")
        .trim_matches(|c: char| c == '\0' || c.is_ascii_whitespace());
    u64::from_str_radix(s, 8).unwrap_or(0)
}

#[derive(Default)]
struct PaxOverrides {
    next_path: Option<String>,
    next_size: Option<u64>,
    global_path: Option<String>,
    global_size: Option<u64>,
}

fn parse_pax_records(raw: &[u8], is_global: bool, pax: &mut PaxOverrides) {
    let mut pos = 0usize;
    while pos < raw.len() {
        let rest = &raw[pos..];
        let Some(space_rel) = rest.iter().position(|&b| b == b' ') else {
            break;
        };
        let len_str = std::str::from_utf8(&rest[..space_rel]).unwrap_or("");
        let Ok(rec_len) = len_str.parse::<usize>() else {
            break;
        };
        if rec_len <= space_rel + 1 || pos + rec_len > raw.len() {
            break;
        }
        let kv_slice = &rest[space_rel + 1..rec_len];
        let kv_trimmed = kv_slice.strip_suffix(b"\n").unwrap_or(kv_slice);
        if let Some(eq_rel) = kv_trimmed.iter().position(|&b| b == b'=') {
            let key = std::str::from_utf8(&kv_trimmed[..eq_rel]).unwrap_or("");
            let val = String::from_utf8_lossy(&kv_trimmed[eq_rel + 1..]).into_owned();
            match key {
                "path" => {
                    if is_global {
                        pax.global_path = Some(val);
                    } else {
                        pax.next_path = Some(val);
                    }
                }
                "size" => {
                    if let Ok(sz) = val.trim().parse::<u64>() {
                        if is_global {
                            pax.global_size = Some(sz);
                        } else {
                            pax.next_size = Some(sz);
                        }
                    }
                }
                _ => {}
            }
        }
        pos += rec_len;
    }
}

fn skip_exact<R: Read>(reader: &mut R, mut bytes: u64) -> Result<()> {
    let mut sink = [0u8; 4096];
    while bytes > 0 {
        let want = (bytes as usize).min(sink.len());
        let n = reader.read(&mut sink[..want])?;
        if n == 0 {
            break;
        }
        bytes -= n as u64;
    }
    Ok(())
}

fn read_bounded<R: Read>(reader: &mut R, len: u64, cap: usize) -> Result<Vec<u8>> {
    let take_len = (len as usize).min(cap);
    let mut out = vec![0u8; take_len];
    let mut filled = 0usize;
    while filled < take_len {
        let n = reader.read(&mut out[filled..])?;
        if n == 0 {
            out.truncate(filled);
            break;
        }
        filled += n;
    }
    if len > take_len as u64 {
        skip_exact(reader, len - take_len as u64)?;
    }
    Ok(out)
}

fn inspect_tar_stream<R: Read>(reader: &mut R) -> Result<(Vec<ArchiveEntry>, bool)> {
    inspect_tar_inner(reader, |r, bytes| skip_exact(r, bytes), None)
}

fn inspect_tar_file(file: &mut fs::File, file_len: u64) -> Result<(Vec<ArchiveEntry>, bool)> {
    let mut reader = BufReader::new(file);
    inspect_tar_inner(
        &mut reader,
        |r, bytes| {
            let cur = r.stream_position()?;
            if cur >= file_len {
                return Ok(());
            }
            let target = cur.saturating_add(bytes).min(file_len);
            let _ = r.seek(std::io::SeekFrom::Start(target))?;
            Ok(())
        },
        Some(file_len),
    )
}

fn inspect_tar_inner<R: Read>(
    reader: &mut R,
    mut skip_fn: impl FnMut(&mut R, u64) -> Result<()>,
    file_len: Option<u64>,
) -> Result<(Vec<ArchiveEntry>, bool)> {
    let mut entries = Vec::new();
    let mut truncated = false;
    let mut header = [0u8; 512];
    let mut zero_blocks = 0usize;
    let mut next_long_name: Option<String> = None;
    let mut pax = PaxOverrides::default();
    let mut logical_offset = 0u64;

    loop {
        if file_len.is_some_and(|len| logical_offset >= len) {
            break;
        }
        let mut filled = 0usize;
        while filled < 512 {
            let n = reader.read(&mut header[filled..])?;
            if n == 0 {
                break;
            }
            filled += n;
        }
        if filled < 512 {
            break;
        }
        logical_offset = logical_offset.saturating_add(512);
        if header.iter().all(|&b| b == 0) {
            zero_blocks += 1;
            if zero_blocks >= 2 {
                break;
            }
            continue;
        }
        zero_blocks = 0;

        let raw_size = parse_tar_octal(&header[124..136]);
        let typeflag = header[156];

        if typeflag == b'L' {
            let raw_name = read_bounded(reader, raw_size, 16 * 1024)?;
            let pad = (512 - (raw_size % 512)) % 512;
            skip_fn(reader, pad)?;
            logical_offset = logical_offset.saturating_add(raw_size.saturating_add(pad));
            next_long_name = Some(
                String::from_utf8_lossy(&raw_name)
                    .trim_end_matches('\0')
                    .to_owned(),
            );
            continue;
        }

        if typeflag == b'x' || typeflag == b'g' {
            let raw_pax = read_bounded(reader, raw_size, MAX_PAX_HEADER_BYTES as usize)?;
            let pad = (512 - (raw_size % 512)) % 512;
            skip_fn(reader, pad)?;
            logical_offset = logical_offset.saturating_add(raw_size.saturating_add(pad));
            parse_pax_records(&raw_pax, typeflag == b'g', &mut pax);
            continue;
        }

        let size = pax.next_size.take().or(pax.global_size).unwrap_or(raw_size);
        let pax_path = pax.next_path.take();
        let long_name = next_long_name.take();

        let raw_path = if let Some(p) = pax_path {
            p
        } else if let Some(long_name) = long_name {
            long_name
        } else if let Some(gp) = pax.global_path.clone() {
            gp
        } else {
            let name_part =
                String::from_utf8_lossy(header[0..100].split(|&b| b == 0).next().unwrap_or(&[]));
            let prefix_part =
                String::from_utf8_lossy(header[345..500].split(|&b| b == 0).next().unwrap_or(&[]));
            if prefix_part.is_empty() {
                name_part.into_owned()
            } else {
                format!("{prefix_part}/{name_part}")
            }
        };

        let is_dir = typeflag == b'5' || raw_path.ends_with('/');
        let mut clean_path = sanitize_archive_path(&raw_path);
        if is_dir && !clean_path.is_empty() && !clean_path.ends_with('/') {
            clean_path.push('/');
        }

        if !clean_path.is_empty() {
            if entries.len() >= MAX_ARCHIVE_ENTRIES {
                truncated = true;
                break;
            }
            entries.push(ArchiveEntry {
                path: clean_path,
                is_dir,
                compressed_size: size,
                uncompressed_size: size,
                encrypted: false,
                unsupported_method: false,
            });
        }

        let padded = size.div_ceil(512).saturating_mul(512);
        skip_fn(reader, padded)?;
        logical_offset = logical_offset.saturating_add(padded);
    }

    Ok((entries, truncated))
}

#[allow(dead_code)]
pub(crate) fn inspect_archive(path: &Path, stamp: FileStamp) -> ArchiveDocumentState {
    let kind = match detect_archive_kind(path) {
        Ok(k) => k,
        Err(err) => {
            return ArchiveDocumentState {
                path: path.to_path_buf(),
                stamp,
                kind: ArchiveKind::Zip,
                entries: Vec::new(),
                truncated: false,
                error: Some(err.to_string()),
            };
        }
    };

    match kind {
        ArchiveKind::Zip => match parse_zip_central_directory(path) {
            Ok((records, truncated)) => ArchiveDocumentState {
                path: path.to_path_buf(),
                stamp,
                kind,
                entries: records.into_iter().map(|r| r.entry).collect(),
                truncated,
                error: None,
            },
            Err(err) => ArchiveDocumentState {
                path: path.to_path_buf(),
                stamp,
                kind,
                entries: Vec::new(),
                truncated: false,
                error: Some(err.to_string()),
            },
        },
        ArchiveKind::Tar => match fs::File::open(path) {
            Ok(mut file) => {
                let file_len = file.metadata().map(|m| m.len()).unwrap_or(stamp.len);
                match inspect_tar_file(&mut file, file_len) {
                    Ok((entries, truncated)) => ArchiveDocumentState {
                        path: path.to_path_buf(),
                        stamp,
                        kind,
                        entries,
                        truncated,
                        error: None,
                    },
                    Err(err) => ArchiveDocumentState {
                        path: path.to_path_buf(),
                        stamp,
                        kind,
                        entries: Vec::new(),
                        truncated: false,
                        error: Some(err.to_string()),
                    },
                }
            }
            Err(err) => ArchiveDocumentState {
                path: path.to_path_buf(),
                stamp,
                kind,
                entries: Vec::new(),
                truncated: false,
                error: Some(err.to_string()),
            },
        },
        ArchiveKind::TarGz => match fs::File::open(path) {
            Ok(file) => {
                let compressed_len = file.metadata().map(|m| m.len()).unwrap_or(stamp.len);
                let limit = compressed_len
                    .max(64)
                    .saturating_mul(MAX_INFLATION_RATIO)
                    .min(MAX_INSPECT_DECOMPRESS_BYTES);
                let gz = flate2::read::MultiGzDecoder::new(BufReader::new(file));
                let mut bounded = BoundedReader::new(gz, limit);
                match inspect_tar_stream(&mut bounded) {
                    Ok((entries, truncated)) => ArchiveDocumentState {
                        path: path.to_path_buf(),
                        stamp,
                        kind,
                        entries,
                        truncated: truncated || bounded.exceeded,
                        error: None,
                    },
                    Err(err) => ArchiveDocumentState {
                        path: path.to_path_buf(),
                        stamp,
                        kind,
                        entries: Vec::new(),
                        truncated: false,
                        error: Some(err.to_string()),
                    },
                }
            }
            Err(err) => ArchiveDocumentState {
                path: path.to_path_buf(),
                stamp,
                kind,
                entries: Vec::new(),
                truncated: false,
                error: Some(err.to_string()),
            },
        },
        ArchiveKind::Gzip => {
            let inner_name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("payload")
                .to_owned();
            ArchiveDocumentState {
                path: path.to_path_buf(),
                stamp,
                kind,
                entries: vec![ArchiveEntry {
                    path: sanitize_archive_path(&inner_name),
                    is_dir: false,
                    compressed_size: stamp.len,
                    uncompressed_size: 0,
                    encrypted: false,
                    unsupported_method: false,
                }],
                truncated: false,
                error: None,
            }
        }
    }
}

fn read_decompressed_capped<R: Read>(
    reader: &mut R,
    compressed_size: u64,
    check_ratio: bool,
) -> Result<Vec<u8>> {
    let ratio_limit = if check_ratio {
        compressed_size
            .max(64)
            .saturating_mul(MAX_INFLATION_RATIO)
            .min(MAX_PREVIEW_BYTES as u64) as usize
    } else {
        MAX_PREVIEW_BYTES
    };
    let hard_cap = ratio_limit.min(MAX_PREVIEW_BYTES);
    let mut out = Vec::new();
    let mut buf = [0u8; 16 * 1024];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        if out.len() + n > hard_cap {
            if check_ratio
                && compressed_size > 0
                && (out.len() + n) as u64
                    > compressed_size.max(64).saturating_mul(MAX_INFLATION_RATIO)
            {
                bail!("Archive entry exceeded 100x inflation ratio guard (zip-bomb protection)");
            }
            bail!("Archive entry preview exceeded 8 MiB limit");
        }
        out.extend_from_slice(&buf[..n]);
    }
    Ok(out)
}

fn build_preview_from_bytes(entry_path: &str, bytes: Vec<u8>) -> ArchiveEntryPreview {
    let p = Path::new(entry_path);
    let magic = detect_magic_kind(&bytes[..bytes.len().min(512)]);
    let looks_image = is_image(p)
        || matches!(
            magic,
            FileMagicKind::Png
                | FileMagicKind::Jpeg
                | FileMagicKind::Gif
                | FileMagicKind::Webp
                | FileMagicKind::Bmp
                | FileMagicKind::Ico
        );
    if looks_image {
        if let Ok(img) = decode_image_bounded(&bytes) {
            return ArchiveEntryPreview {
                path: entry_path.to_owned(),
                text: None,
                hex_preview: None,
                image_bytes: Some((bytes, img.width(), img.height())),
                error: None,
            };
        }
    }
    if !bytes.contains(&0) {
        if let Ok(text) = String::from_utf8(bytes.clone()) {
            return ArchiveEntryPreview {
                path: entry_path.to_owned(),
                text: Some(text),
                hex_preview: None,
                image_bytes: None,
                error: None,
            };
        }
    }
    let hex_len = bytes.len().min(64 * 1024);
    ArchiveEntryPreview {
        path: entry_path.to_owned(),
        text: None,
        hex_preview: Some(bytes[..hex_len].to_vec()),
        image_bytes: None,
        error: None,
    }
}

fn extract_zip_entry(path: &Path, entry_path: &str) -> Result<Vec<u8>> {
    let target = sanitize_archive_path(entry_path);
    let (records, _) = parse_zip_central_directory(path)?;
    let rec = records
        .into_iter()
        .find(|r| r.entry.path == target)
        .ok_or_else(|| anyhow!("Archive entry not found"))?;

    if rec.entry.is_dir {
        bail!("Entry is a directory");
    }
    if rec.entry.encrypted {
        bail!("Encrypted ZIP entries cannot be previewed");
    }
    if rec.is_zip64 || (rec.method != 0 && rec.method != 8) {
        bail!("Unsupported ZIP compression method or ZIP64 entry");
    }
    if rec.entry.uncompressed_size > MAX_PREVIEW_BYTES as u64 {
        bail!("Archive entry exceeds 8 MiB preview limit");
    }
    if rec.method == 8
        && rec.entry.uncompressed_size
            > rec
                .entry
                .compressed_size
                .max(64)
                .saturating_mul(MAX_INFLATION_RATIO)
    {
        bail!("Archive entry exceeded 100x inflation ratio guard (zip-bomb protection)");
    }

    let file = fs::File::open(path)?;
    let file_len = file.metadata()?.len();
    if rec
        .local_header_offset
        .checked_add(30)
        .is_none_or(|end| end > file_len)
    {
        bail!("ZIP local file header out of bounds");
    }
    let lfh = read_exact_at(&file, rec.local_header_offset, 30)?;
    if !lfh.starts_with(b"PK\x03\x04") {
        bail!("Invalid ZIP local file header signature");
    }
    let name_len = le_u16(&lfh, 26).unwrap_or(0) as u64;
    let extra_len = le_u16(&lfh, 28).unwrap_or(0) as u64;
    let data_offset = rec
        .local_header_offset
        .checked_add(30)
        .and_then(|v| v.checked_add(name_len))
        .and_then(|v| v.checked_add(extra_len))
        .ok_or_else(|| anyhow!("ZIP local file header offset overflow"))?;
    if data_offset
        .checked_add(rec.entry.compressed_size)
        .is_none_or(|end| end > file_len)
    {
        bail!("ZIP entry data out of bounds");
    }

    let compressed_cap = (MAX_PREVIEW_BYTES as u64).min(rec.entry.compressed_size) as usize;
    if rec.method == 0 && rec.entry.compressed_size > MAX_PREVIEW_BYTES as u64 {
        bail!("Archive entry exceeds 8 MiB preview limit");
    }
    let raw = read_exact_at(&file, data_offset, compressed_cap)?;

    match rec.method {
        0 => Ok(raw),
        8 => {
            let mut decoder = flate2::read::DeflateDecoder::new(&raw[..]);
            read_decompressed_capped(&mut decoder, rec.entry.compressed_size, true)
        }
        _ => bail!("Unsupported ZIP compression method"),
    }
}

fn extract_tar_entry<R: Read>(reader: &mut R, target: &str) -> Result<Vec<u8>> {
    let mut header = [0u8; 512];
    let mut zero_blocks = 0usize;
    let mut next_long_name: Option<String> = None;
    let mut pax = PaxOverrides::default();

    loop {
        let mut filled = 0usize;
        while filled < 512 {
            let n = reader.read(&mut header[filled..])?;
            if n == 0 {
                break;
            }
            filled += n;
        }
        if filled < 512 {
            break;
        }
        if header.iter().all(|&b| b == 0) {
            zero_blocks += 1;
            if zero_blocks >= 2 {
                break;
            }
            continue;
        }
        zero_blocks = 0;

        let raw_size = parse_tar_octal(&header[124..136]);
        let typeflag = header[156];

        if typeflag == b'L' {
            let raw_name = read_bounded(reader, raw_size, 16 * 1024)?;
            let pad = (512 - (raw_size % 512)) % 512;
            skip_exact(reader, pad)?;
            next_long_name = Some(
                String::from_utf8_lossy(&raw_name)
                    .trim_end_matches('\0')
                    .to_owned(),
            );
            continue;
        }
        if typeflag == b'x' || typeflag == b'g' {
            let raw_pax = read_bounded(reader, raw_size, MAX_PAX_HEADER_BYTES as usize)?;
            let pad = (512 - (raw_size % 512)) % 512;
            skip_exact(reader, pad)?;
            parse_pax_records(&raw_pax, typeflag == b'g', &mut pax);
            continue;
        }

        let size = pax.next_size.take().or(pax.global_size).unwrap_or(raw_size);
        let pax_path = pax.next_path.take();
        let long_name = next_long_name.take();

        let raw_path = if let Some(p) = pax_path {
            p
        } else if let Some(long_name) = long_name {
            long_name
        } else if let Some(gp) = pax.global_path.clone() {
            gp
        } else {
            let name_part =
                String::from_utf8_lossy(header[0..100].split(|&b| b == 0).next().unwrap_or(&[]));
            let prefix_part =
                String::from_utf8_lossy(header[345..500].split(|&b| b == 0).next().unwrap_or(&[]));
            if prefix_part.is_empty() {
                name_part.into_owned()
            } else {
                format!("{prefix_part}/{name_part}")
            }
        };
        let is_dir = typeflag == b'5' || raw_path.ends_with('/');
        let mut clean_path = sanitize_archive_path(&raw_path);
        if is_dir && !clean_path.is_empty() && !clean_path.ends_with('/') {
            clean_path.push('/');
        }

        if clean_path == target {
            if is_dir {
                bail!("Entry is a directory");
            }
            if size > MAX_PREVIEW_BYTES as u64 {
                bail!("Archive entry exceeds 8 MiB preview limit");
            }
            let mut limited = reader.take(size);
            return read_decompressed_capped(&mut limited, size, false);
        }

        let padded = size.div_ceil(512).saturating_mul(512);
        skip_exact(reader, padded)?;
    }

    bail!("Archive entry not found")
}

#[allow(dead_code)]
pub(crate) fn preview_archive_entry(
    path: &Path,
    kind: ArchiveKind,
    entry_path: &str,
) -> ArchiveEntryPreview {
    let target = sanitize_archive_path(entry_path);
    let result = match kind {
        ArchiveKind::Zip => extract_zip_entry(path, &target),
        ArchiveKind::Tar => fs::File::open(path)
            .map_err(anyhow::Error::from)
            .and_then(|file| extract_tar_entry(&mut BufReader::new(file), &target)),
        ArchiveKind::TarGz => fs::File::open(path)
            .map_err(anyhow::Error::from)
            .and_then(|file| {
                let compressed_len = file.metadata().map(|m| m.len()).unwrap_or(0);
                let limit = compressed_len
                    .max(64)
                    .saturating_mul(MAX_INFLATION_RATIO)
                    .min(MAX_INSPECT_DECOMPRESS_BYTES);
                let gz = flate2::read::MultiGzDecoder::new(BufReader::new(file));
                let mut bounded = BoundedReader::new(gz, limit);
                let extracted = extract_tar_entry(&mut bounded, &target);
                if bounded.exceeded {
                    bail!("Archive decompression exceeded 64 MiB / 100x safety limit");
                }
                extracted
            }),
        ArchiveKind::Gzip => fs::File::open(path)
            .map_err(anyhow::Error::from)
            .and_then(|file| {
                let compressed_size = file.metadata().map(|m| m.len()).unwrap_or(0);
                let mut gz = flate2::read::MultiGzDecoder::new(BufReader::new(file));
                read_decompressed_capped(&mut gz, compressed_size, true)
            }),
    };

    match result {
        Ok(bytes) => build_preview_from_bytes(&target, bytes),
        Err(err) => ArchiveEntryPreview {
            path: target,
            text: None,
            hex_preview: None,
            image_bytes: None,
            error: Some(err.to_string()),
        },
    }
}
