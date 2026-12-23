SECTIONS
{
  /* The kernel is loaded by the UEFI bootloader at its linked virtual
   * addresses via PT_LOAD program headers. */
  . = 0x100000;

  .text : {
    *(.text._start*)
    *(.text .text.*)
  }

  . = ALIGN(4096);
  .rodata : {
    *(.rodata .rodata.*)
  }

  . = ALIGN(4096);
  .data : {
    *(.data .data.*)
  }

  . = ALIGN(4096);
  .bss : {
    *(.bss .bss.*)
    *(COMMON)
  }

  /DISCARD/ : {
    *(.eh_frame)
    *(.eh_frame_hdr)
  }
}
