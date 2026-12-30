import type * as Native from './native-types.js';
import {existsSync} from 'node:fs';
import {join} from 'node:path';

/**
 * Packages with the native addon, by `process.platform`-`process.arch`; the same list as
 * scripts/platforms.mjs. The requires are literal so that bundlers can trace them.
 */
const packages: Readonly<Record<string, () => unknown>> = {
  'linux-x64': () => require('textforge-node-linux-x64-gnu'),
  'win32-x64': () => require('textforge-node-win32-x64-msvc'),
  'darwin-arm64': () => require('textforge-node-darwin-arm64'),
};
function load(): unknown {
  // A source checkout uses the addon `npm run build` made; the published package has none.
  const local = join(__dirname, '../../native.node');
  if (existsSync(local)) return require(local);
  const platform = `${process.platform}-${process.arch}`;
  const addon = packages[platform];
  if (!addon) throw new Error(`textforge-node has no native addon for ${platform}; supported: ${Object.keys(packages).join(', ')}`);
  try {
    return addon();
  } catch (cause) {
    // Any other error (such as an incompatible libc) explains itself.
    if ((cause as NodeJS.ErrnoException).code !== 'MODULE_NOT_FOUND') throw cause;
    throw new Error(
      `the textforge-node package for ${platform} is not installed; reinstall without --omit=optional, on this platform`
      + (process.platform === 'linux' ? ' (glibc only; musl is not supported)' : ''), {cause});
  }
}
const native = load() as typeof Native;
export = native;
