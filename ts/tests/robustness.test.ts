import {test} from 'node:test';
import assert from 'node:assert/strict';
import {createRequire} from 'node:module';
import {mkdirSync,mkdtempSync,readFileSync,writeFileSync,existsSync,rmSync,readdirSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {pathToFileURL} from 'node:url';
import * as api from '../index.js';
const {Pipeline,CompiledPipeline,Processor,Instruction,Variable,FilePath,PortableBuffer,BufferOptions,Observers,TextForgeError}=api;
const cjs:typeof api=createRequire(import.meta.url)('../../../dist/cjs/index.js');
function directory(t:{after(fn:()=>void):void}):string {
  const result=mkdtempSync(join(tmpdir(),'textforge usage with spaces '));
  t.after(()=>rmSync(result,{recursive:true,force:true}));return result;
}

test('registration accepts external plans, compiled plans and instruction snapshots',()=>{
  const plan=new Pipeline().trimBothSides().addToBeginning('Banana ').addToEnd('!')
    .blockAssoc('banana',new Pipeline().toReverse().toLowercaseAll().replaceAllWith('a','o')).callBlock('banana');
  const processor=new Processor();
  const expected=plan.compile().process(' é ');
  for(const source of [plan,plan.compile()]) for(const method of ['register','addTransform'] as const){
    const id=processor[method](source);
    assert.equal(processor.processAll(id,' é '),expected);
    processor.removeTransform(id);
    assert.equal(source instanceof CompiledPipeline?source.process(' é '):source.compile().process(' é '),expected);
  }
  const id=processor.register([new Instruction('atb','Banana '),new Instruction('ate','!')]);
  assert.equal(processor.processAll(id,'é'),'Banana é!');
  const snapshot=processor.getTransformVec(id);
  const second=new Processor();assert.equal(second.processAll(second.addTransform(snapshot),'é'),'Banana é!');
  assert.equal(processor.processSingle(new Pipeline().addToEnd('!'),'é'),'é!');
});

test('ESM and CommonJS share class identities and can exchange every object type',t=>{
  for(const name of ['Pipeline','CompiledPipeline','Instruction','Variable','Processor','FilePath','Observers','PortableBuffer','BufferOptions','BatchPool','ExecutionProfile'] as const)
    assert.equal(api[name],cjs[name],name);
  const plan=new Pipeline(new cjs.Instruction('atb','🍌')).var('n','2').repeat(new cjs.Variable('n'));
  const processor=new cjs.Processor();const id=processor.register(plan.compile());
  assert.equal(processor.processAll(id,'é'),'🍌é🍌é');
  const dir=directory(t);
  processor.writeToBytecodeFile(id,cjs.FilePath.fromText(join(dir,'pipeline.tfb')));
  assert.equal(processor.processAll(processor.readFromBytecodeFile(FilePath.fromText(join(dir,'pipeline.tfb'))),'é'),'🍌é🍌é');
  const buffer=cjs.PortableBuffer.fromText('é',new BufferOptions(1,dir));
  assert.equal(processor.processAllBuffered(id,buffer).intoString(),'🍌é🍌é');
  const observers=new cjs.Observers();t.after(()=>observers.close());observers.set('x',o=>o.current);observers.scheduleAll('x');
  assert.equal(new Processor().processSingle(new cjs.Instruction('atb','🍌'),'é'),'🍌é');
  assert.equal(processor.processAllWithWatchers(id,'é',observers,join(dir,'report.json')),'🍌é🍌é');
});

test('write APIs create new files in existing directories and reject missing parents',t=>{
  // Since TextForge 0.4.0 (adopted by binding 0.2.0) the engine creates the file but
  // never its parent directories; a missing directory is a persistence error.
  const dir=directory(t),processor=new Processor(),id=processor.register(new Pipeline().addToEnd('!'));
  for(const extension of ['tft','textforge','tfb','textforgebc']){
    const destination=join(dir,'pipeline.'+extension);
    assert.equal(existsSync(destination),false);
    const binary=['tfb','textforgebc'].includes(extension);
    if(binary)processor.writeToBytecodeFile(id,pathToFileURL(destination));
    else processor.writePipelineToFile(id,pathToFileURL(destination));
    const restored=binary?processor.readFromBytecodeFile(destination):processor.getPipelineFromFile(destination);
    assert.equal(processor.processAll(restored,'é'),'é!');
    if(binary)assert.deepEqual([...readFileSync(destination).subarray(0,8)],[38,235,245,8,244,137,1,179]);
    const missing=join(dir,'missing',extension,'pipeline.'+extension);
    assert.throws(()=>binary?processor.writeToBytecodeFile(id,missing):processor.writePipelineToFile(id,missing),
      e=>e instanceof TextForgeError&&e.stage==='persistence'&&/does not exist/.test(e.message));
  }
  assert.equal(existsSync(join(dir,'missing')),false);
  const observers=new Observers();t.after(()=>observers.close());observers.setBuiltin('size','current_len_chars');observers.scheduleAll('size');
  processor.processAllWithWatchers(id,'é',observers,join(dir,'report.json'));
  assert.ok(readFileSync(join(dir,'report.json'),'utf8').length>0);
  observers.run({current:'é',before:'',instruction:'ate'});observers.writeReport(join(dir,'manual.json'));
  const buffer=PortableBuffer.fromText('é',new BufferOptions(1,dir));
  assert.equal(buffer.writeToFile(join(dir,'output.txt')),2n);buffer.close();
  const input=join(dir,'input.txt');writeFileSync(input,'é');
  processor.processFile(id,input,join(dir,'processed.txt'));
  assert.equal(readFileSync(join(dir,'processed.txt'),'utf8'),'é!');
  assert.deepEqual(processor.processBatch([{pipelineId:id,input,output:join(dir,'batch.txt')}]),[null]);
  // processFile and batches, unlike the pipeline/report/buffer writers, create missing parents (core behavior).
  assert.deepEqual(processor.processBatch([{pipelineId:id,input,output:join(dir,'nested','batch.txt')}]),[null]);
  assert.equal(readFileSync(join(dir,'nested','batch.txt'),'utf8'),'é!');
});

test('text persistence round-trips whitespace, quotes, backslashes, empty and nested arguments',t=>{
  const dir=directory(t),processor=new Processor();
  const cases=[
    new Pipeline().addToBeginning('Banana ').addToEnd('!'),
    new Pipeline().addToBeginning(''),
    new Pipeline().addToBeginning('é\0🍌'),
    new Pipeline().replaceAllWith('a b','"quoted" \\ 🍌'),
    new Pipeline().blockAssoc('named block',p=>p.addToBeginning("a'b \\")).callBlock('named block'),
    new Pipeline().iter(2,new Pipeline().addToEnd(' two words ')),
    new Pipeline().var('prefix','hello world ').addToBeginning(new Variable('prefix')),
    new Pipeline().val('n',2).repeat(new Variable('n')),
  ];
  for(const [index,plan] of cases.entries()){
    const id=processor.register(plan),file=join(dir,`plan${index}.tft`);
    processor.writePipelineToFile(id,file);
    const restored=processor.getPipelineFromFile(file);
    for(const input of ['', 'a b é🍌','e\u0301\0'])assert.equal(processor.processAll(restored,input),plan.compile().process(input));
  }
});

test('invalid writes preserve previous content and line breaks round-trip in both formats',t=>{
  const dir=directory(t),processor=new Processor();
  const file=join(dir,'pipeline.tft');writeFileSync(file,'original');
  assert.throws(()=>processor.writePipelineToFile('missing',file),e=>e instanceof TextForgeError&&e.stage==='persistence');
  assert.equal(readFileSync(file,'utf8'),'original');
  // TextForge 0.3.1 writes line breaks as escapes inside double quotes.
  const id=processor.register(new Pipeline().addToBeginning('line 1\nline 2\t"tab"'));
  processor.writePipelineToFile(id,file);
  assert.equal(processor.processAll(processor.getPipelineFromFile(file),'é'),'line 1\nline 2\t"tab"é');
  const binary=join(dir,'multiline.tfb');processor.writeToBytecodeFile(id,binary);
  assert.equal(processor.processAll(processor.readFromBytecodeFile(binary),'é'),'line 1\nline 2\t"tab"é');
  const valid=processor.register(new Pipeline().addToEnd('!'));
  assert.throws(()=>processor.writePipelineToFile(valid,join(dir,'bad.txt')),e=>e instanceof TextForgeError&&/\.tft/.test(e.message));
  assert.throws(()=>processor.writeToBytecodeFile(valid,join(dir,'text.tft')),e=>e instanceof TextForgeError&&e.stage==='persistence');
  writeFileSync(join(dir,'blocker'),'data');
  assert.throws(()=>processor.writeToBytecodeFile(valid,join(dir,'blocker','pipeline.tfb')),e=>e instanceof TextForgeError&&e.stage==='persistence');
  assert.equal(readFileSync(join(dir,'blocker'),'utf8'),'data');
  assert.deepEqual(readdirSync(dir).sort(),['blocker','multiline.tfb','pipeline.tft']);
});

test('invalid JavaScript arguments fail at the public boundary with actionable errors',()=>{
  const processor=new Processor();
  for(const value of [null,{},42,'an-id',()=>{},[{}],new Array(1)]){
    assert.throws(()=>processor.register(value as api.Pipeline),e=>e instanceof TypeError&&!/lower|toNative|\.map/.test(e.message));
    assert.throws(()=>processor.addTransform(value as api.Pipeline),TypeError);
  }
  assert.throws(()=>processor.processSingle({} as api.Instruction,'é'),TypeError);
  assert.throws(()=>FilePath.fromNativeBytes('path' as unknown as Uint8Array),TypeError);
  assert.throws(()=>PortableBuffer.fromReader(null as unknown as api.StreamReader),TypeError);
  const observers=new Observers();try{assert.throws(()=>observers.set('x',null as unknown as api.Observer),TypeError);}finally{observers.close();}
  const buffer=PortableBuffer.fromText('é');try{assert.throws(()=>buffer.copyTo(null as unknown as api.StreamWriter),TypeError);}finally{buffer.close();}
  assert.throws(()=>processor.processBatch(null as unknown as api.FileTask[]),TypeError);
  assert.throws(()=>processor.processBatch([null] as unknown as api.FileTask[]),TypeError);
  assert.throws(()=>processor.processAllBuffered('x',{} as api.PortableBuffer),TypeError);
});


test('variable references round-trip through bytecode and text',t=>{
  const dir=directory(t),processor=new Processor();
  const id=processor.register(new Pipeline().var('n_value',2).repeat(new Variable('n_value')));
  const binary=join(dir,'pipeline.tfb');processor.writeToBytecodeFile(id,binary);
  assert.equal(processor.processAll(processor.readFromBytecodeFile(binary),'é'),'éé');
  const file=join(dir,'pipeline.tft');processor.writePipelineToFile(id,file);
  assert.equal(processor.processAll(processor.getPipelineFromFile(file),'é'),'éé');
});

test('pipeline export preserves non-UTF-8 Unix destination names',t=>{
  // Windows paths are UTF-16, and the macOS file system rejects names that are not UTF-8.
  if(process.platform!=='linux'){t.skip('needs a file system with arbitrary byte names');return;}
  const dir=directory(t),processor=new Processor(),id=processor.register(new Pipeline().addToEnd('🍌'));
  const parent=Buffer.concat([Buffer.from(dir+'/'),Buffer.from([255])]);mkdirSync(parent);
  const bytes=Buffer.concat([parent,Buffer.from('/pipeline.tft')]);
  const destination=FilePath.fromNativeBytes(bytes);
  assert.equal(destination.toText(),null);
  processor.writePipelineToFile(id,destination);
  assert.equal(processor.processAll(processor.getPipelineFromFile(destination),'é'),'é🍌');
  assert.ok(readFileSync(bytes).length>0);
});


test('buffer spooling uses an existing storage directory and cleans up files',t=>{
  const dir=directory(t),storage=join(dir,'spill directory');mkdirSync(storage);
  const buffer=PortableBuffer.fromText('é🍌',new BufferOptions(1,storage));
  assert.equal(buffer.isSpilled(),true);
  assert.deepEqual(buffer.readAt(0,6),Buffer.from('é🍌'));
  buffer.close();assert.deepEqual(readdirSync(storage),[]); // Linux may use an unnamed temporary file.
  assert.throws(()=>PortableBuffer.fromText('é',new BufferOptions(1,join(dir,'missing'))),TextForgeError);
  assert.equal(existsSync(join(dir,'missing')),false);
  writeFileSync(join(dir,'blocker'),'data');
  assert.throws(()=>PortableBuffer.fromText('é',new BufferOptions(1,join(dir,'blocker'))),TextForgeError);
});


test('the reported script creates banana.tfb and banana.tft without placeholders',t=>{
  const dir=directory(t);
  const cp=new Pipeline().trimBothSides().addToBeginning('Banana ').addToEnd('!')
    .blockAssoc('banana',new Pipeline().toReverse().toLowercaseAll().replaceAllWith('a','o'))
    .normalizeUnicode('nfc').callBlock('banana');
  const processor=new Processor();
  const id=processor.register(cp);
  const binary=join(dir,'banana.tfb'),text=join(dir,'banana.tft');
  assert.equal(existsSync(binary),false);assert.equal(existsSync(text),false);
  processor.writeToBytecodeFile(id,binary);
  processor.writePipelineToFile(id,text);
  assert.equal(processor.processAll(processor.readFromBytecodeFile(binary),' e\u0301 '),'!é ononob');
  assert.equal(processor.processAll(processor.getPipelineFromFile(text),' e\u0301 '),'!é ononob');
  assert.deepEqual([...readFileSync(binary).subarray(0,8)],[38,235,245,8,244,137,1,179]);
  assert.ok(readFileSync(text,'utf8').includes('Banana '));
});

test('unsupported .txf and .txb extensions are rejected without creating files',t=>{
  // Regression: these aliases are not recognized by the upstream core.
  const dir=directory(t),processor=new Processor(),id=processor.register(new Pipeline().addToEnd('!'));
  const text=join(dir,'rejected','pipeline.txf'),binary=join(dir,'rejected','pipeline.txb');
  assert.throws(()=>processor.writePipelineToFile(id,text),TextForgeError);
  assert.throws(()=>processor.writeToBytecodeFile(id,binary),TextForgeError);
  assert.equal(existsSync(join(dir,'rejected')),false);
});

test('scoped replacement maps and debug execution preserve ordinary results',t=>{
  const directoryPath=directory(t);
  const base=new Pipeline().trimBothSides().addToBeginning('Banana ').addToEnd('!')
    .blockAssoc('banana',new Pipeline().toReverse().toLowercaseAll().replaceAllWith('a','o'))
    .normalizeUnicode('nfc').callBlock('banana').addToEnd('banana laranja fogo vermelho do inferno');
  const plan=base.defineReplaceMap('rmap1',map=>map.addReplace('a','b').addReplace('o','x').addReplace('e','t').end()).executeReplaceMap('rmap1');
  const legacy=base.defineReplaceMap('rmap1','a','b').defineReplaceMap('rmap1','o','x').defineReplaceMap('rmap1','e','t').executeReplaceMap('rmap1');
  const expected='!tiurf xnxnxbbbnbnb lbrbnjb fxgx vtrmtlhx dx inftrnx';
  const processor=new Processor();
  for(const source of [plan,legacy]){
    const id=processor.register(source);
    assert.equal(processor.processAll(id,'Fruit'),expected);
    assert.equal(processor.processAllWithDebug(id,'Fruit'),expected);
    for(const extension of ['tft','tfb']){
      const path=join(directoryPath,'map.'+extension);
      if(extension==='tft')processor.writePipelineToFile(id,path);else processor.writeToBytecodeFile(id,path);
      const restored=extension==='tft'?processor.getPipelineFromFile(path):processor.readFromBytecodeFile(path);
      assert.equal(processor.processAllWithDebug(restored,'Fruit'),expected);
    }
  }
  const map=new Pipeline().defineReplaceMap('m',m=>m.addReplace('cat','wolf').addReplace('wolf','dog').end()).executeReplaceMap('m').addToEnd('!');
  assert.equal(map.compile().process('cat wolf'),'wolf dog!');
});

test('map configuration is scoped, atomic, synchronous and requires end',()=>{
  const base=new Pipeline().addToEnd('!');let escaped:api.ReplaceMapBuilder|undefined;
  const plan=base.defineReplaceMap('m',map=>{escaped=map;map.addReplace('a','b').end();}).executeReplaceMap('m');
  assert.equal(plan.compile().process('a'),'b!');
  assert.throws(()=>escaped!.addReplace('x','y'),/closed/);
  assert.throws(()=>escaped!.end(),/closed/);
  assert.throws(()=>base.defineReplaceMap('m',map=>{map.addReplace('a','b');}),/end/);
  assert.throws(()=>base.defineReplaceMap('m',map=>{map.addReplace('a','b').end();map.end();}),/closed/);
  assert.throws(()=>base.defineReplaceMap('m',()=>{throw new Error('configuration failed');}),/configuration failed/);
  assert.throws(()=>base.defineReplaceMap('m',m=>m.end()).compile(),e=>e instanceof TextForgeError&&e.stage==='validation');
  assert.throws(()=>base.defineReplaceMap('m',(()=>Promise.resolve()) as unknown as api.ReplaceMapBody),/synchronous/);
  assert.equal(base.compile().process('a'),'a!');
});
