param(
    [string]$Version,
    [switch]$Activate,
    [switch]$IconsOnly,
    [switch]$SkipFont,
    [switch]$VSCode,
    [switch]$Cursor,
    [switch]$WindowsTerminal,
    [switch]$Uninstall,
    [switch]$Purge
)
$ErrorActionPreference = 'Stop'

if ($Uninstall) {
    if ($Version -or $Activate -or $IconsOnly -or $SkipFont -or $VSCode -or $Cursor -or $WindowsTerminal) { throw '-Uninstall accepts only -Purge' }
    $codexHome = $env:CODEX_HOME
    if (-not $codexHome) { $codexHome = Join-Path $env:USERPROFILE '.codex' }
    $installDir = Join-Path $codexHome 'codex-statusline'
    $installed = Join-Path $installDir 'codex-statusline.exe'
    if (-not (Test-Path -LiteralPath $installed -PathType Leaf)) {
        if ($Purge) {
            $settings = Join-Path $installDir 'config.json'
            if (Test-Path -LiteralPath $settings -PathType Leaf) {
                Remove-Item -LiteralPath $settings
            }
            if ((Test-Path -LiteralPath $installDir -PathType Container) -and
                -not (Get-ChildItem -LiteralPath $installDir -Force | Select-Object -First 1)) {
                Remove-Item -LiteralPath $installDir
            }
        }
        Write-Output 'codex-statusline is already uninstalled.'
        return
    }
    $temp = Join-Path ([System.IO.Path]::GetTempPath()) ('codex-statusline-' + [guid]::NewGuid().ToString('N'))
    [void](New-Item -ItemType Directory -Path $temp)
    try {
        $helper = Join-Path $temp 'codex-statusline.exe'
        Copy-Item -LiteralPath $installed -Destination $helper
        $options = @('--uninstall')
        if ($Purge) { $options += '--purge' }
        & $helper @options
        if ($LASTEXITCODE -ne 0) { throw 'Could not uninstall codex-statusline.' }
    } finally {
        Remove-Item -LiteralPath $temp -Recurse -Force
    }
    return
}
if ($Purge) { throw '-Purge requires -Uninstall' }
if ($IconsOnly -and $Activate) { throw '-IconsOnly cannot be used with -Activate' }

try {
    $cpu = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString()
} catch {
    $cpu = $env:PROCESSOR_ARCHITEW6432
    if (-not $cpu) { $cpu = $env:PROCESSOR_ARCHITECTURE }
}
$arch = switch ($cpu) {
    'X64' { 'x86_64' }
    'AMD64' { 'x86_64' }
    'Arm64' { 'arm64' }
    default { throw "Unsupported Windows architecture: $cpu" }
}

$repo = 'https://github.com/Fzz748/codex-statusline'
$asset = "codex-statusline-windows-$arch.zip"
if ($Version) {
    $tag = 'v' + ($Version -creplace '^v', '')
} else {
    $release = Invoke-RestMethod -Uri 'https://api.github.com/repos/Fzz748/codex-statusline/releases/latest'
    $tag = $release.tag_name
    if ($release.prerelease -or $release.draft -or $tag -cnotmatch '^v[0-9]+\.[0-9]+\.[0-9]+(\+[0-9A-Za-z.-]+)?\z') {
        throw 'GitHub did not return a stable version tag.'
    }
}
if ($tag -cnotmatch '^v[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?\z') {
    throw 'Invalid version tag.'
}

$temp = Join-Path ([System.IO.Path]::GetTempPath()) ('codex-statusline-' + [guid]::NewGuid().ToString('N'))
[void](New-Item -ItemType Directory -Path $temp)
try {
    $archive = Join-Path $temp $asset
    $checksum = "$archive.sha256"
    $url = "$repo/releases/download/$tag/$asset"
    Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $archive
    Invoke-WebRequest -UseBasicParsing -Uri "$url.sha256" -OutFile $checksum
    $expected = ((Get-Content -LiteralPath $checksum -TotalCount 1).Trim() -split '\s+')[0]
    if ($expected -notmatch '^[0-9a-f]{64}\z') { throw 'Invalid SHA-256 checksum file.' }
    $actual = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash
    if ($actual -ne $expected) { throw "SHA-256 mismatch for $asset." }

    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $binary = Join-Path $temp 'codex-statusline.exe'
    $zip = [System.IO.Compression.ZipFile]::OpenRead($archive)
    try {
        $entry = $zip.GetEntry('codex-statusline.exe')
        if (-not $entry) { throw 'The archive has no codex-statusline.exe.' }
        [System.IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $binary)
    } finally {
        $zip.Dispose()
    }
    $versionOutput = & $binary --version
    if ($LASTEXITCODE -ne 0 -or $versionOutput -cne "codex-statusline $($tag.Substring(1))") {
        throw 'Downloaded executable version does not match the release tag.'
    }
    $options = @('--install')
    if ($IconsOnly) { $options = @('--setup-icons') }
    if ($Activate) { $options += '--activate' }
    if ($SkipFont) { $options += '--skip-font' }
    if ($VSCode) { $options += '--vscode' }
    if ($Cursor) { $options += '--cursor' }
    if ($WindowsTerminal) { $options += '--windows-terminal' }
    & $binary @options
    if ($LASTEXITCODE -ne 0) { throw 'Codex Statusline setup failed. See the error above.' }
} finally {
    Remove-Item -LiteralPath $temp -Recurse -Force
}
