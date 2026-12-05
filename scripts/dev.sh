#!/usr/bin/env bash
# Build, validate, and optionally install/activate the Street Fighter II' CE Flash Pinyin WASM theme.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

ROM_PATH="${SF2CE_ROM_PATH:-}"
DO_INSTALL=0
DO_TEST=0
DO_BENCH=0
ALLOW_NETWORK=1

while [[ $# -gt 0 ]]; do
  case "$1" in
    --rom)
      ROM_PATH="$2"
      shift 2
      ;;
    --install)
      DO_INSTALL=1
      shift
      ;;
    --test)
      DO_TEST=1
      shift
      ;;
    --bench)
      DO_BENCH=1
      shift
      ;;
    --deny-network)
      ALLOW_NETWORK=0
      shift
      ;;
    --all)
      DO_TEST=1
      DO_BENCH=1
      DO_INSTALL=1
      shift
      ;;
    -h|--help)
      echo "Usage: scripts/dev.sh [--rom <sf2ce.zip>] [--test] [--bench] [--install] [--deny-network] [--all]"
      exit 0
      ;;
    *)
      echo "Unknown arg: $1" >&2
      exit 2
      ;;
  esac
done

ENV_ARGS=()
if [[ -n "$ROM_PATH" ]]; then
  ROM_ABS="$(cd "$(dirname "$ROM_PATH")" && pwd)/$(basename "$ROM_PATH")"
  ENV_ARGS+=(SF2CE_ROM_PATH="$ROM_ABS")
fi

if [[ "$DO_TEST" -eq 1 ]]; then
  echo "[Test] Running native unit tests..."
  env "${ENV_ARGS[@]}" cargo test --manifest-path "$ROOT_DIR/Cargo.toml"
fi

echo "[Build] Building wasm32-unknown-unknown release plugin..."
env "${ENV_ARGS[@]}" cargo build \
  --manifest-path "$ROOT_DIR/Cargo.toml" \
  --target wasm32-unknown-unknown \
  --release

BUILT_WASM="$ROOT_DIR/target/wasm32-unknown-unknown/release/flash_theme_sf2ce.wasm"
OUT_WASM="$ROOT_DIR/dist/cps1-sf2ce.wasm"
mkdir -p "$ROOT_DIR/dist"
cp "$BUILT_WASM" "$OUT_WASM"
echo "Built -> $OUT_WASM ($(du -h "$OUT_WASM" | awk '{print $1}'))"

CLI_BIN="flash-pinyin-cli"
if [[ -x "$ROOT_DIR/../s-ime/dist/flash-pinyin-cli" ]]; then
  CLI_BIN="$ROOT_DIR/../s-ime/dist/flash-pinyin-cli"
fi

echo "[Validate] Validating WASM ABI v1..."
"$CLI_BIN" theme validate --input "$OUT_WASM" --pretty

if [[ "$DO_BENCH" -eq 1 ]]; then
  echo "[Bench] Running 120-frame steady-state benchmark..."
  "$CLI_BIN" theme bench --input "$OUT_WASM" --frames 120 --pretty
fi

if [[ "$DO_INSTALL" -eq 1 ]]; then
  echo "[Install] Installing and activating cps1-sf2ce..."
  INSTALL_ARGS=(theme install --input "$OUT_WASM" --activate --force)
  if [[ "$ALLOW_NETWORK" -eq 1 ]]; then
    INSTALL_ARGS+=(--allow-network)
  else
    INSTALL_ARGS+=(--deny-network)
  fi
  "$CLI_BIN" "${INSTALL_ARGS[@]}"
fi
