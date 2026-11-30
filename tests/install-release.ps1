param([string]$Binary = './target/release/codex-statusline.exe')
$ErrorActionPreference = 'Stop'
$installer = Join-Path (Split-Path $PSScriptRoot) 'scripts/install-release.ps1'
$api = 'https://api.github.com/repos/Fzz748/codex-statusline/releases/latest'
$fixtureRepo = 'https://github.com/Fzz748/codex-statusline/releases'
$arch = switch ([System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString()) {
    'X64' { 'x86_64' }
    'Arm64' { 'arm64' }
    default { throw 'Unsupported test architecture' }
}
$fixtureAsset = "codex-statusline-windows-$arch.zip"
$windows = [System.Runtime.InteropServices.RuntimeInformation]::IsOSPlatform(
    [System.Runtime.InteropServices.OSPlatform]::Windows)
$previousHome = $env:CODEX_HOME
$temp = Join-Path ([System.IO.Path]::GetTempPath()) ('statusline-test-' + [guid]::NewGuid().ToString('N'))
[void](New-Item -ItemType Directory -Path $temp)
$env:CODEX_HOME = Join-Path $temp 'Codex home'
$installDir = Join-Path $env:CODEX_HOME 'codex-statusline'
$installed = Join-Path $installDir 'codex-statusline.exe'
$settings = Join-Path $installDir 'config.json'
$globalConfig = Join-Path $env:CODEX_HOME 'config.toml'
$fixtureArchive = Join-Path $temp $fixtureAsset
$requests = [System.Collections.Generic.List[string]]::new()
$fixtureTag = 'v1.2.3'
$prerelease = $false
$failDownload = $false

function Invoke-RestMethod([string]$Uri) {
    $requests.Add($Uri)
    if ($Uri -cne $api) { throw "Unexpected API request $Uri" }
    return @{tag_name = $fixtureTag; prerelease = $prerelease; draft = $false}
}
function Invoke-WebRequest([switch]$UseBasicParsing, [string]$Uri, [string]$OutFile) {
    $requests.Add($Uri)
    $base = "$fixtureRepo/download/$fixtureTag/$fixtureAsset"
    if ($Uri -ceq $base) {
        if ($failDownload) { throw 'Mock download failure' }
        Copy-Item -LiteralPath $fixtureArchive -Destination $OutFile
    } elseif ($Uri -ceq "$base.sha256") {
        Copy-Item -LiteralPath "$fixtureArchive.sha256" -Destination $OutFile
    } else {
        throw "Unexpected download request $Uri"
    }
}
function Write-Checksum {
    (Get-FileHash -LiteralPath $fixtureArchive -Algorithm SHA256).Hash |
        Set-Content -LiteralPath "$fixtureArchive.sha256"
}
function Expect-Failure([string]$Expected, [scriptblock]$Operation) {
    $message = ''
    try {
        & $Operation
    } catch {
        $message = $_.Exception.Message
    }
    if (-not $message.Contains($Expected)) {
        throw "Expected '$Expected' but got '$message'."
    }
}

try {
    if ($windows) {
        $binaryPath = (Resolve-Path -LiteralPath $Binary).Path
        $version = & $binaryPath --version
        if ($LASTEXITCODE -ne 0 -or $version -cnotmatch '^codex-statusline (.+)$') {
            throw "Unexpected test executable version: $version"
        }
        $fixtureTag = 'v' + $Matches[1]
        Compress-Archive -LiteralPath $binaryPath -DestinationPath $fixtureArchive
        Write-Checksum
        & $installer -Activate
        if ($requests.Count -ne 3 -or $requests[0] -ne $api -or -not (Test-Path -LiteralPath $installed)) {
            throw 'Latest stable installation failed.'
        }
        '{"theme":"classic"}' | Set-Content -LiteralPath $settings
        $requests.Clear()
        & $installer -Version $fixtureTag
        if ($requests.Count -ne 2 -or (Get-Content -LiteralPath $settings) -ne '{"theme":"classic"}') {
            throw 'An explicit update changed the provider settings or fetched the latest API.'
        }
        $originalBinary = (Get-FileHash -LiteralPath $installed).Hash
        $originalConfig = Get-Content -LiteralPath $globalConfig -Raw
    } else {
        'mock archive' | Set-Content -LiteralPath $fixtureArchive
    }

    $failDownload = $true
    Expect-Failure 'Mock download failure' { & $installer -Version $fixtureTag }
    $failDownload = $false
    ('0' * 64) | Set-Content -LiteralPath "$fixtureArchive.sha256"
    Expect-Failure 'SHA-256 mismatch' { & $installer -Version $fixtureTag }
    'invalid zip' | Set-Content -LiteralPath $fixtureArchive
    Write-Checksum
    Expect-Failure 'Central Directory' { & $installer -Version $fixtureTag }
    $prerelease = $true
    Expect-Failure 'stable version tag' { & $installer }
    Expect-Failure 'Invalid version tag' { & $installer -Version "1.2.3`n4.5.6" }

    if ($windows) {
        if ((Get-FileHash -LiteralPath $installed).Hash -ne $originalBinary -or
            (Get-Content -LiteralPath $globalConfig -Raw) -ne $originalConfig) {
            throw 'A failed install changed the existing installation.'
        }
        & $installer -Uninstall
        if ((Test-Path -LiteralPath $installed) -or -not (Test-Path -LiteralPath $settings)) {
            throw 'Uninstall did not remove the executable while retaining settings.'
        }
        & $installer -Uninstall -Purge
        & $installer -Uninstall -Purge
        if (Test-Path -LiteralPath $installDir) { throw 'Purge left the provider directory behind.' }
    }
    Write-Output 'PowerShell release installer tests passed.'
} finally {
    $env:CODEX_HOME = $previousHome
    Remove-Item -LiteralPath $temp -Recurse -Force
}
