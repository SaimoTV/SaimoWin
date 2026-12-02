; Instalador do Saimo TV para Windows (NSIS). Montado por empacotar.sh:
;   makensis -DVERSAO=x.y.z -DORIGEM=dist/SaimoTV -DSAIDA=dist/SaimoTV-Windows-Instalador.exe scripts/instalador.nsi
;
; Instala só para o usuário (sem senha de administrador) em
; %LOCALAPPDATA%\Programs\Saimo TV, com atalhos no menu Iniciar e na área de
; trabalho, e aparece em Configurações > Aplicativos para desinstalar.
; Antes era um ZIP: quem abria o .exe de dentro do compactador ficava sem a
; DLL do mpv (o vídeo não abria) e sem o OpenGL por software (o app não abria).

Unicode true
SetCompressor /SOLID lzma
RequestExecutionLevel user

!include "MUI2.nsh"
!include "FileFunc.nsh"

!define NOME "Saimo TV"
!define EXE "Saimo TV.exe"
!define CHAVE_DESINST "Software\Microsoft\Windows\CurrentVersion\Uninstall\SaimoTV"

Name "${NOME}"
OutFile "${SAIDA}"
InstallDir "$LOCALAPPDATA\Programs\Saimo TV"
InstallDirRegKey HKCU "${CHAVE_DESINST}" "InstallLocation"
BrandingText "Saimo TV ${VERSAO}"

VIProductVersion "${VERSAO}.0"
VIAddVersionKey "ProductName" "${NOME}"
VIAddVersionKey "FileDescription" "Instalador do ${NOME}"
VIAddVersionKey "FileVersion" "${VERSAO}"
VIAddVersionKey "ProductVersion" "${VERSAO}"
VIAddVersionKey "CompanyName" "Saimo TV"
VIAddVersionKey "LegalCopyright" "Saimo TV"

!define MUI_ICON "${ICONE}"
!define MUI_UNICON "${ICONE}"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Abrir o Saimo TV agora"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "PortugueseBR"

; O app aberto segura o .exe e as DLLs: pede para fechar antes de copiar por
; cima. Antes era "taskkill /F" pelo nsExec, um padrão que antivírus olham com
; desconfiança (3.5.4); agora só confere se o arquivo está livre.
!macro FecharApp
  StrCpy $1 0
  tentar:
    IfFileExists "$INSTDIR\${EXE}" 0 livre
    ClearErrors
    FileOpen $0 "$INSTDIR\${EXE}" a
    IfErrors 0 aberto
      ; Atualização automática (/S): o app acabou de mandar fechar; espera até 20 s.
      IfSilent 0 perguntar
        IntOp $1 $1 + 1
        IntCmp $1 40 0 0 desistir
        Sleep 500
        Goto tentar
      desistir:
        Abort
      perguntar:
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "O Saimo TV está aberto. Feche o app e toque em Repetir." IDRETRY tentar
      Abort
    aberto:
    FileClose $0
  livre:
!macroend

Section "Saimo TV" SecPrincipal
  SectionIn RO
  !insertmacro FecharApp
  SetOutPath "$INSTDIR"
  ; Versão anterior: a pasta é trocada inteira (a do Mesa e as DLLs também).
  RMDir /r "$INSTDIR\mesa"
  ; Até a 3.5.4 o motor de torrent era um .exe à parte; agora vai dentro do app.
  Delete "$INSTDIR\saimo-torrent.exe"
  File /r "${ORIGEM}\*.*"

  WriteUninstaller "$INSTDIR\Desinstalar.exe"

  CreateDirectory "$SMPROGRAMS\Saimo TV"
  CreateShortcut "$SMPROGRAMS\Saimo TV\Saimo TV.lnk" "$INSTDIR\${EXE}"
  CreateShortcut "$SMPROGRAMS\Saimo TV\Desinstalar o Saimo TV.lnk" "$INSTDIR\Desinstalar.exe"
  CreateShortcut "$DESKTOP\Saimo TV.lnk" "$INSTDIR\${EXE}"

  WriteRegStr HKCU "${CHAVE_DESINST}" "DisplayName" "${NOME}"
  WriteRegStr HKCU "${CHAVE_DESINST}" "DisplayVersion" "${VERSAO}"
  WriteRegStr HKCU "${CHAVE_DESINST}" "Publisher" "Saimo TV"
  WriteRegStr HKCU "${CHAVE_DESINST}" "DisplayIcon" "$INSTDIR\${EXE}"
  WriteRegStr HKCU "${CHAVE_DESINST}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${CHAVE_DESINST}" "UninstallString" '"$INSTDIR\Desinstalar.exe"'
  WriteRegDWORD HKCU "${CHAVE_DESINST}" "NoModify" 1
  WriteRegDWORD HKCU "${CHAVE_DESINST}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${CHAVE_DESINST}" "EstimatedSize" "$0"
SectionEnd

; Atualização automática (o app roda o instalador com /S e fecha): no fim,
; abre o Saimo TV de novo, já na versão nova.
Function .onInstSuccess
  IfSilent 0 +2
    Exec '"$INSTDIR\${EXE}"'
FunctionEnd

; Não deu para instalar (o app não fechou a tempo): reabre a versão que já estava.
Function .onInstFailed
  IfSilent 0 +3
    IfFileExists "$INSTDIR\${EXE}" 0 +2
      Exec '"$INSTDIR\${EXE}"'
FunctionEnd

Section "Uninstall"
  !insertmacro FecharApp
  Delete "$DESKTOP\Saimo TV.lnk"
  RMDir /r "$SMPROGRAMS\Saimo TV"
  RMDir /r "$INSTDIR"
  DeleteRegKey HKCU "${CHAVE_DESINST}"
  MessageBox MB_YESNO|MB_ICONQUESTION "Apagar também seus favoritos, perfis e o ponto onde cada filme parou?" IDNO fim
    RMDir /r "$APPDATA\SaimoTV"
  fim:
SectionEnd
