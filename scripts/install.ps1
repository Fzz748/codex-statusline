$ErrorActionPreference = 'Stop'

$action = '--install'
$options = @(foreach ($argument in $args) {
    switch ($argument) {
        '-IconsOnly'       { $action = '--setup-icons' }
        '--icons-only'     { $action = '--setup-icons' }
        '-Activate'        { '--activate' }
        '-SkipFont'        { '--skip-font' }
        '-VSCode'          { '--vscode' }
        '-Cursor'          { '--cursor' }
        '-WindowsTerminal' { '--windows-terminal' }
        default            { $argument }
    }
})

Push-Location (Join-Path $PSScriptRoot '..')
try {
    & cargo run --release --locked -- $action @options
    $result = $LASTEXITCODE
} finally {
    Pop-Location
}
exit $result
