$ErrorActionPreference = 'Stop'

Push-Location (Join-Path $PSScriptRoot '..')
try {
    & cargo run --release --locked -- --install @args
    $result = $LASTEXITCODE
} finally {
    Pop-Location
}
exit $result
