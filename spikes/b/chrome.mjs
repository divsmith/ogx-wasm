import { writeFileSync } from 'node:fs';
import { runInChrome } from '../a/chrome.mjs';

writeFileSync(new URL('./results/chrome.json', import.meta.url), JSON.stringify(await runInChrome('/b/worker.mjs'), null, 1));
