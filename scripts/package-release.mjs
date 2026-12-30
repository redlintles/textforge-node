/**
 * Pack what is published, from an existing build (`npm run package` builds first):
 *
 *   release/platform/<package>-<version>.tgz  the addon of the current platform
 *   release/textforge-node-<version>.tgz      JavaScript and types, without an addon
 *
 * The main package pins every platform package in optionalDependencies, so npm installs
 * the one that matches. They are added here and not in package.json because `npm ci`
 * would need them in the lockfile before they are published. Nothing is published.
 */
import {cpSync,mkdirSync,mkdtempSync,readFileSync,rmSync,writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {npm} from './npm.mjs';
import {platforms} from './platforms.mjs';

const root=resolve('.'), release=join(root,'release');
const {name,version,description,license,type,main,module,types,exports,files,engines}=JSON.parse(readFileSync('package.json','utf8'));
const current=platforms.find(p=>p.os===process.platform&&p.cpu===process.arch);
if(!current)throw new Error(`No package is defined for ${process.platform}-${process.arch}; see scripts/platforms.mjs`);
const loader=readFileSync('ts/loader.cts','utf8');
const loaded=[...loader.matchAll(/require\('(textforge-node-[^']+)'\)/g)].map(match=>match[1]);
if(loaded.join()!==platforms.map(p=>p.name).join())throw new Error('ts/loader.cts and scripts/platforms.mjs list different packages');

function pack(manifest,entries,destination,readme) {
  const staging=mkdtempSync(join(tmpdir(),'textforge-package-'));
  try {
    for(const entry of entries)cpSync(join(root,entry),join(staging,entry),{recursive:true});
    if(readme)writeFileSync(join(staging,'README.md'),readme);
    writeFileSync(join(staging,'package.json'),JSON.stringify(manifest,null,2)+'\n');
    mkdirSync(destination,{recursive:true});
    npm(['pack','--pack-destination',destination],staging);
  } finally {
    rmSync(staging,{recursive:true,force:true});
  }
}
rmSync(release,{recursive:true,force:true});
const {name:platformName,os,cpu,libc}=current;
pack({name:platformName,version,description:`Native addon of ${name} for ${os} ${cpu}${libc?` (${libc})`:''}`,license,
  os:[os],cpu:[cpu],...(libc&&{libc:[libc]}),main:'native.node',files:['native.node','LICENSE-MIT','LICENSE-APACHE'],engines},
['native.node','LICENSE-MIT','LICENSE-APACHE'],join(release,'platform'),
`# ${platformName}\n\nNative addon of [${name}](https://www.npmjs.com/package/${name}), which installs it by itself.\nDo not depend on this package directly.\n`);
pack({name,version,description,license,type,main,module,types,exports,files,engines,
  optionalDependencies:Object.fromEntries(platforms.map(p=>[p.name,version]))},files,release);
