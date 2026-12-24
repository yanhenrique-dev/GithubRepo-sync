# Empacota o GithubRepo-sync para Windows (ZIP portátil + Inno Setup se houver iscc).
#
# Uso (no Windows, PowerShell):
#   cargo build --release -p ghs-desktop -p ghs-server
#   powershell -ExecutionPolicy Bypass -File packaging/windows/package.ps1
#
# Parâmetros:
#   -Binary  caminho do githubreposync.exe (padrão: target/release/githubreposync.exe)
#   -OutDir  diretório de saída (padrão: <repo>/dist)
param(
    [string]$Binary = "target\release\githubreposync.exe",
    [string]$OutDir = ""
)
$ErrorActionPreference = "Stop"

$Root = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
if (-not [System.IO.Path]::IsPathRooted($Binary)) {
    $Binary = Join-Path $Root $Binary
}
if (-not (Test-Path $Binary)) {
    throw "Binário não encontrado: $Binary. Rode: cargo build --release -p ghs-desktop -p ghs-server"
}
$Version = (Select-String -Path (Join-Path $Root "Cargo.toml") -Pattern '^version = "([^"]+)"' | Select-Object -First 1).Matches.Groups[1].Value
if (-not $Version) { throw "Não foi possível ler version do Cargo.toml" }
if (-not $OutDir) { $OutDir = Join-Path $Root "dist" }
if (-not [System.IO.Path]::IsPathRooted($OutDir)) { $OutDir = Join-Path $Root $OutDir }

$Arch = switch ($env:PROCESSOR_ARCHITECTURE) {
    "ARM64" { "aarch64" }
    "AMD64" { "x86_64" }
    "x86" { "x86" }
    default {
        if ($env:CARGO_BUILD_TARGET -like "*aarch64*") { "aarch64" } else { "x86_64" }
    }
}
$Name = "githubreposync-$Version-windows-$Arch"
$Stage = Join-Path $OutDir $Name
if (Test-Path $Stage) { Remove-Item -Recurse -Force $Stage }
New-Item -ItemType Directory -Force -Path $Stage | Out-Null

Copy-Item $Binary (Join-Path $Stage "githubreposync.exe")
$Server = Join-Path (Split-Path $Binary) "githubreposync-server.exe"
if (Test-Path $Server) {
    Copy-Item $Server (Join-Path $Stage "githubreposync-server.exe")
}
Copy-Item (Join-Path $Root "README.md") (Join-Path $Stage "README.md")
Copy-Item (Join-Path $Root "LICENSE") (Join-Path $Stage "LICENSE")
Copy-Item (Join-Path $Root "static\icon-180.png") (Join-Path $Stage "githubreposync.png")

$Zip = Join-Path $OutDir "$Name.zip"
if (Test-Path $Zip) { Remove-Item -Force $Zip }
Compress-Archive -Path (Join-Path $Stage "*") -DestinationPath $Zip
Write-Host "Pacote Windows: $Zip"

$Iscc = Get-Command iscc -ErrorAction SilentlyContinue
if (-not $Iscc) {
    $Candidate = "C:\Program Files (x86)\Inno Setup 6\ISCC.exe"
    if (Test-Path $Candidate) { $Iscc = Get-Item $Candidate }
}
if ($Iscc) {
    $IsccPath = if ($Iscc.Source) { $Iscc.Source } else { $Iscc.FullName }
    & $IsccPath "/DAppVersion=$Version" "/DStageDir=$Stage" "/DOutDir=$OutDir" "/DArch=$Arch" (Join-Path $PSScriptRoot "githubreposync.iss")
    if ($LASTEXITCODE -ne 0) { throw "Inno Setup falhou (exit $LASTEXITCODE)" }
    Write-Host "Instalador Windows: $(Join-Path $OutDir ("githubreposync-$Version-windows-$Arch-setup.exe"))"
} else {
    Write-Host "iscc (Inno Setup) não encontrado; instalador .exe opcional não gerado (ZIP gerado)."
}