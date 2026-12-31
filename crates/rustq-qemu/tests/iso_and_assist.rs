use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use rustq_compat::facts::{
    AcceleratorAvailability, AcceleratorProbe, CpuFeatureBits, CpuTopology, CpuVendor,
};
use rustq_compat::{
    AccelBits, AuxMediaPlan, BinaryFingerprint, CompatEngine, CompatRequest, DefaultCompatEngine,
    DetectedIsoOs, DeviceBits, DisplayBits, FirmwareArtifact, FirmwareDeliveryBits,
    FirmwareMetaSource, HostCpuFacts, HostFacts, HostMemoryFacts, HostOsInfo, IsaLevel,
    IsoInspectionConfidence, IsoInspector, PlannedVmLauncher, PolicyMode, ProbeCompleteness,
    QemuFacts, SemVer, TpmBackendBits, TriState,
};
use rustq_core::{
    AcceleratorKind, AppDirectories, Architecture, AssistMediaPolicy, BootOrder, DiskFormat,
    FirmwareMode, GuestOsProfile, HostCapabilities, NetworkConfig, PlatformProvider,
    QemuTuningConfig, Resolution, SecurityConfig, StorageMode, VmSpec,
};
use rustq_qemu::{
    DefaultIsoInspector, EmittedFirmwarePaths, LocalVmProcessManager, WIN11_ASSIST_ISO_FILENAME,
    WIN11_ASSIST_VOLUME_ID, build_single_file_iso9660, build_win11_autounattend_xml,
    emit_launch_plan_with_paths, ensure_win11_assist_iso, vm_win11_assist_iso_path,
};

const SECTOR_SIZE: usize = 2048;

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rustq-qemu-assist-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

/// Builds a synthetic UDF 1.02 ISO containing `/efi/`, `/sources/boot.wim`, and
/// `/sources/install.wim` with a real `MSWIM\0\0\0` 208-byte header pointing to UTF-16LE XML.
fn build_synthetic_windows_udf_iso(volume_id: &str, build: u32, image_name: &str) -> Vec<u8> {
    // Layout (all 2048-byte sectors):
    // 16: BEA01, 17: NSR02
    // 256: AVDP (Tag 2) -> MVDS at sector 32 (4 sectors)
    // 32: PVD (Tag 1), 33: PD (Tag 5, partition_start=260, len=64), 34: LVD (Tag 6, bs=2048, fsd=0), 35: TD (Tag 8)
    // Partition starts at sector 260:
    //   rel 0 (260): File Set Descriptor (Tag 256) -> root ICB = rel 1
    //   rel 1 (261): Root Directory File Entry (Tag 261, Short AD -> rel 2)
    //   rel 2 (262): Root Directory FIDs ("efi" dir -> rel 3, "sources" dir -> rel 4)
    //   rel 3 (263): EFI dir FE (empty)
    //   rel 4 (264): Sources Directory FE (Tag 261, Short AD -> rel 5)
    //   rel 5 (265): Sources Directory FIDs ("boot.wim" -> rel 6, "install.wim" -> rel 7)
    //   rel 6 (266): boot.wim FE (empty)
    //   rel 7 (267): install.wim FE (Tag 261, Short AD -> rel 8, info_len = wim_bytes.len())
    //   rel 8.. (268..): install.wim bytes (MSWIM header + UTF-16LE XML)
    let xml = format!(
        "<WIM><IMAGE INDEX=\"1\"><NAME>{image_name}</NAME><WINDOWS><VERSION><BUILD>{build}</BUILD></VERSION></WINDOWS></IMAGE></WIM>"
    );
    let mut xml_utf16le = Vec::with_capacity(2 + xml.len() * 2);
    xml_utf16le.extend_from_slice(&0xFEFFu16.to_le_bytes());
    for unit in xml.encode_utf16() {
        xml_utf16le.extend_from_slice(&unit.to_le_bytes());
    }

    let xml_offset: u64 = 208;
    let xml_size: u64 = xml_utf16le.len() as u64;
    let mut wim = vec![0u8; 208 + xml_utf16le.len()];
    wim[0..8].copy_from_slice(b"MSWIM\0\0\0");
    // rhXmlData at offset 72..96: size (56-bit) at 72..80, offset at 80..88
    let size_with_flags: u64 = xml_size | (0x04u64 << 56);
    wim[72..80].copy_from_slice(&size_with_flags.to_le_bytes());
    wim[80..88].copy_from_slice(&xml_offset.to_le_bytes());
    wim[208..].copy_from_slice(&xml_utf16le);

    let wim_sectors = wim.len().div_ceil(SECTOR_SIZE).max(1);
    let total_sectors = 268 + wim_sectors + 4;
    let mut img = vec![0u8; total_sectors * SECTOR_SIZE];

    // UDF Recognition Sequence at sectors 16..17
    img[16 * SECTOR_SIZE + 1..16 * SECTOR_SIZE + 6].copy_from_slice(b"BEA01");
    img[17 * SECTOR_SIZE + 1..17 * SECTOR_SIZE + 6].copy_from_slice(b"NSR02");

    // AVDP at sector 256 (Tag 2)
    {
        let s = &mut img[256 * SECTOR_SIZE..257 * SECTOR_SIZE];
        s[0..2].copy_from_slice(&2u16.to_le_bytes());
        s[16..20].copy_from_slice(&((4 * SECTOR_SIZE) as u32).to_le_bytes());
        s[20..24].copy_from_slice(&32u32.to_le_bytes());
    }

    // MVDS sector 32: Primary Volume Descriptor (Tag 1)
    {
        let s = &mut img[32 * SECTOR_SIZE..33 * SECTOR_SIZE];
        s[0..2].copy_from_slice(&1u16.to_le_bytes());
        // Volume Identifier dstring at 24..56 (CS0 0x08 + ASCII, length at 55)
        let bytes = volume_id.as_bytes();
        let len = bytes.len().min(30);
        s[24] = 0x08;
        s[25..25 + len].copy_from_slice(&bytes[..len]);
        s[55] = (len + 1) as u8;
    }

    // MVDS sector 33: Partition Descriptor (Tag 5)
    {
        let s = &mut img[33 * SECTOR_SIZE..34 * SECTOR_SIZE];
        s[0..2].copy_from_slice(&5u16.to_le_bytes());
        s[188..192].copy_from_slice(&260u32.to_le_bytes()); // partition_start
        s[192..196].copy_from_slice(&64u32.to_le_bytes()); // partition_length
    }

    // MVDS sector 34: Logical Volume Descriptor (Tag 6)
    {
        let s = &mut img[34 * SECTOR_SIZE..35 * SECTOR_SIZE];
        s[0..2].copy_from_slice(&6u16.to_le_bytes());
        s[212..216].copy_from_slice(&(SECTOR_SIZE as u32).to_le_bytes());
        // Logical Volume Contents Use (long_ad) at 248..264 -> fsd_block = 0
        s[248..252].copy_from_slice(&(SECTOR_SIZE as u32).to_le_bytes());
        s[252..256].copy_from_slice(&0u32.to_le_bytes());
    }

    // MVDS sector 35: Terminating Descriptor (Tag 8)
    {
        let s = &mut img[35 * SECTOR_SIZE..36 * SECTOR_SIZE];
        s[0..2].copy_from_slice(&8u16.to_le_bytes());
    }

    // Partition rel 0 (sector 260): File Set Descriptor (Tag 256)
    {
        let s = &mut img[260 * SECTOR_SIZE..261 * SECTOR_SIZE];
        s[0..2].copy_from_slice(&256u16.to_le_bytes());
        // Root Directory ICB (long_ad) at 400..416 -> block = 1
        s[400..404].copy_from_slice(&(SECTOR_SIZE as u32).to_le_bytes());
        s[404..408].copy_from_slice(&1u32.to_le_bytes());
    }

    let write_fe_short_ad =
        |buf: &mut [u8], sector: usize, info_len: u64, ext_pos: u32, ext_len: u32| {
            let s = &mut buf[sector * SECTOR_SIZE..(sector + 1) * SECTOR_SIZE];
            s[0..2].copy_from_slice(&261u16.to_le_bytes()); // Tag 261
            s[34..36].copy_from_slice(&0u16.to_le_bytes()); // Short AD (type 0)
            s[56..64].copy_from_slice(&info_len.to_le_bytes());
            s[168..172].copy_from_slice(&0u32.to_le_bytes()); // L_EA
            s[172..176].copy_from_slice(&8u32.to_le_bytes()); // L_AD
            s[176..180].copy_from_slice(&ext_len.to_le_bytes());
            s[180..184].copy_from_slice(&ext_pos.to_le_bytes());
        };

    let build_fid = |name: &str, is_dir: bool, icb_block: u32| -> Vec<u8> {
        let mut fi = Vec::with_capacity(1 + name.len());
        fi.push(0x08); // CS0 Latin-1
        fi.extend_from_slice(name.as_bytes());
        let raw_len = 38 + fi.len();
        let padded_len = (raw_len + 3) & !3;
        let mut fid = vec![0u8; padded_len];
        fid[0..2].copy_from_slice(&257u16.to_le_bytes());
        fid[18] = if is_dir { 0x02 } else { 0x00 };
        fid[19] = fi.len() as u8;
        fid[24..28].copy_from_slice(&icb_block.to_le_bytes());
        fid[36..38].copy_from_slice(&0u16.to_le_bytes()); // L_IU
        fid[38..38 + fi.len()].copy_from_slice(&fi);
        fid
    };

    // Root dir FIDs -> rel 2 (sector 262)
    let mut root_dir = Vec::new();
    root_dir.extend_from_slice(&build_fid("efi", true, 3));
    root_dir.extend_from_slice(&build_fid("sources", true, 4));
    write_fe_short_ad(
        &mut img,
        261,
        root_dir.len() as u64,
        2,
        root_dir.len() as u32,
    );
    img[262 * SECTOR_SIZE..262 * SECTOR_SIZE + root_dir.len()].copy_from_slice(&root_dir);

    // Sources dir FIDs -> rel 5 (sector 265)
    let mut src_dir = Vec::new();
    src_dir.extend_from_slice(&build_fid("boot.wim", false, 6));
    src_dir.extend_from_slice(&build_fid("install.wim", false, 7));
    write_fe_short_ad(&mut img, 264, src_dir.len() as u64, 5, src_dir.len() as u32);
    img[265 * SECTOR_SIZE..265 * SECTOR_SIZE + src_dir.len()].copy_from_slice(&src_dir);

    // install.wim FE at rel 7 (sector 267) -> extent at rel 8 (sector 268)
    write_fe_short_ad(&mut img, 267, wim.len() as u64, 8, wim.len() as u32);
    img[268 * SECTOR_SIZE..268 * SECTOR_SIZE + wim.len()].copy_from_slice(&wim);

    img
}

/// Builds a synthetic ISO-9660 Linux image with `casper/` and `isolinux/` in the root directory.
fn build_synthetic_linux_iso9660(volume_id: &str) -> Vec<u8> {
    let total_sectors = 22usize;
    let mut img = vec![0u8; total_sectors * SECTOR_SIZE];

    // PVD at sector 16
    {
        let pvd = &mut img[16 * SECTOR_SIZE..17 * SECTOR_SIZE];
        pvd[0] = 0x01;
        pvd[1..6].copy_from_slice(b"CD001");
        pvd[6] = 0x01;
        for b in &mut pvd[40..72] {
            *b = b' ';
        }
        let vb = volume_id.as_bytes();
        pvd[40..40 + vb.len().min(32)].copy_from_slice(&vb[..vb.len().min(32)]);
        // Root directory record at 156..190 -> sector 18, size 2048
        pvd[156] = 34;
        pvd[158..162].copy_from_slice(&18u32.to_le_bytes());
        pvd[166..170].copy_from_slice(&(SECTOR_SIZE as u32).to_le_bytes());
        pvd[181] = 0x02;
        pvd[188] = 1;
        pvd[189] = 0x00;
    }

    // Terminator at sector 17
    {
        let term = &mut img[17 * SECTOR_SIZE..18 * SECTOR_SIZE];
        term[0] = 0xFF;
        term[1..6].copy_from_slice(b"CD001");
        term[6] = 0x01;
    }

    let make_dir_rec = |name: &[u8], lba: u32| -> Vec<u8> {
        let pad = usize::from(name.len().is_multiple_of(2));
        let len = 33 + name.len() + pad;
        let mut r = vec![0u8; len];
        r[0] = len as u8;
        r[2..6].copy_from_slice(&lba.to_le_bytes());
        r[10..14].copy_from_slice(&(SECTOR_SIZE as u32).to_le_bytes());
        r[25] = 0x02;
        r[32] = name.len() as u8;
        r[33..33 + name.len()].copy_from_slice(name);
        r
    };

    // Root directory at sector 18
    let mut off = 18 * SECTOR_SIZE;
    for rec in [
        make_dir_rec(&[0x00], 18),
        make_dir_rec(&[0x01], 18),
        make_dir_rec(b"CASPER", 19),
        make_dir_rec(b"ISOLINUX", 20),
    ] {
        img[off..off + rec.len()].copy_from_slice(&rec);
        off += rec.len();
    }

    img
}

fn win_host() -> HostFacts {
    HostFacts {
        os: HostOsInfo::Windows {
            build: Some(26100),
            whpx_enabled: TriState::Yes,
        },
        arch: Architecture::X86_64,
        cpu: HostCpuFacts {
            vendor: CpuVendor::Intel,
            topology: CpuTopology::Uniform {
                logical_cpus: 8,
                physical_cores: Some(4),
            },
            isa_level: IsaLevel::X86V3,
            features: CpuFeatureBits::SSE4_2
                .union(CpuFeatureBits::POPCNT)
                .union(CpuFeatureBits::AVX2),
            logical_cpus: 8,
            brand_string: Some("Intel Core i7".to_string()),
        },
        memory: HostMemoryFacts {
            total_mib: Some(16384),
            available_mib: Some(8192),
        },
        accelerators: vec![
            AcceleratorProbe {
                kind: AcceleratorKind::Whpx,
                availability: AcceleratorAvailability::Available,
            },
            AcceleratorProbe {
                kind: AcceleratorKind::Tcg,
                availability: AcceleratorAvailability::Available,
            },
        ],
    }
}

fn qemu_facts_for(arch: Architecture) -> QemuFacts {
    QemuFacts {
        fingerprint: BinaryFingerprint {
            path: PathBuf::from(arch.qemu_binary_stem().to_string()),
            size_bytes: 1_000_000,
            mtime_unix_secs: 1_700_000_000,
        },
        version: SemVer::new(10, 0, 0),
        target_arch: arch,
        completeness: ProbeCompleteness::Complete,
        accelerators: AccelBits::WHPX.union(AccelBits::TCG),
        machines: BTreeSet::from(["q35".to_string(), "virt".to_string()]),
        cpu_models: BTreeSet::from([
            "max".to_string(),
            "Haswell".to_string(),
            "cortex-a72".to_string(),
        ]),
        devices: DeviceBits::VIRTIO_VGA
            .union(DeviceBits::VIRTIO_GPU_PCI)
            .union(DeviceBits::VIRTIO_NET_PCI)
            .union(DeviceBits::QEMU_XHCI)
            .union(DeviceBits::USB_TABLET)
            .union(DeviceBits::USB_KBD),
        tpm_backends: TpmBackendBits::EMPTY,
        displays: DisplayBits::GTK.union(DisplayBits::SDL),
        firmwares: vec![FirmwareArtifact {
            id: "ovmf-std".to_string(),
            arch,
            code_path: PathBuf::from("edk2-code.fd"),
            vars_template_path: Some(PathBuf::from("edk2-vars.fd")),
            secure_boot: false,
            requires_smm: false,
            enrolled_ms_keys: false,
            delivery_modes: FirmwareDeliveryBits::SPLIT_PFLASH
                .union(FirmwareDeliveryBits::COMBINED_BIOS),
            metadata_source: FirmwareMetaSource::QemuJsonDescriptor,
        }],
        swtpm: None,
        has_chardev_qemu_vdagent: false,
    }
}

struct TestPlatform {
    dirs: AppDirectories,
}

impl PlatformProvider for TestPlatform {
    fn directories(&self) -> &AppDirectories {
        &self.dirs
    }

    fn capabilities(&self) -> HostCapabilities {
        HostCapabilities {
            os_name: "Linux".into(),
            arch: "x86_64".into(),
            logical_cpus: 8,
            total_memory_mib: Some(16384),
            available_accelerators: vec![AcceleratorKind::Tcg],
            cpu_model: None,
            hypervisor_note: None,
        }
    }

    fn executable_name(&self, stem: &str) -> String {
        stem.to_string()
    }

    fn well_known_qemu_dirs(&self) -> Vec<PathBuf> {
        Vec::new()
    }

    fn system_path_dirs(&self) -> Vec<PathBuf> {
        Vec::new()
    }
}

#[test]
fn iso_inspector_detects_win11_win10_linux_unknown_and_corrupted_safely() {
    let dir = temp_dir("iso-inspect");
    let inspector = DefaultIsoInspector::new();

    // 1. Windows 11 UDF + MSWIM XML with neutral filename
    let win11_path = dir.join("my_image.iso");
    fs::write(
        &win11_path,
        build_synthetic_windows_udf_iso("CCCOMA_X64FRE_EN-US_DV9", 26100, "Windows 11 Pro"),
    )
    .unwrap();
    let win11 = inspector.inspect(&win11_path);
    assert_eq!(win11.confidence, IsoInspectionConfidence::Verified);
    assert!(win11.has_windows_installer_layout);
    assert!(win11.has_efi_boot);
    assert_eq!(win11.wim_build, Some(26100));
    assert_eq!(
        win11.detected_os,
        DetectedIsoOs::Windows11 {
            build: Some(26100),
            image_name: Some("Windows 11 Pro".to_string()),
        }
    );

    // 2. Windows 10 UDF + MSWIM XML
    let win10_path = dir.join("installer_old.iso");
    fs::write(
        &win10_path,
        build_synthetic_windows_udf_iso("CENA_X64FREV_EN-US_DV5", 19045, "Windows 10 Pro"),
    )
    .unwrap();
    let win10 = inspector.inspect(&win10_path);
    assert_eq!(win10.confidence, IsoInspectionConfidence::Verified);
    assert_eq!(
        win10.detected_os,
        DetectedIsoOs::Windows10 {
            build: Some(19045),
            image_name: Some("Windows 10 Pro".to_string()),
        }
    );

    // 3. Linux ISO intentionally named "win11_fake.iso" -> Verified Linux, no Win11 assist in Auto
    let linux_path = dir.join("win11_fake.iso");
    fs::write(&linux_path, build_synthetic_linux_iso9660("UBUNTU_24_04")).unwrap();
    let linux = inspector.inspect(&linux_path);
    assert_eq!(linux.confidence, IsoInspectionConfidence::Verified);
    assert_eq!(linux.detected_os, DetectedIsoOs::Linux);

    let engine = DefaultCompatEngine::new();
    let host = win_host();
    let qemu = qemu_facts_for(Architecture::X86_64);
    let win11_spec = VmSpec {
        id: "vm-linux-in-win11".into(),
        name: "Win11 Profile".into(),
        architecture: Architecture::X86_64,
        cpu_cores: 4,
        memory_mib: 4096,
        disk_path: dir.join("disk.qcow2"),
        disk_format: DiskFormat::Qcow2,
        disk_size_gib: 64,
        iso_path: Some(linux_path.clone()),
        accelerator: AcceleratorKind::Auto,
        guest_resolution: Resolution::new(1920, 1080),
        auto_guest_resolution: true,
        clipboard_sharing: true,
        extra_disks: Vec::new(),
        firmware: FirmwareMode::Uefi,
        boot_order: BootOrder::IsoThenDisk,
        network: NetworkConfig::default(),
        qemu_tuning: QemuTuningConfig::default(),
        security: SecurityConfig::default(),
        guest_os: GuestOsProfile::Windows11,
    };
    let linux_res = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &win11_spec,
        iso_facts: Some(&linux),
        policy: PolicyMode::Automatic,
    });
    assert!(linux_res.plan.auxiliary_media.is_empty());

    // 4. Custom/unknown ISO -> Unknown, but ForceEnable still attaches Win11UnattendIso
    let custom_path = dir.join("custom.iso");
    fs::write(&custom_path, vec![0u8; 20 * SECTOR_SIZE]).unwrap();
    let custom = inspector.inspect(&custom_path);
    assert_eq!(custom.detected_os, DetectedIsoOs::Unknown);
    assert_eq!(custom.confidence, IsoInspectionConfidence::Unknown);

    let mut forced_spec = win11_spec.clone();
    forced_spec.guest_os = GuestOsProfile::Generic;
    forced_spec.security.win11_assist = AssistMediaPolicy::ForceEnable;
    let forced_res = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &forced_spec,
        iso_facts: Some(&custom),
        policy: PolicyMode::Automatic,
    });
    assert!(
        forced_res
            .plan
            .auxiliary_media
            .iter()
            .any(|m| matches!(m, AuxMediaPlan::Win11UnattendIso { .. }))
    );

    // 5. Corrupted / truncated ISO -> no panic, returns Unknown
    let corrupt_path = dir.join("corrupt.iso");
    fs::write(&corrupt_path, b"not a valid iso").unwrap();
    let corrupt = inspector.inspect(&corrupt_path);
    assert_eq!(corrupt.detected_os, DetectedIsoOs::Unknown);
    assert_eq!(corrupt.confidence, IsoInspectionConfidence::Unknown);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn win11_assist_iso_round_trip_validates_iso9660_joliet_and_xml_content() {
    let dir = temp_dir("assist-iso");

    // Verify both x86_64 (amd64) and aarch64 (arm64) XML generation
    let xml_x64 = build_win11_autounattend_xml(Architecture::X86_64, true, true, true, true);
    assert!(xml_x64.contains("processorArchitecture=\"amd64\""));
    assert!(xml_x64.contains("BypassTPMCheck"));
    assert!(xml_x64.contains("BypassSecureBootCheck"));
    assert!(xml_x64.contains("BypassRAMCheck"));
    assert!(xml_x64.contains("BypassCPUCheck"));

    let xml_arm = build_win11_autounattend_xml(Architecture::Aarch64, true, false, false, true);
    assert!(xml_arm.contains("processorArchitecture=\"arm64\""));
    assert!(xml_arm.contains("BypassTPMCheck"));
    assert!(!xml_arm.contains("BypassSecureBootCheck"));
    assert!(!xml_arm.contains("BypassRAMCheck"));
    assert!(xml_arm.contains("BypassCPUCheck"));

    // Materialize via ensure_win11_assist_iso and verify ISO-9660 + Joliet layout
    let iso_path =
        ensure_win11_assist_iso(&dir, Architecture::X86_64, true, true, true, true).unwrap();
    assert_eq!(iso_path, dir.join(WIN11_ASSIST_ISO_FILENAME));
    let bytes = fs::read(&iso_path).unwrap();
    assert_eq!(bytes.len() % SECTOR_SIZE, 0);

    // Determinism check: pure builder produces identical bytes
    let pure_bytes = build_single_file_iso9660(
        WIN11_ASSIST_VOLUME_ID,
        "AUTOUNATTEND.XML",
        "autounattend.xml",
        xml_x64.as_bytes(),
    );
    assert_eq!(bytes, pure_bytes);

    // Sector 16: PVD
    let pvd = &bytes[16 * SECTOR_SIZE..17 * SECTOR_SIZE];
    assert_eq!(pvd[0], 0x01);
    assert_eq!(&pvd[1..6], b"CD001");
    assert_eq!(
        String::from_utf8_lossy(&pvd[40..72]).trim(),
        WIN11_ASSIST_VOLUME_ID
    );

    // Sector 17: Joliet SVD
    let svd = &bytes[17 * SECTOR_SIZE..18 * SECTOR_SIZE];
    assert_eq!(svd[0], 0x02);
    assert_eq!(&svd[1..6], b"CD001");
    assert_eq!(&svd[88..91], &[0x25, 0x2F, 0x45]);

    // Sector 18: Terminator
    let term = &bytes[18 * SECTOR_SIZE..19 * SECTOR_SIZE];
    assert_eq!(term[0], 0xFF);
    assert_eq!(&term[1..6], b"CD001");

    // Sector 21: ISO-9660 root directory contains AUTOUNATTEND.XML;1 pointing to sector 25
    let iso_root = &bytes[21 * SECTOR_SIZE..22 * SECTOR_SIZE];
    let iso_root_str = String::from_utf8_lossy(iso_root);
    assert!(iso_root_str.contains("AUTOUNATTEND.XML;1"));

    // Sector 25: Exact XML payload
    let extracted = &bytes[25 * SECTOR_SIZE..25 * SECTOR_SIZE + xml_x64.len()];
    assert_eq!(extracted, xml_x64.as_bytes());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn emit_and_preview_attach_win11_assist_for_x86_64_and_aarch64_without_second_cdrom() {
    let dir = temp_dir("emit-assist");
    let engine = DefaultCompatEngine::new();
    let host = win_host();

    let dirs = AppDirectories {
        mode: StorageMode::Portable,
        config_dir: dir.join("config"),
        data_dir: dir.join("data"),
        settings_file: dir.join("config/settings.toml"),
        machines_dir: dir.join("machines"),
        isos_dir: dir.join("isos"),
        runtime_dir: dir.join("runtime"),
    };
    let platform = Arc::new(TestPlatform { dirs });
    let runner = LocalVmProcessManager::new(platform);

    // 1. x86_64: ide-cd + coexists with -cdrom
    let vm_dir_x64 = dir.join("machines/win11-x64");
    let spec_x64 = VmSpec {
        id: "win11-x64".into(),
        name: "Win11 x64".into(),
        architecture: Architecture::X86_64,
        cpu_cores: 4,
        memory_mib: 4096,
        disk_path: vm_dir_x64.join("disk.qcow2"),
        disk_format: DiskFormat::Qcow2,
        disk_size_gib: 64,
        iso_path: Some(dir.join("win11-installer.iso")),
        accelerator: AcceleratorKind::Auto,
        guest_resolution: Resolution::new(1920, 1080),
        auto_guest_resolution: true,
        clipboard_sharing: true,
        extra_disks: Vec::new(),
        firmware: FirmwareMode::Uefi,
        boot_order: BootOrder::IsoThenDisk,
        network: NetworkConfig::default(),
        qemu_tuning: QemuTuningConfig::default(),
        security: SecurityConfig::default(),
        guest_os: GuestOsProfile::Windows11,
    };
    let res_x64 = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu_facts_for(Architecture::X86_64),
        spec: &spec_x64,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });
    let expected_assist_x64 = vm_win11_assist_iso_path(&vm_dir_x64);
    let args_x64 = emit_launch_plan_with_paths(
        &res_x64.plan,
        None,
        None,
        EmittedFirmwarePaths {
            assist_iso_path: Some(&expected_assist_x64),
            ..Default::default()
        },
    );
    assert_eq!(args_x64.iter().filter(|a| *a == "-cdrom").count(), 1);
    assert!(
        args_x64
            .iter()
            .any(|a| a.contains("id=rustq_assist,media=cdrom,readonly=on"))
    );
    assert!(args_x64.iter().any(|a| a == "ide-cd,drive=rustq_assist"));

    // preview_plan matches emitted args and does NOT create the file on disk
    let preview_x64 = runner.preview_plan(None, &res_x64.plan).unwrap();
    assert!(preview_x64.contains("ide-cd,drive=rustq_assist"));
    assert!(preview_x64.contains(WIN11_ASSIST_ISO_FILENAME));
    assert!(!expected_assist_x64.exists());

    // 2. aarch64: usb-storage + coexists with -cdrom
    let vm_dir_arm = dir.join("machines/win11-arm");
    let mut spec_arm = spec_x64.clone();
    spec_arm.id = "win11-arm".into();
    spec_arm.name = "Win11 ARM64".into();
    spec_arm.architecture = Architecture::Aarch64;
    spec_arm.disk_path = vm_dir_arm.join("disk.qcow2");
    let res_arm = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu_facts_for(Architecture::Aarch64),
        spec: &spec_arm,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });
    let expected_assist_arm = vm_win11_assist_iso_path(&vm_dir_arm);
    let args_arm = emit_launch_plan_with_paths(
        &res_arm.plan,
        None,
        None,
        EmittedFirmwarePaths {
            assist_iso_path: Some(&expected_assist_arm),
            ..Default::default()
        },
    );
    assert_eq!(args_arm.iter().filter(|a| *a == "-cdrom").count(), 1);
    assert!(
        args_arm
            .iter()
            .any(|a| a.contains("id=rustq_assist,format=raw,readonly=on"))
    );
    assert!(
        args_arm
            .iter()
            .any(|a| a == "usb-storage,drive=rustq_assist,removable=on")
    );

    let preview_arm = runner.preview_plan(None, &res_arm.plan).unwrap();
    assert!(preview_arm.contains("usb-storage,drive=rustq_assist,removable=on"));
    assert!(!expected_assist_arm.exists());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn emit_launch_plan_respects_device_plan_usb_flags_and_fallback_gpu() {
    let spec = VmSpec {
        id: "no-usb-fallback-gpu".into(),
        name: "NoUsbFallbackGpu".into(),
        architecture: Architecture::X86_64,
        cpu_cores: 2,
        memory_mib: 2048,
        disk_path: PathBuf::from("disk.qcow2"),
        disk_format: DiskFormat::Qcow2,
        disk_size_gib: 32,
        iso_path: None,
        accelerator: AcceleratorKind::Auto,
        guest_resolution: Resolution::new(1920, 1080),
        auto_guest_resolution: true,
        clipboard_sharing: true,
        extra_disks: Vec::new(),
        firmware: FirmwareMode::Bios,
        boot_order: BootOrder::default(),
        network: NetworkConfig::default(),
        qemu_tuning: QemuTuningConfig::default(),
        security: SecurityConfig::default(),
        guest_os: GuestOsProfile::LinuxModern,
    };

    let mut qemu = qemu_facts_for(Architecture::X86_64);
    qemu.devices = DeviceBits::BOCHS_DISPLAY.union(DeviceBits::VIRTIO_NET_PCI);
    let host = win_host();
    let engine = DefaultCompatEngine::new();
    let res = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });

    assert_eq!(res.plan.devices.gpu_device, "bochs-display");
    assert!(!res.plan.devices.usb_controller);
    assert!(!res.plan.devices.usb_tablet);
    assert!(!res.plan.devices.usb_kbd);

    let args = emit_launch_plan_with_paths(&res.plan, None, None, EmittedFirmwarePaths::default());
    assert!(!args.iter().any(|a| a == "qemu-xhci"));
    assert!(!args.iter().any(|a| a == "usb-tablet"));
    assert!(!args.iter().any(|a| a == "usb-kbd"));
    assert!(args.iter().any(|a| a == "bochs-display"));
    assert!(!args.iter().any(|a| a.starts_with("bochs-display,edid=")));
}
