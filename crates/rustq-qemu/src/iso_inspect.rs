use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use rustq_compat::{
    BinaryFingerprint, DetectedIsoOs, IsoFacts, IsoInspectionConfidence, IsoInspector,
};

const SECTOR_SIZE: u64 = 2048;
const MAX_VD_SECTORS: u64 = 32;
const MAX_MVDS_SECTORS: usize = 64;
const MAX_DIR_BYTES: usize = 1_048_576;
const MAX_DIR_ENTRIES: usize = 4096;
const MAX_WIM_XML_BYTES: usize = 1_048_576;
const WIM_HEADER_BYTES: usize = 208;
const WIM_SIZE_MASK: u64 = 0x00FF_FFFF_FFFF_FFFF;

/// Pure-Rust, bounded 3-level ISO inspector (ISO-9660/Joliet -> UDF ECMA-167 -> WIM/ESD XML)
/// with an in-memory cache keyed by [`BinaryFingerprint`].
#[derive(Debug, Default)]
pub struct DefaultIsoInspector {
    cache: Mutex<HashMap<BinaryFingerprint, IsoFacts>>,
}

impl DefaultIsoInspector {
    pub fn new() -> Self {
        Self {
            cache: Mutex::new(HashMap::new()),
        }
    }
}

impl IsoInspector for DefaultIsoInspector {
    fn inspect(&self, iso_path: &Path) -> IsoFacts {
        let fingerprint = compute_fingerprint(iso_path);
        if let Some(fp) = &fingerprint
            && let Ok(guard) = self.cache.lock()
            && let Some(cached) = guard.get(fp)
        {
            return cached.clone();
        }

        let facts = inspect_iso_uncached(iso_path, fingerprint.clone());

        if let Some(fp) = fingerprint
            && let Ok(mut guard) = self.cache.lock()
        {
            guard.insert(fp, facts.clone());
        }

        facts
    }
}

fn compute_fingerprint(path: &Path) -> Option<BinaryFingerprint> {
    let meta = std::fs::metadata(path).ok()?;
    let mtime_unix_secs = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    Some(BinaryFingerprint {
        path: path.to_path_buf(),
        size_bytes: meta.len(),
        mtime_unix_secs,
    })
}

#[derive(Debug, Default)]
struct ScanFindings {
    volume_id: Option<String>,
    has_sources_dir: bool,
    has_setup_exe: bool,
    has_bootmgr: bool,
    has_efi_boot: bool,
    has_boot_wim: bool,
    has_install_image: bool,
    has_linux_indicator: bool,
    has_bsd_indicator: bool,
    install_wim_extent: Option<(u64, u64)>,
}

impl ScanFindings {
    fn has_windows_installer_layout(&self) -> bool {
        (self.has_boot_wim && self.has_install_image)
            || (self.has_setup_exe && self.has_sources_dir)
            || (self.has_bootmgr && self.has_sources_dir)
    }

    fn record_root_entry(&mut self, name_lower: &str, is_dir: bool) {
        match name_lower {
            "sources" if is_dir => self.has_sources_dir = true,
            "setup.exe" => self.has_setup_exe = true,
            "bootmgr" => self.has_bootmgr = true,
            "bootmgr.efi" => {
                self.has_bootmgr = true;
                self.has_efi_boot = true;
            }
            "efi" if is_dir => self.has_efi_boot = true,
            "casper" | "live" | "isolinux" | ".disk" if is_dir => {
                self.has_linux_indicator = true;
            }
            "freebsd" | "openbsd" | "netbsd" => {
                self.has_bsd_indicator = true;
            }
            _ => {
                if name_lower.contains("freebsd")
                    || name_lower.contains("openbsd")
                    || name_lower.contains("netbsd")
                {
                    self.has_bsd_indicator = true;
                }
            }
        }
    }

    fn record_sources_entry(&mut self, name_lower: &str, extent: Option<(u64, u64)>) {
        match name_lower {
            "boot.wim" => self.has_boot_wim = true,
            "install.wim" | "install.esd" => {
                self.has_install_image = true;
                if self.install_wim_extent.is_none() {
                    self.install_wim_extent = extent;
                }
            }
            _ => {}
        }
    }
}

fn inspect_iso_uncached(iso_path: &Path, fingerprint: Option<BinaryFingerprint>) -> IsoFacts {
    let mut facts = IsoFacts {
        fingerprint,
        ..Default::default()
    };

    let mut file = match File::open(iso_path) {
        Ok(f) => f,
        Err(_) => return facts,
    };
    let file_len = match file.metadata() {
        Ok(m) => m.len(),
        Err(_) => return facts,
    };
    if file_len < 17 * SECTOR_SIZE {
        return facts;
    }

    let mut findings = ScanFindings::default();

    // Level 1: ISO-9660 + Joliet
    let has_udf_marker = scan_iso9660_and_joliet(&mut file, file_len, &mut findings);

    // Level 2: UDF ECMA-167 (official Windows 10/11 ISOs use UDF 1.02)
    if has_udf_marker || findings.install_wim_extent.is_none() {
        let _ = scan_udf(&mut file, file_len, &mut findings);
    }

    facts.volume_id = findings.volume_id.clone();
    facts.has_windows_installer_layout = findings.has_windows_installer_layout();
    facts.has_efi_boot = findings.has_efi_boot;

    // Level 3: WIM/ESD MSWIM header -> UTF-16LE XML metadata
    if let Some((wim_offset, wim_size)) = findings.install_wim_extent
        && let Some((build, image_name)) =
            inspect_wim_xml(&mut file, file_len, wim_offset, wim_size)
    {
        facts.wim_build = build;
        facts.image_name = image_name.clone();

        if let Some(detected) = classify_from_wim(build, image_name) {
            facts.detected_os = detected;
            facts.confidence = IsoInspectionConfidence::Verified;
            return facts;
        }
    }

    // Level 4: Structured fallback
    if facts.has_windows_installer_layout {
        facts.detected_os = infer_windows_version(facts.volume_id.as_deref(), iso_path);
        facts.confidence = IsoInspectionConfidence::Inferred;
    } else if findings.has_linux_indicator {
        facts.detected_os = DetectedIsoOs::Linux;
        facts.confidence = IsoInspectionConfidence::Verified;
    } else if findings.has_bsd_indicator {
        facts.detected_os = DetectedIsoOs::Bsd;
        facts.confidence = IsoInspectionConfidence::Verified;
    } else {
        facts.detected_os = DetectedIsoOs::Unknown;
        facts.confidence = IsoInspectionConfidence::Unknown;
    }

    facts
}

fn read_exact_at(file: &mut File, file_len: u64, offset: u64, buf: &mut [u8]) -> bool {
    let end = match offset.checked_add(buf.len() as u64) {
        Some(e) if e <= file_len => e,
        _ => return false,
    };
    let _ = end;
    if file.seek(SeekFrom::Start(offset)).is_err() {
        return false;
    }
    file.read_exact(buf).is_ok()
}

fn scan_iso9660_and_joliet(file: &mut File, file_len: u64, findings: &mut ScanFindings) -> bool {
    let mut has_udf_marker = false;
    let mut pvd_root: Option<(u32, u32)> = None;
    let mut joliet_root: Option<(u32, u32)> = None;
    let mut sector_buf = [0u8; SECTOR_SIZE as usize];

    for idx in 0..MAX_VD_SECTORS {
        let offset = match (16u64 + idx).checked_mul(SECTOR_SIZE) {
            Some(o) => o,
            None => break,
        };
        if !read_exact_at(file, file_len, offset, &mut sector_buf) {
            break;
        }
        let sig = &sector_buf[1..6];
        if sig == b"BEA01" || sig == b"NSR02" || sig == b"NSR03" {
            has_udf_marker = true;
            continue;
        }
        if sig != b"CD001" {
            continue;
        }

        let vd_type = sector_buf[0];
        if vd_type == 0xFF {
            // Volume Descriptor Set Terminator; keep scanning a few sectors for BEA01/NSR02
            continue;
        }

        if vd_type == 0x01 && pvd_root.is_none() {
            let vol = String::from_utf8_lossy(&sector_buf[40..72])
                .trim()
                .to_string();
            if !vol.is_empty() {
                findings.volume_id = Some(vol);
            }
            if let Some(root) = parse_iso9660_root_record(&sector_buf[156..190]) {
                pvd_root = Some(root);
            }
        } else if vd_type == 0x02 && joliet_root.is_none() {
            let esc = &sector_buf[88..91];
            let is_joliet =
                esc == [0x25, 0x2F, 0x40] || esc == [0x25, 0x2F, 0x43] || esc == [0x25, 0x2F, 0x45];
            if is_joliet {
                if findings.volume_id.is_none() {
                    let vol = decode_utf16be(&sector_buf[40..72]).trim().to_string();
                    if !vol.is_empty() {
                        findings.volume_id = Some(vol);
                    }
                }
                if let Some(root) = parse_iso9660_root_record(&sector_buf[156..190]) {
                    joliet_root = Some(root);
                }
            }
        }
    }

    if let Some((lba, len)) = pvd_root {
        walk_iso9660_root(file, file_len, lba, len, false, findings);
    }
    if let Some((lba, len)) = joliet_root {
        walk_iso9660_root(file, file_len, lba, len, true, findings);
    }

    has_udf_marker
}

fn parse_iso9660_root_record(rec: &[u8]) -> Option<(u32, u32)> {
    if rec.len() < 34 || rec[0] < 34 {
        return None;
    }
    let lba = u32::from_le_bytes([rec[2], rec[3], rec[4], rec[5]]);
    let len = u32::from_le_bytes([rec[10], rec[11], rec[12], rec[13]]);
    Some((lba, len))
}

#[derive(Debug)]
struct IsoDirEntry {
    name_lower: String,
    is_dir: bool,
    extent_lba: u32,
    data_len: u32,
}

fn read_iso9660_dir(
    file: &mut File,
    file_len: u64,
    lba: u32,
    data_len: u32,
    is_joliet: bool,
) -> Vec<IsoDirEntry> {
    let mut out = Vec::new();
    let byte_len = (data_len as usize).min(MAX_DIR_BYTES);
    if byte_len == 0 {
        return out;
    }
    let offset = match (lba as u64).checked_mul(SECTOR_SIZE) {
        Some(o) => o,
        None => return out,
    };
    let mut buf = vec![0u8; byte_len];
    if !read_exact_at(file, file_len, offset, &mut buf) {
        return out;
    }

    let mut pos = 0usize;
    while pos < buf.len() && out.len() < MAX_DIR_ENTRIES {
        let rec_len = buf[pos] as usize;
        if rec_len == 0 {
            // Advance to next 2048-byte sector boundary
            let next_sector = ((pos / SECTOR_SIZE as usize) + 1) * SECTOR_SIZE as usize;
            if next_sector <= pos || next_sector >= buf.len() {
                break;
            }
            pos = next_sector;
            continue;
        }
        if rec_len < 34 || pos + rec_len > buf.len() {
            break;
        }

        let rec = &buf[pos..pos + rec_len];
        let extent_lba = u32::from_le_bytes([rec[2], rec[3], rec[4], rec[5]]);
        let entry_len = u32::from_le_bytes([rec[10], rec[11], rec[12], rec[13]]);
        let flags = rec[25];
        let is_dir = (flags & 0x02) != 0;
        let id_len = rec[32] as usize;
        if 33 + id_len <= rec.len() && id_len > 0 {
            let id_bytes = &rec[33..33 + id_len];
            // Skip "." (0x00) and ".." (0x01)
            if !(id_len == 1 && (id_bytes[0] == 0x00 || id_bytes[0] == 0x01)) {
                let raw_name = if is_joliet {
                    decode_utf16be(id_bytes)
                } else {
                    String::from_utf8_lossy(id_bytes).into_owned()
                };
                let clean = strip_iso_version(&raw_name).to_ascii_lowercase();
                if !clean.is_empty() {
                    out.push(IsoDirEntry {
                        name_lower: clean,
                        is_dir,
                        extent_lba,
                        data_len: entry_len,
                    });
                }
            }
        }
        pos += rec_len;
    }
    out
}

fn walk_iso9660_root(
    file: &mut File,
    file_len: u64,
    lba: u32,
    data_len: u32,
    is_joliet: bool,
    findings: &mut ScanFindings,
) {
    let entries = read_iso9660_dir(file, file_len, lba, data_len, is_joliet);
    let mut sources_dir: Option<(u32, u32)> = None;
    for entry in &entries {
        findings.record_root_entry(&entry.name_lower, entry.is_dir);
        if entry.is_dir && entry.name_lower == "sources" {
            sources_dir = Some((entry.extent_lba, entry.data_len));
        }
    }

    if let Some((src_lba, src_len)) = sources_dir {
        let src_entries = read_iso9660_dir(file, file_len, src_lba, src_len, is_joliet);
        for entry in src_entries {
            if !entry.is_dir {
                let extent = (entry.extent_lba as u64)
                    .checked_mul(SECTOR_SIZE)
                    .map(|off| (off, entry.data_len as u64));
                findings.record_sources_entry(&entry.name_lower, extent);
            }
        }
    }
}

fn strip_iso_version(name: &str) -> &str {
    let without_ver = name.split(';').next().unwrap_or(name);
    without_ver.trim_end_matches('.')
}

fn decode_utf16be(bytes: &[u8]) -> String {
    let iter = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_be_bytes(*pair));
    char::decode_utf16(iter)
        .map(|r| r.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect::<String>()
        .trim_end_matches('\0')
        .to_string()
}

fn decode_utf16le(bytes: &[u8]) -> String {
    let mut iter = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .peekable();
    if iter.peek() == Some(&0xFEFF) {
        let _ = iter.next();
    }
    char::decode_utf16(iter)
        .map(|r| r.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

fn decode_udf_cs0(bytes: &[u8]) -> Option<String> {
    let (&compression, payload) = bytes.split_first()?;
    match compression {
        8 => Some(payload.iter().map(|&b| b as char).collect()),
        16 => Some(decode_utf16be(payload)),
        _ => None,
    }
}

fn decode_udf_dstring(field: &[u8]) -> Option<String> {
    let len = *field.last()? as usize;
    if len == 0 || len >= field.len() {
        return None;
    }
    decode_udf_cs0(&field[..len]).map(|s| s.trim().to_string())
}

// =============================================================================
// Level 2: UDF (ECMA-167 / ISO 13346)
// =============================================================================

fn read_udf_tag(buf: &[u8]) -> Option<u16> {
    if buf.len() < 16 {
        return None;
    }
    Some(u16::from_le_bytes([buf[0], buf[1]]))
}

fn locate_udf_avdp(file: &mut File, file_len: u64) -> Option<[u8; SECTOR_SIZE as usize]> {
    let mut candidates = Vec::with_capacity(3);
    candidates.push(256u64 * SECTOR_SIZE);
    if let Some(off) = file_len.checked_sub(256u64 * SECTOR_SIZE) {
        candidates.push((off / SECTOR_SIZE) * SECTOR_SIZE);
    }
    if let Some(off) = file_len.checked_sub(SECTOR_SIZE) {
        candidates.push((off / SECTOR_SIZE) * SECTOR_SIZE);
    }

    let mut buf = [0u8; SECTOR_SIZE as usize];
    for offset in candidates {
        if read_exact_at(file, file_len, offset, &mut buf) && read_udf_tag(&buf) == Some(2) {
            return Some(buf);
        }
    }
    None
}

enum UdfFileContent {
    Extents(Vec<(u64, u64)>),
    Embedded(Vec<u8>),
}

struct UdfFileEntry {
    info_len: u64,
    content: UdfFileContent,
}

fn scan_udf(file: &mut File, file_len: u64, findings: &mut ScanFindings) -> Option<()> {
    let avdp = locate_udf_avdp(file, file_len)?;
    let mvds_len = u32::from_le_bytes([avdp[16], avdp[17], avdp[18], avdp[19]]) as usize;
    let mvds_loc = u32::from_le_bytes([avdp[20], avdp[21], avdp[22], avdp[23]]) as u64;
    let mvds_sectors = (mvds_len / SECTOR_SIZE as usize).clamp(1, MAX_MVDS_SECTORS);

    let mut partition_start: Option<u64> = None;
    let mut partition_len: Option<u64> = None;
    let mut block_size: u64 = SECTOR_SIZE;
    let mut fsd_block: Option<u64> = None;

    let mut sector_buf = [0u8; SECTOR_SIZE as usize];
    for idx in 0..mvds_sectors {
        let offset = mvds_loc.checked_add(idx as u64)?.checked_mul(SECTOR_SIZE)?;
        if !read_exact_at(file, file_len, offset, &mut sector_buf) {
            break;
        }
        match read_udf_tag(&sector_buf)? {
            1 => {
                // Primary Volume Descriptor: Volume Identifier is dstring at 24..56
                if findings.volume_id.is_none()
                    && let Some(vol) = decode_udf_dstring(&sector_buf[24..56])
                    && !vol.is_empty()
                {
                    findings.volume_id = Some(vol);
                }
            }
            5 => {
                // Partition Descriptor
                let start = u32::from_le_bytes([
                    sector_buf[188],
                    sector_buf[189],
                    sector_buf[190],
                    sector_buf[191],
                ]) as u64;
                let len = u32::from_le_bytes([
                    sector_buf[192],
                    sector_buf[193],
                    sector_buf[194],
                    sector_buf[195],
                ]) as u64;
                partition_start = Some(start);
                partition_len = Some(len);
            }
            6 => {
                // Logical Volume Descriptor
                let bs = u32::from_le_bytes([
                    sector_buf[212],
                    sector_buf[213],
                    sector_buf[214],
                    sector_buf[215],
                ]) as u64;
                if (512..=8192).contains(&bs) && bs.is_power_of_two() {
                    block_size = bs;
                }
                // Logical Volume Contents Use (long_ad) at 248..264: block at 252..256
                let block = u32::from_le_bytes([
                    sector_buf[252],
                    sector_buf[253],
                    sector_buf[254],
                    sector_buf[255],
                ]) as u64;
                fsd_block = Some(block);
            }
            8 => break,
            _ => {}
        }
    }

    let part_start = partition_start?;
    let _part_len = partition_len?;
    let fsd_blk = fsd_block?;

    // File Set Descriptor (Tag 256)
    let fsd_offset = part_start.checked_add(fsd_blk)?.checked_mul(block_size)?;
    let mut fsd_buf = vec![0u8; block_size as usize];
    if !read_exact_at(file, file_len, fsd_offset, &mut fsd_buf) {
        return None;
    }
    if read_udf_tag(&fsd_buf) != Some(256) || fsd_buf.len() < 416 {
        return None;
    }
    // Root Directory ICB (long_ad) at 400..416: logical block number at 404..408
    let root_icb_block =
        u32::from_le_bytes([fsd_buf[404], fsd_buf[405], fsd_buf[406], fsd_buf[407]]) as u64;

    let root_entries = read_udf_directory(file, file_len, part_start, block_size, root_icb_block)?;
    let mut sources_icb: Option<u64> = None;

    for (name_lower, is_dir, icb_block) in root_entries {
        findings.record_root_entry(&name_lower, is_dir);
        if is_dir && name_lower == "sources" {
            sources_icb = Some(icb_block);
        }
    }

    if let Some(src_icb) = sources_icb
        && let Some(src_entries) =
            read_udf_directory(file, file_len, part_start, block_size, src_icb)
    {
        for (name_lower, is_dir, icb_block) in src_entries {
            if is_dir {
                continue;
            }
            let extent = if name_lower == "install.wim" || name_lower == "install.esd" {
                read_udf_file_entry(file, file_len, part_start, block_size, icb_block).and_then(
                    |fe| match fe.content {
                        UdfFileContent::Extents(exts) => {
                            exts.first().map(|(off, _)| (*off, fe.info_len))
                        }
                        UdfFileContent::Embedded(_) => None,
                    },
                )
            } else {
                None
            };
            findings.record_sources_entry(&name_lower, extent);
        }
    }

    Some(())
}

fn read_udf_file_entry(
    file: &mut File,
    file_len: u64,
    part_start: u64,
    block_size: u64,
    icb_block: u64,
) -> Option<UdfFileEntry> {
    let offset = part_start.checked_add(icb_block)?.checked_mul(block_size)?;
    let mut buf = vec![0u8; block_size as usize];
    if !read_exact_at(file, file_len, offset, &mut buf) {
        return None;
    }

    let tag = read_udf_tag(&buf)?;
    let (icb_flags, info_len, ad_offset, l_ad) = match tag {
        261 => {
            if buf.len() < 176 {
                return None;
            }
            let flags = u16::from_le_bytes([buf[34], buf[35]]);
            let info_len = u64::from_le_bytes([
                buf[56], buf[57], buf[58], buf[59], buf[60], buf[61], buf[62], buf[63],
            ]);
            let l_ea = u32::from_le_bytes([buf[168], buf[169], buf[170], buf[171]]) as usize;
            let l_ad = u32::from_le_bytes([buf[172], buf[173], buf[174], buf[175]]) as usize;
            (flags, info_len, 176usize.checked_add(l_ea)?, l_ad)
        }
        266 => {
            if buf.len() < 216 {
                return None;
            }
            let flags = u16::from_le_bytes([buf[34], buf[35]]);
            let info_len = u64::from_le_bytes([
                buf[56], buf[57], buf[58], buf[59], buf[60], buf[61], buf[62], buf[63],
            ]);
            let l_ea = u32::from_le_bytes([buf[208], buf[209], buf[210], buf[211]]) as usize;
            let l_ad = u32::from_le_bytes([buf[212], buf[213], buf[214], buf[215]]) as usize;
            (flags, info_len, 216usize.checked_add(l_ea)?, l_ad)
        }
        _ => return None,
    };

    let ad_end = ad_offset.checked_add(l_ad)?;
    if ad_end > buf.len() {
        return None;
    }
    let ad_slice = &buf[ad_offset..ad_end];
    let ad_type = icb_flags & 0x07;

    let content = match ad_type {
        0 => {
            // Short Allocation Descriptors (8 bytes each)
            let mut extents = Vec::new();
            for chunk in ad_slice.as_chunks::<8>().0 {
                let len = (u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]])
                    & 0x3FFF_FFFF) as u64;
                let pos = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]) as u64;
                if len == 0 {
                    continue;
                }
                if let Some(phys) = part_start
                    .checked_add(pos)
                    .and_then(|b| b.checked_mul(block_size))
                {
                    extents.push((phys, len));
                }
            }
            UdfFileContent::Extents(extents)
        }
        1 => {
            // Long Allocation Descriptors (16 bytes each)
            let mut extents = Vec::new();
            for chunk in ad_slice.as_chunks::<16>().0 {
                let len = (u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]])
                    & 0x3FFF_FFFF) as u64;
                let pos = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]) as u64;
                if len == 0 {
                    continue;
                }
                if let Some(phys) = part_start
                    .checked_add(pos)
                    .and_then(|b| b.checked_mul(block_size))
                {
                    extents.push((phys, len));
                }
            }
            UdfFileContent::Extents(extents)
        }
        3 => {
            // Embedded data directly inside the allocation descriptor area
            let take = (info_len as usize).min(ad_slice.len()).min(MAX_DIR_BYTES);
            UdfFileContent::Embedded(ad_slice[..take].to_vec())
        }
        _ => return None,
    };

    Some(UdfFileEntry { info_len, content })
}

fn read_udf_directory(
    file: &mut File,
    file_len: u64,
    part_start: u64,
    block_size: u64,
    dir_icb_block: u64,
) -> Option<Vec<(String, bool, u64)>> {
    let fe = read_udf_file_entry(file, file_len, part_start, block_size, dir_icb_block)?;
    let dir_bytes = match fe.content {
        UdfFileContent::Embedded(bytes) => bytes,
        UdfFileContent::Extents(extents) => {
            let target_len = (fe.info_len as usize).min(MAX_DIR_BYTES);
            let mut data = Vec::with_capacity(target_len);
            for (phys_off, ext_len) in extents {
                if data.len() >= target_len {
                    break;
                }
                let remaining = target_len - data.len();
                let to_read = (ext_len as usize).min(remaining);
                let mut chunk = vec![0u8; to_read];
                if !read_exact_at(file, file_len, phys_off, &mut chunk) {
                    break;
                }
                data.extend_from_slice(&chunk);
            }
            data
        }
    };

    let mut entries = Vec::new();
    let mut pos = 0usize;
    while pos + 38 <= dir_bytes.len() && entries.len() < MAX_DIR_ENTRIES {
        let slice = &dir_bytes[pos..];
        if read_udf_tag(slice) != Some(257) {
            break;
        }
        let file_char = slice[18];
        let l_fi = slice[19] as usize;
        let icb_block = u32::from_le_bytes([slice[24], slice[25], slice[26], slice[27]]) as u64;
        let l_iu = u16::from_le_bytes([slice[36], slice[37]]) as usize;

        let name_start = match 38usize.checked_add(l_iu) {
            Some(v) => v,
            None => break,
        };
        let name_end = match name_start.checked_add(l_fi) {
            Some(v) if v <= slice.len() => v,
            _ => break,
        };
        let padded_len = (name_end + 3) & !3;
        if padded_len == 0 {
            break;
        }

        let is_deleted = (file_char & 0x04) != 0;
        let is_parent = (file_char & 0x08) != 0;
        let is_dir = (file_char & 0x02) != 0;

        if !is_deleted
            && !is_parent
            && l_fi > 0
            && let Some(name) = decode_udf_cs0(&slice[name_start..name_end])
        {
            let lower = name.trim().to_ascii_lowercase();
            if !lower.is_empty() {
                entries.push((lower, is_dir, icb_block));
            }
        }

        pos = match pos.checked_add(padded_len) {
            Some(next) if next > pos => next,
            _ => break,
        };
    }

    Some(entries)
}

// =============================================================================
// Level 3: WIM / ESD (MSWIM Header -> UTF-16LE XML)
// =============================================================================

fn inspect_wim_xml(
    file: &mut File,
    file_len: u64,
    wim_offset: u64,
    wim_size: u64,
) -> Option<(Option<u32>, Option<String>)> {
    let mut header = [0u8; WIM_HEADER_BYTES];
    if !read_exact_at(file, file_len, wim_offset, &mut header) {
        return None;
    }
    if &header[0..8] != b"MSWIM\0\0\0" {
        return None;
    }

    let raw_size = u64::from_le_bytes([
        header[72], header[73], header[74], header[75], header[76], header[77], header[78],
        header[79],
    ]);
    let xml_size = raw_size & WIM_SIZE_MASK;
    let xml_offset = u64::from_le_bytes([
        header[80], header[81], header[82], header[83], header[84], header[85], header[86],
        header[87],
    ]);

    if xml_size == 0 || xml_size > MAX_WIM_XML_BYTES as u64 {
        return None;
    }
    if wim_size > 0 && xml_offset.checked_add(xml_size)? > wim_size {
        return None;
    }

    let abs_offset = wim_offset.checked_add(xml_offset)?;
    let mut xml_bytes = vec![0u8; xml_size as usize];
    if !read_exact_at(file, file_len, abs_offset, &mut xml_bytes) {
        return None;
    }

    let xml = decode_utf16le(&xml_bytes);
    let build = extract_xml_tag(&xml, "BUILD").and_then(|s| s.trim().parse::<u32>().ok());
    let name = extract_xml_tag(&xml, "NAME")
        .or_else(|| extract_xml_tag(&xml, "DISPLAYNAME"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    if build.is_none() && name.is_none() {
        return None;
    }

    Some((build, name))
}

fn extract_xml_tag(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let upper = xml.to_ascii_uppercase();
    let start = upper.find(&open)? + open.len();
    let rest_upper = &upper[start..];
    let rel_end = rest_upper.find(&close)?;
    Some(xml[start..start + rel_end].to_string())
}

fn classify_from_wim(build: Option<u32>, image_name: Option<String>) -> Option<DetectedIsoOs> {
    let name_lower = image_name
        .as_deref()
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    if build.is_some_and(|b| b >= 22000) || name_lower.contains("windows 11") {
        Some(DetectedIsoOs::Windows11 { build, image_name })
    } else if build.is_some_and(|b| (10240..22000).contains(&b))
        || name_lower.contains("windows 10")
    {
        Some(DetectedIsoOs::Windows10 { build, image_name })
    } else {
        None
    }
}

fn infer_windows_version(volume_id: Option<&str>, iso_path: &Path) -> DetectedIsoOs {
    if let Some(vol) = volume_id {
        let vol_upper = vol.to_ascii_uppercase();
        if vol_upper.starts_with("CCCOMA_") || vol_upper.contains("WIN11") {
            return DetectedIsoOs::Windows11 {
                build: None,
                image_name: None,
            };
        }
        if vol_upper.starts_with("CENA_")
            || vol_upper.starts_with("J_CCSA_")
            || vol_upper.contains("WIN10")
        {
            return DetectedIsoOs::Windows10 {
                build: None,
                image_name: None,
            };
        }
    }

    let file_lower = iso_path
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    if file_lower.contains("win11")
        || file_lower.contains("windows 11")
        || file_lower.contains("windows_11")
        || file_lower.contains("windows-11")
        || file_lower.contains("tiny11")
        || file_lower.contains("24h2")
        || file_lower.contains("23h2")
        || file_lower.contains("22h2")
    {
        return DetectedIsoOs::Windows11 {
            build: None,
            image_name: None,
        };
    }

    if file_lower.contains("win10")
        || file_lower.contains("windows 10")
        || file_lower.contains("windows_10")
        || file_lower.contains("windows-10")
    {
        return DetectedIsoOs::Windows10 {
            build: None,
            image_name: None,
        };
    }

    DetectedIsoOs::WindowsUnknown
}
