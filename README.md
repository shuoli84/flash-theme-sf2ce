# flash-theme-sf2ce

《街头霸王2' 冠军版》（Street Fighter II': Champion Edition）Flash Pinyin 独立 WASM 街机主题，底层基于独立纯 Rust 模拟器 crate [`cps1-emu`](../cps1-emu) 构建。

## 目录结构

- `src/lib.rs`：Flash Pinyin 街机框体 UI、6 键格斗键位映射、实时状态栏与 2P 局域网联机面板
- `build.rs`：编译期通过 `cps1-emu`（`rom-loader` feature）加载预解码 `sf2ce.zip` 并内嵌预览图
- `assets/previews/`：内置实机 WebP 预览图（对战 + 经典 12 人选人）
- `roms/`：本地放置 `sf2ce.zip`（已被 `.gitignore` 忽略）
- `scripts/dev.sh`：一键测试、打包 `dist/cps1-sf2ce.wasm`、校验与安装激活

## 快速构建与安装

将 MAME/FBNeo `sf2ce.zip` 放到 `roms/sf2ce.zip`（或通过 `--rom` 指定路径），执行：

```bash
bash scripts/dev.sh --install
```

或指定外部 ROM 路径：

```bash
bash scripts/dev.sh --rom /path/to/sf2ce.zip --all
```

## 默认键位

| 动作 | 键位 |
| --- | --- |
| 移动 | `W A S D` 或 `↑ ↓ ← →` |
| 轻 / 中 / 重拳 | `U` / `I` / `O`（`Space` 可确认/轻拳） |
| 轻 / 中 / 重脚 | `J` / `K` / `L` |
| 投币 / 开始 | `5` / `Tab` 投币，`1` / `Enter` 开始 |
| 系统控制 | `P` 暂停，`M` 静音，`Ctrl+=/-/0` 缩放，`Esc` 退出，`Ctrl+]` 切换主题 |
