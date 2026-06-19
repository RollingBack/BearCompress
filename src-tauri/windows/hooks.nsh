; BearCompress NSIS hooks — 卸载前清理 HKCU 注册表项
!macro NSIS_HOOK_PREUNINSTALL
  ; 可执行文件尚未删除，调用内置取消注册
  ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --unregister-shell'
!macroend
