/** Compile-only contract tests: this function is intentionally never executed. */
import {Pipeline, Processor, Observers, getVar} from '../index.js';
import type {BuiltinWatcherMetric, NormalizationMode, TextFunctionName, ValidationReport} from '../index.js';

export function checkLiteralOptionTypes(mode: NormalizationMode, metric: BuiltinWatcherMetric, arbitrary: string): void {
  const pipeline = new Pipeline();
  for (const value of ['nfc', 'nfd', 'nfkc', 'nfkd'] as const) pipeline.normalizeUnicode(value);
  pipeline.normalizeUnicode(mode);
  pipeline.normalizeUnicode(getVar('normalization'));
  pipeline.addToBeginning(arbitrary); // Free-form text retains its original type.

  // @ts-expect-error Invalid normalization mode must not widen to string.
  pipeline.normalizeUnicode('invalid');
  // @ts-expect-error Mode names are case-sensitive.
  pipeline.normalizeUnicode('NFC');
  // @ts-expect-error Arbitrary strings must be narrowed to a supported mode.
  pipeline.normalizeUnicode(arbitrary);

  const observers = new Observers();
  observers.setBuiltin('words', 'word_count');
  observers.setBuiltin('chosen metric', metric);
  const metrics: BuiltinWatcherMetric[] = Observers.builtinNames();
  for (const value of metrics) observers.setBuiltin(value, value);
  // @ts-expect-error Unknown built-in metrics must be rejected by TypeScript.
  observers.setBuiltin('wrong metric', 'wordCount');
  // @ts-expect-error A built-in metric is a registry option, not a context reference.
  observers.setBuiltin('variable', getVar('metric'));
  // @ts-expect-error Arbitrary strings are not known metrics.
  observers.setBuiltin('dynamic', arbitrary);
  observers.close();
}

export function checkReplaceMapScope(): void {
  const pipeline = new Pipeline();
  pipeline.defineReplaceMap('m', map => map.addReplace('a','b').addReplace('b','c').end());
  // @ts-expect-error Asynchronous configuration cannot satisfy the scoped callback contract.
  pipeline.defineReplaceMap('m', async map => { map.addReplace('a','b').end(); });
  pipeline.defineReplaceMap('m', map => {
    // @ts-expect-error Every rule needs a replacement value.
    map.addReplace('pattern');
    map.end();
  });
  pipeline.defineReplaceMap('m', map => {
    // @ts-expect-error A map scope does not expose unrelated pipeline transforms.
    map.addToEnd('!');
    map.end();
  });
}

export function checkValidationTypes(): void {
  const report: ValidationReport = Processor.validateText('tua;');
  for (const {severity, line, error} of report.diagnostics) {
    const known: 'error' | 'warning' = severity; const kind: string = error.kind;
    // @ts-expect-error A diagnostic may have no line (bytecode and registered pipelines).
    line.toFixed();
    void known; void kind;
  }
  // @ts-expect-error Reports are read-only.
  report.valid = true;
  const names: TextFunctionName[] = Processor.functionNames();
  // @ts-expect-error Misspelled function names are rejected.
  const wrong: TextFunctionName = 'cuont';
  void names; void wrong;
}
