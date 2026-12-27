; Stream Any Desktop - NSIS Modern UI 2 Installer (x86_64)
; Build on Windows or Linux (with nsis installed):
;   makensis /DAPP_VERSION=0.1.2 /DSTAGING_DIR=..\dist\StreamAny-Windows-x86_64-v0.1.2 /DOUT_FILE=..\dist\StreamAny-Setup-x86_64-v0.1.2.exe stream-any.nsi

!include "MUI2.nsh"
!include "FileFunc.nsh"

!ifndef APP_VERSION
  !define APP_VERSION "0.1.2"
!endif
!ifndef STAGING_DIR
  !define STAGING_DIR "..\dist\StreamAny-Windows-x86_64-v${APP_VERSION}"
!endif
!ifndef OUT_FILE
  !define OUT_FILE "..\dist\StreamAny-Setup-x86_64-v${APP_VERSION}.exe"
!endif

!define APP_NAME "Stream Any"
!define APP_EXE "StreamAny.exe"
!define APP_PUBLISHER "Stream Any"
!define APP_URL "https://github.com/tmk69545-gif/stream-any"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\StreamAny"

Name "${APP_NAME} ${APP_VERSION}"
OutFile "${OUT_FILE}"
Unicode True
SetCompressor /SOLID lzma
InstallDir "$LOCALAPPDATA\Programs\StreamAny"
InstallDirRegKey HKCU "Software\StreamAny" "InstallDir"
RequestExecutionLevel user
BrandingText "${APP_NAME} Desktop v${APP_VERSION}"

!define MUI_ABORTWARNING
!define MUI_ICON "..\assets\icon-windows.ico"
!define MUI_UNICON "..\assets\icon-windows.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Launch ${APP_NAME}"
!define MUI_FINISHPAGE_LINK "Stream Any on GitHub (Releases & Requirements)"
!define MUI_FINISHPAGE_LINK_LOCATION "${APP_URL}/releases"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "..\..\LICENSE"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

Section "${APP_NAME} (Required)" SecCore
  SectionIn RO
  SetOutPath "$INSTDIR"

  File /r "${STAGING_DIR}\*.*"

  WriteRegStr HKCU "Software\StreamAny" "InstallDir" "$INSTDIR"
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  ; Add/Remove Programs registration (per-user, no UAC prompt required)
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "URLInfoAbout" "${APP_URL}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1

  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" "$0"
SectionEnd

Section "Start Menu Shortcut" SecStartMenu
  CreateDirectory "$SMPROGRAMS\${APP_NAME}"
  CreateShortCut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
  CreateShortCut "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk" "$INSTDIR\Uninstall.exe"
SectionEnd

Section "Desktop Shortcut" SecDesktop
  CreateShortCut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
SectionEnd

LangString DESC_SecCore ${LANG_ENGLISH} "Installs Stream Any Desktop with bundled OpenJDK 17 Runtime (jre), FFmpeg (ffmpeg.exe / ffprobe.exe), native Windows audio, and CloudStream plugin host (cs3-host-all.jar). No separate Java or FFmpeg install required."
LangString DESC_SecStartMenu ${LANG_ENGLISH} "Adds a Stream Any entry and uninstaller shortcut to the Start Menu."
LangString DESC_SecDesktop ${LANG_ENGLISH} "Places a Stream Any shortcut on your Desktop."

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecCore} $(DESC_SecCore)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecStartMenu} $(DESC_SecStartMenu)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} $(DESC_SecDesktop)
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  Delete "$DESKTOP\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk"
  RMDir "$SMPROGRAMS\${APP_NAME}"

  ; Remove installed files while preserving user settings in %APPDATA%\StreamAny
  RMDir /r "$INSTDIR"

  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegKey HKCU "Software\StreamAny"
SectionEnd
