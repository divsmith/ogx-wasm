// Consumes a mono frame counter ring from shared memory and outputs silence.
class Ring extends AudioWorkletProcessor {
  constructor(o) { super(); this.ctl = new Int32Array(o.processorOptions.sab); }
  process(_in, outputs) {
    const c = this.ctl, n = outputs[0][0].length;
    const avail = Atomics.load(c, 0) - Atomics.load(c, 1);   // written - read
    Atomics.store(c, 3, n);
    if (avail >= n) Atomics.add(c, 1, n); else if (Atomics.load(c, 0) > 0) Atomics.add(c, 2, 1);
    Atomics.add(c, 4, 1); Atomics.notify(c, 4);
    return true;
  }
}
registerProcessor('ring', Ring);
