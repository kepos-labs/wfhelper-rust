param(
    [string]$MinGWBin = 'D:\Documents\2026-11-06\tu-x20\work\tauri-binutils\mingw64\bin',
    [string]$TargetDir = 'D:\Temp\wfhelper-parity-package-target',
    [switch]$Portable
)

$ErrorActionPreference = 'Stop'
$TargetDir = [IO.Path]::GetFullPath($TargetDir, $PWD.Path)
$previous = @{
    Path = $env:Path
    CARGO_HOME = $env:CARGO_HOME
    RUSTUP_HOME = $env:RUSTUP_HOME
    CARGO_TARGET_DIR = $env:CARGO_TARGET_DIR
}
Push-Location -LiteralPath (Join-Path $PSScriptRoot 'tauri-desktop')
try {
    if (!$env:CARGO_HOME) { $env:CARGO_HOME = 'D:\Applications\Rust\cargo' }
    if (!$env:RUSTUP_HOME) { $env:RUSTUP_HOME = 'D:\Applications\Rust\rustup' }
    $env:Path = "$env:CARGO_HOME\bin;$MinGWBin;$env:Path"
    $env:CARGO_TARGET_DIR = $TargetDir
    Get-Command npm.cmd,cargo.exe,dlltool.exe,gcc.exe,windres.exe | Select-Object -ExpandProperty Source
    npm.cmd run build
    if ($LASTEXITCODE -ne 0) { throw 'Échec de la compilation Svelte.' }
    cargo.exe build --locked --release --features custom-protocol --manifest-path src-tauri/Cargo.toml
    if ($LASTEXITCODE -ne 0) { throw 'Échec de la compilation Tauri.' }
    $release = Join-Path $TargetDir 'release'
    if ($Portable) {
        $dest = New-Item -ItemType Directory -Path (Join-Path $TargetDir "portable-$([guid]::NewGuid().ToString('N'))")
        foreach ($file in 'wfhelper-tauri.exe', 'WebView2Loader.dll') {
            Copy-Item -LiteralPath (Join-Path $release $file) -Destination $dest.FullName
        }
        $release = $dest.FullName
    }
    (Get-Item -LiteralPath (Join-Path $release 'wfhelper-tauri.exe')).FullName
} finally {
    Pop-Location
    foreach ($key in $previous.Keys) {
        [Environment]::SetEnvironmentVariable($key, $previous[$key], 'Process')
    }
}
