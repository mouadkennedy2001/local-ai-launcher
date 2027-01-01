; Aster Agent — optional standalone NSIS installer script.
; The primary Windows build uses Tauri's built-in NSIS bundler:
;   cargo tauri build --bundles nsis
; This script is provided for anyone who wants to repackage target\release\aster-agent.exe
; with custom nsialogo/banner assets using makensis directly.
;
; Usage (from repo root, with makensis on PATH):
;   makensis /DAPPVERSION=0.1.0 packaging\windows\nsis\installer.nsi

Unicode true
SetCompressor /SOLID lzma

!ifndef APPVERSION
  !define APPVERSION "0.1.0"
!endif
!define APPNAME "Aster Agent"
!define PUBLISHER "Aster AI"
!define EXENAME "aster-agent.exe"
!define REGKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Aster Agent"

Name "${APPNAME} ${APPVERSION}"
OutFile "Aster-Agent-${APPVERSION}-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Aster Agent"
InstallDirRegKey HKCU "${REGKEY}" "InstallLocation"
RequestExecutionLevel user
ShowInstDetails show
ShowUninstDetails show

!include "MUI2.nsh"
!define MUI_ABORTWARNING
!define MUI_UNABORTWARNING
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Arabic"

Section "Install"
  SetOutPath "$INSTDIR"
  File /oname=${EXENAME} "..\..\..\target\release\${EXENAME}"
  WriteRegStr HKCU "${REGKEY}" "DisplayName" "${APPNAME}"
  WriteRegStr HKCU "${REGKEY}" "DisplayVersion" "${APPVERSION}"
  WriteRegStr HKCU "${REGKEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "${REGKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${REGKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${REGKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${REGKEY}" "NoRepair" 1
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  CreateDirectory "$SMPROGRAMS\Aster Agent"
  CreateShortcut "$SMPROGRAMS\Aster Agent\${APPNAME}.lnk" "$INSTDIR\${EXENAME}"
  CreateShortcut "$SMPROGRAMS\Aster Agent\Uninstall.lnk" "$INSTDIR\Uninstall.exe"
  CreateShortcut "$DESKTOP\${APPNAME}.lnk" "$INSTDIR\${EXENAME}"
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\${EXENAME}"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Aster Agent\${APPNAME}.lnk"
  Delete "$SMPROGRAMS\Aster Agent\Uninstall.lnk"
  RMDir "$SMPROGRAMS\Aster Agent"
  Delete "$DESKTOP\${APPNAME}.lnk"
  DeleteRegKey HKCU "${REGKEY}"
SectionEnd
