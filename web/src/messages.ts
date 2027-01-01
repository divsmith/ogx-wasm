// Messages between the page and the machine worker.

export interface BootRequest {
  mcpx: File;
  bios: File;
  hdd?: File;
  disc?: File;
  /** Without one, a new console identity is generated. */
  eeprom?: File;
  options: BootOptions;
}

export interface BootOptions {
  /** 733 MHz cycles of virtual time per instruction. */
  cpi: number;
  /** Stop after this many instructions. */
  limit: number;
  /** Scripted buttons: `<button>@<virtual ms>,...`. */
  press: string;
  /** Wall clock at boot, in seconds since 1970. */
  time: number;
  /** Keep virtual time from running ahead of real time. */
  pace: boolean;
}

export interface Progress {
  type: 'progress';
  report: string;
  serial: string;
  stopped: boolean;
  seconds: number;
  instructions: number;
  virtualMs: number;
  /** Time from asking for each disc range until it was in the machine, in ms. */
  discFetchMs: number[];
  hddReads: number;
  hddMs: number;
}

export type WorkerMessage = Progress | { type: 'error'; message: string };
