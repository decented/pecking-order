; Windows installer for Pecking Order: a per-user install (no administrator rights) with a
; Start menu entry, an optional desktop shortcut and an uninstaller.
; Built by tools/package-windows.sh:
;   makensis -DVERSION=x.y.z -DGAME=game.exe -DICON=game.ico -DDOCS=dir -DOUT=setup.exe windows-installer.nsi
Unicode true
SetCompressor /SOLID lzma
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!include "WordFunc.nsh"

!define APP "Pecking Order"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\PeckingOrder"
!define OWNERSHIP_KEY "Software\decented\PeckingOrder\Installer"
!define PROTOCOL_KEY "Software\Classes\pecking-order"
!define PROTOCOL_COMMAND '$\"$INSTDIR\pecking-order.exe$\" $\"%1$\"'
!define UNINSTALL_COMMAND '$\"$INSTDIR\Uninstall.exe$\"'
!define LEGACY_UNINSTALL_HASH "24b4c5aaf00fb6b2367380b96fec7831e8a4321277b51c4b6c6229446a5fdb67"
!define LEGACY_CHARACTER_LICENSE_HASH "9a53439159ba105f21dd88b3ee641b9ee7400cbd1d8e6646d771fa80c3c11f1f"

Var Legacy
Var PayloadName
Var DestinationHash
Var ReplacementHash
Var TemporaryFile
; Silent callers can distinguish path (10s), file (20s) and staging (30s) failures.
Var FailureCode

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
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE CheckDestination
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; Shared list of installable files and their fingerprints in the published 0.9.61 setup.
; Keep retired filenames here for cleanup, with their source omitted from the installer.
!macro Payload ACTION
    !insertmacro GamePayload ${ACTION}
    !insertmacro UninstallerPayload ${ACTION}
!macroend

!macro GamePayload ACTION
    !insertmacro ${ACTION} "pecking-order.exe" "c43c87d1cca3e5d6658e6586ffa48aa0b7184baaaf7ae04c100aa4956688900c" "${GAME}"
    !insertmacro ${ACTION} "LICENSE.txt" "68b0c39e779c546a9f41ae0ff3f92ea96a553a2ac7575c1ecb5118605950ca21" "${DOCS}\LICENSE.txt"
    !insertmacro ${ACTION} "Barlow-LICENSE.txt" "186d750eb496a4c17a76385f82be6aea2ac1cf2de074a811d63786cf374ea73f" "${DOCS}\Barlow-LICENSE.txt"
!ifdef WITH_CHARACTER_LICENSE
    !insertmacro ${ACTION} "600B-Character-LICENSE.txt" "${LEGACY_CHARACTER_LICENSE_HASH}" "${DOCS}\600B-Character-LICENSE.txt"
!else
    !insertmacro ${ACTION} "600B-Character-LICENSE.txt" "${LEGACY_CHARACTER_LICENSE_HASH}" ""
!endif
!macroend

!macro UninstallerPayload ACTION
    !insertmacro ${ACTION} "Uninstall.exe" "${LEGACY_UNINSTALL_HASH}" "@uninstaller"
!macroend

!macro InstallerFunctions PREFIX
Function ${PREFIX}LockInstaller
    System::Call 'kernel32::CreateMutexW(p 0, i 0, w "Local\PeckingOrder.Setup") p.r0 ?e'
    Pop $1
    ${If} $0 == 0
    ${OrIf} $1 == 183 ; ERROR_ALREADY_EXISTS
        MessageBox MB_OK|MB_ICONSTOP "Close the other ${APP} setup or uninstaller and try again." /SD IDOK
        SetErrorLevel 10
        Abort
    ${EndIf}
    ; Keep the mutex handle open until this process exits.
FunctionEnd

; Stack input is a path. Output is its SHA-256, "missing", "different" for
; non-payload items, or an empty string when reading failed.
Function ${PREFIX}FileFingerprint
    Pop $0
    StrCpy $9 ""
    System::Call 'kernel32::GetFileAttributesW(w r0) i.r1 ?e'
    Pop $2
    ${If} $1 == -1
        ${If} $2 == 2
        ${OrIf} $2 == 3
            StrCpy $9 "missing"
        ${EndIf}
        Goto fingerprint_done
    ${EndIf}
    IntOp $1 $1 & 0x410
    ${If} $1 != 0
        StrCpy $9 "different"
        Goto fingerprint_done
    ${EndIf}
    System::Call 'kernel32::CreateFileW(w r0, i 0x80000000, i 7, p 0, i 3, i 0x200000, p 0) p.r1'
    StrCmp $1 -1 fingerprint_done
    System::Call 'kernel32::GetFileSize(p r1, *i .r3) i.r2 ?e'
    Pop $7
    ${If} $2 == -1
    ${AndIf} $7 != 0
        Goto close_file
    ${EndIf}
    ; Bound the mapping size so large unrelated files cannot exhaust address space.
    ${If} $3 == 0
    ${AndIf} $2 > 0
    ${AndIf} $2 <= 0x40000000
        System::Call 'kernel32::CreateFileMappingW(p r1, p 0, i 2, i 0, i 0, p 0) p.r3'
        StrCmp $3 0 close_file
        System::Call 'kernel32::MapViewOfFile(p r3, i 4, i 0, i 0, p 0) p.r4'
        ${If} $4 != 0
            System::Alloc 32
            Pop $5
            System::Call 'crypt32::CryptHashCertificate2(w "SHA256", i 0, p 0, p r4, i r2, p r5, *i 32) i.r6'
            ${If} $6 != 0
                System::Call 'crypt32::CryptBinaryToStringW(p r5, i 32, i 0x4000000c, w .r9, *i 65) i.r6'
                ${If} $6 == 0
                    StrCpy $9 ""
                ${EndIf}
            ${EndIf}
            System::Free $5
            System::Call 'kernel32::UnmapViewOfFile(p r4)'
        ${EndIf}
        System::Call 'kernel32::CloseHandle(p r3)'
    ${Else}
        StrCpy $9 "different"
    ${EndIf}
    close_file:
    System::Call 'kernel32::CloseHandle(p r1)'
    fingerprint_done:
    Push $9
FunctionEnd

!macroend
!insertmacro InstallerFunctions ""
!insertmacro InstallerFunctions "un."

; Adopt only legacy links with the original target and no arguments.
Function ShortcutTarget
    Pop $0
    StrCpy $9 ""
    System::Call 'ole32::OleInitialize(p 0) i.r8'
    ; CLSID_ShellLink, IID_IShellLinkW, IID_IPersistFile
    System::Call 'ole32::CoCreateInstance(g "{00021401-0000-0000-C000-000000000046}", p 0, i 1, g "{000214F9-0000-0000-C000-000000000046}", *p .r2) i.r1'
    ${If} $1 == 0
        System::Call '$2->0(g "{0000010b-0000-0000-C000-000000000046}", *p .r3) i.r1'
        ${If} $1 == 0
            System::Call '$3->5(w r0, i 0) i.r1'
            ${If} $1 == 0
                System::Call '$2->3(w .r9, i ${NSIS_MAX_STRLEN}, p 0, i 4) i.r1'
                ${If} $1 == 0
                    System::Call '$2->10(w .r4, i ${NSIS_MAX_STRLEN}) i.r1'
                ${EndIf}
                ${If} $1 != 0
                ${OrIf} $4 != ""
                    StrCpy $9 ""
                ${EndIf}
            ${EndIf}
            System::Call '$3->2()'
        ${EndIf}
        System::Call '$2->2()'
    ${EndIf}
    ${If} $8 >= 0
        System::Call 'ole32::OleUninitialize()'
    ${EndIf}
    Push $9
FunctionEnd

!macro Fingerprint PREFIX PATH RESULT
    Push "${PATH}"
    Call ${PREFIX}FileFingerprint
    Pop ${RESULT}
!macroend

!macro CheckLocation
    ; A fresh install can have several non-existent path components.
    ; Resolve them lexically, then inspect each existing ancestor below.
    System::Call 'kernel32::GetFullPathNameW(w "$INSTDIR", i ${NSIS_MAX_STRLEN}, w .r0, p 0) i.r1'
    ${If} $1 == 0
    ${OrIf} $1 >= ${NSIS_MAX_STRLEN}
    ${OrIf} $0 == ""
        MessageBox MB_OK|MB_ICONSTOP "Invalid installation folder." /SD IDOK
        SetErrorLevel 11
        Abort
    ${EndIf}
    StrCpy $INSTDIR $0
    ${GetRoot} "$INSTDIR" $2
    StrCpy $3 "$INSTDIR"
    ; A regular leaf can still resolve through a junction higher in the path.
    ${While} $3 != ""
        ${If} $3 == $2
            ${Break}
        ${EndIf}
        System::Call 'kernel32::GetFileAttributesW(w r3) i.r0 ?e'
        Pop $1
        ${If} $0 == -1
            ${If} $1 == 2
            ${OrIf} $1 == 3
                ${GetParent} "$3" $3
                ${Continue}
            ${EndIf}
        ${Else}
            IntOp $0 $0 & 0x410
            ${If} $0 == 16
                ${GetParent} "$3" $3
                ${Continue}
            ${EndIf}
        ${EndIf}
        MessageBox MB_OK|MB_ICONSTOP "Choose a regular folder for ${APP} with no redirected parent folders." /SD IDOK
        SetErrorLevel 12
        Abort
    ${EndWhile}
!macroend

Function .onInit
    Call LockInstaller
FunctionEnd

Function un.onInit
    Call un.LockInstaller
    !insertmacro CheckLocation
    ReadRegStr $0 HKCU "${OWNERSHIP_KEY}" "InstallLocation"
    ${If} $0 != $INSTDIR
        MessageBox MB_OK|MB_ICONSTOP "Setup could not verify the files in this ${APP} folder." /SD IDOK
        SetErrorLevel 13
        Abort
    ${EndIf}
FunctionEnd

; Check every destination before writing any of them. A legacy registration
; authorizes migration only for files matching the published fingerprints.
!macro CheckFile NAME LEGACY_HASH SOURCE
!if "${SOURCE}" != ""
    Push "${NAME}"
    Push "${LEGACY_HASH}"
    Call CheckFile
!endif
!macroend

Function CheckDestination
    !insertmacro CheckLocation
    ReadRegStr $R1 HKCU "${OWNERSHIP_KEY}" "InstallLocation"
    ${If} $R1 != ""
    ${AndIf} $R1 != $INSTDIR
        MessageBox MB_OK|MB_ICONSTOP "${APP} is already managed in $R1. Choose this folder or uninstall that copy first." /SD IDOK
        SetErrorLevel 14
        Abort
    ${EndIf}
    StrCpy $Legacy 0
    ReadRegStr $0 HKCU "${UNINSTALL_KEY}" "InstallLocation"
    ReadRegStr $1 HKCU "${UNINSTALL_KEY}" "UninstallString"
    ReadRegStr $2 HKCU "${UNINSTALL_KEY}" "DisplayVersion"
    ; A side-by-side setup would leave Settings pointing at recursive removal.
    ${If} $2 != ""
        ${VersionCompare} "$2" "0.9.61" $3
        ${If} $3 == 2
            MessageBox MB_OK|MB_ICONSTOP "Setup cannot safely upgrade this older installation. Do not run its old uninstaller. See the Windows upgrade guide." /SD IDOK
            SetErrorLevel 15
            Abort
        ${EndIf}
    ${EndIf}
    ${If} $2 == "0.9.61"
        ${If} $0 == ""
        ${OrIf} $1 != '$\"$0\Uninstall.exe$\"'
            MessageBox MB_OK|MB_ICONSTOP "Setup could not verify the registered 0.9.61 uninstall path. Do not run the old uninstaller. See the Windows upgrade guide." /SD IDOK
            SetErrorLevel 16
            Abort
        ${EndIf}
        ${If} $0 != $INSTDIR
            MessageBox MB_OK|MB_ICONSTOP "Upgrade the existing 0.9.61 installation in $0 first. Do not run its old uninstaller." /SD IDOK
            SetErrorLevel 17
            Abort
        ${EndIf}
        !insertmacro Fingerprint "" "$INSTDIR\Uninstall.exe" $DestinationHash
        ${If} $DestinationHash == "${LEGACY_UNINSTALL_HASH}"
            StrCpy $Legacy 1
        ${Else}
            ; Resume only in the recorded folder with the verified replacement.
            ReadRegStr $0 HKCU "${OWNERSHIP_KEY}" "DisplayVersion"
            ReadRegStr $1 HKCU "${OWNERSHIP_KEY}" "Uninstall.exe"
            ReadRegStr $2 HKCU "${OWNERSHIP_KEY}" "Uninstall.exe.pending"
            ${If} $R1 == $INSTDIR
            ${AndIf} $0 == "0.9.61"
            ${AndIf} $DestinationHash != ""
            ${AndIf} $DestinationHash != "missing"
            ${AndIf} $DestinationHash != "different"
                ${If} $DestinationHash == $1
                ${OrIf} $DestinationHash == $2
                    StrCpy $Legacy 1
                ${EndIf}
            ${EndIf}
            ${If} $Legacy == 0
                MessageBox MB_OK|MB_ICONSTOP "Setup could not verify the registered 0.9.61 uninstaller in $INSTDIR. Do not run it. See the Windows upgrade guide." /SD IDOK
                SetErrorLevel 18
                Abort
            ${EndIf}
        ${EndIf}
    ${EndIf}
    !insertmacro Payload CheckFile
    SetErrorLevel 0
FunctionEnd

Function CheckFile
    Pop $R0 ; Published legacy fingerprint
    Pop $PayloadName
    !insertmacro Fingerprint "" "$INSTDIR\$PayloadName" $DestinationHash
    ${If} $DestinationHash == "missing"
        Return
    ${EndIf}
    ${If} $DestinationHash != ""
    ${AndIf} $DestinationHash != "different"
        ReadRegStr $2 HKCU "${OWNERSHIP_KEY}" "InstallLocation"
        ReadRegStr $0 HKCU "${OWNERSHIP_KEY}" "$PayloadName"
        ReadRegStr $1 HKCU "${OWNERSHIP_KEY}" "$PayloadName.pending"
        ${If} $2 == $INSTDIR
            ${If} $DestinationHash == $0
            ${OrIf} $DestinationHash == $1
                Return
            ${EndIf}
        ${EndIf}
        ${If} $Legacy == 1
        ${AndIf} $DestinationHash == $R0
            Return
        ${EndIf}
    ${EndIf}
    MessageBox MB_OK|MB_ICONSTOP "Setup cannot replace $INSTDIR\$PayloadName because it could not verify that the installer owns it. Move this item somewhere safe or choose another folder." /SD IDOK
    SetErrorLevel 19
    Abort
FunctionEnd

!macro StageFile NAME LEGACY_HASH SOURCE
!if "${SOURCE}" == "@uninstaller"
    WriteUninstaller "$PLUGINSDIR\${NAME}"
!else if "${SOURCE}" != ""
    File "/oname=${NAME}" "${SOURCE}"
!endif
!macroend

!macro InstallFile NAME LEGACY_HASH SOURCE
!if "${SOURCE}" != ""
    Push "${NAME}"
    Push "${LEGACY_HASH}"
    Call InstallFile
!endif
!macroend

Function InstallFile
    Call CheckFile
    StrCpy $FailureCode 20
    !insertmacro Fingerprint "" "$PLUGINSDIR\$PayloadName" $ReplacementHash
    ClearErrors
    ${If} $ReplacementHash == ""
    ${OrIf} $ReplacementHash == "missing"
    ${OrIf} $ReplacementHash == "different"
        Goto file_failed
    ${EndIf}
    ; Keep both fingerprints until the rename succeeds, so an interrupted
    ; upgrade can recognize either version on retry.
    StrCpy $FailureCode 21
    WriteRegStr HKCU "${OWNERSHIP_KEY}" "$PayloadName" "$DestinationHash"
    WriteRegStr HKCU "${OWNERSHIP_KEY}" "$PayloadName.pending" "$ReplacementHash"
    IfErrors file_failed
    StrCpy $FailureCode 22
    GetTempFileName $TemporaryFile "$INSTDIR"
    IfErrors file_failed
    StrCpy $FailureCode 23
    System::Call 'kernel32::CopyFileW(w "$PLUGINSDIR\$PayloadName", w "$TemporaryFile", i 0) i.r0'
    StrCmp $0 0 file_failed
    ; Move without replacement for a fresh file, even if one appeared during setup.
    StrCpy $1 0
    ${If} $DestinationHash != "missing"
        StrCpy $FailureCode 24
        !insertmacro Fingerprint "" "$INSTDIR\$PayloadName" $0
        StrCmp $0 $DestinationHash 0 file_failed
        StrCpy $1 1 ; MOVEFILE_REPLACE_EXISTING
    ${EndIf}
    StrCpy $FailureCode 25
    System::Call 'kernel32::MoveFileExW(w "$TemporaryFile", w "$INSTDIR\$PayloadName", i r1) i.r0'
    StrCmp $0 0 file_failed
    StrCpy $FailureCode 26
    StrCpy $TemporaryFile ""
    ClearErrors
    WriteRegStr HKCU "${OWNERSHIP_KEY}" "$PayloadName" "$ReplacementHash"
    IfErrors file_failed
    DeleteRegValue HKCU "${OWNERSHIP_KEY}" "$PayloadName.pending"
    Return
    file_failed:
    ${If} $TemporaryFile != ""
        Delete "$TemporaryFile"
    ${EndIf}
    MessageBox MB_OK|MB_ICONSTOP "Setup could not install $PayloadName. Close ${APP}, if it is open, and run setup again." /SD IDOK
    SetErrorLevel $FailureCode
    Abort
FunctionEnd

; Get a key's presence without treating empty values or orphaned subkeys as
; permission to take over the registration.
!macro OpenKey ROOT KEY
    System::Call 'advapi32::RegOpenKeyExW(p ${ROOT}, w "${KEY}", i 0, i 0x20019, *p .r1) i.r0'
    ${If} $0 == 0
        System::Call 'advapi32::RegCloseKey(p r1)'
    ${EndIf}
!macroend

!macro AdoptShortcut PATH NAME
    !insertmacro Fingerprint "" "${PATH}" $R0
    ${If} $R0 != ""
    ${AndIf} $R0 != "missing"
    ${AndIf} $R0 != "different"
        Push "${PATH}"
        Call ShortcutTarget
        Pop $0
        ${If} $0 == "$INSTDIR\pecking-order.exe"
            WriteRegStr HKCU "${OWNERSHIP_KEY}" "${NAME}" "$R0"
        ${EndIf}
    ${EndIf}
!macroend

!macro Shortcut PATH OWNED
    Push "${PATH}"
    Push "${OWNED}"
    Call InstallShortcut
!macroend

Function InstallShortcut
    Pop $R1
    Pop $R0
    ClearErrors
    CreateShortcut "$PLUGINSDIR\$R1.lnk" "$INSTDIR\pecking-order.exe" "" "$INSTDIR\pecking-order.exe" 0
    IfErrors shortcut_done
    System::Call 'kernel32::CopyFileW(w "$PLUGINSDIR\$R1.lnk", w "$R0", i 1) i.r0'
    ${If} $0 != 0
        !insertmacro Fingerprint "" "$R0" $0
        ${If} $0 != ""
        ${AndIf} $0 != "missing"
        ${AndIf} $0 != "different"
            WriteRegStr HKCU "${OWNERSHIP_KEY}" "$R1" "$0"
        ${EndIf}
    ${EndIf}
    shortcut_done:
FunctionEnd

!macro AppValues ACTION
    !insertmacro ${ACTION} "DisplayName" "${APP}"
    !insertmacro ${ACTION} "Publisher" "decented"
    !insertmacro ${ACTION} "DisplayIcon" "$INSTDIR\pecking-order.exe"
    !insertmacro ${ACTION} "InstallLocation" "$INSTDIR"
    !insertmacro ${ACTION} "UninstallString" "${UNINSTALL_COMMAND}"
    !insertmacro ${ACTION} "URLInfoAbout" "https://github.com/decented/pecking-order"
!macroend

!macro ProtocolValues ACTION
    !insertmacro ${ACTION} "${PROTOCOL_KEY}" "" "URL:Pecking Order"
    !insertmacro ${ACTION} "${PROTOCOL_KEY}" "URL Protocol" ""
    !insertmacro ${ACTION} "${PROTOCOL_KEY}\DefaultIcon" "" "$INSTDIR\pecking-order.exe,0"
    !insertmacro ${ACTION} "${PROTOCOL_KEY}\shell\open\command" "" "${PROTOCOL_COMMAND}"
!macroend

!macro WriteAppValue NAME VALUE
    WriteRegStr HKCU "${UNINSTALL_KEY}" "${NAME}" "${VALUE}"
!macroend

!macro WriteProtocolValue KEY NAME VALUE
    WriteRegStr HKCU "${KEY}" "${NAME}" "${VALUE}"
!macroend

!macro AdoptLegacyFile NAME LEGACY_HASH SOURCE
    !insertmacro Fingerprint "" "$INSTDIR\${NAME}" $0
    ${If} $0 == "${LEGACY_HASH}"
        WriteRegStr HKCU "${OWNERSHIP_KEY}" "${NAME}" "$0"
        IfErrors install_failed
    ${EndIf}
!macroend

Function InstallRegistrations
    !insertmacro OpenKey 0x80000001 "${UNINSTALL_KEY}" ; HKCU
    ${If} $0 == 2 ; ERROR_FILE_NOT_FOUND
        !insertmacro AppValues WriteAppValue
        WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
        WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
        WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
        WriteRegStr HKCU "${OWNERSHIP_KEY}" "DisplayVersion" "${VERSION}"
    ${Else}
        ReadRegStr $0 HKCU "${UNINSTALL_KEY}" "InstallLocation"
        ReadRegStr $1 HKCU "${UNINSTALL_KEY}" "UninstallString"
        ReadRegStr $2 HKCU "${UNINSTALL_KEY}" "DisplayVersion"
        ReadRegStr $3 HKCU "${OWNERSHIP_KEY}" "DisplayVersion"
        ${If} $0 == $INSTDIR
        ${AndIf} $1 == "${UNINSTALL_COMMAND}"
            ${If} $Legacy == 1
                DeleteRegValue HKCU "${UNINSTALL_KEY}" "EstimatedSize"
            ${EndIf}
            ${If} $3 != ""
                ; Retry can find Settings already updated after an interruption.
                ${If} $2 == $3
                ${OrIf} $2 == "${VERSION}"
                    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
                    WriteRegStr HKCU "${OWNERSHIP_KEY}" "DisplayVersion" "${VERSION}"
                ${EndIf}
            ${EndIf}
        ${EndIf}
    ${EndIf}

    ; pecking-order:// opens My Signet's sign-in callback.
    !insertmacro OpenKey 0x80000000 "pecking-order" ; merged HKCR
    ${If} $0 == 2
        !insertmacro ProtocolValues WriteProtocolValue
        WriteRegStr HKCU "${OWNERSHIP_KEY}" "Protocol" "1"
    ${EndIf}
FunctionEnd

Section "${APP}" SecGame
    SectionIn RO
    SetShellVarContext current
    Call CheckDestination ; Also runs for silent setup and after the directory page.
    ClearErrors
    StrCpy $FailureCode 30
    InitPluginsDir
    IfErrors install_failed
    ClearErrors
    StrCpy $FailureCode 31
    SetOutPath "$PLUGINSDIR"
    !insertmacro Payload StageFile
    IfErrors install_failed
    ReadRegStr $0 HKCU "${OWNERSHIP_KEY}" "InstallLocation"
    ClearErrors
    StrCpy $FailureCode 32
    ${If} $0 == ""
        System::Call 'kernel32::GetFileAttributesW(w "$INSTDIR") i.r0'
        ${If} $0 == -1
            WriteRegStr HKCU "${OWNERSHIP_KEY}" "CreatedDirectory" "1"
        ${EndIf}
        WriteRegStr HKCU "${OWNERSHIP_KEY}" "InstallLocation" "$INSTDIR"
    ${EndIf}
    IfErrors install_failed
    StrCpy $FailureCode 33
    SetOutPath "$INSTDIR"
    IfErrors install_failed
    ${If} $Legacy == 1
        ; Record verified legacy files before making the safe uninstaller available.
        ; That uninstaller can clean up even if the rest of this upgrade fails.
        StrCpy $FailureCode 34
        !insertmacro GamePayload AdoptLegacyFile
        WriteRegStr HKCU "${OWNERSHIP_KEY}" "DisplayVersion" "0.9.61"
        IfErrors install_failed
        !insertmacro AdoptShortcut "$SMPROGRAMS\${APP}.lnk" "StartShortcut"
        !insertmacro AdoptShortcut "$DESKTOP\${APP}.lnk" "DesktopShortcut"
        ReadRegStr $0 HKCU "${PROTOCOL_KEY}\shell\open\command" ""
        ${If} $0 == "${PROTOCOL_COMMAND}"
            WriteRegStr HKCU "${OWNERSHIP_KEY}" "Protocol" "1"
        ${EndIf}
        !insertmacro UninstallerPayload InstallFile
        !insertmacro GamePayload InstallFile
    ${Else}
        !insertmacro Payload InstallFile
    ${EndIf}
    CreateDirectory "$SMPROGRAMS"
    !insertmacro Shortcut "$SMPROGRAMS\${APP}.lnk" "StartShortcut"
    Call InstallRegistrations
    Goto install_done
    install_failed:
    MessageBox MB_OK|MB_ICONSTOP "Setup could not prepare the ${APP} installation." /SD IDOK
    SetErrorLevel $FailureCode
    Abort
    install_done:
SectionEnd

Section "Desktop shortcut" SecDesktop
    !insertmacro Shortcut "$DESKTOP\${APP}.lnk" "DesktopShortcut"
SectionEnd

!macro RemoveFile NAME LEGACY_HASH SOURCE
    Push "${NAME}"
    Call un.RemoveFile
!macroend

!macro CheckRemoveFile NAME LEGACY_HASH SOURCE
    Push "${NAME}"
    Call un.CheckRemoveFile
!macroend

Function un.CheckRemoveFile
    Pop $PayloadName
    ReadRegStr $R0 HKCU "${OWNERSHIP_KEY}" "$PayloadName"
    ReadRegStr $R1 HKCU "${OWNERSHIP_KEY}" "$PayloadName.pending"
    ${If} $R0 == "missing"
        StrCpy $R0 ""
    ${EndIf}
    !insertmacro Fingerprint "un." "$INSTDIR\$PayloadName" $DestinationHash
    ${If} $DestinationHash == ""
        ${If} $R1 != ""
        ${OrIf} $R0 != ""
            Call un.RemovalFailed
        ${EndIf}
    ${EndIf}
FunctionEnd

Function un.RemovalFailed
    MessageBox MB_OK|MB_ICONSTOP "Could not remove $PayloadName. Close ${APP} and any program using the file, then run the uninstaller again." /SD IDOK
    SetErrorLevel 40
    Abort
FunctionEnd

Function un.RemoveFile
    Call un.CheckRemoveFile
    ${If} $DestinationHash != ""
    ${AndIf} $DestinationHash != "missing"
    ${AndIf} $DestinationHash != "different"
        ${If} $DestinationHash == $R0
        ${OrIf} $DestinationHash == $R1
            ClearErrors
            Delete "$INSTDIR\$PayloadName"
            ${If} ${Errors}
                Call un.RemovalFailed
            ${EndIf}
        ${EndIf}
    ${EndIf}
    DeleteRegValue HKCU "${OWNERSHIP_KEY}" "$PayloadName"
    DeleteRegValue HKCU "${OWNERSHIP_KEY}" "$PayloadName.pending"
FunctionEnd

!macro RemoveShortcut PATH NAME
    ReadRegStr $R0 HKCU "${OWNERSHIP_KEY}" "${NAME}"
    ${If} $R0 != ""
    ${AndIf} $R0 != "missing"
    ${AndIf} $R0 != "different"
        !insertmacro Fingerprint "un." "${PATH}" $0
        ${If} $0 == $R0
            Delete "${PATH}"
        ${EndIf}
    ${EndIf}
!macroend

!macro RemoveValue KEY NAME VALUE
    ClearErrors
    ReadRegStr $0 HKCU "${KEY}" "${NAME}"
    ${IfNot} ${Errors}
    ${AndIf} $0 == "${VALUE}"
        DeleteRegValue HKCU "${KEY}" "${NAME}"
    ${EndIf}
!macroend

!macro RemoveAppValue NAME VALUE
    !insertmacro RemoveValue "${UNINSTALL_KEY}" "${NAME}" "${VALUE}"
!macroend

Section "Uninstall"
    SetShellVarContext current
    !insertmacro Payload CheckRemoveFile
    !insertmacro Payload RemoveFile
    !insertmacro RemoveShortcut "$SMPROGRAMS\${APP}.lnk" "StartShortcut"
    !insertmacro RemoveShortcut "$DESKTOP\${APP}.lnk" "DesktopShortcut"

    ReadRegStr $0 HKCU "${UNINSTALL_KEY}" "InstallLocation"
    ReadRegStr $1 HKCU "${UNINSTALL_KEY}" "UninstallString"
    ReadRegStr $R0 HKCU "${OWNERSHIP_KEY}" "DisplayVersion"
    ${If} $0 == $INSTDIR
    ${AndIf} $1 == "${UNINSTALL_COMMAND}"
    ${AndIf} $R0 != ""
        !insertmacro AppValues RemoveAppValue
        !insertmacro RemoveAppValue "DisplayVersion" "$R0"
        ${If} $R0 == "0.9.61"
            DeleteRegValue HKCU "${UNINSTALL_KEY}" "EstimatedSize"
        ${EndIf}
        ReadRegDWORD $0 HKCU "${UNINSTALL_KEY}" "NoModify"
        ${If} $0 == 1
            DeleteRegValue HKCU "${UNINSTALL_KEY}" "NoModify"
        ${EndIf}
        ReadRegDWORD $0 HKCU "${UNINSTALL_KEY}" "NoRepair"
        ${If} $0 == 1
            DeleteRegValue HKCU "${UNINSTALL_KEY}" "NoRepair"
        ${EndIf}
        DeleteRegKey /ifempty HKCU "${UNINSTALL_KEY}"
    ${EndIf}

    ReadRegStr $0 HKCU "${OWNERSHIP_KEY}" "Protocol"
    ReadRegStr $1 HKCU "${PROTOCOL_KEY}\shell\open\command" ""
    ${If} $0 == 1
    ${AndIf} $1 == "${PROTOCOL_COMMAND}"
        !insertmacro ProtocolValues RemoveValue
        DeleteRegKey /ifempty HKCU "${PROTOCOL_KEY}\shell\open\command"
        DeleteRegKey /ifempty HKCU "${PROTOCOL_KEY}\shell\open"
        DeleteRegKey /ifempty HKCU "${PROTOCOL_KEY}\shell"
        DeleteRegKey /ifempty HKCU "${PROTOCOL_KEY}\DefaultIcon"
        DeleteRegKey /ifempty HKCU "${PROTOCOL_KEY}"
    ${EndIf}

    ReadRegStr $0 HKCU "${OWNERSHIP_KEY}" "CreatedDirectory"
    ${If} $0 == 1
        SetOutPath "$TEMP"
        RMDir "$INSTDIR"
    ${EndIf}
    DeleteRegValue HKCU "${OWNERSHIP_KEY}" "StartShortcut"
    DeleteRegValue HKCU "${OWNERSHIP_KEY}" "DesktopShortcut"
    DeleteRegValue HKCU "${OWNERSHIP_KEY}" "Protocol"
    DeleteRegValue HKCU "${OWNERSHIP_KEY}" "DisplayVersion"
    DeleteRegValue HKCU "${OWNERSHIP_KEY}" "CreatedDirectory"
    DeleteRegValue HKCU "${OWNERSHIP_KEY}" "InstallLocation"
    DeleteRegKey /ifempty HKCU "${OWNERSHIP_KEY}"
    ; Settings and recordings in %LOCALAPPDATA%\pecking-order are kept.
SectionEnd
