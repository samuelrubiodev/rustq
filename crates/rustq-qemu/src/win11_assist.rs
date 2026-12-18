use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use rustq_core::{Architecture, CoreError, CoreResult};

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

const SECTOR_SIZE: usize = 2048;
const SYSTEM_AREA_SECTORS: u32 = 16;
const PVD_SECTOR: u32 = 16;
const JOLIET_SVD_SECTOR: u32 = 17;
const TERMINATOR_SECTOR: u32 = 18;
const ISO_PATH_TABLE_L_SECTOR: u32 = 19;
const ISO_PATH_TABLE_M_SECTOR: u32 = 20;
const ISO_ROOT_DIR_SECTOR: u32 = 21;
const JOLIET_PATH_TABLE_L_SECTOR: u32 = 22;
const JOLIET_PATH_TABLE_M_SECTOR: u32 = 23;
const JOLIET_ROOT_DIR_SECTOR: u32 = 24;
const DATA_START_SECTOR: u32 = 25;

pub const WIN11_ASSIST_ISO_FILENAME: &str = "rustq-win11-assist.iso";
pub const WIN11_ASSIST_VOLUME_ID: &str = "RUSTQ_ASSIST";

/// Returns the deterministic path for a VM's generated Windows 11 unattended assist ISO.
pub fn vm_win11_assist_iso_path(vm_dir: &Path) -> PathBuf {
    vm_dir.join(WIN11_ASSIST_ISO_FILENAME)
}

/// Builds a minimal, deterministic Windows 11 `autounattend.xml` that configures `LabConfig`
/// bypass registry keys during the `windowsPE` setup pass.
pub fn build_win11_autounattend_xml(
    arch: Architecture,
    bypass_tpm: bool,
    bypass_secboot: bool,
    bypass_ram: bool,
    bypass_cpu: bool,
) -> String {
    let processor_arch = match arch {
        Architecture::X86_64 => "amd64",
        Architecture::Aarch64 => "arm64",
    };

    let mut commands: Vec<(&'static str, &'static str)> = Vec::new();
    if bypass_tpm {
        commands.push((
            "Bypass TPM 2.0 check",
            r"reg add HKLM\SYSTEM\Setup\LabConfig /v BypassTPMCheck /t REG_DWORD /d 1 /f",
        ));
    }
    if bypass_secboot {
        commands.push((
            "Bypass Secure Boot check",
            r"reg add HKLM\SYSTEM\Setup\LabConfig /v BypassSecureBootCheck /t REG_DWORD /d 1 /f",
        ));
    }
    if bypass_ram {
        commands.push((
            "Bypass RAM check",
            r"reg add HKLM\SYSTEM\Setup\LabConfig /v BypassRAMCheck /t REG_DWORD /d 1 /f",
        ));
    }
    if bypass_cpu {
        commands.push((
            "Bypass CPU check",
            r"reg add HKLM\SYSTEM\Setup\LabConfig /v BypassCPUCheck /t REG_DWORD /d 1 /f",
        ));
    }

    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n");
    xml.push_str("<unattend xmlns=\"urn:schemas-microsoft-com:unattend\">\r\n");
    xml.push_str("  <settings pass=\"windowsPE\">\r\n");
    xml.push_str(&format!(
        "    <component name=\"Microsoft-Windows-Setup\" processorArchitecture=\"{processor_arch}\" publicKeyToken=\"31bf3856ad364e35\" language=\"neutral\" versionScope=\"nonSxS\" xmlns:wcm=\"http://schemas.microsoft.com/WMIConfig/2002/State\">\r\n"
    ));
    xml.push_str("      <RunSynchronous>\r\n");
    for (idx, (desc, cmd)) in commands.iter().enumerate() {
        let order = idx + 1;
        xml.push_str("        <RunSynchronousCommand wcm:action=\"add\">\r\n");
        xml.push_str(&format!("          <Order>{order}</Order>\r\n"));
        xml.push_str(&format!("          <Description>{desc}</Description>\r\n"));
        xml.push_str(&format!("          <Path>{cmd}</Path>\r\n"));
        xml.push_str("        </RunSynchronousCommand>\r\n");
    }
    xml.push_str("      </RunSynchronous>\r\n");
    xml.push_str("    </component>\r\n");
    xml.push_str("  </settings>\r\n");
    xml.push_str("</unattend>\r\n");
    xml
}

/// Builds a deterministic, pure-Rust ISO-9660 + Joliet (UCS-2 Level 3) image containing a single
/// file in the root directory.
pub fn build_single_file_iso9660(
    volume_id: &str,
    filename_83: &str,
    joliet_name: &str,
    content: &[u8],
) -> Vec<u8> {
    let data_sectors = content.len().div_ceil(SECTOR_SIZE).max(1) as u32;
    let total_sectors = DATA_START_SECTOR + data_sectors;
    let mut image = vec![0u8; total_sectors as usize * SECTOR_SIZE];

    let _ = SYSTEM_AREA_SECTORS;

    // Sector 16: Primary Volume Descriptor (ISO-9660)
    write_pvd(
        sector_mut(&mut image, PVD_SECTOR),
        volume_id,
        total_sectors,
        ISO_PATH_TABLE_L_SECTOR,
        ISO_PATH_TABLE_M_SECTOR,
        ISO_ROOT_DIR_SECTOR,
    );

    // Sector 17: Supplementary Volume Descriptor (Joliet UCS-2 Level 3)
    write_joliet_svd(
        sector_mut(&mut image, JOLIET_SVD_SECTOR),
        volume_id,
        total_sectors,
        JOLIET_PATH_TABLE_L_SECTOR,
        JOLIET_PATH_TABLE_M_SECTOR,
        JOLIET_ROOT_DIR_SECTOR,
    );

    // Sector 18: Volume Descriptor Set Terminator
    {
        let term = sector_mut(&mut image, TERMINATOR_SECTOR);
        term[0] = 0xFF;
        term[1..6].copy_from_slice(b"CD001");
        term[6] = 0x01;
    }

    // Sectors 19..20: ISO-9660 Path Tables (L and M)
    write_path_table_l(
        sector_mut(&mut image, ISO_PATH_TABLE_L_SECTOR),
        ISO_ROOT_DIR_SECTOR,
    );
    write_path_table_m(
        sector_mut(&mut image, ISO_PATH_TABLE_M_SECTOR),
        ISO_ROOT_DIR_SECTOR,
    );

    // Sector 21: ISO-9660 Root Directory
    let iso_file_id = format!("{};1", filename_83.to_ascii_uppercase());
    write_root_directory(
        sector_mut(&mut image, ISO_ROOT_DIR_SECTOR),
        ISO_ROOT_DIR_SECTOR,
        iso_file_id.as_bytes(),
        DATA_START_SECTOR,
        content.len() as u32,
    );

    // Sectors 22..23: Joliet Path Tables (L and M)
    write_path_table_l(
        sector_mut(&mut image, JOLIET_PATH_TABLE_L_SECTOR),
        JOLIET_ROOT_DIR_SECTOR,
    );
    write_path_table_m(
        sector_mut(&mut image, JOLIET_PATH_TABLE_M_SECTOR),
        JOLIET_ROOT_DIR_SECTOR,
    );

    // Sector 24: Joliet Root Directory
    let joliet_file_id = encode_utf16be(&format!("{joliet_name};1"));
    write_root_directory(
        sector_mut(&mut image, JOLIET_ROOT_DIR_SECTOR),
        JOLIET_ROOT_DIR_SECTOR,
        &joliet_file_id,
        DATA_START_SECTOR,
        content.len() as u32,
    );

    // Sector 25..: File payload
    let data_offset = DATA_START_SECTOR as usize * SECTOR_SIZE;
    image[data_offset..data_offset + content.len()].copy_from_slice(content);

    image
}

/// Ensures the per-VM Windows 11 assist ISO exists on disk with up-to-date contents.
/// Writes atomically via a temporary file and rename, skipping disk writes when unchanged.
pub fn ensure_win11_assist_iso(
    vm_dir: &Path,
    arch: Architecture,
    bypass_tpm: bool,
    bypass_secboot: bool,
    bypass_ram: bool,
    bypass_cpu: bool,
) -> CoreResult<PathBuf> {
    let target_path = vm_win11_assist_iso_path(vm_dir);
    let xml =
        build_win11_autounattend_xml(arch, bypass_tpm, bypass_secboot, bypass_ram, bypass_cpu);
    let iso_bytes = build_single_file_iso9660(
        WIN11_ASSIST_VOLUME_ID,
        "AUTOUNATTEND.XML",
        "autounattend.xml",
        xml.as_bytes(),
    );

    if let Ok(existing) = std::fs::read(&target_path)
        && existing == iso_bytes
    {
        return Ok(target_path);
    }

    if let Some(parent) = target_path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| {
            CoreError::Qemu(format!(
                "failed to create VM directory '{}' for Win11 assist ISO: {err}",
                parent.display()
            ))
        })?;
    }

    safe_replace_file(&target_path, &iso_bytes).map_err(|err| {
        CoreError::Qemu(format!(
            "failed to finalize Win11 assist ISO '{}': {err}",
            target_path.display()
        ))
    })?;

    Ok(target_path)
}

fn unique_temp_suffix() -> String {
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{}.{seq}.{nanos}", std::process::id())
}

/// Safely replaces `target_path` with `payload` using a unique temporary file, best-effort
/// `sync_all()`, and backup/rollback so an existing valid file is never lost if replacement fails.
pub(crate) fn safe_replace_file(target_path: &Path, payload: &[u8]) -> std::io::Result<()> {
    let parent = target_path.parent().unwrap_or_else(|| Path::new("."));
    let base_name = target_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(WIN11_ASSIST_ISO_FILENAME);
    let suffix = unique_temp_suffix();
    let tmp_path = parent.join(format!("{base_name}.tmp.{suffix}"));

    {
        let mut file = std::fs::File::create(&tmp_path)?;
        file.write_all(payload)?;
        let _ = file.sync_all();
    }

    if let Err(first_err) = std::fs::rename(&tmp_path, target_path) {
        if target_path.exists() {
            let backup_path = parent.join(format!("{base_name}.bak.{suffix}"));
            if let Err(backup_err) = std::fs::rename(target_path, &backup_path) {
                let _ = std::fs::remove_file(&tmp_path);
                return Err(std::io::Error::new(
                    backup_err.kind(),
                    format!("replace failed ({first_err}); backup move failed ({backup_err})"),
                ));
            }
            match std::fs::rename(&tmp_path, target_path) {
                Ok(()) => {
                    let _ = std::fs::remove_file(&backup_path);
                    return Ok(());
                }
                Err(second_err) => {
                    let _ = std::fs::rename(&backup_path, target_path);
                    let _ = std::fs::remove_file(&tmp_path);
                    return Err(second_err);
                }
            }
        }
        let _ = std::fs::remove_file(&tmp_path);
        return Err(first_err);
    }

    Ok(())
}

fn sector_mut(image: &mut [u8], sector: u32) -> &mut [u8] {
    let start = sector as usize * SECTOR_SIZE;
    &mut image[start..start + SECTOR_SIZE]
}

fn put_both_u16(buf: &mut [u8], offset: usize, val: u16) {
    buf[offset..offset + 2].copy_from_slice(&val.to_le_bytes());
    buf[offset + 2..offset + 4].copy_from_slice(&val.to_be_bytes());
}

fn put_both_u32(buf: &mut [u8], offset: usize, val: u32) {
    buf[offset..offset + 4].copy_from_slice(&val.to_le_bytes());
    buf[offset + 4..offset + 8].copy_from_slice(&val.to_be_bytes());
}

fn fill_ascii_field(buf: &mut [u8], offset: usize, len: usize, text: &str) {
    for b in &mut buf[offset..offset + len] {
        *b = b' ';
    }
    let bytes = text.as_bytes();
    let copy_len = bytes.len().min(len);
    buf[offset..offset + copy_len].copy_from_slice(&bytes[..copy_len]);
}

fn encode_utf16be(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() * 2);
    for unit in text.encode_utf16() {
        out.extend_from_slice(&unit.to_be_bytes());
    }
    out
}

fn fill_utf16be_field(buf: &mut [u8], offset: usize, len: usize, text: &str) {
    // Pad with UTF-16BE spaces (0x00, 0x20)
    for pair in buf[offset..offset + len].as_chunks_mut::<2>().0 {
        pair[0] = 0x00;
        pair[1] = 0x20;
    }
    let encoded = encode_utf16be(text);
    let copy_len = encoded.len().min(len & !1);
    buf[offset..offset + copy_len].copy_from_slice(&encoded[..copy_len]);
}

fn write_pvd(
    sec: &mut [u8],
    volume_id: &str,
    total_sectors: u32,
    path_table_l: u32,
    path_table_m: u32,
    root_sector: u32,
) {
    sec[0] = 0x01;
    sec[1..6].copy_from_slice(b"CD001");
    sec[6] = 0x01;
    fill_ascii_field(sec, 8, 32, "RUSTQ");
    fill_ascii_field(sec, 40, 32, volume_id);
    put_both_u32(sec, 80, total_sectors);
    put_both_u16(sec, 120, 1); // Volume Set Size
    put_both_u16(sec, 124, 1); // Volume Sequence Number
    put_both_u16(sec, 128, SECTOR_SIZE as u16); // Logical Block Size
    put_both_u32(sec, 132, 10); // Path Table Size (root entry = 10 bytes)
    sec[140..144].copy_from_slice(&path_table_l.to_le_bytes());
    sec[148..152].copy_from_slice(&path_table_m.to_be_bytes());

    let root_rec = build_dir_record(&[0x00], root_sector, SECTOR_SIZE as u32, true);
    sec[156..156 + root_rec.len()].copy_from_slice(&root_rec);

    fill_ascii_field(sec, 190, 128, "");
    fill_ascii_field(sec, 318, 128, "RUSTQ");
    fill_ascii_field(sec, 446, 128, "RUSTQ-COMPAT");
    fill_ascii_field(sec, 574, 128, "RUSTQ");
    fill_ascii_field(sec, 702, 37, "");
    fill_ascii_field(sec, 739, 37, "");
    fill_ascii_field(sec, 776, 37, "");

    // Deterministic timestamps (2026-01-01 00:00:00.00 UTC)
    let ts = b"2026010100000000\0";
    sec[813..830].copy_from_slice(ts);
    sec[830..847].copy_from_slice(ts);
    sec[847..864].copy_from_slice(b"0000000000000000\0");
    sec[864..881].copy_from_slice(ts);
    sec[881] = 0x01; // File Structure Version
}

fn write_joliet_svd(
    sec: &mut [u8],
    volume_id: &str,
    total_sectors: u32,
    path_table_l: u32,
    path_table_m: u32,
    root_sector: u32,
) {
    sec[0] = 0x02;
    sec[1..6].copy_from_slice(b"CD001");
    sec[6] = 0x01;
    fill_utf16be_field(sec, 8, 32, "RUSTQ");
    fill_utf16be_field(sec, 40, 32, volume_id);
    put_both_u32(sec, 80, total_sectors);
    // Joliet UCS-2 Level 3 escape sequence
    sec[88..91].copy_from_slice(&[0x25, 0x2F, 0x45]);
    put_both_u16(sec, 120, 1);
    put_both_u16(sec, 124, 1);
    put_both_u16(sec, 128, SECTOR_SIZE as u16);
    put_both_u32(sec, 132, 10);
    sec[140..144].copy_from_slice(&path_table_l.to_le_bytes());
    sec[148..152].copy_from_slice(&path_table_m.to_be_bytes());

    let root_rec = build_dir_record(&[0x00], root_sector, SECTOR_SIZE as u32, true);
    sec[156..156 + root_rec.len()].copy_from_slice(&root_rec);

    let ts = b"2026010100000000\0";
    sec[813..830].copy_from_slice(ts);
    sec[830..847].copy_from_slice(ts);
    sec[847..864].copy_from_slice(b"0000000000000000\0");
    sec[864..881].copy_from_slice(ts);
    sec[881] = 0x01;
}

fn write_path_table_l(sec: &mut [u8], root_sector: u32) {
    sec[0] = 1; // Length of Directory Identifier
    sec[1] = 0; // Extended Attribute Record Length
    sec[2..6].copy_from_slice(&root_sector.to_le_bytes());
    sec[6..8].copy_from_slice(&1u16.to_le_bytes());
    sec[8] = 0x00; // Root identifier
    sec[9] = 0x00; // Padding
}

fn write_path_table_m(sec: &mut [u8], root_sector: u32) {
    sec[0] = 1;
    sec[1] = 0;
    sec[2..6].copy_from_slice(&root_sector.to_be_bytes());
    sec[6..8].copy_from_slice(&1u16.to_be_bytes());
    sec[8] = 0x00;
    sec[9] = 0x00;
}

fn build_dir_record(identifier: &[u8], extent_lba: u32, data_len: u32, is_dir: bool) -> Vec<u8> {
    let pad = usize::from(identifier.len().is_multiple_of(2));
    let total_len = 33 + identifier.len() + pad;
    let mut rec = vec![0u8; total_len];
    rec[0] = total_len as u8;
    rec[1] = 0; // Extended Attribute Record Length
    put_both_u32(&mut rec, 2, extent_lba);
    put_both_u32(&mut rec, 10, data_len);
    // Recording Date & Time: 2026-01-01 00:00:00 UTC (years since 1900 = 126)
    rec[18] = 126;
    rec[19] = 1;
    rec[20] = 1;
    rec[21] = 0;
    rec[22] = 0;
    rec[23] = 0;
    rec[24] = 0;
    rec[25] = if is_dir { 0x02 } else { 0x00 };
    rec[26] = 0; // File Unit Size
    rec[27] = 0; // Interleave Gap Size
    put_both_u16(&mut rec, 28, 1); // Volume Sequence Number
    rec[32] = identifier.len() as u8;
    rec[33..33 + identifier.len()].copy_from_slice(identifier);
    rec
}

fn write_root_directory(
    sec: &mut [u8],
    root_sector: u32,
    file_identifier: &[u8],
    file_sector: u32,
    file_len: u32,
) {
    let dot = build_dir_record(&[0x00], root_sector, SECTOR_SIZE as u32, true);
    let dotdot = build_dir_record(&[0x01], root_sector, SECTOR_SIZE as u32, true);
    let file_rec = build_dir_record(file_identifier, file_sector, file_len, false);

    let mut offset = 0usize;
    sec[offset..offset + dot.len()].copy_from_slice(&dot);
    offset += dot.len();
    sec[offset..offset + dotdot.len()].copy_from_slice(&dotdot);
    offset += dotdot.len();
    sec[offset..offset + file_rec.len()].copy_from_slice(&file_rec);
}
