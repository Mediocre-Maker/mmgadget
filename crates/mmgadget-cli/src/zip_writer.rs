//! Zero-dependency pure-Rust PKZIP writer and 3MF/PNG structural validators.
//!
//! - Deterministic PKZIP 2.0 archive writer (STORE method 0, IEEE 802.3 CRC-32,
//!   fixed DOS timestamp 2026-01-01 00:00:00) used by `mmgadget pack`.
//! - Pure-Rust 3MF OPC/ZIP central-directory validator and PNG IHDR header
//!   validator used by `mmgadget verify` for plated `.3mf` and preview `.png` assets.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

/// Fixed DOS date/time for deterministic archives: 2026-01-01 00:00:00.
/// DOS date: ((2026 - 1980) << 9) | (1 << 5) | 1 = (46 << 9) | 33 = 0x5C21.
const FIXED_DOS_TIME: u16 = 0x0000;
const FIXED_DOS_DATE: u16 = 0x5C21;

/// Summary of a validated `.3mf` OPC/ZIP archive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreeMfArchiveReport {
    pub entry_count: usize,
    pub has_model_settings: bool,
    pub external_model_count: usize,
    pub bytes: u64,
}

/// Summary of a validated `.png` image header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PngHeaderReport {
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
}

/// Standard IEEE 802.3 CRC-32 checksum.
pub fn crc32_bytes(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

/// Writes a deterministic PKZIP 2.0 archive (STORE method 0) from `(arc_path, file_path)` pairs.
pub fn write_deterministic_zip(
    out_zip_path: &Path,
    entries: &[(String, std::path::PathBuf)],
) -> Result<u64, String> {
    struct CdRecord {
        name_bytes: Vec<u8>,
        crc: u32,
        size: u32,
        local_offset: u32,
    }

    if let Some(parent) = out_zip_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("failed creating parent directory '{}': {e}", parent.display()))?;
    }

    let mut file = File::create(out_zip_path)
        .map_err(|e| format!("failed creating zip '{}': {e}", out_zip_path.display()))?;
    let mut offset: u64 = 0;
    let mut records: Vec<CdRecord> = Vec::with_capacity(entries.len());

    for (arc_name, src_path) in entries {
        let normalized_name = arc_name.replace('\\', "/");
        let name_bytes = normalized_name.as_bytes().to_vec();
        if name_bytes.len() > u16::MAX as usize {
            return Err(format!("zip entry name too long: '{normalized_name}'"));
        }

        let payload = fs::read(src_path)
            .map_err(|e| format!("failed reading '{}' for zip: {e}", src_path.display()))?;
        let size = u32::try_from(payload.len()).map_err(|_| {
            format!(
                "file '{}' exceeds 4 GiB PKZIP 2.0 entry limit",
                src_path.display()
            )
        })?;
        let local_offset = u32::try_from(offset)
            .map_err(|_| "zip archive exceeds 4 GiB PKZIP 2.0 offset limit".to_owned())?;
        let crc = crc32_bytes(&payload);

        // Local file header (30 bytes + filename)
        let mut lfh = Vec::with_capacity(30 + name_bytes.len());
        lfh.extend_from_slice(&0x0403_4B50u32.to_le_bytes()); // signature PK\x03\x04
        lfh.extend_from_slice(&20u16.to_le_bytes()); // version needed (2.0)
        lfh.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 filename flag (bit 11)
        lfh.extend_from_slice(&0u16.to_le_bytes()); // compression method: STORE
        lfh.extend_from_slice(&FIXED_DOS_TIME.to_le_bytes());
        lfh.extend_from_slice(&FIXED_DOS_DATE.to_le_bytes());
        lfh.extend_from_slice(&crc.to_le_bytes());
        lfh.extend_from_slice(&size.to_le_bytes()); // compressed size
        lfh.extend_from_slice(&size.to_le_bytes()); // uncompressed size
        lfh.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        lfh.extend_from_slice(&0u16.to_le_bytes()); // extra len
        lfh.extend_from_slice(&name_bytes);

        file.write_all(&lfh)
            .map_err(|e| format!("failed writing zip header: {e}"))?;
        file.write_all(&payload)
            .map_err(|e| format!("failed writing zip payload: {e}"))?;
        offset += (lfh.len() + payload.len()) as u64;

        records.push(CdRecord {
            name_bytes,
            crc,
            size,
            local_offset,
        });
    }

    let cd_offset = u32::try_from(offset)
        .map_err(|_| "zip central directory offset exceeds 4 GiB limit".to_owned())?;
    let mut cd_size: u64 = 0;

    for rec in &records {
        let mut cdh = Vec::with_capacity(46 + rec.name_bytes.len());
        cdh.extend_from_slice(&0x0201_4B50u32.to_le_bytes()); // signature PK\x01\x02
        cdh.extend_from_slice(&0x0314u16.to_le_bytes()); // version made by: Unix, 2.0
        cdh.extend_from_slice(&20u16.to_le_bytes()); // version needed
        cdh.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 flag
        cdh.extend_from_slice(&0u16.to_le_bytes()); // method: STORE
        cdh.extend_from_slice(&FIXED_DOS_TIME.to_le_bytes());
        cdh.extend_from_slice(&FIXED_DOS_DATE.to_le_bytes());
        cdh.extend_from_slice(&rec.crc.to_le_bytes());
        cdh.extend_from_slice(&rec.size.to_le_bytes());
        cdh.extend_from_slice(&rec.size.to_le_bytes());
        cdh.extend_from_slice(&(rec.name_bytes.len() as u16).to_le_bytes());
        cdh.extend_from_slice(&0u16.to_le_bytes()); // extra len
        cdh.extend_from_slice(&0u16.to_le_bytes()); // comment len
        cdh.extend_from_slice(&0u16.to_le_bytes()); // disk number start
        cdh.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        cdh.extend_from_slice(&(0o100644u32 << 16).to_le_bytes()); // external attrs
        cdh.extend_from_slice(&rec.local_offset.to_le_bytes());
        cdh.extend_from_slice(&rec.name_bytes);

        file.write_all(&cdh)
            .map_err(|e| format!("failed writing zip central directory: {e}"))?;
        cd_size += cdh.len() as u64;
    }

    let cd_size_u32 = u32::try_from(cd_size)
        .map_err(|_| "zip central directory size exceeds 4 GiB limit".to_owned())?;
    let entry_count_u16 = u16::try_from(records.len())
        .map_err(|_| "zip archive exceeds 65535 entry limit".to_owned())?;

    let mut eocd = Vec::with_capacity(22);
    eocd.extend_from_slice(&0x0605_4B50u32.to_le_bytes()); // signature PK\x05\x06
    eocd.extend_from_slice(&0u16.to_le_bytes()); // disk number
    eocd.extend_from_slice(&0u16.to_le_bytes()); // start disk
    eocd.extend_from_slice(&entry_count_u16.to_le_bytes());
    eocd.extend_from_slice(&entry_count_u16.to_le_bytes());
    eocd.extend_from_slice(&cd_size_u32.to_le_bytes());
    eocd.extend_from_slice(&cd_offset.to_le_bytes());
    eocd.extend_from_slice(&0u16.to_le_bytes()); // comment length

    file.write_all(&eocd)
        .map_err(|e| format!("failed writing zip EOCD: {e}"))?;
    file.flush()
        .map_err(|e| format!("failed flushing zip '{}': {e}", out_zip_path.display()))?;

    Ok(offset + cd_size + 22)
}

/// Validates a `.3mf` OPC/ZIP archive's PKZIP structure and required OPC entries.
pub fn validate_3mf_opc_archive(path: &Path) -> Result<ThreeMfArchiveReport, String> {
    let bytes = fs::read(path).map_err(|e| format!("failed reading '{}': {e}", path.display()))?;
    if bytes.len() < 22 {
        return Err("file is too small to be a valid 3MF ZIP archive".to_owned());
    }

    // Find End of Central Directory (EOCD) signature PK\x05\x06 scanning backward
    let search_start = bytes.len().saturating_sub(65_557);
    let mut eocd_pos: Option<usize> = None;
    let mut i = bytes.len() - 22;
    loop {
        if &bytes[i..i + 4] == b"PK\x05\x06" {
            let comment_len = le_u16(&bytes, i + 20) as usize;
            if i + 22 + comment_len == bytes.len() {
                eocd_pos = Some(i);
                break;
            }
        }
        if i == search_start {
            break;
        }
        i -= 1;
    }
    let ep = eocd_pos.ok_or_else(|| "missing PKZIP End of Central Directory record".to_owned())?;
    let total_entries = le_u16(&bytes, ep + 10) as usize;
    let cd_size = le_u32(&bytes, ep + 12) as usize;
    let cd_off = le_u32(&bytes, ep + 16) as usize;
    if cd_off.checked_add(cd_size).is_none_or(|end| end > ep) {
        return Err("ZIP central directory out of bounds".to_owned());
    }

    let mut names_lower = HashSet::new();
    let mut external_model_count = 0usize;
    let mut parsed_entries = 0usize;
    let mut off = cd_off;
    let cd_end = cd_off + cd_size;

    while off + 46 <= cd_end && &bytes[off..off + 4] == b"PK\x01\x02" {
        let method = le_u16(&bytes, off + 10);
        let comp_size = le_u32(&bytes, off + 20) as usize;
        let uncomp_size = le_u32(&bytes, off + 24) as usize;
        let fname_len = le_u16(&bytes, off + 28) as usize;
        let extra_len = le_u16(&bytes, off + 30) as usize;
        let cmt_len = le_u16(&bytes, off + 32) as usize;
        let local_off = le_u32(&bytes, off + 42) as usize;

        let name_end = off + 46 + fname_len;
        let next_off = name_end + extra_len + cmt_len;
        if next_off > cd_end {
            return Err("ZIP central directory entry truncated".to_owned());
        }
        if method != 0 && method != 8 {
            return Err(format!("unsupported ZIP compression method {method}"));
        }
        let raw_name = std::str::from_utf8(&bytes[off + 46..name_end])
            .map_err(|_| "ZIP entry filename is not valid UTF-8".to_owned())?;
        let norm_name = raw_name.trim_start_matches('/').to_ascii_lowercase();

        // Validate corresponding local file header signature and payload bounds
        if local_off + 30 > bytes.len() || &bytes[local_off..local_off + 4] != b"PK\x03\x04" {
            return Err(format!("invalid ZIP local header for '{raw_name}'"));
        }
        let l_fname = le_u16(&bytes, local_off + 26) as usize;
        let l_extra = le_u16(&bytes, local_off + 28) as usize;
        let data_end = local_off
            .checked_add(30 + l_fname + l_extra)
            .and_then(|s| s.checked_add(comp_size))
            .ok_or_else(|| format!("ZIP entry size overflow for '{raw_name}'"))?;
        if data_end > bytes.len() {
            return Err(format!("ZIP entry payload truncated for '{raw_name}'"));
        }
        if uncomp_size == 0 && norm_name.ends_with(".model") {
            return Err(format!("empty 3MF model entry '{raw_name}'"));
        }

        if norm_name.starts_with("3d/objects/") && norm_name.ends_with(".model") {
            external_model_count += 1;
        }
        names_lower.insert(norm_name);
        parsed_entries += 1;
        off = next_off;
    }

    if parsed_entries == 0 || parsed_entries != total_entries {
        return Err(format!(
            "ZIP central directory entry count mismatch (parsed {parsed_entries}, header {total_entries})"
        ));
    }

    for required in ["[content_types].xml", "_rels/.rels", "3d/3dmodel.model"] {
        if !names_lower.contains(required) {
            return Err(format!("missing required 3MF OPC entry '{required}'"));
        }
    }

    Ok(ThreeMfArchiveReport {
        entry_count: parsed_entries,
        has_model_settings: names_lower.contains("metadata/model_settings.config"),
        external_model_count,
        bytes: bytes.len() as u64,
    })
}

/// Validates a PNG file's 8-byte magic signature and `IHDR` image dimensions.
pub fn validate_png_header(path: &Path) -> Result<PngHeaderReport, String> {
    let bytes = fs::read(path).map_err(|e| format!("failed reading '{}': {e}", path.display()))?;
    if bytes.len() < 24 {
        return Err("file is too small to be a valid PNG".to_owned());
    }
    if &bytes[0..8] != b"\x89PNG\r\n\x1a\n" {
        return Err("invalid PNG magic signature".to_owned());
    }
    let ihdr_len = u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    if ihdr_len != 13 || &bytes[12..16] != b"IHDR" {
        return Err("missing or malformed PNG IHDR chunk".to_owned());
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    if width == 0 || height == 0 {
        return Err(format!("invalid PNG dimensions {width}x{height}"));
    }
    Ok(PngHeaderReport {
        width,
        height,
        bytes: bytes.len() as u64,
    })
}

fn le_u16(buf: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([buf[off], buf[off + 1]])
}

fn le_u32(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_matches_known_vector() {
        assert_eq!(crc32_bytes(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32_bytes(b""), 0x0000_0000);
    }
}
