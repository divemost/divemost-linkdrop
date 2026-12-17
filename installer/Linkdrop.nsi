; SPDX-License-Identifier: GPL-3.0-or-later
; Linkdrop Windows installer (NSIS 3, Modern UI 2).
;
; Build:  makensis -DVERSION=0.24.1 -DSTAGE=<absolute folder> -DOUTFILE=<setup.exe> installer/Linkdrop.nsi
; STAGE must hold exactly the files shipped in the release ZIP:
;   Linkdrop.exe, README.txt, LICENSE, THIRD-PARTY-NOTICES.md
;
; Per-user install without elevation, matching the app's own per-user model
; (WinGet current-user scope, %LOCALAPPDATA%\Linkdrop, HKCU settings).
; The uninstaller removes only the files it installed, so a portable "tools"
; folder next to Linkdrop.exe is never deleted.

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma
RequestExecutionLevel user

!ifndef VERSION
  !error "Pass -DVERSION=x.y.z (the contents of VERSION)."
!endif
!ifndef STAGE
  !error "Pass -DSTAGE=<folder with Linkdrop.exe, README.txt, LICENSE, THIRD-PARTY-NOTICES.md>."
!endif
!ifndef OUTFILE
  !define OUTFILE "Linkdrop-${VERSION}-Windows-Setup.exe"
!endif

!define APP_NAME "Linkdrop"
!define PUBLISHER "Divemost"
!define APP_URL "https://github.com/divemost/divemost-linkdrop"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Linkdrop"
; Owned by the app itself; removed only when the user opts in during uninstall.
!define DATA_KEY "Software\Linkdrop"

!include "MUI2.nsh"
!include "FileFunc.nsh"

Name "${APP_NAME} ${VERSION}"
OutFile "${OUTFILE}"
BrandingText "${APP_NAME} ${VERSION} — Windows preview"
; Not $LOCALAPPDATA\Linkdrop: that folder is the app's data, which the
; uninstaller may be asked to delete.
InstallDir "$LOCALAPPDATA\Programs\Linkdrop"
InstallDirRegKey HKCU "${UNINSTALL_KEY}" "InstallLocation"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP_NAME}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "${APP_NAME} ${VERSION} Setup"
VIAddVersionKey "CompanyName" "${PUBLISHER}"
VIAddVersionKey "LegalCopyright" "GPL-3.0-or-later"

; makensis compiles from this script's folder, so repo files are one level up.
; Keep STAGE absolute (CI passes $PWD/stage).
!define MUI_ICON "../Linkdrop.ico"
!define MUI_UNICON "../Linkdrop.ico"
!define MUI_ABORTWARNING
!define MUI_COMPONENTSPAGE_NODESC

!define MUI_WELCOMEPAGE_TEXT "This installs ${APP_NAME} ${VERSION} for your Windows account only. No administrator rights are needed.$\r$\n$\r$\nyt-dlp, FFmpeg and Deno are not included. ${APP_NAME} checks for them on first start and can install them through WinGet.$\r$\n$\r$\nThis preview is not code-signed, so Windows SmartScreen may warn before it runs.$\r$\n$\r$\n$_CLICK"
!insertmacro MUI_PAGE_WELCOME
; GPL is a licence grant, not an agreement the user must accept.
!define MUI_LICENSEPAGE_TEXT_TOP "${APP_NAME} is free software under the GNU General Public License v3 or later."
!define MUI_LICENSEPAGE_TEXT_BOTTOM "You don't have to accept this licence to use ${APP_NAME}. It sets out your rights to copy, change and share it."
!define MUI_LICENSEPAGE_BUTTON "$(^NextBtn)"
!insertmacro MUI_PAGE_LICENSE "${STAGE}/LICENSE"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\Linkdrop.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Start ${APP_NAME}"
!define MUI_FINISHPAGE_SHOWREADME "$INSTDIR\README.txt"
!define MUI_FINISHPAGE_SHOWREADME_TEXT "Show README"
!define MUI_FINISHPAGE_SHOWREADME_NOTCHECKED
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_COMPONENTS
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

; A running Linkdrop.exe cannot be opened for writing. Ask the user to close it
; rather than failing halfway through copying files.
!macro DEFINE_CHECK_NOT_RUNNING UN
Function ${UN}CheckNotRunning
  IfFileExists "$INSTDIR\Linkdrop.exe" 0 done
  retry:
    ClearErrors
    FileOpen $0 "$INSTDIR\Linkdrop.exe" a
    IfErrors locked
    FileClose $0
    Goto done
  locked:
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "${APP_NAME} is running. Close it, then choose Retry." /SD IDCANCEL IDRETRY retry
    SetErrorLevel 2
    Abort "${APP_NAME} is still running."
  done:
FunctionEnd
!macroend
!insertmacro DEFINE_CHECK_NOT_RUNNING ""
!insertmacro DEFINE_CHECK_NOT_RUNNING "un."

Section "${APP_NAME}" SecApp
  SectionIn RO
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  Call CheckNotRunning
  File "${STAGE}/Linkdrop.exe"
  File "${STAGE}/README.txt"
  File "${STAGE}/LICENSE"
  File "${STAGE}/THIRD-PARTY-NOTICES.md"
  WriteUninstaller "$INSTDIR\Uninstall Linkdrop.exe"

  CreateShortcut "$SMPROGRAMS\${APP_NAME}.lnk" "$INSTDIR\Linkdrop.exe" "" "$INSTDIR\Linkdrop.exe" 0

  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "URLInfoAbout" "${APP_URL}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\Linkdrop.exe,0"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall Linkdrop.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall Linkdrop.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" "$0"
SectionEnd

Section /o "Desktop shortcut" SecDesktop
  SetShellVarContext current
  CreateShortcut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\Linkdrop.exe" "" "$INSTDIR\Linkdrop.exe" 0
SectionEnd

Section "un.${APP_NAME}" UnSecApp
  SectionIn RO
  SetShellVarContext current
  Call un.CheckNotRunning
  Delete "$SMPROGRAMS\${APP_NAME}.lnk"
  Delete "$DESKTOP\${APP_NAME}.lnk"
  ; Known files only; RMDir without /r leaves any user-added "tools" folder.
  Delete "$INSTDIR\Linkdrop.exe"
  Delete "$INSTDIR\README.txt"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\THIRD-PARTY-NOTICES.md"
  Delete "$INSTDIR\Uninstall Linkdrop.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
SectionEnd

; Off by default: keeps appearance, saved sign-in choice and the first-run marker
; for a later reinstall. Cookie values are never stored by the app; this removes
; only its settings and any leftover temporary session folders.
Section /o "un.Settings and saved sign-in choice" UnSecData
  SetShellVarContext current
  StrCmp "$LOCALAPPDATA" "" skipdata
  RMDir /r "$LOCALAPPDATA\Linkdrop"
  skipdata:
  DeleteRegKey HKCU "${DATA_KEY}"
SectionEnd
