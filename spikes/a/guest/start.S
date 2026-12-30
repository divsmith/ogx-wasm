/* Entry: ECX = iteration count (set by the host). Result left in EAX, then HLT. */
  .text
  .globl _start
_start:
  movl $0x80400000, %esp
  xorl %ebp, %ebp
  pushl %ecx
  call kmain
  hlt
