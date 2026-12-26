; 小米音箱控制 — NSIS 简体中文安装脚本
Unicode true
!include "MUI2.nsh"

!define APP_NAME "小米音箱控制"
!define APP_EXE  "小米音箱控制.exe"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\XiaomiSpeakerControl"

Name "${APP_NAME}"
!system 'cmd /c if not exist "out" mkdir "out"'
OutFile "out\XiaomiSpeakerControl-Setup-1.0.0.exe"
InstallDir "$LOCALAPPDATA\Programs\XiaomiSpeakerControl"
InstallDirRegKey HKCU "${UNINST_KEY}" "InstallLocation"
RequestExecutionLevel user
BrandingText "Xiaomi Speaker Control"

; 压缩与图标
SetCompressor /SOLID lzma
Icon "..\assets\icon.ico"
UninstallIcon "..\assets\icon.ico"

; 界面文本
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "立即启动 ${APP_NAME}"
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "SimpChinese"

Section "主程序" SecMain
    SectionIn RO
    ; 安装前结束正在运行的实例，避免文件占用
    nsExec::ExecToLog 'taskkill /F /IM "小米音箱控制.exe" /T'
    nsExec::ExecToLog 'taskkill /F /IM "xiaomi-speaker-control.exe" /T'
    Sleep 300

    SetOutPath "$INSTDIR"
    File "/oname=${APP_EXE}" "..\target\release\xiaomi-speaker-control.exe"
    File "使用说明.txt"

    ; 写入卸载信息与注册表
    WriteUninstaller "$INSTDIR\Uninstall.exe"
    WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP_NAME}"
    WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "1.0.0"
    WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "Xiaomi Speaker Control"
    WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE},0"
    WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
    WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1

    ; 快捷方式：桌面 + 开始菜单
    CreateDirectory "$SMPROGRAMS\${APP_NAME}"
    CreateShortcut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
    CreateShortcut "$SMPROGRAMS\${APP_NAME}\卸载 ${APP_NAME}.lnk" "$INSTDIR\Uninstall.exe"
    CreateShortcut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
SectionEnd

Section "Uninstall"
    nsExec::ExecToLog 'taskkill /F /IM "${APP_EXE}" /T'
    Sleep 300
    Delete "$DESKTOP\${APP_NAME}.lnk"
    RMDir /r "$SMPROGRAMS\${APP_NAME}"

    Delete "$INSTDIR\${APP_EXE}"
    Delete "$INSTDIR\使用说明.txt"
    Delete "$INSTDIR\config.json"
    Delete "$INSTDIR\Uninstall.exe"
    RMDir "$INSTDIR"

    DeleteRegKey HKCU "${UNINST_KEY}"
SectionEnd
