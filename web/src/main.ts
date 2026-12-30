import './style.css';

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
