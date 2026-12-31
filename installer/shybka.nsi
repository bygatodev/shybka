; Збірка: makensis installer/shybka.nsi (після cargo build --profile dist --workspace).
; Це внутрішня частина: вікно в стилі програми додає crates/setup.
; Встановлює лише для поточного користувача, прав адміністратора не треба.
Unicode true
!ifndef EXE
  !define EXE "..\target\dist\shybka.exe"
!endif
!ifndef OUT
  !define OUT "..\target\dist\payload.exe"
!endif
!ifndef DLL
  !define DLL "..\target\dist\shybka_thumb.dll"
!endif
!ifndef CAD
  !define CAD "..\target\dist\shybka_cad.dll"
!endif
!define VER "0.9.11"
!define THUMB "ShellEx\{E357FCCD-A995-4576-B01F-234630154E96}"
!define PROG "Shybka.Model"
!define CLS "Software\Classes"
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Shybka"
!include MUI2.nsh
!include LogicLib.nsh
!include FileFunc.nsh
!include Sections.nsh

Name "Shybka"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\Shybka"
InstallDirRegKey HKCU "Software\Shybka" "Dir"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ManifestDPIAware true
VIProductVersion "${VER}.0"
VIAddVersionKey /LANG=0 "ProductName" "Shybka"
VIAddVersionKey /LANG=0 "FileDescription" "Shybka Setup"
VIAddVersionKey /LANG=0 "CompanyName" "gato"
VIAddVersionKey /LANG=0 "FileVersion" "${VER}"
VIAddVersionKey /LANG=0 "LegalCopyright" "© 2026 gato"

!define MUI_ICON "..\assets\icon.ico"
!define MUI_UNICON "..\assets\icon.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "side.bmp"
!define MUI_COMPONENTSPAGE_SMALLDESC
!define MUI_FINISHPAGE_TEXT "$(T_FINISH)"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\shybka.exe"
!define MUI_FINISHPAGE_RUN_TEXT "$(T_RUN)"
!define MUI_FINISHPAGE_SHOWREADME
!define MUI_FINISHPAGE_SHOWREADME_TEXT "$(T_MAIN)"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION OpenDefaults
!define MUI_FINISHPAGE_SHOWREADME_NOTCHECKED
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
; Перша мова - запасна: для будь-якої Windows, крім української, буде англійська.
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Ukrainian"
!macro Text ID EN UK
  LangString ${ID} ${LANG_ENGLISH} "${EN}"
  LangString ${ID} ${LANG_UKRAINIAN} "${UK}"
!macroend
!insertmacro Text T_FINISH "Shybka is installed.$\r$\n$\r$\nThe second checkbox opens Windows settings: choose Shybka there for the file types you want." "Shybka встановлено.$\r$\n$\r$\nДруга позначка відкриє налаштування Windows: виберіть там Shybka для потрібних типів файлів."
!insertmacro Text T_RUN "Start Shybka" "Запустити Shybka"
!insertmacro Text T_MAIN "Make it the default for 3D files" "Зробити основною для 3D-файлів"
!insertmacro Text T_BUSY "Shybka is open. Close all its windows and click Retry." "Програма Shybka зараз відкрита. Закрийте всі її вікна й натисніть «Повторити»."
!insertmacro Text T_MODEL "3D model" "3D-модель"
!insertmacro Text T_MENU "Open in Shybka" "Відкрити в Shybka"
!insertmacro Text T_ABOUT "Fast 3D model viewer" "Швидкий переглядач 3D-моделей"
!insertmacro Text S_OPEN "Open with a double-click" "Подвійне клацання"
!insertmacro Text S_MENU "Right-click menu item" "Пункт у меню правої кнопки"
!insertmacro Text S_THUMB "Model previews in Explorer" "Прев'ю моделей у Провіднику"
!insertmacro Text S_DESK "Desktop shortcut" "Ярлик на робочому столі"
!insertmacro Text D_MAIN "The app itself and a Start menu shortcut." "Сама програма та ярлик у меню «Пуск»."
!insertmacro Text D_OPEN "STL, 3MF, OBJ, STEP, IGES, FBX and more. Formats of your CAD apps stay with them." "STL, 3MF, OBJ, STEP, IGES, FBX та інші. Формати ваших CAD-програм лишаються за ними."
!insertmacro Text D_MENU "Adds “Open in Shybka” for these files." "Пункт «Відкрити в Shybka» для файлів цих типів."
!insertmacro Text D_THUMB "Shows the model itself instead of a file icon." "Замість значка файлу видно саму модель."
!insertmacro Text D_DESK "An icon on the desktop." "Значок програми на робочому столі."

; EachExt: усі формати та їхні номери класів прев'ю.
!include formats.nsh
; Формати, які Shybka відкриває подвійним клацанням завжди.
!macro EachMain M
  !insertmacro ${M} "stl"
  !insertmacro ${M} "3mf"
  !insertmacro ${M} "obj"
  !insertmacro ${M} "ply"
  !insertmacro ${M} "off"
  !insertmacro ${M} "amf"
  !insertmacro ${M} "glb"
  !insertmacro ${M} "gltf"
  !insertmacro ${M} "step"
  !insertmacro ${M} "stp"
  !insertmacro ${M} "iges"
  !insertmacro ${M} "igs"
  !insertmacro ${M} "fbx"
  !insertmacro ${M} "dae"
  !insertmacro ${M} "3ds"
!macroend
; Решту беремо, лише якщо для неї на комп'ютері ще немає програми.
!macro AssocFree E ID
  ReadRegStr $0 HKCU "${CLS}\.${E}" ""
  ${If} $0 == ""
    ReadRegStr $0 HKCR ".${E}" ""
  ${EndIf}
  ${If} $0 == ""
    WriteRegStr HKCU "${CLS}\.${E}" "" "${PROG}"
  ${EndIf}
!macroend
!macro Thumb E ID
  WriteRegStr HKCU "${CLS}\CLSID\${ID}" "" "Shybka: прев'ю ${E}"
  WriteRegStr HKCU "${CLS}\CLSID\${ID}\InprocServer32" "" "$INSTDIR\shybka_thumb.dll"
  WriteRegStr HKCU "${CLS}\CLSID\${ID}\InprocServer32" "ThreadingModel" "Both"
  ; Чужий обробник прев'ю не чіпаємо.
  ReadRegStr $0 HKCU "${CLS}\.${E}\${THUMB}" ""
  ${If} $0 == ""
    ReadRegStr $0 HKCR ".${E}\${THUMB}" ""
  ${EndIf}
  StrCpy $1 $0 9
  ${If} $0 == ""
  ${OrIf} $1 == "{8E2F6D1A"
    WriteRegStr HKCU "${CLS}\.${E}\${THUMB}" "" "${ID}"
  ${EndIf}
!macroend
!macro NoThumb E ID
  ReadRegStr $0 HKCU "${CLS}\.${E}\${THUMB}" ""
  ${If} $0 == "${ID}"
    DeleteRegKey HKCU "${CLS}\.${E}\${THUMB}"
  ${EndIf}
  DeleteRegKey /ifempty HKCU "${CLS}\.${E}\ShellEx"
  DeleteRegKey HKCU "${CLS}\CLSID\${ID}"
!macroend
; Провідник може тримати бібліотеку: тоді стару відсуваємо вбік.
!macro FreeOne F
  ClearErrors
  Delete "$INSTDIR\${F}.dll"
  ${If} ${Errors}
    System::Call 'kernel32::GetTickCount() i .r9'
    Rename "$INSTDIR\${F}.dll" "$INSTDIR\${F}$9.old"
  ${EndIf}
!macroend
!macro FreeDll
  Delete "$INSTDIR\*.old"
  !insertmacro FreeOne "shybka_thumb"
  !insertmacro FreeOne "shybka_cad"
!macroend
; Попередню програму запам'ятовуємо, щоб повернути під час видалення.
!macro Assoc E
  ReadRegStr $0 HKCU "${CLS}\.${E}" ""
  ${If} $0 != "${PROG}"
    WriteRegStr HKCU "Software\Shybka\Previous" "${E}" "$0"
    WriteRegStr HKCU "${CLS}\.${E}" "" "${PROG}"
  ${EndIf}
!macroend
!macro Known E ID
  WriteRegStr HKCU "${CLS}\.${E}\OpenWithProgids" "${PROG}" ""
  WriteRegStr HKCU "${CLS}\Applications\shybka.exe\SupportedTypes" ".${E}" ""
  WriteRegStr HKCU "Software\Shybka\Capabilities\FileAssociations" ".${E}" "${PROG}"
!macroend
!macro Menu E ID
  WriteRegStr HKCU "${CLS}\SystemFileAssociations\.${E}\shell\Shybka" "" "$(T_MENU)"
  WriteRegStr HKCU "${CLS}\SystemFileAssociations\.${E}\shell\Shybka" "Icon" "$INSTDIR\shybka.exe,0"
  WriteRegStr HKCU "${CLS}\SystemFileAssociations\.${E}\shell\Shybka\command" "" '"$INSTDIR\shybka.exe" "%1"'
!macroend
!macro Forget E ID
  ReadRegStr $0 HKCU "${CLS}\.${E}" ""
  ${If} $0 == "${PROG}"
    ReadRegStr $1 HKCU "Software\Shybka\Previous" "${E}"
    ${If} $1 == ""
      DeleteRegValue HKCU "${CLS}\.${E}" ""
    ${Else}
      WriteRegStr HKCU "${CLS}\.${E}" "" "$1"
    ${EndIf}
  ${EndIf}
  DeleteRegValue HKCU "${CLS}\.${E}\OpenWithProgids" "${PROG}"
  DeleteRegKey /ifempty HKCU "${CLS}\.${E}\OpenWithProgids"
  DeleteRegKey HKCU "${CLS}\SystemFileAssociations\.${E}\shell\Shybka"
  DeleteRegKey /ifempty HKCU "${CLS}\SystemFileAssociations\.${E}\shell"
  DeleteRegKey /ifempty HKCU "${CLS}\SystemFileAssociations\.${E}"
!macroend
; Якщо програма відкрита, файл не замінити.
!macro WaitClosed LABEL
  ${LABEL}_try:
  ${If} ${FileExists} "$INSTDIR\shybka.exe"
    ClearErrors
    Delete "$INSTDIR\shybka.exe"
    ${If} ${Errors}
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(T_BUSY)" /SD IDCANCEL IDRETRY ${LABEL}_try
      Abort
    ${EndIf}
  ${EndIf}
!macroend

; До версії 0.6 програма звалася Oko3D. Переносимо налаштування й прибираємо її власним засобом видалення:
; він повертає попередні програми для файлів, і далі все йде як під час нового встановлення.
Function RemoveOko3D
  ReadRegStr $R1 HKCU "Software\Oko3D" "Dir"
  ${If} $R1 == ""
    Return
  ${EndIf}
  ${If} ${FileExists} "$APPDATA\Oko3D\*.*"
  ${AndIfNot} ${FileExists} "$APPDATA\Shybka\*.*"
    CreateDirectory "$APPDATA\Shybka"
    CopyFiles /SILENT "$APPDATA\Oko3D\*.txt" "$APPDATA\Shybka"
  ${EndIf}
  ${If} ${FileExists} "$R1\uninstall.exe"
    ; _?= змушує дочекатися кінця видалення.
    ExecWait '"$R1\uninstall.exe" /S _?=$R1' $R2
    ${If} $R2 == 0
      Delete "$R1\uninstall.exe"
      RMDir "$R1"
    ${EndIf}
  ${EndIf}
FunctionEnd

Section "Shybka" SecMain
  SectionIn RO
  !insertmacro WaitClosed inst
  Call RemoveOko3D
  SetOutPath "$INSTDIR"
  !insertmacro FreeDll
  File "/oname=shybka_thumb.dll" "${DLL}"
  File "/oname=shybka_cad.dll" "${CAD}"
  Delete "$INSTDIR\Ліцензії.txt"
  File "/oname=LICENSES.txt" "..\LICENSES.txt"
  File "/oname=LICENSE.txt" "..\LICENSE"
  File "/oname=NOTICE.txt" "..\NOTICE"
  File "/oname=shybka.exe" "${EXE}"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Shybka.lnk" "$INSTDIR\shybka.exe"
  WriteRegStr HKCU "Software\Shybka" "Dir" "$INSTDIR"
  WriteRegStr HKCU "Software\Shybka" "Language" "$LANGUAGE"
  WriteRegStr HKCU "${CLS}\${PROG}" "" "$(T_MODEL)"
  WriteRegStr HKCU "${CLS}\${PROG}\DefaultIcon" "" "$INSTDIR\shybka.exe,0"
  WriteRegStr HKCU "${CLS}\${PROG}\shell\open\command" "" '"$INSTDIR\shybka.exe" "%1"'
  WriteRegStr HKCU "${CLS}\Applications\shybka.exe" "FriendlyAppName" "Shybka"
  WriteRegStr HKCU "${CLS}\Applications\shybka.exe\shell\open\command" "" '"$INSTDIR\shybka.exe" "%1"'
  WriteRegStr HKCU "Software\Shybka\Capabilities" "ApplicationName" "Shybka"
  WriteRegStr HKCU "Software\Shybka\Capabilities" "ApplicationDescription" "$(T_ABOUT)"
  WriteRegStr HKCU "Software\RegisteredApplications" "Shybka" "Software\Shybka\Capabilities"
  ; Під час оновлення починаємо з чистого: вимкнене користувачем не має лишатися.
  !insertmacro EachExt Forget
  !insertmacro EachExt NoThumb
  Delete "$DESKTOP\Shybka.lnk"
  !insertmacro EachExt Known
  WriteRegStr HKCU "${UNKEY}" "DisplayName" "Shybka"
  WriteRegStr HKCU "${UNKEY}" "DisplayVersion" "${VER}"
  WriteRegStr HKCU "${UNKEY}" "Publisher" "gato"
  WriteRegStr HKCU "${UNKEY}" "DisplayIcon" "$INSTDIR\shybka.exe"
  WriteRegStr HKCU "${UNKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNKEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNKEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNKEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKCU "${UNKEY}" "EstimatedSize" $0
SectionEnd
Section "$(S_OPEN)" SecOpen
  !insertmacro EachMain Assoc
  !insertmacro EachExt AssocFree
SectionEnd
Section "$(S_MENU)" SecMenu
  !insertmacro EachExt Menu
SectionEnd
Section "$(S_THUMB)" SecThumb
  !insertmacro EachExt Thumb
SectionEnd
Section /o "$(S_DESK)" SecDesk
  CreateShortcut "$DESKTOP\Shybka.lnk" "$INSTDIR\shybka.exe"
SectionEnd
Section
  ; Мертві чужі обробники, вимкнений UAC, застарілі спільні бібліотеки: усе це перевіряє сама програма.
  ExecWait '"$INSTDIR\shybka.exe" --previews-setup'
  ; Провідник одразу бачить нові типи файлів.
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecMain} "$(D_MAIN)"
  !insertmacro MUI_DESCRIPTION_TEXT ${SecOpen} "$(D_OPEN)"
  !insertmacro MUI_DESCRIPTION_TEXT ${SecMenu} "$(D_MENU)"
  !insertmacro MUI_DESCRIPTION_TEXT ${SecThumb} "$(D_THUMB)"
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesk} "$(D_DESK)"
!insertmacro MUI_FUNCTION_DESCRIPTION_END

; Класи прев'ю потрібні 64-бітному Провіднику.
; Вибір, зроблений у вікні shybka-setup: /OPEN=0 /MENU=0 /THUMB=0 /DESK=1
!macro Option KEY SEC
  ClearErrors
  ${GetOptions} $R0 "/${KEY}=" $R1
  ${IfNot} ${Errors}
    ${If} $R1 == "0"
      !insertmacro UnselectSection ${SEC}
    ${Else}
      !insertmacro SelectSection ${SEC}
    ${EndIf}
  ${EndIf}
!macroend
Function .onInit
  SetRegView 64
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/LANG=" $R1
  ${IfNot} ${Errors}
    ${If} $R1 == "uk"
      StrCpy $LANGUAGE ${LANG_UKRAINIAN}
    ${Else}
      StrCpy $LANGUAGE ${LANG_ENGLISH}
    ${EndIf}
  ${EndIf}
  !insertmacro Option "OPEN" ${SecOpen}
  !insertmacro Option "MENU" ${SecMenu}
  !insertmacro Option "THUMB" ${SecThumb}
  !insertmacro Option "DESK" ${SecDesk}
FunctionEnd
Function un.onInit
  SetRegView 64
  ReadRegStr $R1 HKCU "Software\Shybka" "Language"
  ${If} $R1 != ""
    StrCpy $LANGUAGE $R1
  ${EndIf}
FunctionEnd

Function OpenDefaults
  ExecShell "open" "ms-settings:defaultapps?registeredAppUser=Shybka"
FunctionEnd

Section "Uninstall"
  ; Поки програма ще на місці, вона прибирає ремонт прев'ю, зроблений для всього комп'ютера.
  ${If} ${FileExists} "$INSTDIR\shybka.exe"
    ExecWait '"$INSTDIR\shybka.exe" --previews-remove'
  ${EndIf}
  !insertmacro WaitClosed un
  !insertmacro EachExt Forget
  !insertmacro EachExt NoThumb
  !insertmacro FreeDll
  DeleteRegKey HKCU "${CLS}\${PROG}"
  DeleteRegKey HKCU "${CLS}\Applications\shybka.exe"
  DeleteRegValue HKCU "Software\RegisteredApplications" "Shybka"
  DeleteRegKey HKCU "Software\Shybka"
  DeleteRegValue HKCU "Software\Microsoft\DirectX\UserGpuPreferences" "$INSTDIR\shybka.exe"
  DeleteRegKey HKCU "${UNKEY}"
  Delete "$SMPROGRAMS\Shybka.lnk"
  Delete "$DESKTOP\Shybka.lnk"
  Delete "$INSTDIR\LICENSES.txt"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\NOTICE.txt"
  RMDir /r "$APPDATA\Shybka"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd
