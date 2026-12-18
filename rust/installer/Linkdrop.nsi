; SPDX-License-Identifier: GPL-3.0-or-later
; Linkdrop Windows installer (NSIS 3, Modern UI 2).
;
; Build from the Rust workspace with scripts/package-windows.sh.
; Per-user preview with settings and shortcuts separate from WinForms.

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma
RequestExecutionLevel user

!ifndef VERSION
  !error "Pass -DVERSION=<Cargo package version>."
!endif
!ifndef STAGE
  !error "Pass -DSTAGE=<folder with Linkdrop.exe, README.txt, LICENSE, THIRD-PARTY-NOTICES.md>."
!endif
!ifndef OUTFILE
  !define OUTFILE "Linkdrop-${VERSION}-Windows-Setup.exe"
!endif

!define APP_NAME "Linkdrop"
; Beta 1 was called "Linkdrop Rust"; its shortcut name is cleaned up on upgrade.
!define LEGACY_SHORTCUT "Linkdrop Rust"
!define PUBLISHER "Divemost"
!define APP_URL "https://github.com/divemost/divemost-linkdrop"
; Key and install folder keep the beta 1 name so an existing install upgrades in
; place instead of leaving a second Apps & features entry.
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Linkdrop Rust"
!include "MUI2.nsh"
!include "FileFunc.nsh"

Name "${APP_NAME} ${VERSION}"
OutFile "${OUTFILE}"
BrandingText "${APP_NAME} ${VERSION} — Windows"
InstallDir "$LOCALAPPDATA\Programs\Linkdrop Rust"
InstallDirRegKey HKCU "${UNINSTALL_KEY}" "InstallLocation"

VIProductVersion "${FILEVERSION}"
VIAddVersionKey "ProductName" "${APP_NAME}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "${APP_NAME} ${VERSION} Setup"
VIAddVersionKey "CompanyName" "${PUBLISHER}"
VIAddVersionKey "LegalCopyright" "GPL-3.0-or-later"

; makensis compiles from this script's folder, so repo files are two levels up.
; Keep STAGE absolute (CI passes $PWD/stage).
!define MUI_ICON "../../Linkdrop.ico"
!define MUI_UNICON "../../Linkdrop.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "Linkdrop-wizard.bmp"
!define MUI_WELCOMEFINISHPAGE_BITMAP_STRETCH "FitControl"
!define MUI_ABORTWARNING
!define MUI_COMPONENTSPAGE_NODESC

!define MUI_WELCOMEPAGE_TEXT "This installs ${APP_NAME} ${VERSION} for your Windows account only. No administrator rights are needed.$\r$\n$\r$\nDownloads need yt-dlp, FFmpeg and FFprobe. Linkdrop checks for them at startup. Deno or Node.js is optional.$\r$\n$\r$\nThis beta is unsigned, so Windows SmartScreen may warn before it runs.$\r$\n$\r$\n$_CLICK"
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

; Remember only shortcuts created here. Preserve existing or replaced shortcuts.
!macro RemoveShortcut folder key
  ReadRegStr $0 HKCU "${UNINSTALL_KEY}" "${key}"
  ${If} $0 != ""
    ClearErrors
    GetFileTime "${folder}\${APP_NAME}.lnk" $1 $2
    ${IfNot} ${Errors}
    ${AndIf} $0 == "$1:$2"
      Delete "${folder}\${APP_NAME}.lnk"
    ${EndIf}
    ; Beta 1 shortcut: same rule, only deleted if its timestamp is the recorded one.
    ClearErrors
    GetFileTime "${folder}\${LEGACY_SHORTCUT}.lnk" $1 $2
    ${IfNot} ${Errors}
    ${AndIf} $0 == "$1:$2"
      Delete "${folder}\${LEGACY_SHORTCUT}.lnk"
    ${EndIf}
    DeleteRegValue HKCU "${UNINSTALL_KEY}" "${key}"
  ${EndIf}
!macroend

!macro AddShortcut folder key
  ${IfNot} ${FileExists} "${folder}\${APP_NAME}.lnk"
    ClearErrors
    CreateShortcut "${folder}\${APP_NAME}.lnk" "$INSTDIR\Linkdrop.exe" "" "$INSTDIR\Linkdrop.exe" 0
    ${IfNot} ${Errors}
      GetFileTime "${folder}\${APP_NAME}.lnk" $1 $2
      WriteRegStr HKCU "${UNINSTALL_KEY}" "${key}" "$1:$2"
    ${EndIf}
  ${EndIf}
!macroend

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

  ; Run once so Defender/SmartScreen scans the new exe now; $1 keeps a non-zero exit from failing the install.
  ExecWait '"$INSTDIR\Linkdrop.exe" --warm-up' $1
  ClearErrors

  ; Reconcile previous selections on reinstall, including newly unchecked ones.
  !insertmacro RemoveShortcut "$SMPROGRAMS" "StartMenuShortcut"
  !insertmacro RemoveShortcut "$DESKTOP" "DesktopShortcut"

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

Section "Start menu shortcut" SecStartMenu
  SetShellVarContext current
  !insertmacro AddShortcut "$SMPROGRAMS" "StartMenuShortcut"
SectionEnd

Section /o "Desktop shortcut" SecDesktop
  SetShellVarContext current
  !insertmacro AddShortcut "$DESKTOP" "DesktopShortcut"
SectionEnd

Section "un.${APP_NAME}" UnSecApp
  SectionIn RO
  SetShellVarContext current
  Call un.CheckNotRunning
  !insertmacro RemoveShortcut "$SMPROGRAMS" "StartMenuShortcut"
  !insertmacro RemoveShortcut "$DESKTOP" "DesktopShortcut"
  ; Known files only; RMDir without /r leaves any user-added "tools" folder.
  Delete "$INSTDIR\Linkdrop.exe"
  Delete "$INSTDIR\README.txt"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\THIRD-PARTY-NOTICES.md"
  Delete "$INSTDIR\Uninstall Linkdrop.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
SectionEnd

; Only remove named preferences. Never recurse through a user-owned directory.
Section /o "un.Settings and saved sign-in choice" UnSecData
  SetShellVarContext current
  ${If} $APPDATA != ""
    Delete "$APPDATA\Divemost\Linkdrop Rust\config\settings.json"
    Delete "$APPDATA\Divemost\Linkdrop Rust\config\settings.bak"
    RMDir "$APPDATA\Divemost\Linkdrop Rust\config"
  ${EndIf}
SectionEnd
