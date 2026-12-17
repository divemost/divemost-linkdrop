# SPDX-License-Identifier: GPL-3.0-or-later
# Exercise the real entry point, including the process lock and native window.
param([Parameter(Mandatory)][string]$Path)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
if (-not ('LinkdropWindowTest' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class LinkdropWindowTest {
    [StructLayout(LayoutKind.Sequential)]
    public struct Rect { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr hwnd, int command);
    [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr hwnd);
    [StructLayout(LayoutKind.Sequential)]
    public struct Point { public int X, Y; }
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr hwnd, ref Point point);
    [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr hwnd, uint msg, IntPtr wp, IntPtr lp);
    [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr hwnd, int attr, out Rect rect, int size);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out Rect rect);
}
'@
}
function Test-WindowState([IntPtr] $Window, [bool] $Maximized) {
    $work = [System.Windows.Forms.Screen]::FromHandle($Window).WorkingArea
    $command = if ($Maximized) { 3 } else { 9 } # SW_MAXIMIZE / SW_RESTORE
    $null = [LinkdropWindowTest]::ShowWindowAsync($Window, $command)
    $rect = [LinkdropWindowTest+Rect]::new()
    $origin = [LinkdropWindowTest+Point]::new()
    $client = [LinkdropWindowTest+Rect]::new()
    $frame = [LinkdropWindowTest+Rect]::new()
    for ($i = 0; $i -lt 50; $i++) {
        Start-Sleep -Milliseconds 100
        if ([LinkdropWindowTest]::IsZoomed($Window) -ne $Maximized) { continue }
        if (![LinkdropWindowTest]::GetWindowRect($Window, [ref]$rect)) { continue }
        # GetWindowRect includes invisible resize handles. Measure what is painted.
        $origin.X = $origin.Y = 0
        if (![LinkdropWindowTest]::GetClientRect($Window,[ref]$client)) { continue }
        if (![LinkdropWindowTest]::ClientToScreen($Window,[ref]$origin)) { continue }
        $hr = [LinkdropWindowTest]::DwmGetWindowAttribute($Window,9,[ref]$frame,16)
        $coords = (($origin.Y + 20) -shl 16) -bor (($origin.X + 100) -band 65535)
        $hit = [LinkdropWindowTest]::SendMessage($Window,0x84,0,$coords).ToInt32()
        if ($hit -ne 2) { continue } # HTCAPTION on the integrated title row
        if (!$Maximized) {
            if ($client.Right -lt $work.Width -and $client.Bottom -lt $work.Height) { return }
            continue
        }
        if ($origin.X -eq $work.Left -and $origin.Y -eq $work.Top -and
            $client.Right -eq $work.Width -and $client.Bottom -eq $work.Height -and
            ($hr -ne 0 -or ($frame.Left -eq $work.Left -and $frame.Top -eq $work.Top -and
            $frame.Right -eq $work.Right -and $frame.Bottom -eq $work.Bottom))) { return }
    }
    throw "Maximized=$Maximized work $work outer $($rect.Left),$($rect.Top),$($rect.Right),$($rect.Bottom) client $($origin.X),$($origin.Y) size $($client.Right),$($client.Bottom) DWM $hr $($frame.Left),$($frame.Top),$($frame.Right),$($frame.Bottom) hit $hit"
}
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
    Test-WindowState $process.MainWindowHandle $true
    Test-WindowState $process.MainWindowHandle $false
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
