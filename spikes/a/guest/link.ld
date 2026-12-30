ENTRY(_start)
SECTIONS {
  . = 0x80010000;
  .text : { *start.o(.text*) *(.text*) }
  .rodata ALIGN(16) : { *(.rodata*) }
  .data ALIGN(16) : { *(.data*) }
  .bss ALIGN(16) : { *(.bss*) *(COMMON) }
  ASSERT(SIZEOF(.data) == 0 && SIZEOF(.bss) == 0, "guest must not use .data/.bss")
  /DISCARD/ : { *(.comment) *(.note*) *(.eh_frame) *(.llvm_addrsig) }
}
