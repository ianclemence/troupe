; troupe installer, for the native window (troupe-app) and the command line (troupe).
;
; Per-user install: no administrator prompt, everything under
; %LOCALAPPDATA%\Programs\troupe, shortcuts and an uninstall entry in HKCU.
;
; Built by the release workflow (or scripts\release-windows.ps1), which passes
; VERSION, SOURCE, DESKTOP and OUTFILE on the makensis command line.

Unicode true
!include "MUI2.nsh"
!include "LogicLib.nsh"

!ifndef VERSION
  !define VERSION "0.1.0"
!endif
!ifndef SOURCE
  !define SOURCE "target\release\troupe.exe"
!endif
!ifndef DESKTOP
  !define DESKTOP "target\release\troupe-app.exe"
!endif
!ifndef ROOT
  !define ROOT ".."
!endif
!ifndef OUTFILE
  !define OUTFILE "dist\troupe-setup.exe"
!endif

!define APPNAME "troupe"
!define UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\troupe"

Name "${APPNAME} ${VERSION}"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\troupe"
InstallDirRegKey HKCU "Software\troupe" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ShowInstDetails nevershow
ShowUninstDetails nevershow

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "troupe"
VIAddVersionKey "FileDescription" "troupe installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "MIT"

!define MUI_ICON "${ROOT}\crates\troupe-app\icons\icon.ico"
!define MUI_UNICON "${ROOT}\crates\troupe-app\icons\icon.ico"
!define MUI_ABORTWARNING
BrandingText "troupe ${VERSION}"

!define MUI_WELCOMEPAGE_TITLE "Welcome to troupe"
!define MUI_WELCOMEPAGE_TEXT "Your AI production studio: personas, media, hooks, projects, the character-agnostic mini studio and a source-verified browser agent, behind one approved capability registry.$\r$\n$\r$\nThis takes a minute. It installs for you alone, so no administrator password is needed, and it adds troupe to your PATH and the Start menu.$\r$\n$\r$\nGeneration needs an OpenRouter API key (OPENROUTER_API_KEY); ffmpeg on PATH is optional for rendering. The studio works without either."
!insertmacro MUI_PAGE_WELCOME

!define MUI_DIRECTORYPAGE_TEXT_TOP "Choose the folder to install troupe in. Click Browse to pick another one, then click Install.$\r$\n$\r$\nYour data lives in %LOCALAPPDATA%\troupe whichever folder you choose, so it survives an upgrade or a reinstall."
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE DirLeave
!insertmacro MUI_PAGE_DIRECTORY

!insertmacro MUI_PAGE_INSTFILES

!define MUI_FINISHPAGE_TITLE "troupe is ready"
!define MUI_FINISHPAGE_RUN "$INSTDIR\troupe-app.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Open troupe now"
!define MUI_FINISHPAGE_TEXT "troupe is installed.$\r$\n$\r$\nOpen it from the Start menu, the desktop, or run troupe in a new terminal (troupe doctor checks the keys and ffmpeg).$\r$\n$\r$\nThe first start seeds the example character packs and scripts into %LOCALAPPDATA%\troupe."
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

Function DirLeave
  StrLen $1 "$PROGRAMFILES"
  StrCpy $2 "$INSTDIR" $1
  StrCmp $2 "$PROGRAMFILES" protected 0
  StrLen $1 "$PROGRAMFILES64"
  StrCpy $2 "$INSTDIR" $1
  StrCmp $2 "$PROGRAMFILES64" protected 0
  StrLen $1 "$WINDIR"
  StrCpy $2 "$INSTDIR" $1
  StrCmp $2 "$WINDIR" protected done
  protected:
    MessageBox MB_OK|MB_ICONEXCLAMATION "troupe installs for your user without an administrator password, so it cannot write to $INSTDIR.$\r$\n$\r$\nChoose a folder you own, such as the default under %LOCALAPPDATA%\Programs."
    Abort
  done:
FunctionEnd

Function .onInit
  IfFileExists "$INSTDIR\troupe.exe" 0 done
    nsExec::ExecToLog 'taskkill /F /IM troupe.exe'
    nsExec::ExecToLog 'taskkill /F /IM troupe-app.exe'
    Sleep 800
  done:
FunctionEnd

Section "troupe (required)" SecMain
  SectionIn RO
  SetOutPath "$INSTDIR"
  File "${SOURCE}"
  File "${DESKTOP}"
  File /oname=troupe.ico "${ROOT}\crates\troupe-app\icons\icon.ico"
  File "${ROOT}\LICENSE"
  File "${ROOT}\README.md"

  WriteUninstaller "$INSTDIR\uninstall.exe"

  ; PATH helpers, so `troupe` works in a new terminal.
  FileOpen $9 "$INSTDIR\add-to-path.ps1" w
  FileWrite $9 '$$dir = Split-Path -Parent $$MyInvocation.MyCommand.Path$\r$\n'
  FileWrite $9 '$$p = [Environment]::GetEnvironmentVariable("Path", "User")$\r$\n'
  FileWrite $9 '$$parts = @($$p -split ";" | Where-Object { $$_ -ne "" })$\r$\n'
  FileWrite $9 'if ($$parts -notcontains $$dir) { [Environment]::SetEnvironmentVariable("Path", ((@($$parts) + $$dir) -join ";"), "User") }$\r$\n'
  FileClose $9

  FileOpen $9 "$INSTDIR\remove-from-path.ps1" w
  FileWrite $9 '$$dir = Split-Path -Parent $$MyInvocation.MyCommand.Path$\r$\n'
  FileWrite $9 '$$p = [Environment]::GetEnvironmentVariable("Path", "User")$\r$\n'
  FileWrite $9 '$$parts = @($$p -split ";" | Where-Object { $$_ -ne "" -and $$_ -ne $$dir })$\r$\n'
  FileWrite $9 '[Environment]::SetEnvironmentVariable("Path", ($$parts -join ";"), "User")$\r$\n'
  FileClose $9

  nsExec::ExecToLog 'powershell -NoProfile -ExecutionPolicy Bypass -File "$INSTDIR\add-to-path.ps1"'

  CreateDirectory "$SMPROGRAMS\troupe"
  CreateShortcut "$SMPROGRAMS\troupe\troupe.lnk" "$INSTDIR\troupe-app.exe" "" "$INSTDIR\troupe.ico" 0
  CreateShortcut "$SMPROGRAMS\troupe\troupe terminal.lnk" "$SYSDIR\cmd.exe" '/k ""$INSTDIR\troupe.exe" doctor"' "$INSTDIR\troupe.exe" 0
  CreateShortcut "$SMPROGRAMS\troupe\troupe web.lnk" "$SYSDIR\cmd.exe" '/k ""$INSTDIR\troupe.exe" web"' "$INSTDIR\troupe.exe" 0
  CreateShortcut "$SMPROGRAMS\troupe\Uninstall troupe.lnk" "$INSTDIR\uninstall.exe" "" "$INSTDIR\uninstall.exe" 0

  WriteRegStr HKCU "Software\troupe" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayName" "troupe"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTKEY}" "Publisher" "ianclemence"
  WriteRegStr HKCU "${UNINSTKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayIcon" "$INSTDIR\troupe.ico"
  WriteRegStr HKCU "${UNINSTKEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoRepair" 0
  WriteRegDWORD HKCU "${UNINSTKEY}" "EstimatedSize" 40000
SectionEnd

Section "Desktop shortcut" SecDesktop
  CreateShortcut "$DESKTOP\troupe.lnk" "$INSTDIR\troupe-app.exe" "" "$INSTDIR\troupe.ico" 0
SectionEnd

Section "Uninstall"
  nsExec::ExecToLog 'taskkill /F /IM troupe.exe'
  nsExec::ExecToLog 'taskkill /F /IM troupe-app.exe'
  Sleep 500

  nsExec::ExecToLog 'powershell -NoProfile -ExecutionPolicy Bypass -File "$INSTDIR\remove-from-path.ps1"'

  Delete "$SMPROGRAMS\troupe\troupe.lnk"
  Delete "$SMPROGRAMS\troupe\troupe terminal.lnk"
  Delete "$SMPROGRAMS\troupe\troupe web.lnk"
  Delete "$SMPROGRAMS\troupe\Uninstall troupe.lnk"
  RMDir "$SMPROGRAMS\troupe"
  Delete "$DESKTOP\troupe.lnk"

  Delete "$INSTDIR\troupe.exe"
  Delete "$INSTDIR\troupe-app.exe"
  Delete "$INSTDIR\troupe.ico"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\add-to-path.ps1"
  Delete "$INSTDIR\remove-from-path.ps1"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"

  DeleteRegKey HKCU "${UNINSTKEY}"
  DeleteRegKey HKCU "Software\troupe"

  ; The data is the person's: characters, scripts, outputs, settings, state.db.
  ; A silent uninstall keeps it; an interactive one asks (keep is the default).
  ReadEnvStr $9 "TROUPE_HOME"
  StrCmp $9 "" 0 +2
  StrCpy $9 "$LOCALAPPDATA\troupe"
  DetailPrint "Your data is in $9"
  ${IfNot} ${Silent}
    MessageBox MB_YESNO|MB_ICONQUESTION "troupe has kept your data in$\r$\n$9$\r$\n$\r$\nIt holds your character packs, scripts, outputs, settings and approvals.$\r$\n$\r$\nKeep it?$\r$\n$\r$\nYes, keep my data (the default).$\r$\nNo, remove it as well." IDNO remove_data
  ${EndIf}
  DetailPrint "Keeping your data in $9"
  Goto after_data
  remove_data:
  DetailPrint "Removing troupe's data from $9 ..."
  RMDir /r "$9"
  after_data:
SectionEnd
