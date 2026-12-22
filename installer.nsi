; Per-user installer.
;   cargo build --release && makensis installer.nsi
; Built for another target? Pass its exe: makensis -DEXE=path/to/wallpaper-vault.exe installer.nsi

Unicode true
!define NAME "Wallpaper Vault"
!define VERSION "2.0.0"
!define BIN "wallpaper-vault.exe"
!define UNINST "Software\Microsoft\Windows\CurrentVersion\Uninstall\WallpaperVault"
!ifndef EXE
  !define EXE "target/release/${BIN}"
!endif

!include MUI2.nsh

Name "${NAME}"
OutFile "dist/Wallpaper-Vault-Setup-${VERSION}.exe"
InstallDir "$LOCALAPPDATA\Programs\${NAME}"
InstallDirRegKey HKCU "${UNINST}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ManifestDPIAware true

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${NAME}"
VIAddVersionKey "FileDescription" "${NAME} setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Merqace, MIT License"

!define MUI_ICON "assets/icon.ico"
!define MUI_UNICON "assets/icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${BIN}"
!define MUI_UNCONFIRMPAGE_TEXT_TOP "Your wallpapers and folders are kept in $APPDATA\wallpaper-vault. Delete that folder yourself if you no longer want them."
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; The app may sit in the tray without a window, so look for its mutex.
!macro WAIT_FOR_EXIT
  retry:
  System::Call 'kernel32::OpenMutexW(i 0x100000, i 0, w "WallpaperVault.SingleInstance") p .r0'
  ${If} $0 P<> 0
    System::Call 'kernel32::CloseHandle(p r0)'
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "${NAME} is running. Quit it from its tray icon or close its window, then try again." /SD IDCANCEL IDRETRY retry
    SetErrorLevel 2
    Quit
  ${EndIf}
!macroend

Function .onInit
  !insertmacro WAIT_FOR_EXIT
FunctionEnd
Function un.onInit
  !insertmacro WAIT_FOR_EXIT
FunctionEnd

Section "${NAME}" main
  SectionIn RO
  SetOutPath "$INSTDIR"
  File "/oname=${BIN}" "${EXE}"
  File "LICENSE"
  File "assets/FONT-LICENSES.txt"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${NAME}.lnk" "$INSTDIR\${BIN}"

  WriteRegStr HKCU "${UNINST}" "DisplayName" "${NAME}"
  WriteRegStr HKCU "${UNINST}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST}" "DisplayIcon" "$INSTDIR\${BIN}"
  WriteRegStr HKCU "${UNINST}" "Publisher" "Merqace"
  WriteRegStr HKCU "${UNINST}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNINST}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINST}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST}" "NoRepair" 1
  SectionGetSize ${main} $0
  WriteRegDWORD HKCU "${UNINST}" "EstimatedSize" $0
SectionEnd

Section "Desktop shortcut"
  CreateShortcut "$DESKTOP\${NAME}.lnk" "$INSTDIR\${BIN}"
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\${BIN}"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\FONT-LICENSES.txt"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${NAME}.lnk"
  Delete "$DESKTOP\${NAME}.lnk"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${NAME}"
  DeleteRegKey HKCU "${UNINST}"
SectionEnd
