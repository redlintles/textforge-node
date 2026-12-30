/** Install the tarballs to publish, main and platform, in a clean project and test them there. */
import assert from 'node:assert/strict';
import {existsSync,mkdtempSync,readFileSync,writeFileSync,readdirSync,rmSync,mkdirSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {execFileSync,spawnSync} from 'node:child_process';
import {npm} from './npm.mjs';
import {platforms} from './platforms.mjs';
const root=resolve('.');
const temporary=mkdtempSync(join(tmpdir(),'textforge distribution '));
function run(command,args,cwd) {
  execFileSync(command,args,{cwd,stdio:'inherit'});
}
try {
  let build=root;
  if(process.argv.includes('--source')) {
    run(process.platform==='win32'?'python':'python3',['scripts/source-archive.py',join(temporary,'source.tar.gz'),join(temporary,'source')],root);
    build=join(temporary,'source');
    npm(['ci','--ignore-scripts','--no-audit','--no-fund'],build);
  }
  const manifest=JSON.parse(readFileSync(join(build,'package.json'),'utf8'));
  // Exactly the maintainer workflow; CI uploads these tarballs for publishing.
  npm(['run','package'],build);
  const release=join(build,'release');
  const archives=[release,join(release,'platform')].map(directory=>{
    const found=readdirSync(directory).filter(p=>p.endsWith('.tgz'));
    assert.equal(found.length,1,`one tarball in ${directory}`);
    return join(directory,found[0]);
  });
  const consumer=join(temporary,'consumer');mkdirSync(consumer);
  writeFileSync(join(consumer,'package.json'),'{"private":true,"type":"module"}\n');
  // The packages of the other platforms are optional: absent from the registry or not, they are skipped.
  npm(['install','--ignore-scripts','--no-audit','--no-fund',...archives,'@types/node@22'],consumer);
  const installed=join(consumer,'node_modules',manifest.name);
  assert.ok(!existsSync(join(installed,'native.node')),'the main package must not contain an addon');
  const {optionalDependencies}=JSON.parse(readFileSync(join(installed,'package.json'),'utf8'));
  assert.deepEqual(optionalDependencies,Object.fromEntries(platforms.map(p=>[p.name,manifest.version])));
  const tests=readdirSync(join(installed,'dist/esm/tests')).filter(p=>p.endsWith('.test.js')).map(p=>join(installed,'dist/esm/tests',p));
  for (const file of tests) run(process.execPath,[file],consumer);
  const smoke=`import assert from 'node:assert/strict';
import {mkdirSync} from 'node:fs';
import {createRequire} from 'node:module';
import * as esm from '${manifest.name}';
const cjs=createRequire(import.meta.url)('${manifest.name}');
assert.equal(esm.Pipeline,cjs.Pipeline);
const plan=new esm.Pipeline().trimBothSides().addToBeginning('Banana ').addToEnd('!')
  .blockAssoc('banana',new cjs.Pipeline().toReverse().toLowercaseAll().replaceAllWith('a','o')).normalizeUnicode('nfc').callBlock('banana')
  .defineReplaceMap('rmap1',map=>map.addReplace('o','x').end()).executeReplaceMap('rmap1');
const processor=new cjs.Processor();
mkdirSync('new folder'); // TextForge 0.4.0 does not create parent directories.
for(const source of [plan,plan.compile()]) {
  const id=processor.register(source);
  assert.equal(processor.processAll(id,' é '),'!é xnxnxb');
  assert.equal(processor.processAllWithDebug(id,' é '),'!é xnxnxb');
  processor.writePipelineToFile(id,'new folder/banana.tft');
  processor.writeToBytecodeFile(id,'new folder/banana.tfb');
  assert.equal(processor.processAll(processor.getPipelineFromFile('new folder/banana.tft'),' é '),'!é xnxnxb');
  assert.equal(processor.processAll(processor.readFromBytecodeFile('new folder/banana.tfb'),' é '),'!é xnxnxb');
}
// TextForge 0.4.0 surface: tryIgnore, error details and execution profiles.
assert.equal(new esm.Pipeline().tryIgnore(new cjs.Pipeline().deleteSingle(9)).addToEnd('!').compile().process('abc'),'abc!');
assert.throws(()=>new esm.Pipeline().deleteSingle(9).compile().process('abc'),
  e=>e instanceof cjs.TextForgeError&&e.kind==='IndexOutOfRange'&&e.parameters[0].name==='index'&&e.report.startsWith('error[12]'));
const limited=new esm.Processor().withProfile(cjs.ExecutionProfile.balanced().withLimits({maxGeneratedBytes:8,maxIterations:null}));
assert.throws(()=>limited.processAll(limited.register(new esm.Pipeline().repeat(3)),'abc'),e=>e.code===31&&!e.ignorable);
// TextForge 0.5.0 surface: functions, toAscii and validation.
assert.equal(new esm.Pipeline().toAscii().addToEnd(' <<count "a">>').compile().process('baná'),'bana 2');
const report=cjs.Processor.validateText("raw '(' 'x';");
assert.ok(!report.valid&&report.diagnostics[0].line===1&&report.diagnostics[0].error instanceof esm.TextForgeError);
assert.equal(esm.Processor.functionNames().length,20);
`;
  writeFileSync(join(consumer,'smoke.mjs'),smoke);
  run(process.execPath,['smoke.mjs'],consumer);
  const esm=`import {ExecutionProfile,Pipeline,Processor,PortableBuffer,TextForgeError,Instruction,Observers,getVar} from '${manifest.name}';
const processor=new Processor(); const id=processor.createPipeline().addToBeginning('🍌').deleteLine(0n).build();
const output:string=processor.processAll(id,'é\\nx');
const length:bigint=PortableBuffer.fromText(output).lenBytes();
// @ts-expect-error booleans are not integers
new Pipeline().repeat(true);
// @ts-expect-error methods use camelCase
new Pipeline().add_to_beginning('x');
new Pipeline().defineReplaceMap('m', map=>map.addReplace('a','b').end());
// @ts-expect-error async configuration is unsupported
new Pipeline().defineReplaceMap('m', async map=>{map.addReplace('a','b').end();});
const external=new Pipeline().addToEnd('!');
processor.addTransform(external);
processor.register(external.compile());
processor.register([new Instruction('ate','!')]);
type NormalizationMode = import('${manifest.name}').NormalizationMode;
type BuiltinWatcherMetric = import('${manifest.name}').BuiltinWatcherMetric;
const mode: NormalizationMode = 'nfkc';
external.normalizeUnicode(mode).normalizeUnicode(getVar('mode'));
for (const form of ['nfc','nfd','nfkc','nfkd'] as const) external.normalizeUnicode(form);
const observers = new Observers();
const metrics: BuiltinWatcherMetric[] = Observers.builtinNames();
for (const metric of metrics) observers.setBuiltin('chosen',metric);
// @ts-expect-error normalization options are a closed union
external.normalizeUnicode('NFC');
// @ts-expect-error unsupported normalization option
external.normalizeUnicode('unknown');
// @ts-expect-error misspelled built-in metric
observers.setBuiltin('words','wordCount');
observers.close();
const profile: import('${manifest.name}').ExecutionProfile = ExecutionProfile.fast().unlimited();
processor.setProfile(profile);
const name: string = processor.pipelineName(id);
new Pipeline().tryIgnore(new Instruction('dls',9)).onLine('[[__LINES__ - 1]]',new Pipeline().deleteFirst());
// @ts-expect-error tryIgnore takes an instruction value, not a variable reference
new Pipeline().tryIgnore(getVar('x'));
// @ts-expect-error unknown profile preset
ExecutionProfile.preset('huge');
try { processor.processAll('missing','x'); } catch (error) {
  if (error instanceof TextForgeError) { const kind: string = error.kind; const frames: readonly {instruction:string}[] = error.trace; void kind; void frames; }
}
const report: import('${manifest.name}').ValidationReport = Processor.validateText('tua;');
const functions: import('${manifest.name}').TextFunctionName[] = Processor.functionNames();
void length; void name; void TextForgeError; void report; void functions;
`;
  writeFileSync(join(consumer,'consumer.mts'),esm);
  writeFileSync(join(consumer,'consumer.cts'),esm.replace(`import {ExecutionProfile,Pipeline,Processor,PortableBuffer,TextForgeError,Instruction,Observers,getVar} from '${manifest.name}';`,`import binding = require('${manifest.name}');\nconst {ExecutionProfile,Pipeline,Processor,PortableBuffer,TextForgeError,Instruction,Observers,getVar}=binding;`));
  run(process.execPath,[join(root,'node_modules/typescript/bin/tsc'),'--noEmit','--strict','--target','ES2022','--module','NodeNext','--moduleResolution','NodeNext','consumer.mts','consumer.cts'],consumer);
  const addon=platforms.find(p=>p.os===process.platform&&p.cpu===process.arch).name;
  rmSync(join(consumer,'node_modules',addon),{recursive:true});
  const missing=spawnSync(process.execPath,['-e',`require('${manifest.name}')`],{cwd:consumer,encoding:'utf8'});
  assert.notEqual(missing.status,0);assert.match(missing.stderr,/is not installed; reinstall without --omit=optional/);
  console.log(`Verified installed ${manifest.name} ${manifest.version}: ESM, CommonJS, declarations${build===root?'':' and independent source rebuild'}`);
} finally {
  rmSync(temporary,{recursive:true,force:true});
}
