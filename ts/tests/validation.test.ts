// Pipeline validation, functions and booleans (TextForge 0.5.0).
import {test} from 'node:test';
import assert from 'node:assert/strict';
import {mkdirSync,mkdtempSync,readFileSync,rmSync,writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {pathToFileURL} from 'node:url';
import {FilePath,Pipeline,PortableBuffer,Processor,TextForgeError} from '../index.js';
import type {TextFunctionName} from '../index.js';

function temporary(t: {after(run: () => void): void}): string {
  const dir = mkdtempSync(join(tmpdir(),'textforge-node-validation-'));
  t.after(() => rmSync(dir,{recursive:true,force:true}));
  return dir;
}
const kinds = (source: string) => Processor.validateText(source).diagnostics.map(d => d.error.kind);

test('validateText reports every problem with its line and never runs the pipeline', t => {
  const output = join(temporary(t),'written.txt').replaceAll('\\','/');
  const report = Processor.validateText(`wtf '${output}';\nraw '(' 'x';\nate '{{missing}}';\n`);
  assert.equal(report.valid,false); assert.equal(report.instructions,3);
  assert.deepEqual(report.diagnostics.map(d => [d.severity,d.line,d.instruction]),[['error',2,1],['error',3,2]]);
  const [regex,variable] = report.diagnostics;
  assert.ok(regex!.error instanceof TextForgeError); assert.equal(regex!.error.stage,'validation');
  assert.equal(typeof regex!.error.cause,'string');
  assert.equal(variable!.error.kind,'VariableNotFound'); assert.ok(variable!.error.report.startsWith('error['));
  assert.throws(() => readFileSync(output),{code:'ENOENT'});
});

test('warnings leave a pipeline valid', () => {
  const report = Processor.validateText('tua;\nend;\ntla;\n');
  assert.equal(report.valid,true);
  assert.deepEqual(report.diagnostics.map(d => [d.severity,d.line]),[['warning',3]]);
  assert.deepEqual(Processor.validateText('tua;\n'),{valid:true,instructions:1,diagnostics:[]});
});

test('a line that does not load has no instruction index', () => {
  const [problem] = Processor.validateText('tua;\nunknown;\n').diagnostics;
  assert.equal(problem!.line,2); assert.equal(problem!.instruction,null); assert.equal(problem!.error.kind,'TokenNotFound');
});

test('baseDir and the file directory locate joined pipelines', t => {
  const dir = temporary(t), parts = join(dir,'parts'); mkdirSync(parts);
  writeFileSync(join(parts,'inner.textforge'),'tua;\n');
  const source = "ppjn 'inner.textforge';\n", main = join(parts,'main.textforge'); writeFileSync(main,source);
  assert.equal(Processor.validateText(source,parts).valid,true);
  assert.equal(Processor.validateText(source,FilePath.fromText(parts)).valid,true);
  assert.equal(Processor.validateText(source,dir).valid,false);
  assert.equal(Processor.validateFile(main).valid,true);
});

test('validateFile accepts text and bytecode through every Path form', t => {
  const dir = temporary(t), processor = new Processor();
  const id = processor.register(new Pipeline().removePattern('[').toAscii());
  const text = join(dir,'p.textforge'), bytecode = join(dir,'p.textforgebc');
  processor.writePipelineToFile(id,text); processor.writeToBytecodeFile(id,bytecode);
  assert.deepEqual(Processor.validateFile(pathToFileURL(text)).diagnostics.map(d => [d.line,d.instruction]),[[1,0]]);
  assert.deepEqual(Processor.validateFile(bytecode).diagnostics.map(d => [d.line,d.instruction]),[[null,0]]);
  const bytes = readFileSync(bytecode), padded = new Uint8Array([0,...bytes,0]);
  assert.equal(Processor.validateBytecode(padded.subarray(1,-1)).instructions,2,'a view keeps its bounds');
});

test('only an unreadable file throws; its problems are returned', t => {
  const missing = join(temporary(t),'missing.textforge');
  assert.throws(() => Processor.validateFile(missing),e => e instanceof TextForgeError && e.stage === 'persistence' && e.kind === 'FileReadingError');
  assert.throws(() => new Processor().validatePipeline('missing'),e => e instanceof TextForgeError && e.stage === 'execution' && e.code === 3);
});

test('validation rejects invalid JavaScript arguments at the boundary', () => {
  assert.throws(() => Processor.validateText('\ud800'),TypeError);
  assert.throws(() => Processor.validateText(1 as never),TypeError);
  assert.throws(() => Processor.validateBytecode('tua;' as never),TypeError);
  assert.throws(() => Processor.functionSignature(1 as never),TypeError);
});

test('a registered pipeline is validated without changing it', () => {
  const processor = new Processor(), id = processor.register(new Pipeline().addToEnd('{{missing}}'));
  const before = processor.getTextTransformVec(id), report = processor.validatePipeline(id);
  assert.equal(report.valid,false); assert.equal(report.diagnostics[0]!.line,null);
  assert.deepEqual(processor.getTextTransformVec(id),before);
});

test('the function catalog matches what the engine accepts', () => {
  const names = Processor.functionNames();
  assert.equal(names.length,20); assert.equal(new Set(names).size,20);
  for (const name of names) assert.ok(Processor.functionSignature(name)!.split(' ')[0] === name);
  const typed: TextFunctionName = 'getpt';
  assert.equal(Processor.functionSignature(typed),'getpt <pattern> [occurrence]');
  assert.equal(Processor.functionSignature('cuont'),null);
  assert.deepEqual(kinds("ate '<<cuont \"a\">>';\nate '<<count>>';\n"),['FunctionNotFound','FunctionArityError']);
});

test('function calls work in text and numeric parameters and see the current text', () => {
  const run = (plan: Pipeline, input: string) => plan.compile().process(input);
  assert.equal(run(new Pipeline().addToEnd('!').addToEnd('<<chars>>'),'é🍌'),'é🍌!3');
  assert.equal(run(new Pipeline().deleteAfter('<<findpt ":">>'),'key: value'),'key:');
  assert.equal(run(new Pipeline().repeat('[[ <<count "a">> - 1 ]]'),'aaa'),'aaaaaa');
});

test('unknown functions and wrong argument counts fail before any text is processed', () => {
  for (const [call,code] of [['<<cuont "a">>',32],['<<count>>',33]] as const) {
    assert.throws(() => new Pipeline().addToEnd(call).compile(),e => e instanceof TextForgeError && e.code === code);
    assert.throws(() => new Processor().register(new Pipeline().addToEnd(call)),e => e instanceof TextForgeError && e.code === code);
  }
});

test('calls and booleans survive snapshots, persistence and buffered runs', t => {
  const dir = temporary(t), processor = new Processor();
  const plan = new Pipeline().var('many','[[ <<count "a">> > 1 ]]').addToEnd(' {{many}}').toAscii();
  const id = processor.register(plan), text = join(dir,'p.tft'), bytecode = join(dir,'p.tfb');
  processor.writePipelineToFile(id,text); processor.writeToBytecodeFile(id,bytecode);
  const ids = [id,processor.clonePipeline(id),processor.register(processor.getTransformVec(id)),
    processor.getPipelineFromFile(text),processor.readFromBytecodeFile(bytecode)];
  for (const each of ids) {
    assert.equal(processor.validatePipeline(each).valid,true);
    assert.equal(processor.processAll(each,'baná aa'),'bana aa true');
    assert.equal(processor.processAllBuffered(each,PortableBuffer.fromText('á')).intoString(),'a false');
  }
  assert.throws(() => new Pipeline().var('t','[[true]]').repeat('{{t}}').compile().process('x'),
    e => e instanceof TextForgeError && e.code === 23);
});
