SECTIONS {
  .text : { *(.text .text.*) }
  .data : { *(.data .data.* .rodata .rodata.*) }
  .bss : { *(.bss .bss.* COMMON) }
  /DISCARD/ : { *(.eh_frame* .note* .comment .llvm_addrsig) }
}
