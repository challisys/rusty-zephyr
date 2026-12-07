param([string]$ProfileData)
$ErrorActionPreference = 'Stop'
$previousFlags = $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS
Push-Location $PSScriptRoot
try {
    $cargo = (Get-Command cargo -ErrorAction SilentlyContinue).Source
    if (!$cargo) { $cargo = Join-Path $env:USERPROFILE '.cargo/bin/cargo.exe' }
    # Optimise native code for the machine that will play the matches.
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = '-C target-cpu=native'
    if ($ProfileData) {
        $profileFile = (Resolve-Path -LiteralPath $ProfileData).Path
        $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS += " -Cprofile-use=$profileFile"
    }
    & $cargo build --release --locked --bin rusty-zephyr
    if ($LASTEXITCODE) { throw 'Native compilation failed' }
    & $cargo test --release --locked --lib --test parity
    if ($LASTEXITCODE) { throw 'Parity tests failed' }
    node --test tests/uci.test.mjs
    if ($LASTEXITCODE) { throw 'Native UCI tests failed' }
    & $cargo rustc --locked --release --target wasm32-unknown-unknown --lib --crate-type cdylib
    if ($LASTEXITCODE) { throw 'WebAssembly compilation failed' }
    Copy-Item target/wasm32-unknown-unknown/release/rusty_zephyr.wasm web/
    node tests/wasm-smoke.mjs
    if ($LASTEXITCODE) { throw 'WebAssembly smoke test failed' }
} finally {
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = $previousFlags
    Pop-Location
}
