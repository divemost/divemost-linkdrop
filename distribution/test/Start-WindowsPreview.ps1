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
    [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr hwnd, uint cmd);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr wp, IntPtr lp);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string name);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern bool GetCursorPos(out Point point);
    [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(Point point);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags,uint x,uint y,uint buttons,IntPtr extra);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hwnd,IntPtr order,int x,int y,int width,int height,uint flags);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr hwnd, System.Text.StringBuilder cls, int size);
    [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr hwnd, int attr, out Rect rect, int size);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out Rect rect);
}
'@
}
function Test-WindowIcons([IntPtr] $Window) {
    # WM_GETICON should return both sizes as soon as the window is visible.
    foreach ($kind in 0,1) {
        $icon = [LinkdropWindowTest]::SendMessage($Window, 0x7f, $kind, 0)
        if ($icon -eq 0) { throw "Missing window icon $kind" }
        $bitmap = [System.Drawing.Icon]::FromHandle($icon).ToBitmap()
        try {
            # Check for the mint logo, so a generic application icon cannot pass.
            $found = $false
            for ($x = 0; $x -lt $bitmap.Width -and !$found; $x++) {
                for ($y = 0; $y -lt $bitmap.Height; $y++) {
                    $c = $bitmap.GetPixel($x,$y)
                    if ($c.A -gt 200 -and $c.G -gt 160 -and $c.B -gt 140 -and $c.G -gt ($c.R + 70)) {
                        $found = $true
                        break
                    }
                }
            }
            if (!$found) { throw "Unexpected artwork for window icon $kind" }
        } finally { $bitmap.Dispose() }
    }
}
function Test-Settings([IntPtr] $Window) {
    $scale = [LinkdropWindowTest]::GetDpiForWindow($Window) / 96.0
    $work = [System.Windows.Forms.Screen]::FromHandle($Window).WorkingArea
    $rect = [LinkdropWindowTest+Rect]::new()
    if (![LinkdropWindowTest]::GetClientRect($Window,[ref]$rect)) { throw 'No client bounds' }
    # Send one complete click through the normal event queue. A pause between
    # mouse events can let the runner deliver a spurious mouse-leave event.
    $width = $rect.Right
    $height = $rect.Bottom
    # Beta 2 opens the main window at its minimum height: 500 logical pixels.
    if ([Math]::Abs($height - 500 * $scale) -gt 1) {
        throw "Expected the main window to open 500 px tall at scale $scale, got $height"
    }
    $dialog = [IntPtr]::Zero
    # The hosted runner can cover the upper-left of the initial client area.
    $null = [LinkdropWindowTest]::ShowWindowAsync($Window,9)
    Start-Sleep -Milliseconds 400
    $placed = [LinkdropWindowTest]::SetWindowPos($Window,-1, [int](($work.Width-$width)/2),[int](($work.Height-$height)/2),0,0,0x41)
    $null = [LinkdropWindowTest]::SetForegroundWindow($Window)
    Start-Sleep -Milliseconds 500
    $pos = [LinkdropWindowTest+Point]::new()
    $cursor = [LinkdropWindowTest+Point]::new()
    $pos.X = $width - [int](161 * $scale)
    $pos.Y = [int](22 * $scale)
    $coords = ($pos.Y -shl 16) -bor $pos.X
    if (![LinkdropWindowTest]::ClientToScreen($Window,[ref]$pos)) { throw 'No screen position' }
    $hit = [LinkdropWindowTest]::SendMessage($Window,0x84,0,(($pos.Y -shl 16) -bor ($pos.X -band 65535)))
    foreach ($method in 'cursor','messages','queued') {
        if ([LinkdropWindowTest]::IsWindowEnabled($Window)) {
            $moved = [LinkdropWindowTest]::SetCursorPos($pos.X,$pos.Y)
            Start-Sleep -Milliseconds 250
            $null = [LinkdropWindowTest]::GetCursorPos([ref]$cursor)
            $target = [LinkdropWindowTest]::WindowFromPoint($cursor)
            $cls = [System.Text.StringBuilder]::new(128)
            $null = [LinkdropWindowTest]::GetClassName($target,$cls,128)
            [uint32]$ownerPid = 0
            $null = [LinkdropWindowTest]::GetWindowThreadProcessId($target,[ref]$ownerPid)
            $other = Get-Process -Id $ownerPid -ErrorAction SilentlyContinue
            Write-Host "Placement $placed, iconic $([LinkdropWindowTest]::IsIconic($Window)), pointer owner $($other.ProcessName) class $cls"
            Write-Host "Gear $($pos.X) $($pos.Y) hit $hit, move $moved to $($cursor.X) $($cursor.Y), target $target expected $Window"
            if ($method -eq 'cursor' -and $target -eq $Window -and $cursor.X -eq $pos.X -and $cursor.Y -eq $pos.Y) {
                [LinkdropWindowTest]::mouse_event(2,0,0,0,0)
                Start-Sleep -Milliseconds 100
                [LinkdropWindowTest]::mouse_event(4,0,0,0,0)
            } elseif ($method -eq 'messages') {
                foreach ($msg in 0x200,0x201,0x202) {
                    $null = [LinkdropWindowTest]::SendMessage($Window,$msg,[int]($msg -eq 0x201),$coords)
                    Start-Sleep -Milliseconds 100
                }
            } else {
                foreach ($msg in 0x200,0x201,0x200,0x202) {
                    if (![LinkdropWindowTest]::PostMessage($Window,$msg,[int]($msg -eq 0x201),$coords)) { throw 'Input message failed' }
                }
            }
        }
        for ($i = 0; $i -lt 25; $i++) {
            $dialog = [LinkdropWindowTest]::FindWindow($null, 'Linkdrop — Settings')
            if ($dialog -eq 0) { $dialog = [LinkdropWindowTest]::GetWindow($Window,6) }
            if ($dialog -ne $Window -and [LinkdropWindowTest]::IsWindowVisible($dialog)) { break }
            Start-Sleep -Milliseconds 100
        }
        if ($dialog -ne $Window -and [LinkdropWindowTest]::IsWindowVisible($dialog)) { break }
    }
    if ($dialog -eq $Window -or ![LinkdropWindowTest]::GetWindowRect($dialog,[ref]$rect)) {
        throw "Settings did not open, main ${width}x${height} scale $scale, work $work, enabled $([LinkdropWindowTest]::IsWindowEnabled($Window))"
    }
    if ([LinkdropWindowTest]::GetWindow($dialog,4) -ne $Window) { throw 'Unexpected owner' }
    Write-Host "Verified Settings for ${width}x${height} main window at scale $scale"
    $margin = [int](12 * $scale)
    $width = [Math]::Min([int](860 * $scale), $work.Width - 2 * $margin)
    $height = [Math]::Min([int](832 * $scale), $work.Height - 2 * $margin)
    if ($rect.Right - $rect.Left -ne $width -or $rect.Bottom - $rect.Top -ne $height -or
        $rect.Left -lt $work.Left -or $rect.Top -lt $work.Top -or
        $rect.Right -gt $work.Right -or $rect.Bottom -gt $work.Bottom) {
        throw "Expected Settings ${width}x${height} inside $work, got $($rect.Left),$($rect.Top),$($rect.Right),$($rect.Bottom)"
    }
    $null = [LinkdropWindowTest]::SendMessage($dialog,0x10,0,0) # WM_CLOSE
    for ($i = 0; $i -lt 50; $i++) {
        if ([LinkdropWindowTest]::IsWindowEnabled($Window)) { return }
        Start-Sleep -Milliseconds 100
    }
    throw 'Settings did not return control to the main window'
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
        Start-Sleep -Milliseconds 50
        $process.Refresh()
        if ($process.HasExited) { throw "Early exit ($($process.ExitCode))" }
        if ($process.MainWindowHandle -ne 0 -and $process.MainWindowTitle -eq 'Linkdrop 0.25.0-beta.2' -and $process.Responding) {
            if (!$ready) {
                $ready = Get-Date
                Write-Host "First responsive window after $([int](($ready - $start).TotalMilliseconds)) ms"
                Test-WindowIcons $process.MainWindowHandle
            }
            if (((Get-Date) - $ready).TotalSeconds -ge 3) { break }
        } else {
            $ready = $null
        }
        if ((Get-Date) -ge $deadline) { throw "No responsive Linkdrop window. Title '$($process.MainWindowTitle)'" }
    } while ($true)
    Test-Settings $process.MainWindowHandle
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
