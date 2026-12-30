// Page glue: wires the machine worker and I/O worker around one user-picked File.
const MAX_READ = 2 * 1024 * 1024;

window.spikeE = async ({ requests, gapMs = 0, checkFirst = 0 }) => {
  const file = document.getElementById('disc').files[0];
  if (!file) throw new Error('no file selected');
  if (!crossOriginIsolated) throw new Error('not cross-origin isolated');
  const ctrl = new SharedArrayBuffer(32);
  const data = new SharedArrayBuffer(MAX_READ);
  const { port1, port2 } = new MessageChannel();
  const io = new Worker('/io-worker.js');
  const machine = new Worker('/machine-worker.js');
  try {
    io.postMessage({ file, ctrl, data, port: port1 }, [port1]);
    const done = new Promise((resolve, reject) => {
      machine.onmessage = (e) => resolve(e.data);
      machine.onerror = (e) => reject(new Error(e.message));
      io.onerror = (e) => reject(new Error(e.message));
    });
    machine.postMessage({ port: port2, ctrl, data, requests, gapMs, checkFirst }, [port2]);
    return { fileSize: file.size, ...(await done) };
  } finally {
    io.terminate();
    machine.terminate();
  }
};
