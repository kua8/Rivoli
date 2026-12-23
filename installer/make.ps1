param(
    [string]$App = "$PSScriptRoot\..\target\release\Rivoli.exe",
    [string]$Out = "$PSScriptRoot\..\dist\Rivoli-Setup.exe"
)
$ErrorActionPreference = 'Stop'
[Diagnostics.Process]::GetCurrentProcess().PriorityClass = 'BelowNormal'
$App = (Resolve-Path $App).Path
$Out = [IO.Path]::GetFullPath($Out)
New-Item -ItemType Directory -Force (Split-Path $Out) | Out-Null
$ErrorActionPreference = 'Continue'
Push-Location $PSScriptRoot
try {
    cargo build --release --locked -j 5
    if ($LASTEXITCODE) { throw 'The setup did not build.' }
    $built = "$PSScriptRoot\..\target\setup\release"
    & "$built\pack.exe" "$built\Setup.exe" $App (Get-Item $App).VersionInfo.ProductVersion $Out
    if ($LASTEXITCODE) { throw 'Packing failed.' }
} finally {
    Pop-Location
}
