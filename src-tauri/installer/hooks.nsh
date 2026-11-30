!macro NSIS_HOOK_PREINSTALL
  SetDetailsPrint none
  SetCtlColors $HWNDPARENT 0xF4F4F6 0x0A0A0C
!macroend

!macro NSIS_HOOK_POSTINSTALL
  SetDetailsPrint lastused
!macroend
