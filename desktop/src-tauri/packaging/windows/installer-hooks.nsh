!macro NSIS_HOOK_POSTINSTALL
  ; Persist the language chosen in the NSIS installer wizard into a one-shot handoff file
  ; consumed by LyricsAnywhere on its next launch so app UI and tray match the chosen language.
  StrCpy $R0 ""
  StrCmp $LANGUAGE 1033 la_lang_en la_check_zh
la_lang_en:
  StrCpy $R0 "en"
  Goto la_write_locale
la_check_zh:
  StrCmp $LANGUAGE 2052 la_lang_zh la_check_ja
la_lang_zh:
  StrCpy $R0 "zh-CN"
  Goto la_write_locale
la_check_ja:
  StrCmp $LANGUAGE 1041 la_lang_ja la_done_locale
la_lang_ja:
  StrCpy $R0 "ja"
la_write_locale:
  CreateDirectory "$APPDATA\LyricsAnywhere\data"
  FileOpen $R1 "$APPDATA\LyricsAnywhere\data\installer-locale.txt" w
  FileWrite $R1 $R0
  FileClose $R1
la_done_locale:
!macroend
