// Guards for the extension UI languages: complete dictionaries, consistent
// placeholders, browser _locales manifests, and the shared language picker.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const ROOT = path.resolve(__dirname, '..');
const LOCALES = ['en', 'ar', 'ru', 'zh-CN', 'fr', 'hi'];
const i18nSource = fs.readFileSync(path.join(ROOT, 'lib/i18n.ts'), 'utf8');

function objectLiteral(source, startMarker, endMarker) {
  const start = source.indexOf(startMarker);
  assert.notEqual(start, -1, `missing ${startMarker}`);
  const open = source.indexOf('{', start);
  const end = endMarker ? source.indexOf(endMarker, open) : source.length;
  assert.notEqual(end, -1, `missing ${endMarker}`);
  const block = source.slice(open, end);
  return block.slice(0, block.lastIndexOf('}') + 1);
}

function evaluate(literal) {
  return vm.runInNewContext(`(${literal})`, Object.create(null), { timeout: 500 });
}

const dicts = {
  en: evaluate(objectLiteral(i18nSource, 'const en: Dict = {', 'const ar: Dict = {')),
  ar: evaluate(
    objectLiteral(i18nSource, 'const ar: Dict = {', 'export type ExtensionTranslationKey'),
  ),
};
for (const code of ['ru', 'zh-CN', 'fr', 'hi']) {
  const source = fs.readFileSync(path.join(ROOT, 'lib/locales', `${code}.ts`), 'utf8');
  dicts[code] = evaluate(objectLiteral(source, '= {', null));
}

test('every language defines the same keys with non-empty strings', () => {
  const expected = Object.keys(dicts.en).sort();
  assert.ok(expected.length >= 130, `expected the full dictionary, saw ${expected.length} keys`);
  for (const code of LOCALES) {
    const keys = Object.keys(dicts[code]).sort();
    assert.deepEqual(keys, expected, `${code} keys differ from English`);
    for (const key of expected) {
      assert.equal(typeof dicts[code][key], 'string', `${code}.${key} is not a string`);
      assert.ok(dicts[code][key].trim().length > 0, `${code}.${key} is empty`);
    }
  }
});

test('translations keep every placeholder from the English string', () => {
  const placeholders = (text) => [...text.matchAll(/\{(\w+)\}/g)].map((match) => match[1]).sort();
  for (const code of LOCALES) {
    for (const [key, value] of Object.entries(dicts.en)) {
      assert.deepEqual(
        placeholders(dicts[code][key]),
        placeholders(value),
        `${code}.${key} placeholders differ from English`,
      );
    }
  }
});

test('browser _locales manifests cover every UI language', () => {
  const dir = path.join(ROOT, 'public/_locales');
  const folders = fs.readdirSync(dir).sort();
  assert.deepEqual(folders, [...LOCALES].sort());

  const read = (code) =>
    JSON.parse(fs.readFileSync(path.join(dir, code, 'messages.json'), 'utf8'));
  const expectedKeys = Object.keys(read('en')).sort();
  assert.deepEqual(expectedKeys, ['actionTitle', 'appDesc', 'appName', 'commandAnalyze']);

  for (const code of LOCALES) {
    const messages = read(code);
    assert.deepEqual(Object.keys(messages).sort(), expectedKeys, `${code} messages.json keys`);
    for (const key of expectedKeys) {
      assert.equal(typeof messages[key]?.message, 'string', `${code}.${key} has no message`);
      assert.ok(messages[key].message.trim().length > 0, `${code}.${key} message is empty`);
    }
    assert.equal(messages.appName.message, dicts[code].appName, `${code} appName mismatch`);
  }
});

test('the language picker offers auto plus every UI language', () => {
  const languages = /export const EXTENSION_LANGUAGES: ExtensionLanguage\[\] = \[([^\]]+)\]/
    .exec(i18nSource)[1]
    .split(',')
    .map((entry) => entry.trim().replace(/^['"]|['"]$/g, ''));
  assert.deepEqual(languages, LOCALES);

  const choices = [...i18nSource.matchAll(/\{ value: '([^']+)', labelKey: '([^']+)' \}/g)];
  assert.deepEqual(
    choices.map((match) => match[1]),
    ['auto', ...LOCALES],
  );
  for (const [, , labelKey] of choices) {
    for (const code of LOCALES) {
      assert.ok(dicts[code][labelKey]?.trim(), `${code} is missing picker label ${labelKey}`);
    }
  }
});
