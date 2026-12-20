# Builds LoFloccus for Windows and zips it, ready to attach to a release.
#
#   package.ps1               x64
#   package.ps1 -Arch arm64   ARM64
#   package.ps1 -Arch all     both

param(
    [ValidateSet('x64', 'arm64', 'all')]
    [string]$Arch = 'x64'
)

$targets = @{ x64 = 'x86_64-pc-windows-msvc'; arm64 = 'aarch64-pc-windows-msvc' }
$wanted = if ($Arch -eq 'all') { 'x64', 'arm64' } else { @($Arch) }
$project = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path

# Check for every target before building any, so a release is not left half made.
if (Get-Command rustup -ErrorAction SilentlyContinue) {
    $installed = rustup target list --installed
    foreach ($name in $wanted) {
        if ($installed -notcontains $targets[$name]) {
            throw ("The $name target is not installed. Run: rustup target add $($targets[$name])`n" +
                'For arm64, also add "MSVC ARM64 build tools" in the Visual Studio Installer.')
        }
    }
}

# Cargo must run inside the project: .cargo\config.toml, which links the C
# runtime into the program, is only found from there.
Push-Location $project
try {
    foreach ($name in $wanted) {
        cargo build --release --target $targets[$name]
        if ($LASTEXITCODE -ne 0) { throw "The $name build failed." }
    }
}
finally {
    Pop-Location
}

$ErrorActionPreference = 'Stop'
$output = Join-Path $project 'target\release'
New-Item -ItemType Directory -Force $output | Out-Null
$license = Join-Path $project '..\LICENSE'
# The Inter font is inside the program; its licence must travel with it.
$fontLicense = Join-Path $project 'assets\fonts\Inter-OFL.txt'
foreach ($name in $wanted) {
    $exe = Join-Path $project "target\$($targets[$name])\release\LoFloccus.exe"
    # Release names have dashes, no dots: LoFloccus-1-2-5-Win-x64.zip
    $version = (Get-Item $exe).VersionInfo.ProductVersion -replace '\.', '-'
    $zip = Join-Path $output "LoFloccus-$version-Win-$name.zip"
    Compress-Archive -LiteralPath $exe, $license, $fontLicense -DestinationPath $zip -Force
    Write-Host "Packaged $zip"
}
