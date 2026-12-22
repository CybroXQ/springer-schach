# Baut engine\wasm\springer.wasm (ohne SIMD, überall lauffähig) und springer_simd.wasm (WASM-SIMD, ca. 30 % schneller).
# Voraussetzung: rustup target add wasm32-unknown-unknown
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$eng = Split-Path -Parent $here
Push-Location $eng
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
$env:CARGO_TARGET_DIR = "$eng\target_wasm"
cargo rustc --release --lib --crate-type cdylib --target wasm32-unknown-unknown -- -C link-arg=-zstack-size=16777216
Copy-Item "$eng\target_wasm\wasm32-unknown-unknown\release\springer.wasm" "$here\springer.wasm" -Force
$env:CARGO_TARGET_DIR = "$eng\target_wasm_simd"
cargo rustc --release --lib --crate-type cdylib --target wasm32-unknown-unknown -- -C link-arg=-zstack-size=16777216 -C target-feature=+simd128
Copy-Item "$eng\target_wasm_simd\wasm32-unknown-unknown\release\springer.wasm" "$here\springer_simd.wasm" -Force
Pop-Location
