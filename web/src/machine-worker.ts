// Runs the machine in slices of about 1 ms, returning to the event loop between
// them so that disc reads can arrive. The hard disk image is read synchronously.

import coreUrl from '../../target/wasm32-unknown-unknown/release/xbox_web.wasm?url';
import type { BootRequest, WorkerMessage } from './messages';

declare class FileReaderSync {
  readAsArrayBuffer(blob: Blob): ArrayBuffer;
}

interface Core {
  memory: WebAssembly.Memory;
  reserve(length: number): number;
  release(at: number, length: number): void;
  create(
    roms: number,
    romsLength: number,
    eeprom: number,
    eepromLength: number,
    presses: number,
    pressesLength: number,
    hdd: number,
    disc: number,
    time: number,
    cpi: number,
    limit: number,
  ): number;
  run_slices(app: number, slices: number): number;
  fetch_len(app: number): number;
  fetch_offset(app: number): number;
  fetch_done(app: number, offset: number, data: number, length: number): void;
  instructions(app: number): number;
  virtual_ns(app: number): number;
  report(app: number): number;
  serial(app: number): number;
  text(app: number): number;
}

const SLICE_TARGET_MS = 1;
const PROGRESS_MS = 500;
/** Bytes of random data from which the core generates an EEPROM. */
const EEPROM_SEED = 55;

const post = (message: WorkerMessage) =>
  (self as unknown as { postMessage(m: WorkerMessage): void }).postMessage(message);

async function boot({ mcpx, bios, hdd, disc, eeprom, options }: BootRequest): Promise<void> {
  const files = new FileReaderSync();
  let core: Core;
  let lastLog = '';
  let hddReads = 0;
  let hddMs = 0;
  // Views are made per use: growing the memory detaches old ones.
  const bytes = (at: number, length: number) => new Uint8Array(core.memory.buffer, at, length);
  const string = (at: number, length: number) => new TextDecoder().decode(bytes(at, length));

  const imports = {
    host: {
      hdd_read(offset: number, to: number, length: number): number {
        const start = performance.now();
        try {
          const data = files.readAsArrayBuffer(hdd!.slice(offset, offset + length));
          if (data.byteLength !== length) return 0;
          bytes(to, length).set(new Uint8Array(data));
          return 1;
        } catch (error) {
          console.error('hard disk image:', error);
          return 0;
        } finally {
          hddReads++;
          hddMs += performance.now() - start;
        }
      },
      log(at: number, length: number): void {
        lastLog = string(at, length);
        console.warn(lastLog);
      },
    },
  };
  const { instance } = await WebAssembly.instantiateStreaming(fetch(coreUrl), imports);
  core = instance.exports as unknown as Core;

  const give = (data: Uint8Array) => {
    const at = core.reserve(data.length);
    bytes(at, data.length).set(data);
    return at;
  };
  const inputs = [
    new Uint8Array(await new Blob([mcpx, bios]).arrayBuffer()),
    eeprom
      ? new Uint8Array(await eeprom.arrayBuffer())
      : crypto.getRandomValues(new Uint8Array(EEPROM_SEED)),
    new TextEncoder().encode(options.press),
  ].map((data) => ({ at: give(data), length: data.length }));
  const [roms, image, presses] = inputs as [Input, Input, Input];
  const app = core.create(
    roms.at,
    roms.length,
    image.at,
    image.length,
    presses.at,
    presses.length,
    hdd?.size ?? 0,
    disc?.size ?? 0,
    options.time,
    options.cpi,
    options.limit,
  );
  for (const input of inputs) core.release(input.at, input.length);
  if (!app) throw new Error(lastLog || 'the machine could not be created');

  const discFetchMs: number[] = [];
  const fetchDisc = async (offset: number, length: number) => {
    const start = performance.now();
    let data: Uint8Array | undefined;
    try {
      data = new Uint8Array(await disc!.slice(offset, offset + length).arrayBuffer());
    } catch (error) {
      console.error(`disc read at ${offset}:`, error);
    }
    core.fetch_done(app, offset, data?.length === length ? give(data) : 0, length);
    discFetchMs.push(performance.now() - start);
  };

  const started = performance.now();
  let reported = started;
  let slices = 16;
  const readText = (length: number) => string(core.text(app), length);
  const progress = (stopped: boolean) => {
    const seconds = (performance.now() - started) / 1000;
    const report = readText(core.report(app));
    post({
      type: 'progress',
      report,
      serial: readText(core.serial(app)),
      stopped,
      seconds,
      instructions: core.instructions(app),
      virtualMs: core.virtual_ns(app) / 1e6,
      discFetchMs: stopped ? discFetchMs : [],
      hddReads,
      hddMs,
    });
  };
  const yielder = new MessageChannel();
  const fail = (error: unknown) =>
    post({ type: 'error', message: lastLog || (error instanceof Error ? error.message : String(error)) });
  yielder.port1.onmessage = () => {
    try {
      step();
    } catch (error) {
      fail(error);
    }
  };
  const step = () => {
    const before = performance.now();
    const stopped = core.run_slices(app, slices) !== 0;
    const after = performance.now();
    for (let length = core.fetch_len(app); length; length = core.fetch_len(app)) {
      void fetchDisc(core.fetch_offset(app), length).catch(fail);
    }
    if (stopped) return progress(true);
    const took = after - before;
    if (took > SLICE_TARGET_MS * 1.5) slices = Math.max(1, slices >> 1);
    else if (took < SLICE_TARGET_MS / 1.5) slices = Math.min(4096, slices * 2);
    if (after - reported > PROGRESS_MS) {
      reported = after;
      progress(false);
    }
    const ahead = core.virtual_ns(app) / 1e6 - (after - started);
    if (options.pace && ahead > 4) setTimeout(() => yielder.port2.postMessage(0), ahead);
    else yielder.port2.postMessage(0);
  };
  step();
}

interface Input {
  at: number;
  length: number;
}

self.onmessage = (event: MessageEvent<BootRequest>) => {
  boot(event.data).catch((error: unknown) =>
    post({ type: 'error', message: error instanceof Error ? error.message : String(error) }),
  );
};
