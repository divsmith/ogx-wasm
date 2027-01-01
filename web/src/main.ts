import './style.css';
import type { BootRequest, WorkerMessage } from './messages';

function setCheck(name: string, ok: boolean, detail: string): void {
  const row = document.querySelector<HTMLElement>(`[data-check="${name}"]`);
  if (!row) return;
  row.dataset.ok = String(ok);
  const value = row.querySelector('strong');
  if (value) value.textContent = detail;
}

setCheck(
  'isolation',
  crossOriginIsolated,
  crossOriginIsolated ? 'crossOriginIsolated' : 'not isolated (COOP/COEP missing)',
);

const hasSab = typeof SharedArrayBuffer === 'function';
setCheck('sab', hasSab, hasSab ? 'available' : 'unavailable');

const hasWebGpu = 'gpu' in navigator && navigator.gpu !== undefined;
if (!hasWebGpu) {
  setCheck('webgpu', false, 'navigator.gpu unavailable');
} else {
  void navigator.gpu
    .requestAdapter()
    .then(async (adapter) => {
      if (!adapter) {
        setCheck('webgpu', false, 'no adapter');
        return;
      }
      const info = adapter.info;
      const label = [info?.vendor, info?.architecture].filter(Boolean).join(' ');
      setCheck('webgpu', true, label || 'adapter available');
    })
    .catch((error: unknown) => {
      setCheck('webgpu', false, error instanceof Error ? error.message : 'adapter request failed');
    });
}

const form = document.querySelector<HTMLFormElement>('#boot')!;
const state = document.querySelector<HTMLElement>('#state')!;
const report = document.querySelector<HTMLElement>('#report')!;
const serial = document.querySelector<HTMLElement>('#serial')!;

/** Settings for tests and debugging come from the address: `?cpi=8&press=a@3000`. */
function bootRequest(): BootRequest {
  const files = new FormData(form);
  const file = (name: string) => {
    const f = files.get(name);
    return f instanceof File && f.size > 0 ? f : undefined;
  };
  const query = new URLSearchParams(location.search);
  const number = (name: string, fallback: number) => {
    const n = Number(query.get(name) ?? fallback);
    if (!Number.isFinite(n) || n < 0) throw new Error(`${name}: not a valid number`);
    return n;
  };
  const mcpx = file('mcpx');
  const bios = file('bios');
  if (!mcpx || !bios) throw new Error('The boot ROM and the BIOS are needed.');
  return {
    mcpx,
    bios,
    hdd: file('hdd'),
    disc: file('disc'),
    eeprom: file('eeprom'),
    options: {
      cpi: number('cpi', 8),
      limit: number('limit', Number.MAX_SAFE_INTEGER),
      press: query.get('press') ?? '',
      time: number('time', Math.floor(Date.now() / 1000)),
      pace: query.get('pace') !== '0',
    },
  };
}

let worker: Worker | undefined;
form.addEventListener('submit', (event) => {
  event.preventDefault();
  const fail = (message: string) => {
    state.textContent = `Stopped: ${message}`;
    state.dataset.state = 'error';
  };
  let request: BootRequest;
  try {
    request = bootRequest();
  } catch (error) {
    fail(error instanceof Error ? error.message : String(error));
    return;
  }
  worker?.terminate();
  worker = new Worker(new URL('./machine-worker.ts', import.meta.url), { type: 'module' });
  worker.onerror = (e) => fail(e.message || 'the machine worker could not start');
  worker.onmessage = ({ data }: MessageEvent<WorkerMessage>) => {
    if (data.type === 'error') {
      fail(data.message);
      return;
    }
    const mips = data.instructions / data.seconds / 1e6;
    const speed = data.virtualMs / data.seconds / 10;
    state.textContent = `${data.stopped ? 'Stopped' : 'Running'}: ${mips.toFixed(0)} million instructions per second, ${speed.toFixed(0)} % of real time`;
    state.dataset.state = data.stopped ? 'stopped' : 'running';
    report.textContent = data.report;
    serial.textContent = data.serial;
    if (data.stopped) window.dispatchEvent(new CustomEvent('machine-stopped', { detail: data }));
  };
  state.textContent = 'Starting…';
  state.dataset.state = 'starting';
  worker.postMessage(request);
});
