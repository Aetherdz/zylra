// Unit tests for extension/lib/capture.ts (pure module, no browser globals).
const test = require('node:test');
const assert = require('node:assert/strict');

const captureLib = require('./.out/lib/capture.js');
const {
  MIN_SIZE_LIMIT_MB,
  normalizeMinSizeMb,
  minSizeBytes,
  normalizeExclusions,
  isExcluded,
  isHtmlMime,
  captureDecision,
  domainMatchesHost,
  filterCookiesForUrl,
  buildCookieHeader,
  sanitizeReferrer,
  sanitizeUserAgent,
  buildCaptureRequest,
} = captureLib;

const enabled = (overrides = {}) => ({
  captureEnabled: true,
  capturePaused: false,
  captureMinSizeMb: 1,
  captureExclusions: [],
  ...overrides,
});

const cookie = (overrides = {}) => ({
  name: 'sid',
  value: 'abc',
  domain: 'example.com',
  ...overrides,
});

test('normalizeMinSizeMb: finite >= 0 clamped to MIN_SIZE_LIMIT_MB, else 1', () => {
  assert.equal(MIN_SIZE_LIMIT_MB, 102400);
  assert.equal(normalizeMinSizeMb(0), 0);
  assert.equal(normalizeMinSizeMb(2.5), 2.5);
  assert.equal(normalizeMinSizeMb(102400), 102400);
  assert.equal(normalizeMinSizeMb(102401), 102400);
  assert.equal(normalizeMinSizeMb(Infinity), 1);
  assert.equal(normalizeMinSizeMb(NaN), 1);
  assert.equal(normalizeMinSizeMb(-1), 1);
  assert.equal(normalizeMinSizeMb('2'), 1);
  assert.equal(normalizeMinSizeMb(null), 1);
  assert.equal(normalizeMinSizeMb(undefined), 1);
});

test('minSizeBytes: rounds megabytes to bytes', () => {
  assert.equal(minSizeBytes(0), 0);
  assert.equal(minSizeBytes(1), 1048576);
  assert.equal(minSizeBytes(1.5), 1572864);
});

test('normalizeExclusions: trims, drops blanks/comments, dedupes, caps length and count', () => {
  const raw = [
    '  example.com  ',
    '',
    '   ',
    '# a comment',
    '  # indented comment',
    'example.com',
    'https://cdn.example.com/a',
  ];
  assert.deepEqual(normalizeExclusions(raw), ['example.com', 'https://cdn.example.com/a']);
  assert.deepEqual(normalizeExclusions('example.com\n# skip\n\n *.example.org \nexample.com'), [
    'example.com',
    '*.example.org',
  ]);
  assert.deepEqual(normalizeExclusions(null), []);
  assert.deepEqual(normalizeExclusions(42), []);
  assert.deepEqual(normalizeExclusions([1, null, 'ok', {}]), ['ok']);

  const long = 'a'.repeat(400);
  assert.equal(normalizeExclusions([long])[0].length, 300);
  const many = Array.from({ length: 250 }, (_, i) => `site${i}.example`);
  const capped = normalizeExclusions(many);
  assert.equal(capped.length, 200);
  assert.equal(capped[0], 'site0.example');
  assert.equal(capped[199], 'site199.example');
});

test('isExcluded: url prefixes, host/wildcard/path patterns, case-insensitive', () => {
  const patterns = [
    'https://cdn.example.com/assets/',
    'EXAMPLE.COM',
    '*.sub.test',
    '.dot.test',
    'video.test/private',
    '*.wild.test/secure',
    ' # ignored',
    '',
  ];
  assert.equal(isExcluded('https://cdn.example.com/assets/file.zip', patterns), true);
  assert.equal(isExcluded('https://cdn.example.com/other/file.zip', patterns), true, 'host pattern');
  assert.equal(isExcluded('https://WWW.EXAMPLE.COM/file.zip', patterns), true);
  assert.equal(isExcluded('https://notexample.com/file.zip', patterns), false);
  assert.equal(isExcluded('https://a.sub.test/file', patterns), true);
  assert.equal(isExcluded('https://sub.test/file', patterns), true);
  assert.equal(isExcluded('https://a.dot.test/file', patterns), true);
  assert.equal(isExcluded('https://dot.test/file', patterns), true);
  assert.equal(isExcluded('https://video.test/private/secret.zip', patterns), true);
  assert.equal(isExcluded('https://video.test/private', patterns), true);
  assert.equal(isExcluded('https://video.test/public/file', patterns), false);
  assert.equal(isExcluded('https://api.wild.test/secure/doc', patterns), true);
  assert.equal(isExcluded('https://api.wild.test/open/doc', patterns), false);
  assert.equal(isExcluded('ftp://example.com/file', patterns), false);
  assert.equal(isExcluded('not a url', patterns), false);
});

test('isExcluded: file type patterns match pathname extensions only', () => {
  const patterns = ['*.iso', '*.7z', 'https://files.test/a/'];
  assert.equal(isExcluded('https://cdn.test/linux/ubuntu.ISO', patterns), true);
  assert.equal(isExcluded('https://cdn.test/archive.7z?x=1', patterns), true);
  assert.equal(isExcluded('https://cdn.test/archive.zip', patterns), false);
  assert.equal(isExcluded('https://cdn.test/iso/file.bin', patterns), false);
  assert.equal(isExcluded('https://files.test/a/file.iso', patterns), true);
  assert.equal(isExcluded('https://files.test/b/file.bin', patterns), false);
});

test('isHtmlMime: detects html/xhtml regardless of case and parameters', () => {
  assert.equal(isHtmlMime('text/html'), true);
  assert.equal(isHtmlMime(' TEXT/HTML; charset=utf-8 '), true);
  assert.equal(isHtmlMime('application/xhtml+xml'), true);
  assert.equal(isHtmlMime('APPLICATION/XHTML+XML; charset=utf-8'), true);
  assert.equal(isHtmlMime('application/json'), false);
  assert.equal(isHtmlMime(undefined), false);
});

test('captureDecision: skip reasons follow the required order', () => {
  const item = {
    url: 'https://example.com/file.zip',
    mime: 'text/html',
    totalBytes: 100,
    byExtensionId: 'my-ext',
  };
  assert.deepEqual(captureDecision(item, enabled({ captureEnabled: false })), {
    capture: false,
    reason: 'disabled',
  });
  assert.deepEqual(
    captureDecision(item, enabled({ captureEnabled: false, capturePaused: true })),
    { capture: false, reason: 'disabled' },
  );
  assert.deepEqual(
    captureDecision(item, enabled({ capturePaused: true }), { extensionId: 'my-ext' }),
    { capture: false, reason: 'paused' },
  );
  assert.deepEqual(
    captureDecision({ url: 'ftp://example.com/a.zip' }, enabled()),
    { capture: false, reason: 'unsupported-url' },
  );
  assert.deepEqual(
    captureDecision({ url: 'invalid' }, enabled()),
    { capture: false, reason: 'unsupported-url' },
  );
  assert.deepEqual(
    captureDecision(item, enabled({ captureExclusions: ['example.com'] }), {
      extensionId: 'my-ext',
    }),
    { capture: false, reason: 'own-download' },
  );
  assert.deepEqual(
    captureDecision({ ...item, byExtensionId: 'other-ext' }, enabled({ captureExclusions: ['example.com'] })),
    { capture: false, reason: 'excluded' },
  );
  assert.deepEqual(captureDecision(item, enabled()), { capture: false, reason: 'html' });
  assert.deepEqual(
    captureDecision({ ...item, mime: 'application/zip' }, enabled()),
    { capture: false, reason: 'too-small' },
  );
});

test('captureDecision: prefers a valid http(s) finalUrl over url', () => {
  assert.deepEqual(
    captureDecision(
      { url: 'https://origin.test/a', finalUrl: 'https://cdn.test/b.zip', totalBytes: 2000000 },
      enabled(),
    ),
    { capture: true, url: 'https://cdn.test/b.zip', sizeUnknown: false },
  );
  assert.equal(
    captureDecision(
      { url: 'https://origin.test/a', finalUrl: 'ftp://cdn.test/b.zip', totalBytes: 2000000 },
      enabled(),
    ).url,
    'https://origin.test/a',
  );
  assert.equal(
    captureDecision(
      { url: 'https://origin.test/a', finalUrl: '', totalBytes: 2000000 },
      enabled(),
    ).url,
    'https://origin.test/a',
  );
  assert.deepEqual(
    captureDecision({ url: 'ftp://a.test', finalUrl: 'ftp://b.test' }, enabled()),
    { capture: false, reason: 'unsupported-url' },
  );
});

test('captureDecision: size known/unknown, totalBytes priority and min 0', () => {
  const big = 1048576;
  assert.deepEqual(
    captureDecision({ url: 'https://a.test/f', totalBytes: big }, enabled()),
    { capture: true, url: 'https://a.test/f', sizeUnknown: false },
  );
  assert.deepEqual(
    captureDecision({ url: 'https://a.test/f', fileSize: big }, enabled()),
    { capture: true, url: 'https://a.test/f', sizeUnknown: false },
  );
  assert.deepEqual(
    captureDecision({ url: 'https://a.test/f', totalBytes: 10, fileSize: big }, enabled()),
    { capture: false, reason: 'too-small' },
  );
  assert.deepEqual(
    captureDecision({ url: 'https://a.test/f', totalBytes: 0, fileSize: big }, enabled()),
    { capture: true, url: 'https://a.test/f', sizeUnknown: false },
  );
  assert.deepEqual(
    captureDecision({ url: 'https://a.test/f' }, enabled()),
    { capture: true, url: 'https://a.test/f', sizeUnknown: true },
  );
  assert.deepEqual(
    captureDecision({ url: 'https://a.test/f', totalBytes: -5, fileSize: 0 }, enabled()),
    { capture: true, url: 'https://a.test/f', sizeUnknown: true },
  );
  assert.deepEqual(
    captureDecision({ url: 'https://a.test/f', totalBytes: 10 }, enabled({ captureMinSizeMb: 0 })),
    { capture: true, url: 'https://a.test/f', sizeUnknown: false },
  );
  assert.deepEqual(
    captureDecision({ url: 'https://a.test/f', totalBytes: big }, enabled({ captureMinSizeMb: 'bad' })),
    { capture: true, url: 'https://a.test/f', sizeUnknown: false },
  );
  assert.deepEqual(
    captureDecision({ url: 'https://a.test/f', totalBytes: 100 }, enabled({ captureMinSizeMb: 0.0001 })),
    { capture: false, reason: 'too-small' },
  );
});

test('domainMatchesHost: leading dots, subdomains, exact hosts, empty inputs', () => {
  assert.equal(domainMatchesHost('.Example.COM', 'sub.example.com'), true);
  assert.equal(domainMatchesHost('example.com', 'example.com'), true);
  assert.equal(domainMatchesHost('EXAMPLE.COM', 'SUB.EXAMPLE.COM'), true);
  assert.equal(domainMatchesHost('example.com', 'evil-example.com'), false);
  assert.equal(domainMatchesHost('', 'example.com'), false);
  assert.equal(domainMatchesHost('example.com', ''), false);
  assert.equal(domainMatchesHost('...', 'example.com'), false);
});

test('filterCookiesForUrl: domain, name/value hygiene, expiry and 80-cookie cap', () => {
  const now = Date.now() / 1000;
  const cookies = [
    cookie({ name: 'a', domain: '.example.com' }),
    cookie({ name: 'b', domain: 'EXAMPLE.COM', value: '' }),
    cookie({ name: 'c', domain: 'other.com' }),
    cookie({ name: '', domain: 'example.com' }),
    cookie({ name: 'bad;name', domain: 'example.com' }),
    cookie({ name: 'bad\r\nname', domain: 'example.com' }),
    cookie({ name: 'bad\x00name', domain: 'example.com' }),
    cookie({ name: 'bad\x7fname', domain: 'example.com' }),
    cookie({ name: 'badval', value: 'x;y', domain: 'example.com' }),
    cookie({ name: 'badlf', value: 'x\ny', domain: 'example.com' }),
    cookie({ name: 'expired', domain: 'example.com', expirationDate: now - 10 }),
    cookie({ name: 'just-expired', domain: 'example.com', expirationDate: now }),
    cookie({ name: 'future', domain: 'example.com', expirationDate: now + 3600 }),
    cookie({ name: 'infinite-expiry', domain: 'example.com', expirationDate: Infinity }),
  ];
  const filtered = filterCookiesForUrl(cookies, 'https://app.example.com/page');
  assert.deepEqual(
    filtered.map((c) => c.name),
    ['a', 'b', 'future', 'infinite-expiry'],
  );
  assert.deepEqual(filterCookiesForUrl(cookies, 'ftp://example.com/page'), []);
  assert.deepEqual(filterCookiesForUrl(cookies, 'bad-url'), []);

  const many = Array.from({ length: 120 }, (_, i) => cookie({ name: `c${i}` }));
  assert.equal(filterCookiesForUrl(many, 'https://example.com').length, 80);
});

test('buildCookieHeader: joins with "; " and stops before exceeding 8192 chars', () => {
  assert.equal(buildCookieHeader([], 'https://example.com'), '');
  assert.equal(
    buildCookieHeader([cookie({ name: 'a', value: '1' }), cookie({ name: 'b', value: '2' })], 'https://example.com'),
    'a=1; b=2',
  );
  const many = Array.from({ length: 100 }, (_, i) => cookie({ name: `k${i}`, value: 'v'.repeat(100) }));
  const header = buildCookieHeader(many, 'https://example.com');
  assert.ok(header.length <= 8192);
  assert.ok(header.length > 8000);
  assert.ok(header.includes('k0='));
  assert.equal(header.includes('k99='), false);
  assert.equal(buildCookieHeader(many, 'ftp://example.com'), '');
});

test('sanitizeReferrer: strips userinfo/hash, allows http(s), enforces 2048 cap', () => {
  assert.equal(
    sanitizeReferrer('https://user:secret@Example.com/path?a=1#frag'),
    'https://example.com/path?a=1',
  );
  assert.equal(sanitizeReferrer('http://example.com/'), 'http://example.com/');
  assert.equal(sanitizeReferrer('javascript:alert(1)'), undefined);
  assert.equal(sanitizeReferrer('ftp://example.com/'), undefined);
  assert.equal(sanitizeReferrer(''), undefined);
  assert.equal(sanitizeReferrer(undefined), undefined);
  assert.equal(sanitizeReferrer('not a url'), undefined);
  const long = `https://example.com/${'a'.repeat(2100)}`;
  assert.equal(sanitizeReferrer(long), undefined);
  assert.ok(sanitizeReferrer(`https://example.com/${'a'.repeat(2000)}`).length <= 2048);
});

test('sanitizeUserAgent: strips control chars, collapses whitespace, caps 512', () => {
  assert.equal(sanitizeUserAgent('  Mozilla/5.0\r\n  Test \t Agent\x00  '), 'Mozilla/5.0 Test Agent');
  assert.equal(sanitizeUserAgent(undefined), undefined);
  assert.equal(sanitizeUserAgent('\r\n\t \x7f'), undefined);
  const long = 'A'.repeat(600);
  assert.equal(sanitizeUserAgent(long).length, 512);
});

test('buildCaptureRequest: basename, sanitization and omission of optional fields', () => {
  const request = buildCaptureRequest(
    'https://example.com/file.zip',
    {
      filename: 'C:\\Users\\me\\Downloads\\my\r\nvideo.zip',
      referrer: 'https://user:pass@example.com/page#top',
    },
    {
      cookies: [cookie()],
      userAgent: 'Test\r\nAgent',
      minSizeBytes: 1048576,
    },
  );
  assert.deepEqual(request, {
    url: 'https://example.com/file.zip',
    referrer: 'https://example.com/page',
    userAgent: 'Test Agent',
    cookie: 'sid=abc',
    filename: 'myvideo.zip',
    minSizeBytes: 1048576,
  });

  assert.deepEqual(
    buildCaptureRequest('https://example.com/a', { filename: '../..', referrer: 'ftp://x.test' }, {}),
    { url: 'https://example.com/a' },
  );
  assert.deepEqual(
    buildCaptureRequest('https://example.com/a', { filename: 'C:\\path\\.', referrer: '' }, {
      cookies: [],
      userAgent: '',
      minSizeBytes: 0,
    }),
    { url: 'https://example.com/a' },
  );
  assert.equal(
    buildCaptureRequest('https://example.com/a', { filename: '/tmp/' + 'f'.repeat(300) }, {}).filename.length,
    255,
  );
  assert.deepEqual(
    buildCaptureRequest('https://example.com/a', {}, { minSizeBytes: -1 }),
    { url: 'https://example.com/a' },
  );
  assert.deepEqual(
    buildCaptureRequest('https://example.com/a', {}, { minSizeBytes: Infinity }),
    { url: 'https://example.com/a' },
  );
});
