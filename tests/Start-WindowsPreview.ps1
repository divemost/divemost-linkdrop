# SPDX-License-Identifier: GPL-3.0-or-later
# Exercise the real entry point, including the process lock and native window.
param([Parameter(Mandatory)][string]$Path)
$ErrorActionPreference = 'Stop'
$start = Get-Date
$process = Start-Process -FilePath (Resolve-Path $Path).Path -PassThru
try {
    $deadline = $start.AddSeconds(25)
    $ready = $null
    do {
        Start-Sleep -Milliseconds 250
        $process.Refresh()
        if ($process.HasExited) { throw "Early exit ($($process.ExitCode))" }
        if ($process.MainWindowHandle -ne 0 -and $process.MainWindowTitle -like 'Linkdrop 0.*' -and $process.Responding) {
            if (!$ready) { $ready = Get-Date }
            if (((Get-Date) - $ready).TotalSeconds -ge 3) { break }
        } else {
            $ready = $null
        }
        if ((Get-Date) -ge $deadline) { throw "No responsive Linkdrop window. Title '$($process.MainWindowTitle)'" }
    } while ($true)
    if (!$process.CloseMainWindow() -or !$process.WaitForExit(15000)) { throw 'Window did not close normally' }
    if ($process.ExitCode -ne 0) { throw "Exit code $($process.ExitCode)" }
    Write-Host "Passed Windows launch and shutdown for $Path"
} catch {
    $failure = $_.Exception.Message
    Start-Sleep -Seconds 2
    $events = Get-WinEvent -FilterHashtable @{LogName='Application';StartTime=$start;Id=1026,1000} -ErrorAction SilentlyContinue |
        Where-Object { $_.Message -match 'Linkdrop.exe' } | ForEach-Object { $_.Message }
    $details = (($events -join ' ') -replace '[\r\n]+',' ')
    Write-Host "::error::Linkdrop startup failed. $failure $($details.Substring(0,[Math]::Min(3000,$details.Length)))"
    throw
} finally {
    if (!$process.HasExited) { $process.Kill($true) }
    $process.Dispose()
}
