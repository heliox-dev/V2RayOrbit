# Run on a clean Windows runner. Never execute files under review.
param([Parameter(Mandatory)][string[]]$Files)
$ErrorActionPreference = 'Stop'
try {
    $mp = Get-ChildItem "$env:ProgramData\Microsoft\Windows Defender\Platform\*\MpCmdRun.exe" |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1 -ExpandProperty FullName
    if (!$mp) { $mp = "$env:ProgramFiles\Windows Defender\MpCmdRun.exe" }
    if (!(Test-Path -LiteralPath $mp)) { throw "Microsoft Defender scanner unavailable" }
    & $mp -SignatureUpdate -MMPC
    if ($LASTEXITCODE -ne 0) { throw "Defender update failed ($LASTEXITCODE)" }
    $status = Get-MpComputerStatus
    if (!$status.AntivirusEnabled -or !$status.AMServiceEnabled -or
        !$status.AntivirusSignatureLastUpdated -or
        $status.AntivirusSignatureLastUpdated -lt (Get-Date).AddDays(-2)) {
        throw 'Defender inactive or security intelligence older than 48 hours'
    }
    $version = $status.AntivirusSignatureVersion
    foreach ($file in $Files) {
        $path = (Get-Item -LiteralPath $file).FullName
        $before = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash
        & $mp -Scan -ScanType 3 -File $path
        if ($LASTEXITCODE -ne 0) { throw "Defender scan failed or detected a threat in $file ($LASTEXITCODE)" }
        if (!(Test-Path -LiteralPath $path) -or
            (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $before) {
            throw "File changed or quarantined during scan of $file"
        }
        if (Get-MpThreatDetection | Where-Object { ($_.Resources -join ' ').Contains($path) }) {
            throw "Defender reported a detection for $file"
        }
        $result = "Defender $version scanned $file SHA256 $before"
        Write-Output $result
        if ($env:GITHUB_STEP_SUMMARY) { Add-Content $env:GITHUB_STEP_SUMMARY $result }
    }
} catch {
    Write-Output "::error::$($_.Exception.Message)"
    throw
}
