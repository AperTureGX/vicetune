<#
.SYNOPSIS
  Compares ViceTune with the official Spotify app on this PC: how long each
  takes to open its window, how much memory it uses, and how much disk space
  it takes.

.DESCRIPTION
  Close both apps first. The script starts each one in turn, times how long
  its window takes to appear, waits for it to settle, then adds up the memory
  of all its processes (Spotify runs several: the app and its embedded
  Chromium helpers). Each app is closed again afterwards.

  Results are printed and saved next to this script as
  compare-results.md, ready to paste into an issue or a post.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File .\compare-with-spotify.ps1
  powershell -ExecutionPolicy Bypass -File .\compare-with-spotify.ps1 -Settle 30 -Runs 3
#>
param(
    # Seconds to let each app settle before memory is measured.
    [int]$Settle = 20,
    # How many times to start each app; the median is reported.
    [int]$Runs = 1
)

$ErrorActionPreference = 'Stop'

function Find-ViceTune {
    $candidates = @(
        "$env:LOCALAPPDATA\Programs\ViceTune\vicetune.exe",
        (Join-Path $PSScriptRoot 'vicetune.exe')
    )
    foreach ($path in $candidates) { if (Test-Path $path) { return $path } }
    return $null
}

function Find-Spotify {
    $classic = "$env:APPDATA\Spotify\Spotify.exe"
    if (Test-Path $classic) { return @{ Path = $classic; Store = $false; Folder = (Split-Path $classic) } }
    $store = Get-AppxPackage -Name 'SpotifyAB.SpotifyMusic' -ErrorAction SilentlyContinue
    if ($store) { return @{ Path = 'spotify:'; Store = $true; Folder = $store.InstallLocation } }
    return $null
}

function Get-FolderMB([string]$folder) {
    if (-not $folder -or -not (Test-Path $folder)) { return $null }
    $bytes = (Get-ChildItem -LiteralPath $folder -Recurse -File -Force -ErrorAction SilentlyContinue |
        Measure-Object -Property Length -Sum).Sum
    return [math]::Round($bytes / 1MB, 1)
}

function Measure-App([string]$name, [string]$processName, [scriptblock]$start) {
    if (Get-Process -Name $processName -ErrorAction SilentlyContinue) {
        throw "$name is running. Close it (including from the tray) and run this again."
    }
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    & $start
    $window = $null
    while ($clock.Elapsed.TotalSeconds -lt 60) {
        $window = Get-Process -Name $processName -ErrorAction SilentlyContinue |
            Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
        if ($window) { break }
        Start-Sleep -Milliseconds 50
    }
    $startup = if ($window) { [math]::Round($clock.Elapsed.TotalSeconds, 2) } else { $null }
    Start-Sleep -Seconds $Settle
    $processes = @(Get-Process -Name $processName -ErrorAction SilentlyContinue)
    $working = ($processes | Measure-Object -Property WorkingSet64 -Sum).Sum
    $private = ($processes | Measure-Object -Property PrivateMemorySize64 -Sum).Sum
    $result = [pscustomobject]@{
        App = $name
        StartupSeconds = $startup
        Processes = $processes.Count
        MemoryMB = [math]::Round($working / 1MB, 0)
        PrivateMB = [math]::Round($private / 1MB, 0)
    }
    $processes | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 3
    return $result
}

function Median($values) {
    $sorted = @($values | Where-Object { $_ -ne $null } | Sort-Object)
    if ($sorted.Count -eq 0) { return $null }
    return $sorted[[math]::Floor(($sorted.Count - 1) / 2)]
}

function Measure-Runs([string]$name, [string]$processName, [scriptblock]$start) {
    $results = @()
    for ($run = 1; $run -le $Runs; $run++) {
        Write-Host "  $name, run $run of $Runs..."
        $results += Measure-App $name $processName $start
    }
    return [pscustomobject]@{
        App = $name
        StartupSeconds = Median ($results.StartupSeconds)
        Processes = Median ($results.Processes)
        MemoryMB = Median ($results.MemoryMB)
        PrivateMB = Median ($results.PrivateMB)
    }
}

$vicetune = Find-ViceTune
$spotify = Find-Spotify
if (-not $vicetune) { throw 'ViceTune is not installed. Install it from the latest release first.' }
if (-not $spotify) { throw 'The Spotify app is not installed, so there is nothing to compare with.' }

Write-Host "Measuring (each app settles for $Settle s before memory is read)..."
$rows = @()
$rows += Measure-Runs 'ViceTune' 'vicetune' { Start-Process -FilePath $vicetune }
$rows += Measure-Runs 'Spotify' 'Spotify' {
    if ($spotify.Store) { Start-Process 'explorer.exe' 'spotify:' } else { Start-Process -FilePath $spotify.Path }
}
$rows[0] | Add-Member DiskMB (Get-FolderMB (Split-Path $vicetune))
$rows[1] | Add-Member DiskMB (Get-FolderMB $spotify.Folder)

$rows | Format-Table App, StartupSeconds, Processes, MemoryMB, PrivateMB, DiskMB -AutoSize

$cpu = (Get-CimInstance Win32_Processor | Select-Object -First 1).Name.Trim()
$ram = [math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB, 0)
$os = (Get-CimInstance Win32_OperatingSystem).Caption
$lines = @(
    '| | ViceTune | Spotify |',
    '|---|---|---|',
    "| Window open after | $($rows[0].StartupSeconds) s | $($rows[1].StartupSeconds) s |",
    "| Memory (working set) | $($rows[0].MemoryMB) MB | $($rows[1].MemoryMB) MB |",
    "| Memory (private) | $($rows[0].PrivateMB) MB | $($rows[1].PrivateMB) MB |",
    "| Processes | $($rows[0].Processes) | $($rows[1].Processes) |",
    "| Disk space | $($rows[0].DiskMB) MB | $($rows[1].DiskMB) MB |",
    '',
    "Measured on $os, $cpu, $ram GB RAM; $Settle s after start, median of $Runs run(s), nothing playing."
)
$out = Join-Path $PSScriptRoot 'compare-results.md'
$lines | Set-Content -Path $out -Encoding UTF8
Write-Host "Saved to $out"
