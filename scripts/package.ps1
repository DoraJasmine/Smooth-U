# Run with PowerShell 7 after cargo build --release.
param([string]$Destination = (Join-Path $PSScriptRoot '..\out'),
      [ValidateSet('x64','arm64')][string]$Architecture = 'x64',
      [switch]$RequireInstaller)
$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$binary = Join-Path $repoRoot 'target\release\smooth.exe'
$Destination = (New-Item -ItemType Directory -Path $Destination -Force).FullName
$file = if ($Architecture -eq 'arm64') { 'Smooth-I-arm64.exe' } else { 'Smooth-I.exe' }
$asset = Join-Path $Destination $file
$archive = Join-Path $Destination "Smooth-I-$Architecture.zip"
Copy-Item -LiteralPath $binary -Destination $asset -Force
if (Test-Path -LiteralPath $archive) { Remove-Item -LiteralPath $archive -Force }
$zip = [IO.Compression.ZipFile]::Open($archive, [IO.Compression.ZipArchiveMode]::Create)
try {
    $null = [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $asset, 'Smooth-I/Smooth-I.exe', [IO.Compression.CompressionLevel]::Optimal)
} finally {
    $zip.Dispose()
}

$outputs = [System.Collections.Generic.List[string]]::new()
$outputs.Add($asset)
$outputs.Add($archive)

$iscc = $null
$cmd = Get-Command iscc -ErrorAction SilentlyContinue
if ($cmd) {
    $iscc = $cmd.Source
} else {
    $candidates = @(
        'C:\Program Files (x86)\Inno Setup 6\ISCC.exe',
        'C:\Program Files\Inno Setup 6\ISCC.exe',
        (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe')
    )
    $iscc = $candidates | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
}

if ($iscc) {
    $cargoToml = Get-Content -LiteralPath (Join-Path $repoRoot 'Cargo.toml') -Raw
    if ($cargoToml -notmatch '(?ms)^\[workspace\.package\].*?^version\s*=\s*"([^"]+)"') {
        throw 'Could not find workspace version in Cargo.toml'
    }
    $version = $Matches[1]
    $setupBase = "Smooth-I-Setup-$Architecture"
    $iss = Join-Path $PSScriptRoot 'installer.iss'
    & $iscc /Q "/DAppVersion=$version" "/DAppArch=$Architecture" "/DSourceExe=$asset" "/DOutputDir=$Destination" "/DOutputBase=$setupBase" "/DRepoRoot=$repoRoot" $iss
    if ($LASTEXITCODE -ne 0) {
        throw "ISCC failed with exit code $LASTEXITCODE"
    }
    $outputs.Add((Join-Path $Destination "$setupBase.exe"))
} elseif ($RequireInstaller) {
    throw 'Inno Setup (ISCC.exe) not found, cannot build installer.'
} else {
    Write-Warning 'Inno Setup (ISCC.exe) not found; skipping Setup.exe packaging.'
}

Get-FileHash -LiteralPath $outputs -Algorithm SHA256
