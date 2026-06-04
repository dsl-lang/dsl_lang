; DSL-Lang Windows Installer (NSIS)
; Built by .github/workflows/release.yml
; Requires: NSIS + EnVar plugin (https://nsis.sourceforge.io/EnVar_plug-in)

!define PRODUCT_NAME      "DSL-Lang"
!define PRODUCT_VERSION   "VERSION_PLACEHOLDER"
!define PRODUCT_PUBLISHER "DSL-Lang Project"
!define PRODUCT_URL       "https://github.com/samantsagar/dsl_language"
!define INSTALL_REG_KEY   "Software\Microsoft\Windows\CurrentVersion\Uninstall\DSLLang"
!define INSTALL_DIR       "$PROGRAMFILES64\DSL-Lang"

Name "${PRODUCT_NAME} ${PRODUCT_VERSION}"
OutFile "dsl-lang-setup.exe"
InstallDir "${INSTALL_DIR}"
InstallDirRegKey HKLM "${INSTALL_REG_KEY}" "InstallLocation"
RequestExecutionLevel admin
SetCompressor /SOLID lzma

;------------------------------------------------
; Pages
;------------------------------------------------
Page directory
Page instfiles
UninstPage instfiles

;------------------------------------------------
; Installer section
;------------------------------------------------
Section "DSL-Lang (required)" SecMain
  SectionIn RO
  SetOutPath "$INSTDIR\bin"

  ; Binaries (placed here by the CI step before calling makensis)
  File "dsl-lang.exe"
  File /nonfatal "dsl-pkg.exe"

  ; 'dsl.exe' — short alias so users can type 'dsl script.dsl' instead of 'dsl-lang script.dsl'
  CopyFiles "$INSTDIR\bin\dsl-lang.exe" "$INSTDIR\bin\dsl.exe"

  ; Write uninstaller
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  ; Add to system PATH using EnVar plugin
  EnVar::SetHKLM
  EnVar::AddValue "PATH" "$INSTDIR\bin"
  Pop $0

  ; Register in Add/Remove Programs
  WriteRegStr   HKLM "${INSTALL_REG_KEY}" "DisplayName"     "${PRODUCT_NAME} ${PRODUCT_VERSION}"
  WriteRegStr   HKLM "${INSTALL_REG_KEY}" "DisplayVersion"  "${PRODUCT_VERSION}"
  WriteRegStr   HKLM "${INSTALL_REG_KEY}" "Publisher"       "${PRODUCT_PUBLISHER}"
  WriteRegStr   HKLM "${INSTALL_REG_KEY}" "URLInfoAbout"    "${PRODUCT_URL}"
  WriteRegStr   HKLM "${INSTALL_REG_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr   HKLM "${INSTALL_REG_KEY}" "UninstallString" "$INSTDIR\Uninstall.exe"
  WriteRegDWORD HKLM "${INSTALL_REG_KEY}" "NoModify"        1
  WriteRegDWORD HKLM "${INSTALL_REG_KEY}" "NoRepair"        1

  ; Notify Windows that PATH has changed
  SendMessage ${HWND_BROADCAST} ${WM_SETTINGCHANGE} 0 "STR:Environment" /TIMEOUT=2000
SectionEnd

;------------------------------------------------
; Uninstaller section
;------------------------------------------------
Section "Uninstall"
  ; Remove binaries
  Delete "$INSTDIR\bin\dsl-lang.exe"
  Delete "$INSTDIR\bin\dsl-pkg.exe"
  Delete "$INSTDIR\bin\dsl.exe"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir  "$INSTDIR\bin"
  RMDir  "$INSTDIR"

  ; Remove from PATH
  EnVar::SetHKLM
  EnVar::DeleteValue "PATH" "$INSTDIR\bin"
  Pop $0

  ; Remove from Add/Remove Programs
  DeleteRegKey HKLM "${INSTALL_REG_KEY}"

  SendMessage ${HWND_BROADCAST} ${WM_SETTINGCHANGE} 0 "STR:Environment" /TIMEOUT=2000
SectionEnd
