; FST 2.40.0 (item 3): o updater lanca o instalador e o app
; sai logo em seguida; por instantes os dois coexistem e o
; CheckIfAppIsRunning do template NSIS abortava com
; "Permissoes insuficientes para fechar FST" mesmo com o
; app ja fechando. Este hook roda ANTES dessa conferencia
; e, so em atualizacao passiva/silenciosa, espera ate ~15s
; o FST.exe liberar (abrir em append so se ja existir).
; Instalacao manual interativa nao espera nada.
!macro NSIS_HOOK_PREINSTALL
  ${If} $PassiveMode == 1
  ${OrIf} ${Silent}
    StrCpy $R9 0
    fst_espera_exe:
      IfFileExists "$INSTDIR\FST.exe" 0 fst_exe_livre
      ClearErrors
      FileOpen $R8 "$INSTDIR\FST.exe" a
      IfErrors fst_exe_ocupado
      FileClose $R8
      Goto fst_exe_livre
      fst_exe_ocupado:
      IntOp $R9 $R9 + 1
      ${If} $R9 >= 30
        Goto fst_exe_livre
      ${EndIf}
      Sleep 500
      Goto fst_espera_exe
    fst_exe_livre:
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ${If} $PassiveMode == 1
  ${OrIf} ${Silent}
    StrCpy $R9 0
    fst_espera_exe_un:
      IfFileExists "$INSTDIR\FST.exe" 0 fst_exe_livre_un
      ClearErrors
      FileOpen $R8 "$INSTDIR\FST.exe" a
      IfErrors fst_exe_ocupado_un
      FileClose $R8
      Goto fst_exe_livre_un
      fst_exe_ocupado_un:
      IntOp $R9 $R9 + 1
      ${If} $R9 >= 30
        Goto fst_exe_livre_un
      ${EndIf}
      Sleep 500
      Goto fst_espera_exe_un
    fst_exe_livre_un:
  ${EndIf}
!macroend
