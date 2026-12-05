//! `cps1-cartridge` — Self-Contained Capcom CPS-1.5 (QSound) Arcade Theme for Flash Pinyin.
//!
//! Bundles a pure-Rust CPS-1.5 emulator (Motorola 68000 @ 12 MHz via `r68k`, Z80 @ 8 MHz via
//! `z80emu`, Kabuki opcode/data decryption, DL-1425 QSound stereo DSP HLE, CPS-A/B 384×224 PPU,
//! and 93C46 serial EEPROM) together with a compile-time prepared arcade ROM.
//!
//! Build default open-source test board:
//! ```sh
//! cargo build --manifest-path examples/themes/cps1-cartridge/Cargo.toml \
//!   --target wasm32-unknown-unknown --release
//! ```
//!
//! Pack any supported MAME/FBNeo CPS-1.5 ROM zip (e.g. `dino.zip` Cadillacs and Dinosaurs):
//! ```sh
//! bash scripts/pack-cps1-theme.sh /path/to/dino.zip --install
//! ```

include!(concat!(env!("OUT_DIR"), "/cartridge_config.rs"));

use cps1_emu::{ArcadeInput, Cps1Core, SAMPLE_RATE, SCREEN_H, SCREEN_W, inp};
use flash_pinyin_theme_sdk::{
    AlignH, AlignV, BackdropSpec, Canvas, DiscoveredSubnet, HitRegion, HitTarget, HostApi,
    LayoutRequest, NetErrorCode, NetState, PluginLayoutResult, PointF, PreviewAppearance,
    PreviewMediaFormat, RectF, RenderRequest, Rgba, ThemeEvent, ThemeEventKind, ThemeInputOutcome,
    ThemeKey, ThemeKeyEvent, ThemeMetadata, ThemeParamKind, ThemeParamSpec, ThemePlugin,
    ThemePreviewAsset, ThemePreviews, capabilities, export_theme, key_modifiers,
    netplay::{LockstepPhase, LockstepSession, LockstepTick, NetplayInput, format_rom_scope},
};
use std::cell::RefCell;

const BTN_COIN: u32 = 1;
const BTN_PAUSE: u32 = 2;
const BTN_RESET: u32 = 3;
const BTN_MUTE: u32 = 4;
const BTN_CLOSE: u32 = 5;
const BTN_NET_TOGGLE: u32 = 10;
const BTN_NET_CREATE: u32 = 11;
const BTN_NET_JOIN: u32 = 12;
const BTN_NET_LEAVE: u32 = 13;
const BTN_NET_RESYNC: u32 = 14;
const BTN_NET_REFRESH: u32 = 15;
const BTN_NET_OVERLAY_CLOSE: u32 = 16;
const BTN_NET_JOIN_FOUND_BASE: u32 = 20;

fn rom_hash() -> u64 {
    ROM_HASH
}

const HEADER_H: f32 = 30.0;
const BEZEL_PAD: f32 = 10.0;
const SCREEN_INSET: f32 = 6.0;
const FOOTER_H: f32 = 28.0;
const SAVE_FLUSH_INTERVAL_MS: u64 = 1_500;
/// Exact 60.0 Hz target in 1/3 ms units (50 / 3 = 16.667 ms per frame).
const FRAME_STEP_THIRD_MS: u64 = 50;

struct CabinetPalette {
    shell_top: Rgba,
    shell_bot: Rgba,
    shell_border: Rgba,
    header_bar: Rgba,
    trim_accent: Rgba,
    bezel: Rgba,
    bezel_border: Rgba,
    led_running: Rgba,
    text_primary: Rgba,
    text_muted: Rgba,
    pill_bg: Rgba,
    pill_active: Rgba,
    pill_active_text: Rgba,
    btn_bg: Rgba,
    btn_hover: Rgba,
    coin_bg: Rgba,
    coin_hover: Rgba,
}

fn palette_for(idx: usize, is_dark: bool, host_accent: Rgba) -> CabinetPalette {
    match idx {
        // 1: Classic Capcom Arcade (royal blue + vivid arcade gold)
        1 => CabinetPalette {
            shell_top: Rgba::new(26, 48, 108, 250),
            shell_bot: Rgba::new(14, 24, 62, 252),
            shell_border: Rgba::new(255, 204, 48, 165),
            header_bar: Rgba::new(16, 30, 76, 246),
            trim_accent: Rgba::rgb(255, 204, 42),
            bezel: Rgba::rgb(10, 12, 18),
            bezel_border: Rgba::new(255, 204, 48, 110),
            led_running: Rgba::rgb(255, 212, 56),
            text_primary: Rgba::rgb(250, 252, 255),
            text_muted: Rgba::new(196, 214, 248, 210),
            pill_bg: Rgba::new(255, 255, 255, 20),
            pill_active: Rgba::rgb(255, 204, 42),
            pill_active_text: Rgba::rgb(18, 22, 34),
            btn_bg: Rgba::new(255, 255, 255, 22),
            btn_hover: Rgba::new(255, 255, 255, 50),
            coin_bg: Rgba::new(255, 188, 36, 72),
            coin_hover: Rgba::new(255, 196, 44, 130),
        },
        // 2: Crimson Fighter (stealth charcoal + arcade crimson)
        2 => CabinetPalette {
            shell_top: Rgba::new(36, 28, 34, 250),
            shell_bot: Rgba::new(18, 14, 18, 252),
            shell_border: Rgba::new(230, 56, 74, 135),
            header_bar: Rgba::new(146, 22, 36, 244),
            trim_accent: Rgba::rgb(255, 196, 72),
            bezel: Rgba::rgb(10, 10, 13),
            bezel_border: Rgba::new(230, 56, 74, 86),
            led_running: Rgba::rgb(255, 78, 84),
            text_primary: Rgba::rgb(252, 244, 246),
            text_muted: Rgba::new(212, 188, 196, 205),
            pill_bg: Rgba::new(255, 255, 255, 18),
            pill_active: Rgba::rgb(232, 58, 76),
            pill_active_text: Rgba::rgb(255, 250, 250),
            btn_bg: Rgba::new(255, 255, 255, 24),
            btn_hover: Rgba::new(255, 255, 255, 56),
            coin_bg: Rgba::new(255, 196, 62, 68),
            coin_hover: Rgba::new(255, 196, 62, 120),
        },
        // 3: Obsidian Minimal
        3 => CabinetPalette {
            shell_top: Rgba::new(30, 33, 42, 248),
            shell_bot: Rgba::new(16, 18, 25, 250),
            shell_border: Rgba::new(255, 255, 255, 38),
            header_bar: Rgba::new(22, 25, 34, 236),
            trim_accent: host_accent,
            bezel: Rgba::rgb(8, 10, 14),
            bezel_border: Rgba::new(255, 255, 255, 28),
            led_running: Rgba::rgb(78, 234, 146),
            text_primary: Rgba::rgb(240, 244, 252),
            text_muted: Rgba::new(178, 188, 208, 200),
            pill_bg: Rgba::new(255, 255, 255, 18),
            pill_active: Rgba::rgb(78, 234, 146),
            pill_active_text: Rgba::rgb(12, 16, 24),
            btn_bg: Rgba::new(255, 255, 255, 20),
            btn_hover: Rgba::new(255, 255, 255, 44),
            coin_bg: Rgba::new(255, 196, 64, 52),
            coin_hover: Rgba::new(255, 196, 64, 102),
        },
        // 0 (default): Classic Sega Astro City Candy Cabinet (ivory white + arcade neon green)
        _ => CabinetPalette {
            shell_top: if is_dark {
                Rgba::new(232, 235, 238, 248)
            } else {
                Rgba::new(244, 246, 249, 250)
            },
            shell_bot: if is_dark {
                Rgba::new(196, 202, 208, 248)
            } else {
                Rgba::new(216, 221, 228, 250)
            },
            shell_border: Rgba::new(34, 184, 108, 155),
            header_bar: Rgba::new(26, 30, 38, 246),
            trim_accent: Rgba::rgb(42, 214, 124),
            bezel: Rgba::rgb(14, 16, 20),
            bezel_border: Rgba::new(42, 214, 124, 118),
            led_running: Rgba::rgb(46, 234, 134),
            text_primary: Rgba::rgb(244, 248, 252),
            text_muted: Rgba::new(42, 50, 62, 215),
            pill_bg: Rgba::new(24, 30, 40, 26),
            pill_active: Rgba::rgb(32, 178, 102),
            pill_active_text: Rgba::rgb(250, 255, 252),
            btn_bg: Rgba::new(255, 255, 255, 24),
            btn_hover: Rgba::new(255, 255, 255, 56),
            coin_bg: Rgba::new(42, 214, 124, 66),
            coin_hover: Rgba::new(42, 214, 124, 126),
        },
    }
}

enum MappedInput {
    P1(u16),
    TurboP1(u16),
    SpecialAB,
    Sys(u8),
}

fn map_arcade_input(event: &ThemeKeyEvent) -> Option<MappedInput> {
    if BOARD_CONFIG.six_button {
        return match event.key {
            ThemeKey::Up => Some(MappedInput::P1(inp::UP)),
            ThemeKey::Down => Some(MappedInput::P1(inp::DOWN)),
            ThemeKey::Left => Some(MappedInput::P1(inp::LEFT)),
            ThemeKey::Right => Some(MappedInput::P1(inp::RIGHT)),
            ThemeKey::Return => Some(MappedInput::Sys(inp::SYS_START1)),
            ThemeKey::Tab | ThemeKey::Backspace => Some(MappedInput::Sys(inp::SYS_COIN1)),
            ThemeKey::Space => Some(MappedInput::P1(inp::BTN1)),
            ThemeKey::Text => match event.text.to_ascii_lowercase().as_str() {
                "w" => Some(MappedInput::P1(inp::UP)),
                "s" => Some(MappedInput::P1(inp::DOWN)),
                "a" => Some(MappedInput::P1(inp::LEFT)),
                "d" => Some(MappedInput::P1(inp::RIGHT)),
                // 6-button Street Fighter arcade layout: top row U/I/O = LP/MP/HP, bottom row J/K/L = LK/MK/HK
                "u" | "z" => Some(MappedInput::P1(inp::BTN1)),
                "i" | "x" => Some(MappedInput::P1(inp::BTN2)),
                "o" | "c" => Some(MappedInput::P1(inp::BTN3)),
                "j" => Some(MappedInput::P1(inp::BTN4)),
                "k" => Some(MappedInput::P1(inp::BTN5)),
                "l" => Some(MappedInput::P1(inp::BTN6)),
                "5" => Some(MappedInput::Sys(inp::SYS_COIN1)),
                "1" => Some(MappedInput::Sys(inp::SYS_START1)),
                "2" => Some(MappedInput::Sys(inp::SYS_START2)),
                _ => None,
            },
            _ => None,
        };
    }

    match event.key {
        ThemeKey::Up => Some(MappedInput::P1(inp::UP)),
        ThemeKey::Down => Some(MappedInput::P1(inp::DOWN)),
        ThemeKey::Left => Some(MappedInput::P1(inp::LEFT)),
        ThemeKey::Right => Some(MappedInput::P1(inp::RIGHT)),
        ThemeKey::Return => Some(MappedInput::Sys(inp::SYS_START1)),
        ThemeKey::Tab | ThemeKey::Backspace => Some(MappedInput::Sys(inp::SYS_COIN1)),
        ThemeKey::Space => Some(MappedInput::P1(inp::BTN2)),
        ThemeKey::Text => match event.text.to_ascii_lowercase().as_str() {
            "w" => Some(MappedInput::P1(inp::UP)),
            "s" => Some(MappedInput::P1(inp::DOWN)),
            "a" => Some(MappedInput::P1(inp::LEFT)),
            "d" => Some(MappedInput::P1(inp::RIGHT)),
            "j" | "z" => Some(MappedInput::P1(inp::BTN1)),
            "k" | "x" => Some(MappedInput::P1(inp::BTN2)),
            "l" | "c" => Some(MappedInput::SpecialAB),
            "u" | "q" => Some(MappedInput::TurboP1(inp::BTN1)),
            "i" | "e" => Some(MappedInput::P1(inp::BTN3)),
            "5" => Some(MappedInput::Sys(inp::SYS_COIN1)),
            "1" => Some(MappedInput::Sys(inp::SYS_START1)),
            "2" => Some(MappedInput::Sys(inp::SYS_START2)),
            _ => None,
        },
        _ => None,
    }
}

struct CartridgeState {
    core: Option<Cps1Core>,
    held_p1: u16,
    turbo_p1: u16,
    held_special_ab: bool,
    held_sys: u8,
    coin_pulse_frames: u8,
    paused: bool,
    muted: bool,
    booted: bool,
    last_tick_ms: u64,
    frame_accum_3ms: u64,
    last_save_ms: u64,
    frame_count: u64,
    fps_window_ms: u64,
    fps_window_frames: u32,
    measured_fps: u32,
    netplay: LockstepSession,
    net_overlay_open: bool,
    join_input: String,
    discovered: Vec<DiscoveredSubnet>,
    last_discover_ms: u64,
    net_feedback: String,
}

impl Default for CartridgeState {
    fn default() -> Self {
        Self {
            core: None,
            held_p1: 0,
            turbo_p1: 0,
            held_special_ab: false,
            held_sys: 0,
            coin_pulse_frames: 0,
            paused: false,
            muted: false,
            booted: false,
            last_tick_ms: 0,
            frame_accum_3ms: 0,
            last_save_ms: 0,
            frame_count: 0,
            fps_window_ms: 0,
            fps_window_frames: 0,
            measured_fps: 60,
            netplay: LockstepSession::new(rom_hash()),
            net_overlay_open: false,
            join_input: String::new(),
            discovered: Vec::new(),
            last_discover_ms: 0,
            net_feedback: String::new(),
        }
    }
}

impl CartridgeState {
    fn ensure_core(&mut self, host: &HostApi, now_ms: u64) {
        if self.core.is_none() {
            let mut core = Cps1Core::new(PRG_ROM, GFX_ROM, Z80_ROM, SAMPLE_ROM, BOARD_CONFIG);
            if let Some(saved) = host.load_save() {
                core.load_save(&saved);
            }
            self.core = Some(core);
            self.booted = false;
            self.last_tick_ms = now_ms;
            self.frame_accum_3ms = 0;
            self.last_save_ms = now_ms;
            self.fps_window_ms = now_ms;
            self.fps_window_frames = 0;
        }
    }

    fn flush_save_if_dirty(&mut self, host: &HostApi, now_ms: u64, force: bool) {
        if !force && now_ms.saturating_sub(self.last_save_ms) < SAVE_FLUSH_INTERVAL_MS {
            return;
        }
        if let Some(core) = self.core.as_mut()
            && let Some(data) = core.take_dirty_save()
        {
            let _ = host.write_save(data);
            self.last_save_ms = now_ms;
        }
    }

    fn release_all_keys(&mut self) {
        self.held_p1 = 0;
        self.turbo_p1 = 0;
        self.held_special_ab = false;
        self.held_sys = 0;
    }

    fn reset(&mut self, host: &HostApi, now_ms: u64, scanlines: bool) {
        self.flush_save_if_dirty(host, now_ms, true);
        self.core = None;
        self.release_all_keys();
        self.coin_pulse_frames = 0;
        self.paused = false;
        self.frame_count = 0;
        self.ensure_core(host, now_ms);
        if let Some(core) = self.core.as_mut() {
            core.step_frame(scanlines);
            core.clear_audio();
        }
        self.booted = true;
        self.last_tick_ms = now_ms;
        self.frame_accum_3ms = 0;
    }

    fn effective_input(&self) -> ArcadeInput {
        let turbo_high = ((self.frame_count / 3) & 1) == 0;
        let mut p1 = self.held_p1 | if turbo_high { self.turbo_p1 } else { 0 };
        if self.held_special_ab {
            p1 |= inp::BTN1 | inp::BTN2;
        }
        let mut sys = self.held_sys;
        if self.coin_pulse_frames > 0 {
            sys |= inp::SYS_COIN1;
        }
        ArcadeInput {
            p1,
            p2: 0,
            system: sys,
        }
    }

    fn reset_deterministic_for_netplay(&mut self, host: &HostApi, now_ms: u64, scanlines: bool) {
        self.flush_save_if_dirty(host, now_ms, true);
        let core = Cps1Core::new(PRG_ROM, GFX_ROM, Z80_ROM, SAMPLE_ROM, BOARD_CONFIG);
        self.core = Some(core);
        self.release_all_keys();
        self.coin_pulse_frames = 0;
        self.paused = false;
        self.frame_count = 0;
        if let Some(core) = self.core.as_mut() {
            core.set_input(ArcadeInput::default());
            core.step_frame(scanlines);
            core.clear_audio();
        }
        self.booted = true;
        self.last_tick_ms = now_ms;
        self.frame_accum_3ms = 0;
    }

    fn step_if_due(&mut self, host: &HostApi, now_ms: u64, scanlines: bool) {
        self.ensure_core(host, now_ms);
        if self.net_overlay_open
            && now_ms.saturating_sub(self.last_discover_ms) >= 500
        {
            self.discovered = host.net_discover_subnets();
            self.last_discover_ms = now_ms;
        }
        let is_net_running = self.netplay.phase() == LockstepPhase::Running;
        let mut due_steps = if !self.booted {
            self.last_tick_ms = now_ms;
            self.frame_accum_3ms = 0;
            1usize
        } else if self.paused && !is_net_running {
            self.last_tick_ms = now_ms;
            self.frame_accum_3ms = 0;
            0usize
        } else {
            let dt = now_ms.saturating_sub(self.last_tick_ms).min(60);
            self.last_tick_ms = now_ms;
            self.frame_accum_3ms = self
                .frame_accum_3ms
                .saturating_add(dt * 3)
                .min(FRAME_STEP_THIRD_MS * 3);
            if self.frame_accum_3ms >= FRAME_STEP_THIRD_MS {
                1usize
            } else {
                0usize
            }
        };
        if is_net_running && self.netplay.buffered_remote_ahead() >= 2 {
            // Peer is already 2+ frames ahead: step up to 2 frames this tick to catch up smoothly.
            due_steps = due_steps.max(1).min(2);
            if self.frame_accum_3ms >= FRAME_STEP_THIRD_MS * 2
                || self.netplay.buffered_remote_ahead() >= 3
            {
                due_steps = 2;
            }
        }

        let local_eff = if self.net_overlay_open {
            ArcadeInput::default()
        } else {
            self.effective_input()
        };
        let muted = self.muted;
        let max_iters = due_steps.max(1);
        let mut stepped_count = 0usize;

        for iter_idx in 0..max_iters {
            let want_step = iter_idx < due_steps;
            let tick = self.netplay.poll_and_tick(
                host,
                now_ms,
                NetplayInput {
                    buttons: local_eff.p1,
                    sys: local_eff.system,
                },
                want_step,
            );
            match tick {
                LockstepTick::ResetAndStart { .. } => {
                    self.reset_deterministic_for_netplay(host, now_ms, scanlines);
                    self.net_overlay_open = false;
                    self.net_feedback.clear();
                    break;
                }
                LockstepTick::Step {
                    frame,
                    p1,
                    p2,
                    sample_crc,
                } => {
                    self.frame_accum_3ms = self.frame_accum_3ms.saturating_sub(FRAME_STEP_THIRD_MS);
                    // Map P2's local Coin1/Start1 keys cleanly onto arcade P2 Coin2/Start2 lines.
                    let mut sys = p1.sys & (inp::SYS_COIN1 | inp::SYS_START1);
                    if (p2.sys & (inp::SYS_COIN1 | inp::SYS_COIN2)) != 0 {
                        sys |= inp::SYS_COIN2;
                    }
                    if (p2.sys & (inp::SYS_START1 | inp::SYS_START2)) != 0 {
                        sys |= inp::SYS_START2;
                    }
                    let combined = ArcadeInput {
                        p1: p1.buttons,
                        p2: p2.buttons,
                        system: sys,
                    };
                    if let Some(core) = self.core.as_mut() {
                        core.set_input(combined);
                        core.step_frame(scanlines);
                        if sample_crc {
                            let crc = core.ram_crc16();
                            self.netplay.record_local_crc(frame, crc);
                        }
                        let samples = core.audio_samples();
                        if !muted && !samples.is_empty() {
                            let chunk_limit = 4_096;
                            let slice = if samples.len() > chunk_limit {
                                &samples[samples.len() - chunk_limit..]
                            } else {
                                samples
                            };
                            let _ = host.push_audio_pcm_i16(SAMPLE_RATE, 2, slice);
                        }
                        core.clear_audio();
                        stepped_count += 1;
                    }
                }
                LockstepTick::WaitRemote => {
                    // Preserve frame_accum_3ms so the very next tick steps immediately when the packet arrives.
                    break;
                }
                LockstepTick::Local => {
                    if let Some(core) = self.core.as_mut() {
                        core.set_input(local_eff);
                        if want_step {
                            self.frame_accum_3ms =
                                self.frame_accum_3ms.saturating_sub(FRAME_STEP_THIRD_MS);
                            core.step_frame(scanlines);
                            let samples = core.audio_samples();
                            if !muted && !samples.is_empty() {
                                let chunk_limit = 4_096;
                                let slice = if samples.len() > chunk_limit {
                                    &samples[samples.len() - chunk_limit..]
                                } else {
                                    samples
                                };
                                let _ = host.push_audio_pcm_i16(SAMPLE_RATE, 2, slice);
                            }
                            stepped_count += 1;
                        }
                        core.clear_audio();
                    }
                    break;
                }
            }
        }

        if stepped_count > 0 {
            if self.coin_pulse_frames > 0 {
                self.coin_pulse_frames = self.coin_pulse_frames.saturating_sub(stepped_count as u8);
            }
            self.booted = true;
            self.frame_count = self.frame_count.saturating_add(stepped_count as u64);
            self.fps_window_frames = self.fps_window_frames.saturating_add(stepped_count as u32);
            let elapsed = now_ms.saturating_sub(self.fps_window_ms);
            if elapsed >= 500 {
                self.measured_fps =
                    ((u64::from(self.fps_window_frames) * 1000) / elapsed.max(1)).min(120) as u32;
                self.fps_window_ms = now_ms;
                self.fps_window_frames = 0;
            }
            if self.netplay.phase() != LockstepPhase::Running {
                self.flush_save_if_dirty(host, now_ms, false);
            }
        }
    }
}

fn scale_from_param(host: &HostApi) -> f32 {
    match host.param_enum_index("scale", 2) {
        0 => 1.0,
        1 => 1.25,
        3 => 2.0,
        4 => 2.5,
        5 => 3.0,
        _ => 1.5,
    }
}

fn decode_scale_blob(blob: &[u8]) -> Option<f32> {
    if blob.len() >= 4 {
        let v = f32::from_le_bytes([blob[0], blob[1], blob[2], blob[3]]);
        if v.is_finite() && v > 0.0 {
            return Some(v);
        }
    }
    None
}

struct LayoutGeometry {
    effective_scale: f32,
    panel_w: f32,
    panel_h: f32,
    header_rect: RectF,
    bezel_rect: RectF,
    screen_rect: RectF,
    btn_net: RectF,
    btn_coin: RectF,
    btn_pause: RectF,
    btn_reset: RectF,
    btn_mute: RectF,
    btn_close: RectF,
    overlay_card: RectF,
    btn_net_create: RectF,
    btn_net_refresh: RectF,
    btn_net_join: RectF,
    btn_net_leave: RectF,
    btn_net_resync: RectF,
    btn_net_overlay_close: RectF,
    found_rows: [RectF; 3],
    show_controls: bool,
    scanlines: bool,
}

fn compute_geometry(
    host: &HostApi,
    scale_override: Option<f32>,
    bounds: Option<(f32, f32)>,
) -> LayoutGeometry {
    let desired_scale = scale_override.unwrap_or_else(|| scale_from_param(host));
    let show_controls = host.param_bool("show_controls", true);
    let scanlines = host.param_bool("scanlines", true);
    let footer = if show_controls { FOOTER_H } else { 4.0 };
    let chrome_w = (BEZEL_PAD + SCREEN_INSET) * 2.0;
    let chrome_h = BEZEL_PAD * 2.0 + HEADER_H + SCREEN_INSET * 2.0 + footer;
    let effective_scale = if let Some((max_w, max_h)) = bounds {
        let fit_w = if max_w.is_finite() && max_w > chrome_w + 80.0 {
            (max_w - chrome_w) / SCREEN_W as f32
        } else {
            desired_scale
        };
        let fit_h = if max_h.is_finite() && max_h > chrome_h + 80.0 {
            (max_h - chrome_h) / SCREEN_H as f32
        } else {
            desired_scale
        };
        desired_scale.min(fit_w).min(fit_h).max(0.75)
    } else {
        desired_scale
    };
    let screen_w = (SCREEN_W as f32 * effective_scale).round();
    let screen_h = (SCREEN_H as f32 * effective_scale).round();
    let bezel_w = screen_w + SCREEN_INSET * 2.0;
    let bezel_h = screen_h + SCREEN_INSET * 2.0;
    let panel_w = bezel_w + BEZEL_PAD * 2.0;
    let panel_h = BEZEL_PAD + HEADER_H + bezel_h + footer + BEZEL_PAD;

    let header_rect = RectF::new(BEZEL_PAD, BEZEL_PAD, bezel_w, HEADER_H - 4.0);
    let bezel_rect = RectF::new(BEZEL_PAD, BEZEL_PAD + HEADER_H, bezel_w, bezel_h);
    let screen_rect = RectF::new(
        bezel_rect.x + SCREEN_INSET,
        bezel_rect.y + SCREEN_INSET,
        screen_w,
        screen_h,
    );

    let btn_w = 24.0;
    let coin_w = 42.0;
    let net_w = 56.0;
    let btn_h = 19.0;
    let btn_gap = 4.0;
    let btn_y = header_rect.y + (header_rect.height - btn_h) * 0.5;
    let right_edge = header_rect.x + header_rect.width - 4.0;
    let btn_close = RectF::new(right_edge - btn_w, btn_y, btn_w, btn_h);
    let btn_mute = RectF::new(btn_close.x - btn_gap - btn_w, btn_y, btn_w, btn_h);
    let btn_reset = RectF::new(btn_mute.x - btn_gap - btn_w, btn_y, btn_w, btn_h);
    let btn_pause = RectF::new(btn_reset.x - btn_gap - btn_w, btn_y, btn_w, btn_h);
    let btn_coin = RectF::new(btn_pause.x - btn_gap - coin_w, btn_y, coin_w, btn_h);
    let btn_net = RectF::new(btn_coin.x - btn_gap - net_w, btn_y, net_w, btn_h);

    let card_w = (screen_w - 28.0).clamp(260.0, 350.0);
    let card_h = (screen_h - 24.0).clamp(180.0, 224.0);
    let overlay_card = RectF::new(
        screen_rect.x + (screen_rect.width - card_w) * 0.5,
        screen_rect.y + (screen_rect.height - card_h) * 0.5,
        card_w,
        card_h,
    );
    let pad = 12.0;
    let inner_w = card_w - pad * 2.0;
    let btn_net_overlay_close = RectF::new(
        overlay_card.x + card_w - pad - 20.0,
        overlay_card.y + 8.0,
        20.0,
        18.0,
    );
    let action_y = overlay_card.y + 36.0;
    let btn_net_create = RectF::new(overlay_card.x + pad, action_y, (inner_w - 6.0) * 0.62, 24.0);
    let btn_net_refresh = RectF::new(
        btn_net_create.x + btn_net_create.width + 6.0,
        action_y,
        inner_w - btn_net_create.width - 6.0,
        24.0,
    );
    let join_y = action_y + 32.0;
    let join_btn_w = 54.0;
    let btn_net_join = RectF::new(
        overlay_card.x + card_w - pad - join_btn_w,
        join_y,
        join_btn_w,
        24.0,
    );
    let found_y0 = join_y + 34.0;
    let found_rows = [
        RectF::new(overlay_card.x + pad, found_y0, inner_w, 22.0),
        RectF::new(overlay_card.x + pad, found_y0 + 26.0, inner_w, 22.0),
        RectF::new(overlay_card.x + pad, found_y0 + 52.0, inner_w, 22.0),
    ];
    let online_btn_y = overlay_card.y + card_h - 36.0;
    let half_w = (inner_w - 8.0) * 0.5;
    let btn_net_resync = RectF::new(overlay_card.x + pad, online_btn_y, half_w, 24.0);
    let btn_net_leave = RectF::new(
        overlay_card.x + pad + half_w + 8.0,
        online_btn_y,
        half_w,
        24.0,
    );

    LayoutGeometry {
        effective_scale,
        panel_w,
        panel_h,
        header_rect,
        bezel_rect,
        screen_rect,
        btn_net,
        btn_coin,
        btn_pause,
        btn_reset,
        btn_mute,
        btn_close,
        overlay_card,
        btn_net_create,
        btn_net_refresh,
        btn_net_join,
        btn_net_leave,
        btn_net_resync,
        btn_net_overlay_close,
        found_rows,
        show_controls,
        scanlines,
    }
}

#[derive(Default)]
pub struct Cps1CartridgeTheme {
    state: RefCell<CartridgeState>,
}

impl ThemePlugin for Cps1CartridgeTheme {
    fn metadata(&self) -> ThemeMetadata {
        ThemeMetadata {
            id: THEME_ID.into(),
            name: THEME_NAME.into(),
            version: "0.2.0".into(),
            author: "Flash Pinyin".into(),
            description: THEME_DESC.into(),
            capabilities: capabilities::DARK_MODE
                | capabilities::ANIMATED
                | capabilities::AUDIO
                | capabilities::HOVER_FEEDBACK
                | capabilities::INPUT_CAPTURE
                | capabilities::HIGH_COMPUTE
                | capabilities::NETWORK
                | capabilities::PANEL_SCALE,
        }
    }

    fn network_scope(&self) -> Option<String> {
        Some(format_rom_scope("cps1", rom_hash()))
    }

    fn params_schema(&self) -> Vec<ThemeParamSpec> {
        vec![
            ThemeParamSpec {
                key: "scale".into(),
                label: "屏幕缩放".into(),
                description: "CPS-1 384×224 原生像素倍率（默认 1.5x = 576×336，游玩时可按 Ctrl+=/- /0 切换）".into(),
                kind: ThemeParamKind::Enum {
                    default: "1.5x".into(),
                    options: vec![
                        "1x".into(),
                        "1.25x".into(),
                        "1.5x".into(),
                        "2x".into(),
                        "2.5x".into(),
                        "3x".into(),
                    ],
                },
            },
            ThemeParamSpec {
                key: "cabinet".into(),
                label: "街机框体".into(),
                description: "经典街机机身配色（Astro City / Capcom 蓝黄 / 暗红 / 暗夜）".into(),
                kind: ThemeParamKind::Enum {
                    default: match BOARD_CONFIG.default_cabinet {
                        1 => "capcom",
                        2 => "crimson",
                        3 => "obsidian",
                        _ => "astro",
                    }
                    .into(),
                    options: vec![
                        "astro".into(),
                        "capcom".into(),
                        "crimson".into(),
                        "obsidian".into(),
                    ],
                },
            },
            ThemeParamSpec {
                key: "scanlines".into(),
                label: "CRT 扫描线".into(),
                description: "开启复古街机显像管偶数行扫描线质感".into(),
                kind: ThemeParamKind::Bool { default: true },
            },
            ThemeParamSpec {
                key: "show_controls".into(),
                label: "显示按键提示".into(),
                description: if BOARD_CONFIG.six_button {
                    "底部显示实时摇杆、六键拳脚、投币与开始状态条".into()
                } else {
                    "底部显示实时摇杆、按键、投币与一键必杀状态条".into()
                },
                kind: ThemeParamKind::Bool { default: true },
            },
        ]
    }

    fn previews(&self) -> ThemePreviews {
        ThemePreviews {
            items: EMBEDDED_PREVIEWS
                .iter()
                .filter_map(|(label, fmt_tag, data)| {
                    Some(ThemePreviewAsset {
                        label: (*label).into(),
                        appearance: PreviewAppearance::Any,
                        format: PreviewMediaFormat::from_u8(*fmt_tag)?,
                        width_hint: 0,
                        height_hint: 0,
                        data: data.to_vec(),
                    })
                })
                .collect(),
        }
    }

    fn fit_capacity(&self, _host: &HostApi, req: &LayoutRequest) -> u32 {
        req.page_size.max(1)
    }

    fn on_event(&self, host: &HostApi, event: &ThemeEvent) {
        if event.kind == ThemeEventKind::PanelHide {
            let now_ms = host.now_ms();
            let mut st = self.state.borrow_mut();
            st.release_all_keys();
            st.paused = true;
            st.flush_save_if_dirty(host, now_ms, true);
        }
    }

    fn on_key(&self, host: &HostApi, event: &ThemeKeyEvent) -> ThemeInputOutcome {
        // Never steal Control / Option modified shortcuts (e.g. Ctrl+] theme switcher).
        if (event.modifiers & (key_modifiers::CONTROL | key_modifiers::OPTION)) != 0 {
            return ThemeInputOutcome::Pass;
        }
        let now_ms = host.now_ms();
        let mut st = self.state.borrow_mut();

        if !event.pressed {
            if let Some(mapped) = map_arcade_input(event) {
                match mapped {
                    MappedInput::P1(bit) => st.held_p1 &= !bit,
                    MappedInput::TurboP1(bit) => st.turbo_p1 &= !bit,
                    MappedInput::SpecialAB => st.held_special_ab = false,
                    MappedInput::Sys(bit) => st.held_sys &= !bit,
                }
            }
            return if event.panel_visible {
                ThemeInputOutcome::Consume
            } else {
                ThemeInputOutcome::Pass
            };
        }

        if event.key == ThemeKey::Escape {
            if !event.panel_visible {
                return ThemeInputOutcome::Pass;
            }
            if st.net_overlay_open {
                st.net_overlay_open = false;
                return ThemeInputOutcome::ConsumeRelayout;
            }
            st.release_all_keys();
            st.paused = true;
            st.flush_save_if_dirty(host, now_ms, true);
            return ThemeInputOutcome::ConsumeHide;
        }

        if event.panel_visible && st.net_overlay_open {
            match event.key {
                ThemeKey::Backspace => {
                    st.join_input.pop();
                    return ThemeInputOutcome::Consume;
                }
                ThemeKey::Return => {
                    let target = st.join_input.trim().to_owned();
                    if !target.is_empty() {
                        match host.net_join_subnet(&target) {
                            Ok(()) => st.net_feedback = format!("正在加入 {target}…"),
                            Err(err) => st.net_feedback = format_net_err(err),
                        }
                        return ThemeInputOutcome::ConsumeRelayout;
                    }
                    return ThemeInputOutcome::Consume;
                }
                ThemeKey::Text => {
                    for ch in event.text.chars() {
                        if (ch.is_ascii_alphanumeric() || matches!(ch, '.' | ':' | '-'))
                            && st.join_input.len() < 32
                        {
                            st.join_input.push(ch.to_ascii_uppercase());
                        }
                    }
                    return ThemeInputOutcome::Consume;
                }
                _ => return ThemeInputOutcome::Consume,
            }
        }

        if !event.panel_visible {
            if event.is_composing {
                return ThemeInputOutcome::Pass;
            }
            if map_arcade_input(event).is_some() {
                st.paused = false;
                st.release_all_keys();
                st.last_tick_ms = now_ms;
                st.frame_accum_3ms = 0;
                return ThemeInputOutcome::ConsumeRelayout;
            }
            return ThemeInputOutcome::Pass;
        }

        if event.key == ThemeKey::Text && !event.repeat {
            match event.text.to_ascii_lowercase().as_str() {
                "p" => {
                    st.paused = !st.paused;
                    st.release_all_keys();
                    if !st.paused {
                        st.last_tick_ms = now_ms;
                        st.frame_accum_3ms = 0;
                    } else {
                        st.flush_save_if_dirty(host, now_ms, true);
                    }
                    return ThemeInputOutcome::Consume;
                }
                "m" => {
                    st.muted = !st.muted;
                    return ThemeInputOutcome::Consume;
                }
                _ => {}
            }
        }

        if let Some(mapped) = map_arcade_input(event) {
            if st.paused {
                st.paused = false;
                st.last_tick_ms = now_ms;
                st.frame_accum_3ms = 0;
            }
            match mapped {
                MappedInput::P1(bit) => st.held_p1 |= bit,
                MappedInput::TurboP1(bit) => st.turbo_p1 |= bit,
                MappedInput::SpecialAB => st.held_special_ab = true,
                MappedInput::Sys(bit) => st.held_sys |= bit,
            }
            return ThemeInputOutcome::Consume;
        }

        ThemeInputOutcome::Consume
    }

    fn on_custom_hit(&self, host: &HostApi, action_id: u32) -> ThemeInputOutcome {
        let now_ms = host.now_ms();
        let scanlines = host.param_bool("scanlines", true);
        let mut st = self.state.borrow_mut();
        match action_id {
            BTN_COIN => {
                if st.paused {
                    st.paused = false;
                    st.last_tick_ms = now_ms;
                    st.frame_accum_3ms = 0;
                }
                st.coin_pulse_frames = 6;
                ThemeInputOutcome::Consume
            }
            BTN_PAUSE => {
                st.paused = !st.paused;
                st.release_all_keys();
                if !st.paused {
                    st.last_tick_ms = now_ms;
                    st.frame_accum_3ms = 0;
                } else {
                    st.flush_save_if_dirty(host, now_ms, true);
                }
                ThemeInputOutcome::Consume
            }
            BTN_RESET => {
                if st.netplay.phase() == LockstepPhase::Running {
                    let rtt = host.net_status().avg_rtt_ms;
                    st.netplay.request_resync(host, now_ms, rtt);
                } else {
                    st.reset(host, now_ms, scanlines);
                }
                ThemeInputOutcome::Consume
            }
            BTN_MUTE => {
                st.muted = !st.muted;
                ThemeInputOutcome::Consume
            }
            BTN_CLOSE => {
                st.release_all_keys();
                st.net_overlay_open = false;
                st.paused = true;
                st.flush_save_if_dirty(host, now_ms, true);
                ThemeInputOutcome::ConsumeHide
            }
            BTN_NET_TOGGLE => {
                st.net_overlay_open = !st.net_overlay_open;
                st.release_all_keys();
                if st.net_overlay_open {
                    st.discovered = host.net_discover_subnets();
                    st.last_discover_ms = now_ms;
                }
                ThemeInputOutcome::ConsumeRelayout
            }
            BTN_NET_OVERLAY_CLOSE => {
                st.net_overlay_open = false;
                ThemeInputOutcome::ConsumeRelayout
            }
            BTN_NET_CREATE => {
                match host.net_create_subnet() {
                    Ok(code) => st.net_feedback = format!("已建网 {code}，等待 2P 加入"),
                    Err(err) => st.net_feedback = format_net_err(err),
                }
                ThemeInputOutcome::ConsumeRelayout
            }
            BTN_NET_REFRESH => {
                st.discovered = host.net_discover_subnets();
                st.last_discover_ms = now_ms;
                st.net_feedback = if st.discovered.is_empty() {
                    "暂未发现同街机基板局域网子网".into()
                } else {
                    format!("发现 {} 个同游戏子网", st.discovered.len())
                };
                ThemeInputOutcome::ConsumeRelayout
            }
            BTN_NET_JOIN => {
                let target = st.join_input.trim().to_owned();
                if target.is_empty() {
                    st.net_feedback = "请先键入 4 位子网码或私网 IP:端口".into();
                } else {
                    match host.net_join_subnet(&target) {
                        Ok(()) => st.net_feedback = format!("正在加入 {target}…"),
                        Err(err) => st.net_feedback = format_net_err(err),
                    }
                }
                ThemeInputOutcome::ConsumeRelayout
            }
            BTN_NET_LEAVE => {
                st.netplay.disconnect(host);
                st.net_feedback = "已断开联机".into();
                ThemeInputOutcome::ConsumeRelayout
            }
            BTN_NET_RESYNC => {
                let rtt = host.net_status().avg_rtt_ms;
                st.netplay.request_resync(host, now_ms, rtt);
                st.net_feedback = "已请求双方同步重置".into();
                ThemeInputOutcome::ConsumeRelayout
            }
            id if id >= BTN_NET_JOIN_FOUND_BASE && id < BTN_NET_JOIN_FOUND_BASE + 3 => {
                let idx = (id - BTN_NET_JOIN_FOUND_BASE) as usize;
                if let Some(item) = st.discovered.get(idx).cloned() {
                    match host.net_join_subnet(&item.join_token) {
                        Ok(()) => st.net_feedback = format!("正在加入 {}…", item.subnet_code),
                        Err(err) => st.net_feedback = format_net_err(err),
                    }
                }
                ThemeInputOutcome::ConsumeRelayout
            }
            _ => ThemeInputOutcome::Pass,
        }
    }

    fn layout(&self, host: &HostApi, req: &LayoutRequest) -> PluginLayoutResult {
        let g = compute_geometry(host, None, Some((req.max_width, req.max_height)));
        let st = self.state.borrow();
        let net_st = host.net_status();
        let mut hit_regions = vec![
            HitRegion {
                rect: g.btn_net,
                target: HitTarget::Custom(BTN_NET_TOGGLE),
            },
            HitRegion {
                rect: g.btn_coin,
                target: HitTarget::Custom(BTN_COIN),
            },
            HitRegion {
                rect: g.btn_pause,
                target: HitTarget::Custom(BTN_PAUSE),
            },
            HitRegion {
                rect: g.btn_reset,
                target: HitTarget::Custom(BTN_RESET),
            },
            HitRegion {
                rect: g.btn_mute,
                target: HitTarget::Custom(BTN_MUTE),
            },
            HitRegion {
                rect: g.btn_close,
                target: HitTarget::Custom(BTN_CLOSE),
            },
        ];
        if st.net_overlay_open {
            hit_regions.push(HitRegion {
                rect: g.btn_net_overlay_close,
                target: HitTarget::Custom(BTN_NET_OVERLAY_CLOSE),
            });
            match net_st.state {
                NetState::Offline | NetState::Error => {
                    hit_regions.push(HitRegion {
                        rect: g.btn_net_create,
                        target: HitTarget::Custom(BTN_NET_CREATE),
                    });
                    hit_regions.push(HitRegion {
                        rect: g.btn_net_refresh,
                        target: HitTarget::Custom(BTN_NET_REFRESH),
                    });
                    hit_regions.push(HitRegion {
                        rect: g.btn_net_join,
                        target: HitTarget::Custom(BTN_NET_JOIN),
                    });
                    for (i, row) in g.found_rows.iter().enumerate() {
                        if i < st.discovered.len() {
                            hit_regions.push(HitRegion {
                                rect: *row,
                                target: HitTarget::Custom(BTN_NET_JOIN_FOUND_BASE + i as u32),
                            });
                        }
                    }
                }
                NetState::Online | NetState::Connecting => {
                    hit_regions.push(HitRegion {
                        rect: g.btn_net_resync,
                        target: HitTarget::Custom(BTN_NET_RESYNC),
                    });
                    hit_regions.push(HitRegion {
                        rect: g.btn_net_leave,
                        target: HitTarget::Custom(BTN_NET_LEAVE),
                    });
                }
                NetState::Disabled | NetState::Denied => {}
            }
        }
        PluginLayoutResult {
            width: g.panel_w,
            height: g.panel_h,
            backdrop: BackdropSpec::CustomTransparent {
                corner_radius: 16.0,
                system_shadow: true,
            },
            hit_regions,
            layout_blob: g.effective_scale.to_le_bytes().to_vec(),
        }
    }

    fn render(&self, host: &HostApi, req: &RenderRequest, canvas: &mut Canvas) {
        let now_ms = host.now_ms();
        let g = compute_geometry(host, decode_scale_blob(&req.layout_blob), None);
        let cab_idx = host.param_enum_index("cabinet", usize::from(BOARD_CONFIG.default_cabinet));
        let pal = palette_for(cab_idx, req.is_dark, req.accent_rgba);

        let mut st = self.state.borrow_mut();
        st.step_if_due(host, now_ms, g.scanlines);

        let panel_rect = RectF::new(0.0, 0.0, g.panel_w, g.panel_h);
        canvas.fill_linear_gradient(
            panel_rect,
            16.0,
            PointF::new(0.0, 0.0),
            PointF::new(0.0, g.panel_h),
            vec![(0.0, pal.shell_top), (1.0, pal.shell_bot)],
        );
        canvas.stroke_rounded_rect(
            RectF::new(
                panel_rect.x + 0.5,
                panel_rect.y + 0.5,
                panel_rect.width - 1.0,
                panel_rect.height - 1.0,
            ),
            15.5,
            pal.shell_border,
            1.2,
        );

        // Top arcade marquee header bar
        canvas.fill_rounded_rect(g.header_rect, 7.0, pal.header_bar);
        canvas.fill_rounded_rect(
            RectF::new(
                g.header_rect.x + 8.0,
                g.header_rect.y + g.header_rect.height - 1.5,
                g.header_rect.width - 16.0,
                1.5,
            ),
            0.75,
            pal.trim_accent,
        );

        let led_color = if st.paused {
            Rgba::rgb(255, 196, 68)
        } else {
            pal.led_running
        };
        let led_rect = RectF::new(
            g.header_rect.x + 7.0,
            g.header_rect.y + (g.header_rect.height - 7.0) * 0.5,
            7.0,
            7.0,
        );
        canvas.fill_rounded_rect(led_rect, 3.5, led_color);

        let net_st = host.net_status();
        let status = if st.paused && st.netplay.phase() != LockstepPhase::Running {
            format!("CPS1 · {ROM_LABEL}  [暂停]")
        } else {
            format!("CPS1 · {ROM_LABEL}  {} FPS", st.measured_fps)
        };
        canvas.draw_text(
            RectF::new(
                g.header_rect.x + 19.0,
                g.header_rect.y,
                (g.btn_net.x - g.header_rect.x - 24.0).max(40.0),
                g.header_rect.height,
            ),
            status,
            "",
            12.0,
            600,
            0,
            pal.text_primary,
            AlignH::Left,
            AlignV::Center,
            false,
        );

        let hovered = req.hovered_region;
        // Netplay button (region 0)
        let (net_label, net_bg, net_fg) = match st.netplay.phase() {
            LockstepPhase::Running if st.netplay.is_desynced() => (
                "失步!".to_owned(),
                Rgba::new(220, 48, 56, 220),
                Rgba::WHITE,
            ),
            LockstepPhase::Running => (
                format!("P{} {}ms", st.netplay.local_player(), net_st.avg_rtt_ms),
                Rgba::new(36, 178, 108, 210),
                Rgba::WHITE,
            ),
            LockstepPhase::WaitingPeer => (
                "等2P".to_owned(),
                Rgba::new(36, 132, 232, 200),
                Rgba::WHITE,
            ),
            LockstepPhase::Idle => {
                let bg = if hovered == Some(0) {
                    pal.btn_hover
                } else {
                    pal.btn_bg
                };
                ("联机".to_owned(), bg, pal.text_primary)
            }
        };
        canvas.fill_rounded_rect(g.btn_net, 5.5, net_bg);
        canvas.draw_text(
            g.btn_net,
            net_label,
            "",
            10.0,
            700,
            0,
            net_fg,
            AlignH::Center,
            AlignV::Center,
            false,
        );

        // Coin button (region 1)
        let coin_bg = if hovered == Some(1) {
            pal.coin_hover
        } else {
            pal.coin_bg
        };
        canvas.fill_rounded_rect(g.btn_coin, 5.5, coin_bg);
        canvas.draw_text(
            g.btn_coin,
            "投币",
            "",
            10.0,
            700,
            0,
            pal.text_primary,
            AlignH::Center,
            AlignV::Center,
            false,
        );

        // Control buttons: 2=Pause, 3=Reset, 4=Mute, 5=Close
        let buttons = [
            (
                2u32,
                g.btn_pause,
                if st.paused { "▶" } else { "⏸" },
                pal.text_primary,
            ),
            (3u32, g.btn_reset, "↻", pal.text_primary),
            (
                4u32,
                g.btn_mute,
                if st.muted { "⊘" } else { "♫" },
                if st.muted {
                    Rgba::new(
                        pal.text_primary.r,
                        pal.text_primary.g,
                        pal.text_primary.b,
                        130,
                    )
                } else {
                    pal.text_primary
                },
            ),
            (5u32, g.btn_close, "✕", pal.text_primary),
        ];
        for (region_idx, rect, glyph, fg) in buttons {
            let bg = if hovered == Some(region_idx) {
                pal.btn_hover
            } else {
                pal.btn_bg
            };
            canvas.fill_rounded_rect(rect, 5.5, bg);
            canvas.draw_text(
                rect,
                glyph,
                "",
                11.0,
                600,
                0,
                fg,
                AlignH::Center,
                AlignV::Center,
                false,
            );
        }

        // CRT Bezel
        canvas.fill_rounded_rect(g.bezel_rect, 8.0, pal.bezel);
        canvas.stroke_rounded_rect(
            RectF::new(
                g.bezel_rect.x + 0.5,
                g.bezel_rect.y + 0.5,
                g.bezel_rect.width - 1.0,
                g.bezel_rect.height - 1.0,
            ),
            7.5,
            pal.bezel_border,
            1.0,
        );

        // Crisp 384×224 CPS-1 framebuffer
        if let Some(core) = st.core.as_ref() {
            canvas.draw_pixel_buffer(
                g.screen_rect,
                SCREEN_W as u32,
                SCREEN_H as u32,
                core.framebuffer_rgba().to_vec(),
            );
        }

        if st.paused && !st.net_overlay_open && st.netplay.phase() != LockstepPhase::Running {
            canvas.fill_rounded_rect(g.screen_rect, 2.0, Rgba::new(10, 12, 18, 150));
            canvas.draw_text(
                g.screen_rect,
                "已暂停 · 按任意游戏键或点击 ▶ 继续",
                "",
                14.0,
                600,
                0,
                Rgba::rgb(245, 248, 255),
                AlignH::Center,
                AlignV::Center,
                false,
            );
        }

        if st.netplay.phase() == LockstepPhase::Running && st.netplay.is_waiting_remote() {
            let pill = RectF::new(
                g.screen_rect.x + g.screen_rect.width - 92.0,
                g.screen_rect.y + 8.0,
                84.0,
                20.0,
            );
            canvas.fill_rounded_rect(pill, 6.0, Rgba::new(16, 20, 30, 200));
            canvas.draw_text(
                pill,
                "同步等待…",
                "",
                10.0,
                600,
                0,
                Rgba::rgb(255, 212, 86),
                AlignH::Center,
                AlignV::Center,
                false,
            );
        }

        if st.net_overlay_open {
            draw_net_overlay(canvas, host, &g, &st, net_st);
        }

        // Compact live-lit arcade HUD bar
        if g.show_controls {
            let y = g.bezel_rect.y + g.bezel_rect.height + 6.0;
            let pill_h = 18.0;
            let mut x = BEZEL_PAD;
            let eff = st.effective_input();
            let dpad = (eff.p1 & (inp::UP | inp::DOWN | inp::LEFT | inp::RIGHT)) != 0;
            let coin = (eff.system & inp::SYS_COIN1) != 0;
            let start = (eff.system & inp::SYS_START1) != 0;

            let pills: Vec<(&str, bool, f32)> = if BOARD_CONFIG.six_button {
                vec![
                    ("WASD/↑↓←→", dpad, 68.0),
                    ("U 轻拳", (eff.p1 & inp::BTN1) != 0, 42.0),
                    ("I 中拳", (eff.p1 & inp::BTN2) != 0, 42.0),
                    ("O 重拳", (eff.p1 & inp::BTN3) != 0, 42.0),
                    ("J 轻脚", (eff.p1 & inp::BTN4) != 0, 42.0),
                    ("K 中脚", (eff.p1 & inp::BTN5) != 0, 42.0),
                    ("L 重脚", (eff.p1 & inp::BTN6) != 0, 42.0),
                    ("5/⇥ 币", coin, 44.0),
                    ("1/⏎ 始", start, 44.0),
                    ("Esc 退", false, 40.0),
                ]
            } else {
                let atk = (eff.p1 & inp::BTN1) != 0 && !st.held_special_ab;
                let jmp = (eff.p1 & inp::BTN2) != 0 && !st.held_special_ab;
                let sp = st.held_special_ab;
                vec![
                    ("WASD/↑↓←→", dpad, 74.0),
                    ("J 攻", atk, 36.0),
                    ("K/␣ 跳", jmp, 46.0),
                    ("L 必杀", sp, 44.0),
                    ("U 连打", st.turbo_p1 != 0, 46.0),
                    ("5/⇥ 币", coin, 46.0),
                    ("1/⏎ 始", start, 46.0),
                    ("Esc 退", false, 44.0),
                ]
            };
            for (label, active, w) in pills {
                if x + w > g.panel_w - BEZEL_PAD + 1.0 {
                    break;
                }
                let r = RectF::new(x, y, w, pill_h);
                canvas.fill_rounded_rect(
                    r,
                    5.0,
                    if active { pal.pill_active } else { pal.pill_bg },
                );
                canvas.draw_text(
                    r,
                    label,
                    "",
                    9.5,
                    600,
                    0,
                    if active {
                        pal.pill_active_text
                    } else {
                        pal.text_muted
                    },
                    AlignH::Center,
                    AlignV::Center,
                    false,
                );
                x += w + 4.0;
            }
        }
    }
}

export_theme!(Cps1CartridgeTheme);

fn format_net_err(err: NetErrorCode) -> String {
    match err {
        NetErrorCode::Denied => "未授权联网或公网地址被拦截".into(),
        NetErrorCode::PrivacyBlocked => "拼音组词态已屏蔽发包".into(),
        NetErrorCode::ScopeMismatch => "目标子网属于其他游戏/应用（隔离域不匹配）".into(),
        NetErrorCode::NotFound => "未找到对应子网码，请先刷新或输入私网 IP:端口".into(),
        NetErrorCode::RateLimited => "发包频率超限".into(),
        _ => "子网操作失败，请重试".into(),
    }
}

fn draw_net_overlay(
    canvas: &mut Canvas,
    host: &HostApi,
    g: &LayoutGeometry,
    st: &CartridgeState,
    net_st: flash_pinyin_theme_sdk::NetStatus,
) {
    canvas.fill_rounded_rect(g.screen_rect, 2.0, Rgba::new(8, 10, 16, 175));
    canvas.fill_rounded_rect(g.overlay_card, 12.0, Rgba::new(22, 26, 36, 246));
    canvas.stroke_rounded_rect(g.overlay_card, 12.0, Rgba::new(255, 255, 255, 42), 1.0);

    let pad = 12.0;
    let title_rect = RectF::new(
        g.overlay_card.x + pad,
        g.overlay_card.y + 8.0,
        g.overlay_card.width - pad * 2.0 - 24.0,
        20.0,
    );
    canvas.draw_text(
        title_rect,
        "局域网私有子网 · 街机双打联机",
        "",
        12.5,
        700,
        0,
        Rgba::rgb(244, 248, 255),
        AlignH::Left,
        AlignV::Center,
        false,
    );
    canvas.fill_rounded_rect(g.btn_net_overlay_close, 5.0, Rgba::new(255, 255, 255, 22));
    canvas.draw_text(
        g.btn_net_overlay_close,
        "✕",
        "",
        10.5,
        600,
        0,
        Rgba::rgb(220, 228, 244),
        AlignH::Center,
        AlignV::Center,
        false,
    );

    let body_x = g.overlay_card.x + pad;
    let body_w = g.overlay_card.width - pad * 2.0;
    match net_st.state {
        NetState::Disabled | NetState::Denied => {
            let msg = format!(
                "当前主题尚未授予局域网子网权限。\n\n请在终端执行授权：\nflash-pinyin-cli theme permission grant --id {THEME_ID} --network\n\n隔离域：{}",
                format_rom_scope("cps1", rom_hash())
            );
            canvas.draw_text(
                RectF::new(body_x, g.overlay_card.y + 40.0, body_w, g.overlay_card.height - 52.0),
                msg,
                "",
                10.5,
                500,
                0,
                Rgba::rgb(218, 226, 242),
                AlignH::Left,
                AlignV::Top,
                true,
            );
        }
        NetState::Offline | NetState::Error => {
            canvas.fill_rounded_rect(g.btn_net_create, 6.0, Rgba::rgb(36, 132, 232));
            canvas.draw_text(
                g.btn_net_create,
                "创建局域网子网 (P1)",
                "",
                10.5,
                700,
                0,
                Rgba::WHITE,
                AlignH::Center,
                AlignV::Center,
                false,
            );
            canvas.fill_rounded_rect(g.btn_net_refresh, 6.0, Rgba::new(255, 255, 255, 24));
            canvas.draw_text(
                g.btn_net_refresh,
                "刷新扫描",
                "",
                10.0,
                600,
                0,
                Rgba::rgb(225, 234, 248),
                AlignH::Center,
                AlignV::Center,
                false,
            );

            let input_rect = RectF::new(
                body_x,
                g.btn_net_join.y,
                g.btn_net_join.x - body_x - 6.0,
                g.btn_net_join.height,
            );
            canvas.fill_rounded_rect(input_rect, 6.0, Rgba::new(10, 12, 18, 220));
            canvas.stroke_rounded_rect(input_rect, 6.0, Rgba::new(120, 170, 255, 90), 1.0);
            let input_text = if st.join_input.is_empty() {
                "键入 4 位子网码或私网 IP:端口".to_owned()
            } else {
                format!("{}_", st.join_input)
            };
            canvas.draw_text(
                RectF::new(input_rect.x + 8.0, input_rect.y, input_rect.width - 12.0, input_rect.height),
                input_text,
                "",
                10.0,
                500,
                0,
                if st.join_input.is_empty() {
                    Rgba::new(160, 174, 198, 160)
                } else {
                    Rgba::WHITE
                },
                AlignH::Left,
                AlignV::Center,
                false,
            );
            canvas.fill_rounded_rect(g.btn_net_join, 6.0, Rgba::rgb(42, 182, 114));
            canvas.draw_text(
                g.btn_net_join,
                "加入",
                "",
                10.5,
                700,
                0,
                Rgba::WHITE,
                AlignH::Center,
                AlignV::Center,
                false,
            );

            if st.discovered.is_empty() {
                canvas.draw_text(
                    g.found_rows[0],
                    "局域网发现：暂未扫到同街机基板子网（隔离域仅显示同 ROM）",
                    "",
                    9.5,
                    500,
                    0,
                    Rgba::new(172, 184, 208, 190),
                    AlignH::Left,
                    AlignV::Center,
                    false,
                );
            } else {
                for (i, item) in st.discovered.iter().take(3).enumerate() {
                    let row = g.found_rows[i];
                    canvas.fill_rounded_rect(row, 6.0, Rgba::new(255, 255, 255, 18));
                    let label = format!(
                        "● {} · {} ({}人)  点击加入",
                        item.subnet_code, item.host_name, item.peer_count
                    );
                    canvas.draw_text(
                        RectF::new(row.x + 8.0, row.y, row.width - 16.0, row.height),
                        label,
                        "",
                        10.0,
                        600,
                        0,
                        Rgba::rgb(132, 232, 180),
                        AlignH::Left,
                        AlignV::Center,
                        false,
                    );
                }
            }
            if !st.net_feedback.is_empty() {
                canvas.draw_text(
                    RectF::new(body_x, g.overlay_card.y + g.overlay_card.height - 22.0, body_w, 16.0),
                    &st.net_feedback,
                    "",
                    9.5,
                    600,
                    0,
                    Rgba::rgb(255, 196, 92),
                    AlignH::Left,
                    AlignV::Center,
                    false,
                );
            }
        }
        NetState::Online | NetState::Connecting => {
            let mesh = host.net_mesh_info();
            let code = mesh
                .as_ref()
                .map(|m| m.subnet_code.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("…");
            let ep = mesh
                .as_ref()
                .map(|m| m.endpoint_hint.as_str())
                .unwrap_or("");
            let phase_line = match st.netplay.phase() {
                LockstepPhase::Running if st.netplay.is_desynced() => {
                    "状态：检测到失步 · 请点击下方「同步重置」".to_owned()
                }
                LockstepPhase::Running => format!(
                    "状态：联机中 · 本机 P{} · 延迟 {}ms (缓冲 {} 帧)",
                    st.netplay.local_player(),
                    net_st.avg_rtt_ms,
                    st.netplay.input_delay()
                ),
                _ if net_st.state == NetState::Connecting => "状态：正在加入子网…".to_owned(),
                _ => "状态：已在线 · 等待同基板 2P 加入子网…".to_owned(),
            };
            let detail = format!(
                "子网码：{code}   在线节点：{}\n直连地址：{ep}\n{phase_line}",
                net_st.peer_count
            );
            canvas.draw_text(
                RectF::new(body_x, g.overlay_card.y + 38.0, body_w, 96.0),
                detail,
                "",
                11.0,
                600,
                0,
                Rgba::rgb(232, 240, 255),
                AlignH::Left,
                AlignV::Top,
                true,
            );
            canvas.fill_rounded_rect(g.btn_net_resync, 6.0, Rgba::rgb(46, 136, 232));
            canvas.draw_text(
                g.btn_net_resync,
                "同步重置",
                "",
                10.5,
                700,
                0,
                Rgba::WHITE,
                AlignH::Center,
                AlignV::Center,
                false,
            );
            canvas.fill_rounded_rect(g.btn_net_leave, 6.0, Rgba::rgb(214, 56, 66));
            canvas.draw_text(
                g.btn_net_leave,
                "断开子网",
                "",
                10.5,
                700,
                0,
                Rgba::WHITE,
                AlignH::Center,
                AlignV::Center,
                false,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_board_runs_and_generates_video_and_audio() {
        if THEME_ID != "cps1-arcade-demo" {
            return;
        }
        let mut core = Cps1Core::new(PRG_ROM, GFX_ROM, Z80_ROM, SAMPLE_ROM, BOARD_CONFIG);
        let mut first_fb: Option<Vec<u8>> = None;
        let mut audio_energy = 0i64;
        for frame in 0..10 {
            if frame >= 3 {
                core.set_input(ArcadeInput {
                    p1: inp::RIGHT,
                    p2: 0,
                    system: 0,
                });
            }
            core.step_frame(false);
            if first_fb.is_none() {
                first_fb = Some(core.framebuffer_rgba().to_vec());
            }
            for &s in core.audio_samples() {
                audio_energy += i64::from(s).abs();
            }
        }
        assert_eq!(core.framebuffer_rgba().len(), SCREEN_W * SCREEN_H * 4);
        assert_ne!(
            first_fb.as_deref(),
            Some(core.framebuffer_rgba()),
            "demo board framebuffer should animate across frames"
        );
        assert!(audio_energy > 0, "demo board QSound should produce audio");
    }

    #[test]
    #[ignore]
    fn verify_loaded_rom_qsound_audio_levels() {
        let mut core = Cps1Core::new(PRG_ROM, GFX_ROM, Z80_ROM, SAMPLE_ROM, BOARD_CONFIG);
        let mut peak_l = 0i32;
        let mut peak_r = 0i32;
        let mut sum_sq = 0f64;
        let mut total_samples = 0usize;
        for f in 0..620u32 {
            let sys = if (380..388).contains(&f) {
                inp::SYS_COIN1
            } else if (420..428).contains(&f) {
                inp::SYS_START1
            } else {
                0
            };
            core.set_input(ArcadeInput {
                p1: 0,
                p2: 0,
                system: sys,
            });
            core.step_frame(false);
            if f >= 380 {
                for lr in core.audio_samples().chunks_exact(2) {
                    let l = i32::from(lr[0]);
                    let r = i32::from(lr[1]);
                    peak_l = peak_l.max(l.abs());
                    peak_r = peak_r.max(r.abs());
                    sum_sq += (l as f64) * (l as f64) + (r as f64) * (r as f64);
                    total_samples += 2;
                }
            }
        }
        let rms = (sum_sq / (total_samples.max(1) as f64)).sqrt();
        println!(
            "QSOUND AUDIO ({THEME_ID}): samples={total_samples} peak_l={peak_l} peak_r={peak_r} rms={rms:.1}"
        );
        assert!(
            peak_l > 500 && peak_r > 500,
            "expected audible stereo QSound BGM/SFX, got peak_l={peak_l} peak_r={peak_r}"
        );
    }

    #[test]
    #[ignore]
    fn verify_sf2ce_gameplay_video_and_audio() {
        let mut core = Cps1Core::new(PRG_ROM, GFX_ROM, Z80_ROM, SAMPLE_ROM, BOARD_CONFIG);
        let dump_dir = std::env::var("SF2_DUMP_DIR").ok();
        let dump_frames = [1000u32, 1120, 1800, 1824, 1862];

        let mut peak_l = 0i32;
        let mut peak_r = 0i32;
        let mut sum_sq = 0f64;
        let mut total_samples = 0usize;
        let mut wav_pcm: Vec<i16> = Vec::new();
        let mut before_kick_fb: Option<Vec<u8>> = None;
        let mut after_kick_fb: Option<Vec<u8>> = None;

        for f in 0..1920u32 {
            let mut p1 = 0u16;
            let mut sys = 0u8;
            match f {
                950..=958 => sys |= inp::SYS_COIN1,
                1040..=1048 => sys |= inp::SYS_START1,
                1160..=1168 => p1 |= inp::BTN1, // confirm Ryu
                1816..=1826 => p1 |= inp::BTN6, // Standing Roundhouse Kick (HK via IN2!)
                1854..=1864 => p1 |= inp::BTN3, // Standing Fierce Punch (HP via IN1!)
                _ => {}
            }
            core.set_input(ArcadeInput {
                p1,
                p2: 0,
                system: sys,
            });
            core.step_frame(false);

            if f == 1814 {
                before_kick_fb = Some(core.framebuffer_rgba().to_vec());
            } else if f == 1824 {
                after_kick_fb = Some(core.framebuffer_rgba().to_vec());
            }

            if f >= 1060 {
                for lr in core.audio_samples().chunks_exact(2) {
                    let l = i32::from(lr[0]);
                    let r = i32::from(lr[1]);
                    peak_l = peak_l.max(l.abs());
                    peak_r = peak_r.max(r.abs());
                    sum_sq += (l as f64) * (l as f64) + (r as f64) * (r as f64);
                    total_samples += 2;
                    if f >= 1560 {
                        wav_pcm.push(lr[0]);
                        wav_pcm.push(lr[1]);
                    }
                }
            }

            if dump_frames.contains(&f)
                && let Some(ref dir) = dump_dir
            {
                let _ = std::fs::create_dir_all(dir);
                let out = std::path::Path::new(dir).join(format!("sf2ce_f{f:04}.rgba"));
                std::fs::write(&out, core.framebuffer_rgba()).expect("write rgba");
            }
        }

        if let Some(ref dir) = dump_dir {
            let pcm_path = std::path::Path::new(dir).join("sf2ce_battle.pcm");
            let bytes: Vec<u8> = wav_pcm.iter().flat_map(|s| s.to_le_bytes()).collect();
            let _ = std::fs::write(&pcm_path, bytes);
        }

        let rms = (sum_sq / (total_samples.max(1) as f64)).sqrt();
        println!(
            "SF2CE BATTLE AUDIO ({THEME_ID}): samples={total_samples} peak_l={peak_l} peak_r={peak_r} rms={rms:.1}"
        );
        assert_ne!(
            before_kick_fb, after_kick_fb,
            "expected HK (IN2) kick input to animate fighter"
        );
        assert!(
            peak_l > 2000 && peak_r > 2000,
            "expected loud FM + ADPCM battle audio, got peak_l={peak_l} peak_r={peak_r}"
        );
    }
}
