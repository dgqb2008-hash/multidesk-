//! 将 assets/ 中的 ICO 图标编译为 COFF 资源对象，链接进 PE 的 .rsrc 节。
//!
//! 项目使用 rust-lld 且零外部依赖，因此不依赖 windres/rc.exe：
//! 这里直接生成标准 x86_64 COFF 对象（含 .rsrc 节与 IMAGE_REL_AMD64_ADDR32NB 重定位），
//! 与 windres -O coff 的输出结构一致，可被引擎链接器原样合并。
//!
//! 资源布局：
//!   RT_GROUP_ICON id=1 -> 主程序图标（Explorer / 任务栏 / 窗口标题栏）
//!   RT_GROUP_ICON id=2 -> 托盘运行图标（通知区域，带绿色运行中状态点）

use std::fs;
use std::path::PathBuf;

const RT_ICON: u32 = 3;
const RT_GROUP_ICON: u32 = 14;
const LANG_ENGLISH_US: u32 = 0x0409;
const IMAGE_REL_AMD64_ADDR32NB: u16 = 3;

struct IcoImage {
    width: u8,
    height: u8,
    bytes: Vec<u8>,
}

fn parse_ico(path: &str) -> Vec<IcoImage> {
    let data = fs::read(path).unwrap_or_else(|e| panic!("读取 {path} 失败: {e}"));
    assert_eq!(&data[..4], &[0, 0, 1, 0], "{path} 不是有效的 ICO 文件");
    let count = u16::from_le_bytes([data[4], data[5]]) as usize;
    assert!(count > 0, "{path} 不含图标图像");
    (0..count)
        .map(|i| {
            let o = 6 + i * 16;
            let size = u32::from_le_bytes(data[o + 8..o + 12].try_into().unwrap()) as usize;
            let off = u32::from_le_bytes(data[o + 12..o + 16].try_into().unwrap()) as usize;
            assert!(off + size <= data.len(), "{path} 第 {i} 项图像越界");
            IcoImage {
                width: data[o],      // 0 表示 256
                height: data[o + 1], // 0 表示 256
                bytes: data[off..off + size].to_vec(),
            }
        })
        .collect()
}

fn align4(buf: &mut Vec<u8>) {
    while buf.len() % 4 != 0 {
        buf.push(0);
    }
}

fn put_u16(buf: &mut Vec<u8>, v: u16) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn put_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn put_dir_header(buf: &mut Vec<u8>, id_entries: u16) {
    put_u32(buf, 0); // Characteristics
    put_u32(buf, 0); // TimeDateStamp
    put_u16(buf, 0); // MajorVersion
    put_u16(buf, 0); // MinorVersion
    put_u16(buf, 0); // NumberOfNamedEntries
    put_u16(buf, id_entries);
}

fn put_dir_entry(buf: &mut Vec<u8>, id: u32, subdir_offset: Option<u32>) {
    put_u32(buf, id);
    match subdir_offset {
        Some(off) => put_u32(buf, 0x8000_0000 | off),
        None => put_u32(buf, 0), // 稍后由数据项填充
    }
}

fn put_data_entry(buf: &mut Vec<u8>, size: u32, relocs: &mut Vec<u32>) -> usize {
    let entry_off = buf.len();
    put_u32(buf, 0); // OffsetToData：由 ADDR32NB 重定位填写
    put_u32(buf, size);
    put_u32(buf, 0); // CodePage
    put_u32(buf, 0); // Reserved
    relocs.push(entry_off as u32);
    entry_off
}

fn group_bytes(images: &[(u16, &IcoImage)]) -> Vec<u8> {
    let mut buf = Vec::new();
    put_u16(&mut buf, 0); // reserved
    put_u16(&mut buf, 1); // RES_ICON
    put_u16(&mut buf, images.len() as u16);
    for &(id, img) in images {
        buf.push(img.width);
        buf.push(img.height);
        buf.push(0); // bColorCount
        buf.push(0); // bReserved
        put_u16(&mut buf, 1); // wPlanes
        put_u16(&mut buf, 32); // wBitCount
        put_u32(&mut buf, img.bytes.len() as u32);
        put_u16(&mut buf, id);
    }
    buf
}

fn build_coff(groups: &[Vec<IcoImage>]) -> Vec<u8> {
    // 为所有图像分配唯一 RT_ICON ID，并建立 (image_id, image) 列表
    let mut all_images: Vec<(u16, &IcoImage)> = Vec::new();
    let mut group_images: Vec<Vec<(u16, &IcoImage)>> = Vec::new();
    for group in groups {
        let mut entries = Vec::new();
        for img in group {
            let id = all_images.len() as u16 + 1;
            all_images.push((id, img));
            entries.push((id, img));
        }
        group_images.push(entries);
    }
    let n_images = all_images.len() as u16;
    let n_groups = group_images.len() as u16;

    // ---- 第一遍：计算资源目录布局 ----
    let root_off = 0usize;
    let icon_l2_off = root_off + 16 + 8 * 2;
    let icon_l3_off = icon_l2_off + 16 + 8 * n_images as usize;
    let group_l2_off = icon_l3_off + 24 * n_images as usize;
    let group_l3_off = group_l2_off + 16 + 8 * n_groups as usize;
    let data_entries_off = group_l3_off + 24 * n_groups as usize;
    let raw_data_off = data_entries_off + 16 * (n_images as usize + n_groups as usize);

    let mut rsrc = Vec::new();
    let mut relocs: Vec<u32> = Vec::new();

    // 根资源目录：RT_ICON 与 RT_GROUP_ICON
    assert_eq!(rsrc.len(), root_off);
    put_dir_header(&mut rsrc, 2);
    put_dir_entry(&mut rsrc, RT_ICON, Some(icon_l2_off as u32));
    put_dir_entry(&mut rsrc, RT_GROUP_ICON, Some(group_l2_off as u32));

    // RT_ICON -> 图像 ID -> 语言 -> DATA_ENTRY
    assert_eq!(rsrc.len(), icon_l2_off);
    put_dir_header(&mut rsrc, n_images);
    for (i, &(id, _)) in all_images.iter().enumerate() {
        put_dir_entry(&mut rsrc, id as u32, Some((icon_l3_off + i * 24) as u32));
    }
    for _ in 0..n_images {
        put_dir_header(&mut rsrc, 1);
        put_dir_entry(&mut rsrc, LANG_ENGLISH_US, None);
    }
    // L3 条目的 OffsetToData 指向按图像顺序排列的 DATA_ENTRY
    for i in 0..n_images as usize {
        let entry_pos = icon_l3_off + i * 24 + 16 + 4;
        rsrc[entry_pos..entry_pos + 4]
            .copy_from_slice(&(data_entries_off as u32 + i as u32 * 16).to_le_bytes());
    }

    // RT_GROUP_ICON -> 组 ID -> 语言 -> DATA_ENTRY
    assert_eq!(rsrc.len(), group_l2_off);
    put_dir_header(&mut rsrc, n_groups);
    for g in 0..n_groups as usize {
        put_dir_entry(
            &mut rsrc,
            (g + 1) as u32,
            Some((group_l3_off + g * 24) as u32),
        );
    }
    for _ in 0..n_groups {
        put_dir_header(&mut rsrc, 1);
        put_dir_entry(&mut rsrc, LANG_ENGLISH_US, None);
    }
    for i in 0..n_groups as usize {
        let entry_pos = group_l3_off + i * 24 + 16 + 4;
        rsrc[entry_pos..entry_pos + 4].copy_from_slice(
            &(data_entries_off as u32 + (n_images as usize + i) as u32 * 16).to_le_bytes(),
        );
    }

    // DATA_ENTRY 表
    assert_eq!(rsrc.len(), data_entries_off);
    for &(_, img) in &all_images {
        put_data_entry(&mut rsrc, img.bytes.len() as u32, &mut relocs);
    }
    for entries in &group_images {
        let g = group_bytes(entries);
        put_data_entry(&mut rsrc, g.len() as u32, &mut relocs);
    }

    // 实际数据：先所有 RT_ICON 图像，再所有 RT_GROUP_ICON 数据，4 字节对齐
    assert_eq!(rsrc.len(), raw_data_off);
    let mut data_offsets = Vec::new();
    for &(_, img) in &all_images {
        align4(&mut rsrc);
        data_offsets.push(rsrc.len() as u32);
        rsrc.extend_from_slice(&img.bytes);
    }
    for entries in &group_images {
        align4(&mut rsrc);
        data_offsets.push(rsrc.len() as u32);
        rsrc.extend_from_slice(&group_bytes(entries));
    }
    for (i, off) in data_offsets.iter().enumerate() {
        let entry_pos = data_entries_off + i * 16;
        rsrc[entry_pos..entry_pos + 4].copy_from_slice(&off.to_le_bytes());
    }
    align4(&mut rsrc);

    // ---- 生成 x86_64 COFF 对象 ----
    // 注意：使用普通静态符号而非「节符号」（名称等于节名、Value=0 的 STATIC 符号），
    // 以兼容 rust-lld 对节符号的重定位处理；符号表后紧跟字符串表，再跟重定位表。
    let mut obj = Vec::new();
    let header_size = 20 + 40;
    let symbol_table_off = header_size + rsrc.len();
    let symbols_size = 18; // 1 个普通静态符号
    let string_table_off = symbol_table_off + symbols_size;
    let string_table_size = 4; // 空字符串表（符号使用 8 字节内联名称）
    let relocations_off = string_table_off + string_table_size;

    // COFF File Header
    put_u16(&mut obj, 0x8664); // Machine: AMD64
    put_u16(&mut obj, 1); // NumberOfSections
    put_u32(&mut obj, 0); // TimeDateStamp
    put_u32(&mut obj, symbol_table_off as u32);
    put_u32(&mut obj, 1); // NumberOfSymbols
    put_u16(&mut obj, 0); // SizeOfOptionalHeader
    put_u16(&mut obj, 0); // Characteristics

    // Section Header: .rsrc
    obj.extend_from_slice(b".rsrc\0\0\0");
    put_u32(&mut obj, 0); // VirtualSize
    put_u32(&mut obj, 0); // VirtualAddress
    put_u32(&mut obj, rsrc.len() as u32); // SizeOfRawData
    put_u32(&mut obj, header_size as u32); // PointerToRawData
    put_u32(&mut obj, relocations_off as u32); // PointerToRelocations
    put_u32(&mut obj, 0); // PointerToLinenumbers
    put_u16(&mut obj, relocs.len() as u16); // NumberOfRelocations
    put_u16(&mut obj, 0); // NumberOfLinenumbers
    put_u32(&mut obj, 0x4000_0040); // CNT_INITIALIZED_DATA | MEM_READ

    assert_eq!(obj.len(), header_size);
    obj.extend_from_slice(&rsrc);

    // Symbol Table: 指向 .rsrc 起始的普通静态符号（8 字节内联名称）
    assert_eq!(obj.len(), symbol_table_off);
    obj.extend_from_slice(b"MD_RSRC_");
    put_u32(&mut obj, 0); // Value：节内偏移 0
    put_u16(&mut obj, 1); // SectionNumber
    put_u16(&mut obj, 0); // Type
    obj.push(3); // StorageClass: STATIC
    obj.push(0); // NumberOfAuxSymbols

    // String Table（空）
    assert_eq!(obj.len(), string_table_off);
    put_u32(&mut obj, string_table_size as u32);

    // Relocations：每个 DATA_ENTRY 的 OffsetToData（节内偏移作为加数）转换为 RVA
    assert_eq!(obj.len(), relocations_off);
    for rva in relocs {
        put_u32(&mut obj, rva);
        put_u32(&mut obj, 0); // SymbolTableIndex = MD_RSRC_
        put_u16(&mut obj, IMAGE_REL_AMD64_ADDR32NB);
    }
    obj
}

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());

    let main_ico = manifest_dir.join("assets/multidesk.ico");
    let tray_ico = manifest_dir.join("assets/multidesk-tray.ico");
    println!("cargo:rerun-if-changed={}", main_ico.display());
    println!("cargo:rerun-if-changed={}", tray_ico.display());

    let coff = build_coff(&[
        parse_ico(main_ico.to_str().unwrap()),
        parse_ico(tray_ico.to_str().unwrap()),
    ]);
    let obj_path = out_dir.join("multidesk_res.o");
    fs::write(&obj_path, coff).unwrap_or_else(|e| panic!("写入资源对象失败: {e}"));
    println!("cargo:rustc-link-arg={}", obj_path.display());
}
