//! The interface between the CPU core and the machine. All addresses are physical.

/// Implemented by the machine; the CPU is generic over it.
pub trait Bus {
    /// Read `size` (1, 2 or 4) bytes, little-endian, zero-extended. The CPU never
    /// passes an access that crosses a 4 KB page.
    fn mem_read(&mut self, paddr: u32, size: u8) -> u32;
    /// The 16 bytes at `paddr`, if they are plain memory. Lets the CPU fetch code
    /// without one read per byte.
    fn code(&mut self, _paddr: u32) -> Option<[u8; 16]> {
        None
    }
    /// Write the low `size` (1, 2 or 4) bytes of `value`.
    fn mem_write(&mut self, paddr: u32, size: u8, value: u32);
    fn io_read(&mut self, port: u16, size: u8) -> u32;
    fn io_write(&mut self, port: u16, size: u8, value: u32);
    /// Time stamp counter (733,333,333 Hz of virtual time).
    fn tsc(&mut self) -> u64;
    /// True while the interrupt controller asserts INTR.
    fn irq_pending(&mut self) -> bool;
    /// Interrupt acknowledge cycle: returns the vector and updates the controller.
    fn irq_ack(&mut self) -> u8;
}
