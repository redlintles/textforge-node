/** Run npm through Node, which preserves paths containing spaces on Windows too. */
import {existsSync} from 'node:fs';
import {dirname,join} from 'node:path';
import {execFileSync} from 'node:child_process';
const cli=[process.env.npm_execpath,
  join(dirname(process.execPath),'node_modules/npm/bin/npm-cli.js'),
  join(dirname(process.execPath),'../lib/node_modules/npm/bin/npm-cli.js')].find(file=>file&&existsSync(file));
if(!cli)throw new Error('Cannot locate npm; run this script through npm run');
export function npm(args,cwd) {
  execFileSync(process.execPath,[cli,...args],{cwd,stdio:'inherit'});
}
