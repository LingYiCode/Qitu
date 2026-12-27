; SPDX-License-Identifier: AGPL-3.0-only
; Compile with scripts/install/windows.mjs and stock Unicode NSIS 3.
Unicode true
RequestExecutionLevel user
ManifestDPIAware true
SetFont "Microsoft YaHei UI" 9
SetCompressor /SOLID lzma
SetDateSave off
AllowSkipFiles off
!include "MUI2.nsh"
!include "Sections.nsh"
!include "x64.nsh"
!include "Win\COM.nsh"

; The release build has no alternate destination, even with /D or _?=.
!ifdef TEST_ID
  !define BASE "$LOCALAPPDATA\Qitu-Setup-Test-${TEST_ID}"
  !define START "${BASE}\Start Menu"
  !define DESK "${BASE}\Desktop"
  !define KEY "Software\QituInstallerTest\${TEST_ID}"
  !define LOCK "Qitu.Setup.Test.${TEST_ID}"
!else
  !define BASE "$LOCALAPPDATA"
  !define START "$SMPROGRAMS"
  !define DESK "$DESKTOP"
  !define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Qitu"
  !define LOCK "Qitu.Setup.User"
!endif
!define ROOT "${BASE}\Programs\Qitu"
!define STAGE "$INSTDIR\.qitu-setup"
!define MENU_LINK "${START}\栖图.lnk"
!define DESK_LINK "${DESK}\栖图.lnk"

Name "栖图"
OutFile "Qitu-Setup.exe"
InstallDir "${ROOT}"
BrandingText "栖图 ${VERSION}   ·   AGPL-3.0-only"
VIProductVersion "${PRODUCT_VERSION}"
VIAddVersionKey /LANG=2052 "ProductName" "栖图"
VIAddVersionKey /LANG=2052 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=2052 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=2052 "FileDescription" "栖图安装向导"
!ifdef TEST_ID
  VIAddVersionKey /LANG=2052 "Comments" "Qitu-Setup-Test-${TEST_ID}"
!endif
VIAddVersionKey /LANG=2052 "LegalCopyright" "栖图贡献者 · AGPL-3.0-only"

!define MUI_ICON "Qitu.ico"
!define MUI_UNICON "Qitu.ico"
!define MUI_TEXTCOLOR "252938"
!define MUI_ABORTWARNING
!define MUI_PAGE_CUSTOMFUNCTION_SHOW WelcomeLogo
!define MUI_PAGE_CUSTOMFUNCTION_DESTROYED FreeLogo
!define MUI_WELCOMEPAGE_TITLE "安装栖图 ${VERSION}"
!define MUI_WELCOMEPAGE_TEXT "栖图帮你在本机收集、浏览和整理图片。$\r$\n$\r$\n只为当前用户安装，无需管理员权限。升级前请退出栖图。素材库、偏好设置和便携版都会保留。$\r$\n$\r$\n安装位置$\r$\n%LOCALAPPDATA%\Programs\Qitu"
!insertmacro MUI_PAGE_WELCOME
!define MUI_LICENSEPAGE_TEXT_TOP "栖图采用 GNU Affero 通用公共许可证第 3 版。"
!define MUI_LICENSEPAGE_TEXT_BOTTOM "安装目录中附有许可全文、第三方声明和对应版本的源码压缩包。"
!define MUI_LICENSEPAGE_BUTTON "下一步(&N) >"
!insertmacro MUI_PAGE_LICENSE "..\LICENSE"
!define MUI_COMPONENTSPAGE_TEXT_TOP "安装后可从开始菜单打开栖图。你也可以添加桌面快捷方式。"
!define MUI_COMPONENTSPAGE_TEXT_COMPLIST "安装内容"
!define MUI_COMPONENTSPAGE_NODESC
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!ifndef TEST_ID
  !define MUI_FINISHPAGE_RUN "$INSTDIR\Qitu.exe"
  !define MUI_FINISHPAGE_RUN_TEXT "启动栖图(&R)"
  !define MUI_FINISHPAGE_RUN_NOTCHECKED
!endif
!define MUI_PAGE_CUSTOMFUNCTION_SHOW FinishLogo
!define MUI_PAGE_CUSTOMFUNCTION_DESTROYED FreeLogo
!define MUI_FINISHPAGE_TITLE "栖图已安装"
!define MUI_FINISHPAGE_TEXT "在开始菜单中搜索“栖图”即可打开。$\r$\n$\r$\n需要卸载时，可在 Windows 设置的应用列表中找到栖图。卸载会保留素材库和偏好设置。"
!insertmacro MUI_PAGE_FINISH
!define MUI_UNCONFIRMPAGE_TEXT_TOP "卸载前请保存工作并退出栖图。仅移除安装的程序和快捷方式，保留素材库、偏好设置和便携版。"
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"

; Use the wizard's own multi-size icon at 80 logical pixels. SS_CENTERIMAGE
; keeps it square and centered in the same area as the stock MUI illustration.
Var LogoIcon
Function WelcomeLogo
  ShowWindow $mui.WelcomePage.Image ${SW_HIDE}
  Call ShowLogo
FunctionEnd
Function FinishLogo
  ShowWindow $mui.FinishPage.Image ${SW_HIDE}
  Call ShowLogo
FunctionEnd
Function ShowLogo
  nsDialogs::CreateControl STATIC ${WS_VISIBLE}|${WS_CHILD}|${SS_ICON}|${SS_CENTERIMAGE} 0 0u 0u 109u 193u ""
  Pop $0
  SetCtlColors $0 "" "EEF1FB"
  System::Call 'user32::GetDC(p r0) p.r1'
  System::Call 'gdi32::GetDeviceCaps(p r1,i 88) i.r2'
  System::Call 'user32::ReleaseDC(p r0,p r1)'
  IntOp $2 $2 * 5
  IntOp $2 $2 / 6
  System::Call 'kernel32::GetModuleHandleW(p 0) p.r1'
  System::Call 'user32::LoadImageW(p r1,p 103,i 1,i r2,i r2,i 0) p.r1'
  StrCpy $LogoIcon $1
  SendMessage $0 ${STM_SETIMAGE} ${IMAGE_ICON} $LogoIcon
FunctionEnd
Function FreeLogo
  ${NSD_FreeIcon} $LogoIcon
FunctionEnd

Var Target
Var Stamp
Var OldVersion
Var RecordedLink
Var MenuState
Var DesktopState

!macro Stop code message
  MessageBox MB_ICONSTOP|MB_OK "${message}" /SD IDOK
  SetErrorLevel ${code}
  Quit
!macroend

!macro Files operation
  !insertmacro ${operation} "Qitu.exe"
  !insertmacro ${operation} "Qitu-THIRD-PARTY.txt"
  !insertmacro ${operation} "Qitu-source.zip"
  !insertmacro ${operation} "LICENSE"
  !insertmacro ${operation} "Uninstall.exe"
!macroend

; GetFileAttributesW must distinguish an absent file from access denied.
!macro Attributes path
  System::Call 'kernel32::GetFileAttributesW(w "${path}") i.r0 ?e'
  Pop $1
  ${If} $0 = -1
  ${AndIf} $1 <> 2
  ${AndIf} $1 <> 3
    !insertmacro Stop 5 "无法检查此位置，请确认当前用户有访问权限。$\r$\n${path}"
  ${EndIf}
!macroend

!macro Directory path
  !insertmacro Attributes "${path}"
  ${If} $0 <> -1
    IntOp $0 $0 & 0x410
    ${If} $0 <> 0x10
      !insertmacro Stop 5 "安装路径中已有同名文件或目录链接。请先检查该位置。$\r$\n${path}"
    ${EndIf}
  ${EndIf}
!macroend

!macro MustBeAbsent path
  !insertmacro Attributes "${path}"
  ${If} $0 <> -1
    !insertmacro Stop 5 "为保护已有内容，请先检查并移出以下文件或目录。$\r$\n${path}"
  ${EndIf}
!macroend

; Validate every path before the first change. Only files whose identity,
; last-write time and length match this user's recorded install can be replaced.
!macro Shared prefix
Function ${prefix}StampFile
  StrCpy $Stamp ""
  System::Call 'kernel32::GetFileAttributesW(w "$Target") i.r0 ?e'
  Pop $1
  ${If} $0 = -1
  ${AndIf} $1 <> 2
  ${AndIf} $1 <> 3
    Goto conflict
  ${EndIf}
  ${If} $0 = -1
    Return
  ${EndIf}
  IntOp $0 $0 & 0x411 ; reparse point, directory or read-only
  IntCmp $0 0 +2
  Goto conflict
  ; OPEN_EXISTING with write access detects a running executable without killing it.
  System::Call 'kernel32::CreateFileW(w "$Target",i 0x40000000,i 1,p 0,i 3,i 0x00200000,p 0) p.r0'
  ${If} $0 = -1
    StrCpy $Stamp "busy"
    Return
  ${EndIf}
  ; BY_HANDLE_FILE_INFORMATION consists of thirteen DWORDs.
  System::Alloc 52
  Pop $1
  System::Call 'kernel32::GetFileInformationByHandle(p r0,p r1) i.r2'
  System::Call 'kernel32::CloseHandle(p r0)'
  ${If} $2 = 0
    System::Free $1
    Goto conflict
  ${EndIf}
  System::Call '*$1(i,i,i,i,i,i.r2,i.r3,i.r4,i.r5,i.r6,i.r7,i.r8,i.r9)'
  System::Free $1
  ${If} $7 = 1
    StrCpy $Stamp "$4:$8:$9:$2:$3:$5:$6"
    Return
  ${EndIf}
conflict:
  StrCpy $Stamp "unsafe"
FunctionEnd

Function ${prefix}CheckFile
  Call ${prefix}StampFile
  ${If} $Stamp == "busy"
    !insertmacro Stop 32 "文件正被使用或无法写入。请退出栖图并关闭占用文件的程序后重试。$\r$\n$Target"
  ${ElseIf} $Stamp == "unsafe"
    !insertmacro Stop 5 "文件属性异常或存在其他链接。请先检查此文件。$\r$\n$Target"
  ${ElseIf} $Stamp != ""
    ReadRegStr $0 HKCU "${KEY}" "$Target"
    ${If} $Stamp != $0
      !insertmacro Stop 5 "此文件已更改，或来自其他安装。请先备份并移出该文件。$\r$\n$Target"
    ${EndIf}
  ${EndIf}
FunctionEnd

; Explorer may rewrite .lnk metadata. Read the saved path and arguments
; without resolving, saving or launching the shortcut. Preserve foreign links.
Function ${prefix}CheckLink
  StrCpy $Stamp "foreign"
  System::Call 'kernel32::GetFileAttributesW(w "$Target") i.r0 ?e'
  Pop $1
  ${If} $0 = -1
    ${If} $1 = 2
    ${OrIf} $1 = 3
      StrCpy $Stamp ""
    ${EndIf}
    Return
  ${EndIf}
  IntOp $0 $0 & 0x411
  ${If} $0 <> 0
  ${OrIf} $RecordedLink != $Target
    Return
  ${EndIf}
  !insertmacro ComHlpr_CreateInProcInstance ${CLSID_ShellLink} ${IID_IShellLink} r0 ""
  ${If} $0 P<> 0
    ${IUnknown::QueryInterface} $0 '("${IID_IPersistFile}",.r1)'
    ${If} $1 P<> 0
      ${IPersistFile::Load} $1 '("$Target",0x40).r2'
      ${If} $2 = 0
        ${IShellLink::GetPath} $0 '(.r3,${NSIS_MAX_STRLEN},0,4).r2'
        ${IShellLink::GetArguments} $0 '(.r4,${NSIS_MAX_STRLEN}).r5'
        ExpandEnvStrings $3 $3
        ${If} $2 = 0
        ${AndIf} $5 = 0
        ${AndIf} $3 == "$INSTDIR\Qitu.exe"
        ${AndIf} $4 == ""
          StrCpy $Stamp "owned"
        ${EndIf}
      ${EndIf}
      ${IUnknown::Release} $1 ""
    ${EndIf}
    ${IUnknown::Release} $0 ""
  ${EndIf}
FunctionEnd
!macroend
!insertmacro Shared ""
!insertmacro Shared "un."

!macro Check name
  StrCpy $Target "$INSTDIR\${name}"
  Call ${prefix}CheckFile
!macroend

!macro Init prefix
  SetShellVarContext current
  SetRegView 64
  !ifdef ARM64_APP
    ${IfNot} ${IsNativeARM64}
      !insertmacro Stop 5 "此版本需要 ARM64 Windows。"
    ${EndIf}
  !else
    ${IfNot} ${RunningX64}
      !insertmacro Stop 5 "此版本需要 64 位 Windows。"
    ${EndIf}
  !endif
  ${If} $LOCALAPPDATA == ""
  ${OrIf} "${START}" == ""
  ${OrIf} "${DESK}" == ""
    !insertmacro Stop 5 "无法定位当前用户的本地应用目录或快捷方式目录。"
  ${EndIf}
  !if "${prefix}" == "un."
    ${If} $INSTDIR != "${ROOT}"
      !insertmacro Stop 5 "卸载程序位置不匹配。请在 Windows 应用列表中卸载栖图。"
    ${EndIf}
  !endif
  StrCpy $INSTDIR "${ROOT}"
  ; Keep this handle open until the installer or uninstaller exits.
  System::Call 'kernel32::CreateMutexW(p 0,i 0,w "Local\${LOCK}") p.r0 ?e'
  Pop $1
  ${If} $0 = 0
  ${OrIf} $1 = 183
    !insertmacro Stop 32 "已有安装或卸载向导正在运行，请稍后重试。"
  ${EndIf}
!macroend

!macro Preflight prefix
  StrCpy $INSTDIR "${ROOT}"
  !insertmacro Directory "$LOCALAPPDATA"
  !ifdef TEST_ID
    !insertmacro Directory "${BASE}"
    !insertmacro Directory "${START}"
    !insertmacro Directory "${DESK}"
  !endif
  !insertmacro Directory "${BASE}\Programs"
  !insertmacro Directory "$INSTDIR"
  !insertmacro MustBeAbsent "$INSTDIR\Qitu.portable"
  !insertmacro MustBeAbsent "$INSTDIR\Data"
  !insertmacro MustBeAbsent "${STAGE}"
  System::Call 'advapi32::RegOpenKeyExW(p 0x80000001,w "${KEY}",i 0,i 0x101,*p .r0) i.r1'
  ${If} $1 = 0
    System::Call 'advapi32::RegCloseKey(p r0)'
    ReadRegStr $0 HKCU "${KEY}" "InstallLocation"
    ReadRegStr $1 HKCU "${KEY}" "Installer"
    ReadRegStr $OldVersion HKCU "${KEY}" "DisplayVersion"
    ${If} $0 != $INSTDIR
    ${OrIf} $1 != "Qitu.Setup.v1"
    ${OrIf} $OldVersion == ""
      !insertmacro Stop 5 "已有安装记录与当前位置不符，请先检查 Windows 应用列表中的栖图。"
    ${EndIf}
  ${Else}
    !if "${prefix}" == "un."
      !insertmacro Stop 5 "找不到当前用户的安装记录，已停止卸载。"
    !else
      ${If} $1 <> 2
        !insertmacro Stop 5 "无法读取当前用户的安装记录。"
      ${EndIf}
      !insertmacro MustBeAbsent "$INSTDIR"
    !endif
  ${EndIf}
  !insertmacro Files Check
  StrCpy $Target "${MENU_LINK}"
  ReadRegStr $RecordedLink HKCU "${KEY}" "MenuShortcut"
  Call ${prefix}CheckLink
  StrCpy $MenuState $Stamp
  StrCpy $DesktopState ""
  ReadRegStr $RecordedLink HKCU "${KEY}" "DesktopShortcut"
  ${If} $RecordedLink == "${DESK_LINK}"
  !if "${prefix}" == ""
  ${OrIf} ${SectionIsSelected} ${DESKTOP_SECTION}
  !endif
    StrCpy $Target "${DESK_LINK}"
    Call ${prefix}CheckLink
    StrCpy $DesktopState $Stamp
  ${EndIf}
!macroend

!macro RemoveRecord
  !insertmacro Files Forget
  DeleteRegValue HKCU "${KEY}" "MenuShortcut"
  DeleteRegValue HKCU "${KEY}" "DesktopShortcut"
  DeleteRegValue HKCU "${KEY}" "Installer"
  DeleteRegValue HKCU "${KEY}" "DisplayName"
  DeleteRegValue HKCU "${KEY}" "DisplayVersion"
  DeleteRegValue HKCU "${KEY}" "Publisher"
  DeleteRegValue HKCU "${KEY}" "InstallLocation"
  DeleteRegValue HKCU "${KEY}" "DisplayIcon"
  DeleteRegValue HKCU "${KEY}" "UninstallString"
  DeleteRegValue HKCU "${KEY}" "QuietUninstallString"
  DeleteRegValue HKCU "${KEY}" "NoModify"
  DeleteRegValue HKCU "${KEY}" "NoRepair"
  DeleteRegKey /ifempty HKCU "${KEY}"
!macroend

!macro Forget name
  DeleteRegValue HKCU "${KEY}" "$INSTDIR\${name}"
!macroend

; The two marker paths must still be absent after extraction. ERROR_FILE_NOT_FOUND
; is expected here: the new installation directory itself must already exist.
!macro StillAbsent name failure
  System::Call 'kernel32::GetFileAttributesW(w "$INSTDIR\${name}") i.r0 ?e'
  Pop $1
  ${If} $0 <> -1
  ${OrIf} $1 <> 2
    Goto ${failure}
  ${EndIf}
!macroend

; On a fresh install Rename never replaces a late arrival. During an update
; validate the file actually moved to backup, not just the preflight snapshot.
Var Published
!macro Replace name
  ${If} $OldVersion != ""
  ${AndIf} ${FileExists} "$INSTDIR\${name}"
    Rename "$INSTDIR\${name}" "${STAGE}\old-${name}"
    IfErrors rollback
    StrCpy $Target "${STAGE}\old-${name}"
    Call StampFile
    ReadRegStr $0 HKCU "${KEY}" "$INSTDIR\${name}"
    IfErrors rollback
    ${If} $Stamp == ""
    ${OrIf} $Stamp == "busy"
    ${OrIf} $Stamp == "unsafe"
    ${OrIf} $Stamp != $0
      Goto rollback
    ${EndIf}
  ${EndIf}
  Rename "${STAGE}\${name}" "$INSTDIR\${name}"
  IfErrors rollback
  IntOp $Published $Published + 1
!macroend

!macro Restore name
  ; Restore runs in the same order as Replace. Only a successfully moved
  ; prefix of the file list belongs to this attempt.
  ${If} $Published > 0
    Delete "$INSTDIR\${name}"
    IntOp $Published $Published - 1
  ${EndIf}
  ${If} $OldVersion != ""
  ${AndIf} ${FileExists} "${STAGE}\old-${name}"
    Rename "${STAGE}\old-${name}" "$INSTDIR\${name}"
  ${EndIf}
!macroend

!macro Discard name
  Delete "${STAGE}\${name}"
!macroend

!macro DiscardOld name
  Delete "${STAGE}\old-${name}"
!macroend

!macro Remove name
  Delete "$INSTDIR\${name}"
  IfErrors blocked
!macroend

Section "栖图和开始菜单快捷方式" Core
  SectionIn RO
SectionEnd
Section /o "创建桌面快捷方式" DESKTOP_SECTION
SectionEnd

Function .onInit
  !insertmacro Init ""
  ReadRegStr $0 HKCU "${KEY}" "DesktopShortcut"
  ${If} $0 == "${DESK_LINK}"
  ${AndIf} ${FileExists} "${DESK_LINK}"
    !insertmacro SelectSection ${DESKTOP_SECTION}
  ${EndIf}
FunctionEnd

Var Version
Var WantDesktop
Var MadeStart
Var MadeDesktop

; The desktop can be redirected to another drive. Use CopyFileW with
; bFailIfExists so a new link cannot overwrite one created while extracting.
!macro PublishLink dir link
  CreateDirectory "${dir}"
  IfErrors rollback
  System::Call 'kernel32::CopyFileW(w "$PLUGINSDIR\Qitu.lnk",w "${link}",i 1) i.r0'
  ${If} $0 = 0
    Goto rollback
  ${EndIf}
!macroend

!macro RemoveOwnLink link
  StrCpy $Target "${link}"
  StrCpy $RecordedLink $Target
  Call CheckLink
  ${If} $Stamp == "owned"
    Delete "${link}"
  ${EndIf}
!macroend

!macro RecordFile name
  StrCpy $Target "$INSTDIR\${name}"
  Call StampFile
  ${If} $Stamp == "unsafe"
  ${OrIf} $Stamp == "busy"
  ${OrIf} $Stamp == ""
    SetErrors
    Return
  ${EndIf}
  WriteRegStr HKCU "${KEY}" "$Target" "$Stamp"
  IfErrors 0 +3
  SetErrors
  Return
!macroend

!macro Staged name
  IfFileExists "${STAGE}\${name}" 0 failed
!macroend

Function Register
  ClearErrors
  !insertmacro Files RecordFile
  ${If} $MenuState != "foreign"
    WriteRegStr HKCU "${KEY}" "MenuShortcut" "${MENU_LINK}"
  ${Else}
    WriteRegStr HKCU "${KEY}" "MenuShortcut" ""
  ${EndIf}
  ${If} $WantDesktop == "1"
    WriteRegStr HKCU "${KEY}" "DesktopShortcut" "${DESK_LINK}"
  ${Else}
    WriteRegStr HKCU "${KEY}" "DesktopShortcut" ""
  ${EndIf}
  WriteRegStr HKCU "${KEY}" "Installer" "Qitu.Setup.v1"
  WriteRegStr HKCU "${KEY}" "DisplayName" "栖图"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "$Version"
  WriteRegStr HKCU "${KEY}" "Publisher" "LingYiCode"
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" '"$INSTDIR\Qitu.exe",0'
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
FunctionEnd

Section -Install
  !insertmacro Preflight ""
  ${If} $MenuState == "foreign"
  ${OrIf} $DesktopState == "foreign"
    MessageBox MB_ICONINFORMATION|MB_OK "已保留其他同名快捷方式。你可以直接打开 $INSTDIR\Qitu.exe。" /SD IDOK
  ${EndIf}
  StrCpy $WantDesktop "0"
  ${If} ${SectionIsSelected} ${DESKTOP_SECTION}
  ${AndIf} $DesktopState != "foreign"
    StrCpy $WantDesktop "1"
  ${EndIf}
  ${If} $OldVersion == ""
    CreateDirectory "${BASE}\Programs"
    System::Call 'kernel32::CreateDirectoryW(w "$INSTDIR",p 0) i.r0'
    ${If} $0 = 0
      !insertmacro Stop 5 "无法新建安装目录，请检查同名文件夹和目录权限。$\r$\n$INSTDIR"
    ${EndIf}
  ${Else}
    CreateDirectory "$INSTDIR"
  ${EndIf}
  System::Call 'kernel32::CreateDirectoryW(w "${STAGE}",p 0) i.r0'
  ${If} $0 = 0
    !insertmacro Stop 5 "无法创建安装临时目录。请检查可用空间和目录权限。$\r$\n$INSTDIR"
  ${EndIf}
  ClearErrors
  SetOutPath "${STAGE}"
  IfErrors failed
  SetOverwrite try
  File "..\Qitu.exe"
  File "..\Qitu-THIRD-PARTY.txt"
  File "..\Qitu-source.zip"
  File "..\LICENSE"
  WriteUninstaller "${STAGE}\Uninstall.exe"
  IfErrors failed
  !insertmacro Files Staged
  SetOutPath "$INSTDIR"
  IfErrors failed
  !insertmacro StillAbsent "Qitu.portable" failed
  !insertmacro StillAbsent "Data" failed
  StrCpy $Published 0
  !insertmacro Files Replace
  ${If} $MenuState == ""
  ${OrIf} $WantDesktop == "1"
    InitPluginsDir
    CreateShortcut "$PLUGINSDIR\Qitu.lnk" "$INSTDIR\Qitu.exe"
    IfErrors rollback
  ${EndIf}
  ${If} $MenuState == ""
    !insertmacro PublishLink "${START}" "${MENU_LINK}"
    StrCpy $MadeStart "1"
  ${EndIf}
  ${If} $WantDesktop == "1"
  ${AndIf} $DesktopState == ""
    !insertmacro PublishLink "${DESK}" "${DESK_LINK}"
    StrCpy $MadeDesktop "1"
  ${EndIf}
  !insertmacro StillAbsent "Qitu.portable" rollback
  !insertmacro StillAbsent "Data" rollback
  StrCpy $Version "${VERSION}"
  Call Register
  IfErrors rollback
  ${If} $WantDesktop == "0"
  ${AndIf} $DesktopState == "owned"
    !insertmacro RemoveOwnLink "${DESK_LINK}"
    IfErrors rollback
  ${EndIf}
  ${If} $OldVersion != ""
    !insertmacro Files DiscardOld
  ${EndIf}
  RMDir "${STAGE}"
  SetErrorLevel 0
  Goto done

rollback:
  ${If} $MadeStart == "1"
    !insertmacro RemoveOwnLink "${MENU_LINK}"
  ${EndIf}
  ${If} $MadeDesktop == "1"
    !insertmacro RemoveOwnLink "${DESK_LINK}"
  ${EndIf}
  !insertmacro Files Restore
  ${If} $Version != ""
    ${If} $OldVersion == ""
      !insertmacro RemoveRecord
    ${Else}
      StrCpy $Version $OldVersion
      StrCpy $WantDesktop "0"
      ${If} $DesktopState == "owned"
        StrCpy $WantDesktop "1"
      ${EndIf}
      Call Register
    ${EndIf}
  ${EndIf}
failed:
  SetOutPath "$TEMP"
  !insertmacro Files Discard
  RMDir "${STAGE}"
  ${If} $OldVersion == ""
    RMDir "$INSTDIR"
  ${EndIf}
  !insertmacro Stop 1 "安装未完成。请关闭栖图，检查可用空间和安装目录后重试。$\r$\n$INSTDIR"
done:
SectionEnd

Function un.onInit
  !insertmacro Init "un."
FunctionEnd

Section "Uninstall"
  !insertmacro Preflight "un."
  SetOutPath "$TEMP"
  ClearErrors
  ${If} $MenuState == "owned"
    Delete "${MENU_LINK}"
  ${EndIf}
  ${If} $DesktopState == "owned"
    Delete "${DESK_LINK}"
  ${EndIf}
  ; A shell extension can hold a shortcut even after ownership checks.
  ; Preserve the uninstaller and its registration until all other files go.
  IfErrors blocked
  !insertmacro Files Remove
  !insertmacro RemoveRecord
  ; Never recurse into unknown files, shortcuts, preferences or libraries.
  RMDir "$INSTDIR"
  SetErrorLevel 0
  Goto done
blocked:
  !insertmacro Stop 1 "有文件正被占用。请退出栖图并关闭占用文件的程序，然后重新卸载。"
done:
SectionEnd
