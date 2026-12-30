# Phase 0 decisions

Decisions required by the Phase 0 gate-failure policy and any scope/interpretation
choices. Gates are not silently weakened; every red gate is recorded with measured
numbers, the chosen fallback (or stop), and rationale.

## Baseline

- No gate failures recorded yet.
- Scope fixed to Phase 0 only. No Phase 1 implementation (CPU interpreter, devices,
  renderer backend) is started in this phase.

## 2026-12-29 — Plan conflicts found by research (not Spike gate failures; owner decision wanted)

### D-1 Supplied BIOS is modified; plan says "no bypass"
`Complex_4627.bin` is a modified retail BIOS. Plan §5 says region/media checks are
performed by the real kernel with no bypass. See `hardware-inventory.md` §13 #1.
Options: (a) amend §5 to "we emulate hardware faithfully and run whatever BIOS the user
supplies"; (b) require an unmodified retail BIOS, which per xemu's docs needs DVD
authentication that xemu does not implement. Lead recommendation: (a). **Open.**

### D-2 Serial output cannot be the Phase 1 boot signal as written
With the supplied BIOS in xemu 0.8.141 the serial file stayed empty through boot to the
dashboard. Phase 1a and the Phase 1 exit assume serial output from 1BL/2BL/nxdk.
Lead recommendation: use an I/O and SMC/LED write trace compared against xemu for boot
milestones, and have the nxdk "hello" program drive the UART itself. **Open.**
