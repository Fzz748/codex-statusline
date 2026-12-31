param(
    [Parameter(Mandatory)][string]$Target,
    [Parameter(Mandatory)][string]$Platform,
    [Parameter(Mandatory)][string]$Architecture,
    [Parameter(Mandatory)][string]$OutputDirectory
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$prefix = "codex-statusline-$Platform-$Architecture"
$extension = if ($Platform -eq 'windows') { 'zip' } else { 'tar.gz' }
$exe = if ($Platform -eq 'windows') { 'codex-statusline.exe' } else { 'codex-statusline' }

[void](New-Item -ItemType Directory -Force -Path $OutputDirectory)
$destination = Join-Path (Resolve-Path -LiteralPath $OutputDirectory) "$prefix.$extension"
$stage = Join-Path ([System.IO.Path]::GetTempPath()) ('codex-statusline-package-' + [guid]::NewGuid().ToString('N'))
[void](New-Item -ItemType Directory -Path $stage)
try {
    Copy-Item -LiteralPath (Join-Path $root "target/$Target/release/$exe") -Destination $stage
    foreach ($file in @('LICENSE', 'config.example.json', 'config.full.example.json', 'config.cometix.example.json')) {
        Copy-Item -LiteralPath (Join-Path $root $file) -Destination $stage
    }
    if ($Platform -eq 'windows') {
        Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $destination -Force
    } else {
        & chmod 755 (Join-Path $stage $exe)
        if ($LASTEXITCODE -ne 0) { throw 'Could not set the executable mode.' }
        & tar -czf $destination -C $stage $exe LICENSE config.example.json config.full.example.json config.cometix.example.json
        if ($LASTEXITCODE -ne 0) { throw 'Could not create the release archive.' }
    }
    $hash = (Get-FileHash -LiteralPath $destination -Algorithm SHA256).Hash.ToLowerInvariant()
    [System.IO.File]::WriteAllText("$destination.sha256", "$hash  $prefix.$extension`n")
} finally {
    Remove-Item -LiteralPath $stage -Recurse -Force
}
