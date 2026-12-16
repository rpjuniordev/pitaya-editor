; Acréscimos do Pitaya ao instalador do Tauri: página para escolher a pasta da biblioteca.
; Ela vem depois da cópia dos arquivos e antes da tela final.
; O app lê a escolha em HKCU\Software\Pitaya Editor\Biblioteca (comando biblioteca_do_instalador).
; A desinstalação não apaga nem a biblioteca nem essa escolha.
!include nsDialogs.nsh
!include LogicLib.nsh

Var PitayaBiblioteca
Var PitayaCampo

!macro PitayaLerBiblioteca
  ReadRegStr $PitayaBiblioteca HKCU "Software\Pitaya Editor" "Biblioteca"
  ${If} $PitayaBiblioteca == ""
    ; quem já usava o Pitaya antes do instalador tem as músicas aqui
    ${If} ${FileExists} "C:\Pitaya\biblioteca\*.*"
      StrCpy $PitayaBiblioteca "C:\Pitaya\biblioteca"
    ${Else}
      StrCpy $PitayaBiblioteca "$PROFILE\Pitaya\Biblioteca"
    ${EndIf}
  ${EndIf}
!macroend

; Instalação silenciosa: não há página, então vale a pasta anterior ou a padrão
!macro NSIS_HOOK_POSTINSTALL
  ${If} ${Silent}
  ${OrIf} $PassiveMode = 1
    !insertmacro PitayaLerBiblioteca
    CreateDirectory "$PitayaBiblioteca"
    WriteRegStr HKCU "Software\Pitaya Editor" "Biblioteca" "$PitayaBiblioteca"
  ${EndIf}
!macroend

; O Tauri insere este trecho logo antes da tela final
!macro NSIS_HOOK_PREFINISHPAGE
  Page custom PitayaPagina PitayaPaginaSair
!macroend

Function PitayaProcurar
  Pop $0
  ${NSD_GetText} $PitayaCampo $0
  nsDialogs::SelectFolderDialog "Pasta da biblioteca" "$0"
  Pop $0
  ${If} $0 != error
    ${NSD_SetText} $PitayaCampo "$0"
  ${EndIf}
FunctionEnd

Function PitayaPagina
  ClearErrors
  ${GetParameters} $0
  ${GetOptions} $0 "/P" $1
  ${IfNot} ${Errors}
    Abort
  ${EndIf}
  ${If} $PitayaBiblioteca == ""
    !insertmacro PitayaLerBiblioteca
  ${EndIf}
  !insertmacro MUI_HEADER_TEXT "Pasta da biblioteca" "Escolha onde as suas músicas vão ficar guardadas."
  nsDialogs::Create 1018
  Pop $0
  ${If} $0 == error
    Abort
  ${EndIf}
  ${NSD_CreateLabel} 0 0 100% 40u "Cada música ocupa perto de 70 MB, então escolha um lugar com espaço. Se a pasta já tiver músicas do Pitaya, elas aparecem no programa.$\r$\n$\r$\nDá para mudar depois, dentro do programa, no botão Alterar."
  Pop $0
  ${NSD_CreateLabel} 0 50u 100% 10u "Pasta da biblioteca:"
  Pop $0
  ${NSD_CreateText} 0 62u 76% 13u "$PitayaBiblioteca"
  Pop $PitayaCampo
  ${NSD_CreateButton} 78% 61u 22% 15u "Procurar..."
  Pop $0
  ${NSD_OnClick} $0 PitayaProcurar
  ; os arquivos já foram copiados: não há para onde voltar
  GetDlgItem $0 $HWNDPARENT 3
  EnableWindow $0 0
  nsDialogs::Show
FunctionEnd

Function PitayaPaginaSair
  ${NSD_GetText} $PitayaCampo $0
  ; só caminho completo: "D:\Pasta" ou "\\servidor\pasta"
  StrCpy $1 $0 2 1
  StrCpy $2 $0 2
  ${If} $1 != ":\"
  ${AndIf} $2 != "\\"
    MessageBox MB_ICONEXCLAMATION "Digite o caminho completo da pasta, por exemplo D:\Pitaya\Biblioteca."
    Abort
  ${EndIf}
  CreateDirectory "$0"
  ${IfNot} ${FileExists} "$0\*.*"
    MessageBox MB_ICONEXCLAMATION "Não consegui criar esta pasta. Escolha outra."
    Abort
  ${EndIf}
  StrCpy $PitayaBiblioteca $0
  WriteRegStr HKCU "Software\Pitaya Editor" "Biblioteca" "$PitayaBiblioteca"
FunctionEnd