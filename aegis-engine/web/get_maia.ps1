# Fetches the Maia-1 weights (CSSLab/maia-chess, GPL-3.0) into web\maia.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$dir = Join-Path $PSScriptRoot 'maia'
New-Item -ItemType Directory -Force $dir | Out-Null
foreach ($elo in 1100, 1200, 1300, 1400, 1500, 1600, 1700, 1800, 1900) {
    $file = Join-Path $dir "maia-$elo.pb.gz"
    if (-not (Test-Path $file)) {
        Invoke-WebRequest "https://github.com/CSSLab/maia-chess/releases/download/v1.0/maia-$elo.pb.gz" -OutFile $file -UseBasicParsing
    }
    "{0} bytes {1} sha256 {2}" -f "maia-$elo.pb.gz", (Get-Item $file).Length, (Get-FileHash $file).Hash.ToLower()
}
