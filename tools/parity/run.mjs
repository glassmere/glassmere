// Runs the parity bench: each framework's runner, then the report.
//
//   node run.mjs                  everything that is installed
//   node run.mjs --skip qt        leave one out (web, qt, glassmere, or the same with ' perf')
//   PARITY_ROWS=100,1000 node run.mjs      the list sizes the performance runs use
//   PARITY_PYTHON=/path/to/python node run.mjs      the Python that has PySide6
import { spawnSync } from 'node:child_process';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const skipAt = args.indexOf('--skip');
const skip = skipAt >= 0 ? args[skipAt + 1].split(',') : [];
const out = join(here, 'out');
const python = process.env.PARITY_PYTHON ?? (process.platform === 'win32' ? 'python' : 'python3');
const xvfb = process.platform === 'linux' && !process.env.DISPLAY ? ['xvfb-run', ['-a']] : null;

function step(name, command, argv, options = {}) {
  if (skip.includes(name)) {
    console.log(`skipping ${name}`);
    return true;
  }
  console.log(`\n== ${name}`);
  const result = spawnSync(command, argv, { stdio: 'inherit', cwd: here, ...options });
  if (result.status !== 0) {
    console.error(`${name} did not finish (exit ${result.status ?? result.error?.message}); the report goes on without it.`);
  }
  return result.status === 0;
}

step('web', process.execPath, [join(here, 'web', 'run.mjs'), '--out', join(out, 'web')]);
step('qt', python, [join(here, 'qt', 'run.py'), '--out', join(out, 'qt')], {
  env: { ...process.env, QT_QPA_PLATFORM: process.env.QT_QPA_PLATFORM ?? 'offscreen' },
});
step('glassmere', 'cargo', [
  'run', '--release', '--quiet', '--manifest-path', join(here, 'glassmere', 'Cargo.toml'), '--', '--out', join(out, 'glassmere'),
]);
step('web perf', process.execPath, [join(here, 'web', 'perf.mjs'), '--out', join(out, 'web')]);
step('qt perf', python, [join(here, 'qt', 'perf.py'), '--out', join(out, 'qt')], {
  env: { ...process.env, QT_QPA_PLATFORM: process.env.QT_QPA_PLATFORM ?? 'offscreen' },
});
step('glassmere perf', 'cargo', [
  'run', '--release', '--quiet', '--manifest-path', join(here, 'glassmere', 'Cargo.toml'), '--', '--perf', '--out', join(out, 'glassmere'),
]);
// A runner that is not installed is left out, but without the report there is no result.
if (step('report', process.execPath, [join(here, 'report.mjs'), out])) {
  console.log(`\nOpen ${join(out, 'report.html')}`);
} else {
  process.exitCode = 1;
}
