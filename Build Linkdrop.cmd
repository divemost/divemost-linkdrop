@echo off
setlocal
cd /d "%~dp0"
set "CSC=%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
if not exist "%CSC%" set "CSC=%WINDIR%\Microsoft.NET\Framework\v4.0.30319\csc.exe"
if not exist "%CSC%" (
  echo Windows .NET Framework 4.x C# compiler not found.
  echo Enable or repair .NET Framework 4.8 and try again.
  pause
  exit /b 1
)
"%CSC%" /nologo /codepage:65001 /target:winexe /optimize+ /out:Linkdrop.exe /win32icon:Linkdrop.ico /resource:Linkdrop.png,Linkdrop.logo.png /reference:System.dll /reference:System.Drawing.dll /reference:System.Windows.Forms.dll /reference:System.Security.dll Linkdrop.cs ToolWindow.cs CookieFile.cs BrowserProfiles.cs Theme.cs Controls.cs LogScroll.cs OperationSupport.cs
if errorlevel 1 (
  echo Build failed. See the compiler output above.
  pause
  exit /b 1
)
start "" "%~dp0Linkdrop.exe"
