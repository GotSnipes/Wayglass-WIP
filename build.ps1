# Use existing Windows GNU Rust and MinGW-w64 on PATH with cached Cargo dependencies.
#   .\build.ps1 -Render
# Or select a directory containing cargo, rustup and mingw64 explicitly.
#   .\build.ps1 -ToolRoot .. -StrictTools -Render


[CmdletBinding()]
param(
    [string]$ToolRoot,
    [string]$TargetDir = (Join-Path $PSScriptRoot 'target'),
    [switch]$StrictTools,
    [switch]$Render
)
$ErrorActionPreference = 'Stop'
$TargetDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($TargetDir)
if ($ToolRoot) { $ToolRoot = (Resolve-Path -LiteralPath $ToolRoot).ProviderPath }
$saved = @{}
foreach ($key in 'PATH','RUSTUP_HOME','CARGO_HOME','RUSTUP_AUTO_INSTALL','RUSTFLAGS','RUSTC',
                  'CARGO_ENCODED_RUSTFLAGS','CARGO_NET_OFFLINE','APPDATA','LOCALAPPDATA') {
    $saved[$key] = [Environment]::GetEnvironmentVariable($key)
}

function Test-BuildTool([string]$File, [string]$Expected) {
    $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $File).Hash
    if ($hash -ne $Expected) {
        if ($StrictTools) { throw "Different toolchain binary $File ($hash)" }
        Write-Warning "Different toolchain binary $File"
    }
    $version = & $File --version
    if ($LASTEXITCODE) { throw "Cannot run $File" }
    Write-Host "$(@($version)[0])  SHA256 $hash"
}

Push-Location -LiteralPath $PSScriptRoot
try {
    $env:RUSTUP_AUTO_INSTALL = '0'
    $env:CARGO_NET_OFFLINE = 'true'

    # Cargo splits plain RUSTFLAGS on spaces. Keep each path intact even for
    # user profiles or workspace directories containing spaces.
    $env:RUSTFLAGS = $null
    $flags = @('-C','link-self-contained=no')
    if ($env:USERPROFILE) { $flags += "--remap-path-prefix=$env:USERPROFILE=profile" }
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    if ($ToolRoot) {
        $env:CARGO_HOME = Join-Path $ToolRoot 'cargo'
        $env:RUSTUP_HOME = Join-Path $ToolRoot 'rustup'
        $bin = Join-Path $env:RUSTUP_HOME 'toolchains\stable-x86_64-pc-windows-gnu\bin'
        $env:PATH = "$bin;$ToolRoot\mingw64\bin;$env:PATH"
    } else {
        $sysroot = & rustc.exe --print sysroot
        if ($LASTEXITCODE) { throw 'An existing Windows GNU Rust toolchain is required.' }
        $bin = Join-Path $sysroot 'bin'
    }
    $env:RUSTC = Join-Path $bin 'rustc.exe'
    $cargo = Join-Path $bin 'cargo.exe'
    $gcc = (Get-Command gcc.exe -CommandType Application).Source
    $windres = (Get-Command windres.exe -CommandType Application).Source
    # Rust 1.101.0, Cargo 1.101.0, GCC 16.2.0, GNU windres 2.47.20260726
    Test-BuildTool $env:RUSTC '0F9EF957A9ADB6DA0D966E61817A3EB001885B811C85B5757F5EFD4DD5D90249'
    Test-BuildTool $cargo '32864325C470D231D7E7D4D4E9CCCEAB7446C1B84148C8D332A837AAC4E55192'
    Test-BuildTool $gcc 'B7E03AE0DD69BDE0C1C0AA02BF149320FBE5CBBF4751E6BC78B6448D7744B582'
    Test-BuildTool $windres '1C16284E53E69682F6C0149D1E7BF8D2C0A5A44DA14C43A1E50A25F91A2BE7F4'
    if ((& $env:RUSTC -vV) -notcontains 'host: x86_64-pc-windows-gnu' -or
        (& $gcc -dumpmachine) -ne 'x86_64-w64-mingw32') { throw 'Use x64 Windows GNU tools.' }
    Write-Host "Cargo.lock SHA256 $((Get-FileHash -LiteralPath Cargo.lock).Hash)"
    $opts = @('--locked','--offline','--target-dir',$TargetDir,'--bin','wayglass')
    & $cargo test @opts -- --test-threads=1
    if ($LASTEXITCODE) { throw 'Unit tests failed.' }
    & $cargo test @opts private_ -- --ignored --test-threads=1
    if ($LASTEXITCODE) { throw 'Hidden Win32 tests failed.' }
    & $cargo build @opts --release
    if ($LASTEXITCODE) { throw 'Release build failed.' }
    $exe = Join-Path $TargetDir 'release\wayglass.exe'
    $info = [Diagnostics.FileVersionInfo]::GetVersionInfo($exe)
    $version = [regex]::Match([IO.File]::ReadAllText((Join-Path $PSScriptRoot 'Cargo.toml')), '(?m)^version\s*=\s*"([0-9]+\.[0-9]+\.[0-9]+)"').Groups[1].Value
    if (!$version -or $info.ProductName -cne 'Wayglass' -or $info.ProductVersion -ne $version -or $info.FileVersion -ne $version) {
        throw "Windows product or file version differs from Cargo.toml ($version)."
    }
    Write-Host "$($info.ProductName) $($info.ProductVersion)   File version $($info.FileVersion)"
    Write-Host "$exe SHA256 $((Get-FileHash -LiteralPath $exe).Hash)"
    if ($Render) {
        $dir = Join-Path ([IO.Path]::GetTempPath()) ("Wayglass-preview-" + [guid]::NewGuid())
        $null = New-Item -Path $dir -ItemType Directory
        $env:APPDATA = $env:LOCALAPPDATA = $dir
        $process = Start-Process -FilePath $exe -ArgumentList @('--render', ('"' + $dir + '"')) -WindowStyle Hidden -Wait -PassThru
        if ($process.ExitCode) { throw "Preview failed with exit code $($process.ExitCode)" }
        $pages = @('Card','Check','Stone','Regex','Weapon','Gear','Damage','Defence','Tree','Setup','Inspect','Swap','Value',
                   'Plan','Abyss','Corruption','Offers','Well','Import','TreeDetection')
        foreach ($page in $pages) {
            $png = [IO.File]::ReadAllBytes((Join-Path $dir "$page.png"))
            $sizes = if ($page -eq 'Card') { 234,208,232 } elseif ($page -in 'Inspect','TreeDetection') { 324,225 } else { 488,658 }
            if ($png.Length -lt 64 -or [BitConverter]::ToString($png,0,8) -ne '89-50-4E-47-0D-0A-1A-0A' -or
                [Net.IPAddress]::NetworkToHostOrder([BitConverter]::ToInt32($png,16)) -ne $sizes[0] -or
                [Net.IPAddress]::NetworkToHostOrder([BitConverter]::ToInt32($png,20)) -notin $sizes[1..($sizes.Count-1)]) {
                throw "Invalid $page.png"
            }
        }
        Write-Host "Verified $($pages.Count) offline previews in $dir"
    }
} finally {
    Pop-Location
    foreach ($key in $saved.Keys) { [Environment]::SetEnvironmentVariable($key,$saved[$key]) }
}
