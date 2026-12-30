// Constants shared by the three threads.
export const W = 640, H = 480, FRAME_BYTES = W * H * 4;
export const MIB = 1024 * 1024;
// Layout of the shared WebAssembly.Memory ("guest RAM" stand-in).
export const SRC_OFF = 0, SRC_BYTES = 64 * MIB;
export const READBACK_OFF = SRC_OFF + SRC_BYTES;
export const PAGES = Math.ceil((READBACK_OFF + FRAME_BYTES) / 65536);
// Int32 control block.
export const REQ = 0, DONE = 1, MODE = 2, STATUS = 3, CHANNEL = 4;
export const MODE_RENDER = 0, MODE_COPY_ONLY = 1, MODE_UNDER_LOAD = 2;
export const TICK = 5; // Int32 slot: map strategy. 0 mapAsync, 1 mapAsync + tick, 2 mapSync
// Float64 slots (second SAB): renderer-side timestamps of the current request.
export const T_WAKE = 0, T_SUBMIT = 1, T_MAPPED = 2, T_DONE = 3;
export const now = () => performance.timeOrigin + performance.now();
// Frame n: clear colour and triangle colour (RGBA bytes).
export const clearColour = (n) => [n & 255, (n >> 8) & 255, 0x40, 255];
export const triColour = (n) => [255 - (n & 255), 255 - ((n >> 8) & 255), 0xc0, 255];
