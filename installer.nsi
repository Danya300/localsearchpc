Unicode true

!include "MUI2.nsh"

!define APP_NAME "LocalSearchPC"
!define APP_EXE "LocalSearchPC.exe"
!define APP_VERSION "1.0.0"
!define APP_PUBLISHER "LocalSearchPC contributors"
!define APP_ID "app.localsearchpc.windows"

Name "${APP_NAME}"
OutFile "dist\LocalSearchPC-Setup-${APP_VERSION}.exe"
InstallDir "$LOCALAPPDATA\Programs\LocalSearchPC"
InstallDirRegKey HKCU "Software\localsearchpc" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID zlib

VIProductVersion "1.0.0.0"
VIAddVersionKey "ProductName" "${APP_NAME}"
VIAddVersionKey "FileDescription" "${APP_NAME} — local search for your PC"
VIAddVersionKey "FileVersion" "${APP_VERSION}"
VIAddVersionKey "ProductVersion" "${APP_VERSION}"
VIAddVersionKey "CompanyName" "${APP_PUBLISHER}"
VIAddVersionKey "LegalCopyright" "LocalSearchPC contributors"

!define MUI_ICON ".nsh\out\LocalSearchPC\nsh\icon.ico"
!define MUI_UNICON ".nsh\out\LocalSearchPC\nsh\icon.ico"
!define MUI_ABORTWARNING

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "Russian"
!insertmacro MUI_LANGUAGE "English"

Section "LocalSearchPC" SecMain
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  File /r ".nsh\out\LocalSearchPC\*"

  WriteUninstaller "$INSTDIR\Uninstall.exe"

  CreateDirectory "$SMPROGRAMS\LocalSearchPC"
  CreateShortcut "$SMPROGRAMS\LocalSearchPC\LocalSearchPC.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\nsh\icon.ico" 0
  CreateShortcut "$DESKTOP\LocalSearchPC.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\nsh\icon.ico" 0

  WriteRegStr HKCU "Software\localsearchpc" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\LocalSearchPC" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\LocalSearchPC" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\LocalSearchPC" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\LocalSearchPC" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\LocalSearchPC" "DisplayIcon" "$INSTDIR\nsh\icon.ico"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\LocalSearchPC" "UninstallString" "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\LocalSearchPC" "QuietUninstallString" "$INSTDIR\Uninstall.exe /S"
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\LocalSearchPC" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\LocalSearchPC" "NoRepair" 1
SectionEnd

Section "Uninstall"
  SetShellVarContext current
  Delete "$DESKTOP\LocalSearchPC.lnk"
  RMDir /r "$SMPROGRAMS\LocalSearchPC"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\LocalSearchPC"
  DeleteRegKey HKCU "Software\localsearchpc"
  RMDir /r "$INSTDIR"
SectionEnd
