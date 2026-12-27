; YARA 2 for Windows, both from the folder package.sh makes (makensis on Linux):
;   setup     installs for the current user, no administrator rights; /S is silent
;   portable  (-DPORTABLE) one file: unpacks once per build under %LOCALAPPDATA%, then starts YARA
; Neither touches the profile in %USERPROFILE%\.yara.
; Defines: VERSION, BUILD (tells builds of one version apart), SRC (the folder), OUT, ICON, SIZE_KB
Unicode true
!include LogicLib.nsh
!include FileFunc.nsh
SetCompressor /SOLID lzma
RequestExecutionLevel user
ManifestDPIAware true
Name "YARA 2"
OutFile "${OUT}"
Icon "${ICON}"
BrandingText "YARA ${VERSION}"

!macro Files
  File "${SRC}\yara-rune.exe"
  File "${SRC}\reticulumd.exe"
  File "${SRC}\meshchat-import.exe"
  File "${SRC}\README.md"
  File "${SRC}\FABRIC_VERSION"
  File "/oname=yara.ico" "${ICON}"
  File /r "${SRC}\public"
  File /r "${SRC}\licenses"
!macroend

!ifdef PORTABLE
!define ROOT "$LOCALAPPDATA\YARA 2 portable"
Caption "Starting YARA ${VERSION}"
AutoCloseWindow true
ShowInstDetails nevershow
Page instfiles

Function start
  Var /GLOBAL args
  Var /GLOBAL set
  System::Call 'kernel32::SetEnvironmentVariable(t "YARA_PORTABLE_DIR", t "$EXEDIR")'
  ReadEnvStr $set RUST_POC_STATE_DIR
  ${If} $set == ""
  ${AndIf} ${FileExists} "$EXEDIR\YARA-data\*.*"
    ; Its own port, or this window would join an installed YARA's daemon and show that identity.
    System::Call 'kernel32::SetEnvironmentVariable(t "RUST_POC_STATE_DIR", t "$EXEDIR\YARA-data")'
    ReadEnvStr $set RUST_POC_BIND
    ${If} $set == ""
      System::Call 'kernel32::SetEnvironmentVariable(t "RUST_POC_BIND", t "127.0.0.1:9338")'
    ${EndIf}
  ${EndIf}
  ${GetParameters} $args
  SetOutPath "$EXEDIR"
  Exec '"$INSTDIR\yara-rune.exe" $args'
FunctionEnd

Function .onInit
  StrCpy $INSTDIR "${ROOT}\${VERSION}-${BUILD}"
  ; One unpacking at a time: a second double-click waits for the first, then finds it done.
  System::Call 'kernel32::CreateMutex(p 0, i 0, t "YARA2PortableUnpack") p .r0'
  System::Call 'kernel32::WaitForSingleObject(p r0, i 120000)'
  ${If} ${FileExists} "$INSTDIR\yara-rune.exe"
    Call start
    Quit
  ${EndIf}
FunctionEnd

Section
  ; Earlier builds go, unless one is running (its program cannot be deleted then).
  FindFirst $0 $1 "${ROOT}\*"
  ${DoWhile} $1 != ""
    ${If} $1 != "."
    ${AndIf} $1 != ".."
      ClearErrors
      Delete "${ROOT}\$1\yara-rune.exe"
      ${IfNot} ${Errors}
        RMDir /r "${ROOT}\$1"
      ${EndIf}
    ${EndIf}
    FindNext $0 $1
  ${Loop}
  FindClose $0
  ; Unpacked under another name and renamed when whole, so an interrupted start is never reused.
  SetOutPath "$INSTDIR.part"
  !insertmacro Files
  SetOutPath "${ROOT}"
  ClearErrors
  Rename "$INSTDIR.part" "$INSTDIR"
  ${If} ${Errors}
    MessageBox MB_ICONSTOP "YARA could not be unpacked in ${ROOT}."
    Abort
  ${EndIf}
  Call start
SectionEnd

!else
!include MUI2.nsh
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\YARA 2"
InstallDir "$LOCALAPPDATA\Programs\YARA 2"
!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_FINISHPAGE_RUN "$INSTDIR\yara-rune.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Start YARA 2"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; A running program cannot be opened for writing.
!macro Closed un
Function ${un}closed
  ${Do}
    StrCpy $1 ""
    ${ForEach} $2 1 2 + 1
      StrCpy $3 "yara-rune.exe"
      ${If} $2 = 2
        StrCpy $3 "reticulumd.exe"
      ${EndIf}
      ${If} ${FileExists} "$INSTDIR\$3"
        ClearErrors
        FileOpen $0 "$INSTDIR\$3" a
        ${If} ${Errors}
          StrCpy $1 "running"
        ${Else}
          FileClose $0
        ${EndIf}
      ${EndIf}
    ${Next}
    ${If} $1 == ""
      Return
    ${EndIf}
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "YARA 2 is running. Close it, then press Retry." /SD IDCANCEL IDRETRY again
    SetErrorLevel 2
    Abort "YARA 2 is running."
    again:
  ${Loop}
FunctionEnd
!macroend
!insertmacro Closed ""
!insertmacro Closed "un."

; Named one by one: the folder itself is removed only when nothing else is in it.
!macro RemoveFiles
  Delete "$INSTDIR\yara-rune.exe"
  Delete "$INSTDIR\reticulumd.exe"
  Delete "$INSTDIR\meshchat-import.exe"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\FABRIC_VERSION"
  Delete "$INSTDIR\yara.ico"
  RMDir /r "$INSTDIR\public"
  RMDir /r "$INSTDIR\licenses"
!macroend

Section
  Call closed
  !insertmacro RemoveFiles
  SetOutPath "$INSTDIR"
  !insertmacro Files
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\YARA 2.lnk" "$INSTDIR\yara-rune.exe" "" "$INSTDIR\yara.ico"
  WriteRegStr HKCU "${KEY}" DisplayName "YARA 2"
  WriteRegStr HKCU "${KEY}" DisplayVersion "${VERSION}"
  WriteRegStr HKCU "${KEY}" Publisher "FreeTAKTeam"
  WriteRegStr HKCU "${KEY}" URLInfoAbout "https://github.com/FreeTAKTeam/YARA"
  WriteRegStr HKCU "${KEY}" DisplayIcon "$INSTDIR\yara.ico"
  WriteRegStr HKCU "${KEY}" InstallLocation "$INSTDIR"
  WriteRegStr HKCU "${KEY}" UninstallString '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${KEY}" QuietUninstallString '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${KEY}" EstimatedSize ${SIZE_KB}
  WriteRegDWORD HKCU "${KEY}" NoModify 1
  WriteRegDWORD HKCU "${KEY}" NoRepair 1
SectionEnd

Section Uninstall
  Call un.closed
  !insertmacro RemoveFiles
  Delete "$INSTDIR\uninstall.exe"
  Delete "$SMPROGRAMS\YARA 2.lnk"
  SetOutPath "$TEMP"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${KEY}"
SectionEnd
!endif
