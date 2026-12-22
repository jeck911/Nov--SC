; Composants Microsoft Visual C++ : pris chez Microsoft seulement s'ils manquent ou sont trop anciens.
!macro NSIS_HOOK_POSTINSTALL
  SetRegView 64
  ReadRegDWORD $0 HKLM "SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64" "Installed"
  ReadRegDWORD $1 HKLM "SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64" "Minor"
  SetRegView default
  ${If} $0 <> 1
  ${OrIf} $1 < 40
    DetailPrint "Composants Microsoft Visual C++..."
    nsExec::ExecToLog '"$WINDIR\Sysnative\curl.exe" -fsSL -o "$TEMP\nova-vc_redist.x64.exe" "https://aka.ms/vs/17/release/vc_redist.x64.exe"'
    Pop $0
    ${If} $0 == 0
      ExecWait '"$TEMP\nova-vc_redist.x64.exe" /install /passive /norestart' $0
    ${EndIf}
    Delete "$TEMP\nova-vc_redist.x64.exe"
    ${If} $0 <> 0
    ${AndIf} $0 <> 3010
    ${AndIf} $0 <> 1638
      MessageBox MB_OK|MB_ICONEXCLAMATION "Les composants Microsoft Visual C++ n'ont pas pu etre installes. Sans eux, Nova ne pourra ni ecouter ni parler. Installe-les depuis https://aka.ms/vs/17/release/vc_redist.x64.exe" /SD IDOK
    ${EndIf}
  ${EndIf}
!macroend

; A la desinstallation (pas pendant une mise a jour), propose d'effacer aussi les modeles telecharges.
; Une nouvelle version installee a la main peut desinstaller l'ancienne d'abord : il faut pouvoir les garder.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Effacer aussi la voix et l'IA telechargees (jusqu'a 3,8 Go) ? Reponds Non si tu vas reinstaller Nova." /SD IDYES IDNO garder
    RMDir /r "$INSTDIR\moteurs"
    garder:
    RMDir "$INSTDIR"
  ${EndIf}
!macroend
