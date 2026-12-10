@echo off
setlocal
cd /d "%~dp0"
set "CSC=%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
if not exist "%CSC%" set "CSC=%WINDIR%\Microsoft.NET\Framework\v4.0.30319\csc.exe"
if not exist "%CSC%" (echo .NET Framework compiler not found. & pause & exit /b 1)
"%CSC%" /nologo /codepage:65001 /target:exe /main:RegressionTests /out:Linkdrop.Tests.exe /reference:System.dll /reference:System.Core.dll /reference:System.Drawing.dll /reference:System.Windows.Forms.dll /reference:System.Security.dll Linkdrop.cs ToolWindow.cs CookieFile.cs BrowserProfiles.cs Theme.cs Controls.cs LogScroll.cs OperationSupport.cs RegressionTests.cs
if errorlevel 1 (pause & exit /b 1)
Linkdrop.Tests.exe
set "RESULT=%ERRORLEVEL%"
del Linkdrop.Tests.exe
pause
exit /b %RESULT%
