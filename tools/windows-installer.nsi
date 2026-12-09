; Windows installer for Pecking Order: a per-user install (no administrator rights) with a
; Start menu entry, an optional desktop shortcut and an uninstaller.
; Built by tools/package-windows.sh:
;   makensis -DVERSION=x.y.z -DGAME=game.exe -DICON=game.ico -DDOCS=dir -DOUT=setup.exe windows-installer.nsi
Unicode true
SetCompressor /SOLID lzma
!include "MUI2.nsh"
!include "FileFunc.nsh"

!define APP "Pecking Order"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\PeckingOrder"

Name "${APP} ${VERSION}"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\${APP}"
InstallDirRegKey HKCU "${UNINSTALL_KEY}" "InstallLocation"
RequestExecutionLevel user
BrandingText "${APP} ${VERSION}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "${APP} installer"
VIAddVersionKey "LegalCopyright" "MIT game source; 600B council characters under the 600B Character Licence"

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_FINISHPAGE_RUN "$INSTDIR\pecking-order.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Start ${APP}"
!insertmacro MUI_PAGE_WELCOME
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE CheckGameClosed
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; Windows refuses to replace or delete a running program, so an update or uninstall over an open
; game would stop at "Error opening file for writing". Before touching files, test whether the
; installed pecking-order.exe can be opened for writing: it cannot while the game is running.
; Retry tests again; Cancel quits (from .onInit) or stays on the directory page.
!macro CHECK_GAME_CLOSED UN
Function ${UN}CheckGameClosed
    retry:
    IfFileExists "$INSTDIR\pecking-order.exe" 0 closed
    ClearErrors
    FileOpen $0 "$INSTDIR\pecking-order.exe" a
    IfErrors running
    FileClose $0
    Goto closed
    running:
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "${APP} is running. Close it to continue, then choose Retry." /SD IDCANCEL IDRETRY retry
    Abort
    closed:
FunctionEnd
!macroend
!insertmacro CHECK_GAME_CLOSED ""
!insertmacro CHECK_GAME_CLOSED "un."

Function .onInit
    Call CheckGameClosed
FunctionEnd

Function un.onInit
    Call un.CheckGameClosed
FunctionEnd

Section "${APP}" SecGame
    SectionIn RO
    SetShellVarContext current
    SetOutPath "$INSTDIR"
    File "/oname=pecking-order.exe" "${GAME}"
    File /r "${DOCS}\*.*"
    WriteUninstaller "$INSTDIR\Uninstall.exe"
    CreateDirectory "$SMPROGRAMS"
    CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\pecking-order.exe" "" "$INSTDIR\pecking-order.exe" 0
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "decented"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\pecking-order.exe"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegStr HKCU "${UNINSTALL_KEY}" "URLInfoAbout" "https://github.com/decented/pecking-order"
    ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" $0
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
    ; pecking-order:// links (My Signet's sign-in callback) open the game.
    WriteRegStr HKCU "Software\Classes\pecking-order" "" "URL:Pecking Order"
    WriteRegStr HKCU "Software\Classes\pecking-order" "URL Protocol" ""
    WriteRegStr HKCU "Software\Classes\pecking-order\DefaultIcon" "" "$INSTDIR\pecking-order.exe,0"
    WriteRegStr HKCU "Software\Classes\pecking-order\shell\open\command" "" '"$INSTDIR\pecking-order.exe" "%1"'
SectionEnd

Section "Desktop shortcut" SecDesktop
    SetShellVarContext current
    CreateShortcut "$DESKTOP\${APP}.lnk" "$INSTDIR\pecking-order.exe" "" "$INSTDIR\pecking-order.exe" 0
SectionEnd

Section "Uninstall"
    SetShellVarContext current
    Delete "$SMPROGRAMS\${APP}.lnk"
    Delete "$DESKTOP\${APP}.lnk"
    RMDir /r "$INSTDIR"
    DeleteRegKey HKCU "${UNINSTALL_KEY}"
    DeleteRegKey HKCU "Software\Classes\pecking-order"
    ; Settings and recordings in %LOCALAPPDATA%\pecking-order are kept.
SectionEnd
