$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$log = Join-Path $PSScriptRoot 'result.txt'
try {
    "Starting as $([Security.Principal.WindowsIdentity]::GetCurrent().Name)" | Set-Content $log
    $sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
    $env:USERPROFILE = (Get-ItemProperty "HKLM:\Software\Microsoft\Windows NT\CurrentVersion\ProfileList\$sid").ProfileImagePath
    $env:LOCALAPPDATA = "$env:USERPROFILE\AppData\Local"
    $env:APPDATA = "$env:USERPROFILE\AppData\Roaming"
    $env:USERNAME = 'LinkdropTest'
    $env:HOMEPATH = $env:USERPROFILE.Substring(2)
    $env:PATH = [Environment]::GetEnvironmentVariable('Path','Machine')
    $env:PSModulePath = "$PSHOME\Modules"
    "$env:USERPROFILE" | Add-Content $log
    $env:TEMP = "$env:LOCALAPPDATA\Temp"
    $env:TMP = $env:TEMP
    $null = New-Item -ItemType Directory -Force $env:TEMP
    foreach ($file in (Get-Item ./*.exe)) {
        $info = $file.VersionInfo
        if ($info.ProductVersion -ne '0.25.0-beta.2' -or $info.FileVersion -ne '0.25.0-beta.2' -or $info.FilePrivatePart -ne 4) {
            throw "Incorrect file version for $($file.Name) $($info.ProductVersion) $($info.FileVersion) $($info.FilePrivatePart)"
        }
    }
    'Testing warm-up' | Add-Content $log
    $appData = Join-Path ([Environment]::GetFolderPath('ApplicationData')) 'Divemost\Linkdrop Rust'
    $hadAppData = Test-Path $appData
    $warm = Start-Process -FilePath ./Linkdrop.exe -ArgumentList '--warm-up' -PassThru
    if (!$warm.WaitForExit(30000)) { $warm.Kill(); throw 'Warm-up did not exit within 30 s' }
    if ($warm.ExitCode -ne 0) { throw "Warm-up exited with $($warm.ExitCode)" }
    "Warm-up finished after $([int]($warm.ExitTime - $warm.StartTime).TotalMilliseconds) ms" | Add-Content $log
    if (Get-Process -Name Linkdrop -ErrorAction SilentlyContinue) { throw 'Warm-up left Linkdrop running' }
    if (!$hadAppData -and (Test-Path $appData)) { throw 'Warm-up created the settings folder' }
    'Testing portable' | Add-Content $log
    ./Start-WindowsPreview.ps1 -Path ./Linkdrop.exe 6>> $log
    'Testing setup' | Add-Content $log
    $installer = Start-Process -FilePath (Get-Item ./*Setup.exe).FullName -ArgumentList '/S' -Wait -PassThru
    if ($installer.ExitCode -ne 0) { throw "Setup failed $($installer.ExitCode)" }
    $exe = "$env:LOCALAPPDATA\Programs\Linkdrop Rust\Linkdrop.exe"
    if ((Get-FileHash $exe).Hash -ne (Get-FileHash Linkdrop.exe).Hash) { throw 'Unexpected installed file' }
    $shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'Linkdrop.lnk'
    if (!(Test-Path $shortcut)) { throw "No Start menu shortcut at $shortcut" }
    if ((New-Object -ComObject WScript.Shell).CreateShortcut($shortcut).TargetPath -ne $exe) { throw 'Wrong shortcut target' }
    if (Test-Path (Join-Path ([Environment]::GetFolderPath('DesktopDirectory', 'DoNotVerify')) 'Linkdrop.lnk')) { throw 'Unrequested desktop link' }
    'Testing installed Linkdrop' | Add-Content $log
    ./Start-WindowsPreview.ps1 -Path $exe 6>> $log
    $uninstall = Start-Process -FilePath "$env:LOCALAPPDATA\Programs\Linkdrop Rust\Uninstall Linkdrop.exe" -ArgumentList '/S' -Wait -PassThru
    if ($uninstall.ExitCode -ne 0 -or (Test-Path $exe) -or (Test-Path $shortcut)) { throw 'Uninstall failed' }
    'PASS' | Add-Content $log
} catch {
    $_.Exception.Message | Add-Content $log
    $_.ScriptStackTrace | Add-Content $log
    exit 1
}
