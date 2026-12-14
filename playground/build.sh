#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

target=wasm32-unknown-unknown
out=docs/public/playground
bindgen=${WASM_BINDGEN:-wasm-bindgen}
version=$(awk '/^name = "wasm-bindgen"$/ { getline; gsub(/"/, "", $3); print $3; exit }' Cargo.lock)
if [[ $("$bindgen" --version 2>/dev/null || true) != "wasm-bindgen $version" ]]; then
    echo "Install matching bindings: cargo install wasm-bindgen-cli --version $version --locked" >&2
    exit 1
fi

# Match Rune's web release preset without changing the desktop profile.
export CARGO_PROFILE_RELEASE_OPT_LEVEL=s CARGO_PROFILE_RELEASE_LTO=thin CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=/home --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo"
cargo build --locked --release --target "$target" -p openui-rune-playground

# Rune embeds a subset of Inter and requests the full faces after first paint.
paths=$(cargo metadata --locked --offline --format-version 1 --filter-platform "$target" | node -e '
    const meta = JSON.parse(require("node:fs").readFileSync(0, "utf8"));
    console.log(meta.target_directory);
    console.log(require("node:path").dirname(meta.packages.find(p => p.name === "rune").manifest_path));
')
target_dir=${paths%%$'\n'*}
assets=${paths#*$'\n'}/assets
mkdir -p "$out"
"$bindgen" --target web --out-name rune --out-dir "$out" --remove-name-section --no-typescript \
    "$target_dir/$target/release/openui_rune_playground.wasm"
cp "$assets"/web/Inter-{Regular,Medium,SemiBold}.ttf "$assets"/{Inter,IBMPlexMono}-LICENSE.txt "$out/"
