; Ensure installer and uninstaller follow Windows Display Language (GetUserDefaultUILanguage)
; rather than Regional Format locale (GetUserDefaultLangID), and persist the chosen
; language so MUI_UNGETLANGUAGE never prompts or falls back to the wrong locale.

!define MUI_CUSTOMFUNCTION_GUIINIT QuotaPulse_SetOsDisplayLanguage
!define MUI_CUSTOMFUNCTION_UNGUIINIT un.QuotaPulse_SetOsDisplayLanguage

Function QuotaPulse_SetOsDisplayLanguage
  System::Call 'kernel32::GetUserDefaultUILanguage() i .r0'
  IntOp $1 $0 & 0x03FF
  ${If} $1 == 21
    StrCpy $LANGUAGE 1045
  ${Else}
    StrCpy $LANGUAGE 1033
  ${EndIf}
FunctionEnd

Function un.QuotaPulse_SetOsDisplayLanguage
  System::Call 'kernel32::GetUserDefaultUILanguage() i .r0'
  IntOp $1 $0 & 0x03FF
  ${If} $1 == 21
    StrCpy $LANGUAGE 1045
  ${Else}
    StrCpy $LANGUAGE 1033
  ${EndIf}
FunctionEnd

!macro NSIS_HOOK_POSTINSTALL
  Call QuotaPulse_SetOsDisplayLanguage
  WriteRegStr "${MUI_LANGDLL_REGISTRY_ROOT}" "${MUI_LANGDLL_REGISTRY_KEY}" "${MUI_LANGDLL_REGISTRY_VALUENAME}" "$LANGUAGE"
!macroend
