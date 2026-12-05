use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn escape_rust_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn detect_preview_format(bytes: &[u8]) -> Option<u8> {
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(0)
    } else if bytes.len() >= 6 && (&bytes[0..6] == b"GIF87a" || &bytes[0..6] == b"GIF89a") {
        Some(1)
    } else if bytes.len() >= 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
        Some(2)
    } else {
        None
    }
}

fn emit_embedded_previews(manifest_dir: &Path) -> String {
    println!("cargo:rerun-if-env-changed=SF2CE_PREVIEW_PATHS");
    let raw = env::var("SF2CE_PREVIEW_PATHS").unwrap_or_default();

    let mut preview_files: Vec<(PathBuf, Option<String>)> = Vec::new();
    if !raw.trim().is_empty() {
        for part in raw.split(':').filter(|s| !s.trim().is_empty()) {
            let (path_str, label_opt) = match part.split_once('|') {
                Some((p, l)) => (p.trim(), Some(l.trim().to_owned())),
                None => (part.trim(), None),
            };
            let pb = PathBuf::from(path_str);
            let full = if pb.is_absolute() {
                pb
            } else {
                manifest_dir.join(pb)
            };
            preview_files.push((full, label_opt));
        }
    } else {
        let default_dir = manifest_dir.join("assets/previews");
        println!("cargo:rerun-if-changed={}", default_dir.display());
        if let Ok(rd) = fs::read_dir(&default_dir) {
            let mut found: Vec<PathBuf> = rd
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file())
                .collect();
            found.sort();
            for p in found {
                let label = match p.file_stem().and_then(|s| s.to_str()).unwrap_or_default() {
                    s if s.contains("battle") => Some("实战对战".to_owned()),
                    s if s.contains("select") => Some("经典选人".to_owned()),
                    _ => None,
                };
                preview_files.push((p, label));
            }
        }
    }

    let mut entries = String::new();
    for (idx, (full, label_opt)) in preview_files.into_iter().enumerate() {
        let canonical = fs::canonicalize(&full)
            .unwrap_or_else(|e| panic!("preview file not found at {}: {e}", full.display()));
        println!("cargo:rerun-if-changed={}", canonical.display());
        let bytes = fs::read(&canonical)
            .unwrap_or_else(|e| panic!("failed to read preview {}: {e}", canonical.display()));
        let Some(fmt_tag) = detect_preview_format(&bytes) else {
            continue;
        };
        let label = label_opt
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("游戏预览 {}", idx + 1));
        entries.push_str(&format!(
            "    ({}, {}, include_bytes!({})),\n",
            escape_rust_str(&label),
            fmt_tag,
            escape_rust_str(&canonical.to_string_lossy()),
        ));
    }
    format!("pub const EMBEDDED_PREVIEWS: &[(&str, u8, &[u8])] = &[\n{entries}];\n")
}

fn resolve_rom_path(manifest_dir: &Path) -> Option<PathBuf> {
    for var in ["SF2CE_ROM_PATH", "CPS1_ROM_PATH"] {
        println!("cargo:rerun-if-env-changed={var}");
        if let Ok(val) = env::var(var) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                let pb = PathBuf::from(trimmed);
                return Some(if pb.is_absolute() {
                    pb
                } else {
                    manifest_dir.join(pb)
                });
            }
        }
    }
    let default_rom = manifest_dir.join("roms/sf2ce.zip");
    println!("cargo:rerun-if-changed={}", default_rom.display());
    if default_rom.is_file() {
        Some(default_rom)
    } else {
        None
    }
}

fn main() {
    println!("cargo:rerun-if-env-changed=SF2CE_THEME_ID");
    println!("cargo:rerun-if-env-changed=SF2CE_THEME_NAME");
    println!("cargo:rerun-if-env-changed=SF2CE_THEME_DESC");

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let prepared = match resolve_rom_path(&manifest_dir) {
        Some(abs) => {
            let canonical = fs::canonicalize(&abs)
                .unwrap_or_else(|e| panic!("CPS1 ROM not found at {}: {e}", abs.display()));
            println!("cargo:rerun-if-changed={}", canonical.display());
            cps1_emu::rom::prepare_from_path(&canonical).unwrap_or_else(|e| panic!("{e}"))
        }
        None => cps1_emu::rom::build_demo_cartridge(),
    };

    let theme_id = env::var("SF2CE_THEME_ID")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| prepared.default_id.clone());
    let theme_name = env::var("SF2CE_THEME_NAME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| prepared.default_name.clone());
    let theme_desc = env::var("SF2CE_THEME_DESC")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| prepared.default_desc.clone());

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let prg_path = out_dir.join("rom_prg.bin");
    let gfx_path = out_dir.join("rom_gfx.bin");
    let z80_path = out_dir.join("rom_z80.bin");
    let sample_path = out_dir.join("rom_sample.bin");
    fs::write(&prg_path, &prepared.prg_68k).expect("write rom_prg.bin");
    fs::write(&gfx_path, &prepared.gfx_packed_4bpp).expect("write rom_gfx.bin");
    fs::write(&z80_path, &prepared.z80_rom).expect("write rom_z80.bin");
    fs::write(&sample_path, &prepared.sample_rom).expect("write rom_sample.bin");

    let rom_hash = prepared.rom_hash();
    let board_expr = prepared.board_config_rust_expr();
    let previews_decl = emit_embedded_previews(&manifest_dir);

    let generated = format!(
        "pub const THEME_ID: &str = {};\n\
         pub const THEME_NAME: &str = {};\n\
         pub const THEME_DESC: &str = {};\n\
         pub const ROM_LABEL: &str = {};\n\
         pub const ROM_HASH: u64 = {:#018X};\n\
         pub const PRG_ROM: &[u8] = include_bytes!({});\n\
         pub const GFX_ROM: &[u8] = include_bytes!({});\n\
         pub const Z80_ROM: &[u8] = include_bytes!({});\n\
         pub const SAMPLE_ROM: &[u8] = include_bytes!({});\n\
         pub const BOARD_CONFIG: cps1_emu::BoardConfig = {board_expr};\n\
         {previews_decl}",
        escape_rust_str(&theme_id),
        escape_rust_str(&theme_name),
        escape_rust_str(&theme_desc),
        escape_rust_str(&prepared.default_label),
        rom_hash,
        escape_rust_str(&prg_path.to_string_lossy()),
        escape_rust_str(&gfx_path.to_string_lossy()),
        escape_rust_str(&z80_path.to_string_lossy()),
        escape_rust_str(&sample_path.to_string_lossy()),
    );
    fs::write(out_dir.join("cartridge_config.rs"), generated)
        .expect("failed to write cartridge_config.rs");
}
