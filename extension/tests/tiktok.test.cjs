// Unit tests for extension/lib/tiktok.ts: link recognition/normalization,
// in-page active-reel extraction and popup/background tab resolution.
const { test } = require('node:test');
const assert = require('node:assert/strict');

let executeScriptImpl = async () => [];
const executeCalls = [];
globalThis.browser = {
  runtime: { id: 'test-extension' },
  scripting: {
    executeScript(injection) {
      executeCalls.push(injection);
      return executeScriptImpl(injection);
    },
  },
};

const {
  classifyTikTokUrl,
  normalizeTikTokUrl,
  isTikTokUrl,
  isTikTokMediaKind,
  isTikTokMediaUrl,
  extractTikTokMediaLinkInPage,
  resolveTikTokTabUrl,
} = require('./.out/lib/tiktok.js');

function matches(element, selector) {
  if (selector === 'a[href]') {
    return element.tagName === 'A' && element.getAttribute('href') !== null;
  }
  if (selector === 'link[href]') {
    return element.tagName === 'LINK' && element.getAttribute('href') !== null;
  }
  if (selector === 'meta') return element.tagName === 'META';
  if (selector === 'video') return element.tagName === 'VIDEO';
  throw new Error(`unsupported test selector: ${selector}`);
}

// Minimal DOM surface used by extractTikTokMediaLinkInPage, so the extension
// test suite stays dependency-free.
class FakeElement {
  constructor(tag) {
    this.tagName = tag.toUpperCase();
    this.parentNode = null;
    this.children = [];
    this.attributes = new Map();
    this.paused = true;
    this.rect = { left: 0, top: 0, width: 0, height: 0, right: 0, bottom: 0 };
  }

  setAttribute(name, value) {
    this.attributes.set(name, String(value));
  }

  getAttribute(name) {
    return this.attributes.has(name) ? this.attributes.get(name) : null;
  }

  append(...nodes) {
    for (const node of nodes) {
      node.parentNode = this;
      this.children.push(node);
    }
  }

  contains(node) {
    let current = node;
    while (current) {
      if (current === this) return true;
      current = current.parentNode;
    }
    return false;
  }

  closest(selector) {
    const attribute = /^\[([a-zA-Z0-9-]+)="([^"]*)"\]$/.exec(selector);
    let current = this;
    while (current) {
      if (!attribute) {
        if (current.tagName === selector.toUpperCase()) return current;
      } else if (current.getAttribute(attribute[1]) === attribute[2]) {
        return current;
      }
      current = current.parentNode;
    }
    return null;
  }

  getBoundingClientRect() {
    return this.rect;
  }

  descendants() {
    const result = [];
    for (const child of this.children) {
      result.push(child, ...child.descendants());
    }
    return result;
  }

  querySelectorAll(selector) {
    return this.descendants().filter((element) => matches(element, selector));
  }
}

class FakeDocument {
  constructor(window) {
    this.defaultView = window;
    this.head = new FakeElement('head');
    this.body = new FakeElement('body');
  }

  createElement(tag) {
    return new FakeElement(tag);
  }

  querySelectorAll(selector) {
    return [
      ...this.head.querySelectorAll(selector),
      ...this.body.querySelectorAll(selector),
    ];
  }
}

function rect(left, top, width, height) {
  return {
    left,
    top,
    width,
    height,
    right: left + width,
    bottom: top + height,
  };
}

function stubRect(element, value) {
  element.rect = value;
}

function page(url) {
  const window = {
    location: { href: new URL(url).href },
    innerWidth: 1024,
    innerHeight: 768,
  };
  const doc = new FakeDocument(window);
  window.document = doc;
  return { window, doc };
}

test('classifyTikTokUrl recognizes video, photo, live and share link forms', () => {
  const video = classifyTikTokUrl(
    'https://www.tiktok.com/@creator.name/video/7300000000000000000?is_from_webapp=1&sender_device=pc&web_id=99',
  );
  assert.deepEqual(video, {
    kind: 'video',
    id: '7300000000000000000',
    url: 'https://www.tiktok.com/@creator.name/video/7300000000000000000',
  });

  assert.deepEqual(classifyTikTokUrl('https://m.tiktok.com/v/7300000000000000000.html?lang=en'), {
    kind: 'video',
    id: '7300000000000000000',
    url: 'https://m.tiktok.com/v/7300000000000000000.html',
  });
  assert.equal(
    classifyTikTokUrl('https://www.tiktok.com/embed/7300000000000000000')?.kind,
    'video',
  );
  assert.equal(
    classifyTikTokUrl('https://www.tiktok.com/embed/v2/7300000000000000000')?.kind,
    'video',
  );
  assert.deepEqual(
    classifyTikTokUrl('https://www.tiktok.com/@creator/photo/7300000000000000000?lang=en'),
    {
      kind: 'photo',
      id: '7300000000000000000',
      url: 'https://www.tiktok.com/@creator/photo/7300000000000000000',
    },
  );
  assert.deepEqual(classifyTikTokUrl('https://www.tiktok.com/@creator/live?lang=en'), {
    kind: 'live',
    id: '',
    url: 'https://www.tiktok.com/@creator/live',
  });
});

test('classifyTikTokUrl recognizes short, profile and feed links', () => {
  assert.deepEqual(classifyTikTokUrl('https://vm.tiktok.com/ZMabc123/?_r=1&_t=abc'), {
    kind: 'short',
    id: 'ZMabc123',
    url: 'https://vm.tiktok.com/ZMabc123',
  });
  assert.deepEqual(classifyTikTokUrl('https://vt.tiktok.com/ZSabc123/'), {
    kind: 'short',
    id: 'ZSabc123',
    url: 'https://vt.tiktok.com/ZSabc123',
  });
  assert.deepEqual(classifyTikTokUrl('https://www.tiktok.com/t/ZTabc123/'), {
    kind: 'short',
    id: 'ZTabc123',
    url: 'https://www.tiktok.com/t/ZTabc123',
  });
  assert.deepEqual(classifyTikTokUrl('https://www.tiktok.com/@creator?lang=en'), {
    kind: 'profile',
    id: '',
    url: 'https://www.tiktok.com/@creator',
  });
  assert.equal(classifyTikTokUrl('https://www.tiktok.com/foryou?lang=en')?.kind, 'feed');
  assert.equal(classifyTikTokUrl('https://www.tiktok.com/')?.kind, 'feed');
});

test('classifyTikTokUrl rejects non-TikTok, lookalike and invalid URLs', () => {
  assert.equal(classifyTikTokUrl('https://example.com/@creator/video/1'), null);
  assert.equal(classifyTikTokUrl('https://tiktok.com.evil.example/@creator/video/1'), null);
  assert.equal(classifyTikTokUrl('https://not-tiktok.com/@creator/video/1'), null);
  assert.equal(classifyTikTokUrl('blob:https://www.tiktok.com/123'), null);
  assert.equal(classifyTikTokUrl('not a url'), null);
  assert.equal(classifyTikTokUrl(undefined), null);
  assert.equal(isTikTokUrl('https://www.tiktok.com/@creator'), true);
  assert.equal(isTikTokUrl('https://example.com'), false);
});

test('normalizeTikTokUrl removes tracking parameters, hash and trailing slashes', () => {
  assert.equal(
    normalizeTikTokUrl(
      'https://www.tiktok.com/@creator/video/7300000000000000000/?utm_source=x&is_from_webapp=1&foo=bar#comments',
    ),
    'https://www.tiktok.com/@creator/video/7300000000000000000?foo=bar',
  );
  assert.equal(
    normalizeTikTokUrl('https://www.tiktok.com/@creator/'),
    'https://www.tiktok.com/@creator',
  );
  assert.equal(normalizeTikTokUrl('https://example.com/a?is_from_webapp=1'), null);
});

test('isTikTokMediaKind and isTikTokMediaUrl distinguish media from pages', () => {
  for (const kind of ['video', 'photo', 'short', 'live']) {
    assert.equal(isTikTokMediaKind(kind), true, kind);
  }
  for (const kind of ['profile', 'feed', 'other']) {
    assert.equal(isTikTokMediaKind(kind), false, kind);
  }
  assert.equal(isTikTokMediaUrl('https://www.tiktok.com/@creator/video/1'), true);
  assert.equal(isTikTokMediaUrl('https://vm.tiktok.com/ZMabc/'), true);
  assert.equal(isTikTokMediaUrl('https://www.tiktok.com/@creator'), false);
  assert.equal(isTikTokMediaUrl('https://www.tiktok.com/foryou'), false);
  assert.equal(isTikTokMediaUrl('https://example.com/video/1'), false);
});

test('extractTikTokMediaLinkInPage returns a direct video URL', () => {
  const { doc, window } = page(
    'https://www.tiktok.com/@creator/video/7300000000000000000?is_from_webapp=1',
  );
  assert.equal(
    extractTikTokMediaLinkInPage(doc, window.location),
    'https://www.tiktok.com/@creator/video/7300000000000000000',
  );
});

test('extractTikTokMediaLinkInPage uses canonical and og:url video links on feed pages', () => {
  const { doc, window } = page('https://www.tiktok.com/foryou');
  const canonical = doc.createElement('link');
  canonical.setAttribute('rel', 'canonical');
  canonical.setAttribute('href', 'https://www.tiktok.com/@creator/video/7300000000000000000');
  doc.head.append(canonical);
  assert.equal(
    extractTikTokMediaLinkInPage(doc, window.location),
    'https://www.tiktok.com/@creator/video/7300000000000000000',
  );

  const fallback = page('https://www.tiktok.com/foryou');
  const og = fallback.doc.createElement('meta');
  og.setAttribute('property', 'og:url');
  og.setAttribute('content', 'https://www.tiktok.com/@creator/video/7300000000000000001');
  fallback.doc.head.append(og);
  assert.equal(
    extractTikTokMediaLinkInPage(fallback.doc, fallback.window.location),
    'https://www.tiktok.com/@creator/video/7300000000000000001',
  );
});

test('extractTikTokMediaLinkInPage picks the active reel from feed containers', () => {
  const { doc, window } = page('https://www.tiktok.com/foryou?lang=en');
  const firstItem = doc.createElement('article');
  firstItem.setAttribute('data-e2e', 'recommend-list-item-container');
  const firstVideo = doc.createElement('video');
  const firstLink = doc.createElement('a');
  firstLink.setAttribute('href', '/@first/video/1111111111111111111');
  firstItem.append(firstVideo, firstLink);
  stubRect(firstVideo, rect(0, -900, 400, 700));
  stubRect(firstLink, rect(0, -900, 400, 700));

  const secondItem = doc.createElement('article');
  secondItem.setAttribute('data-e2e', 'recommend-list-item-container');
  const secondVideo = doc.createElement('video');
  const secondLink = doc.createElement('a');
  secondLink.setAttribute('href', '/@second/video/2222222222222222222?is_from_webapp=1');
  secondItem.append(secondVideo, secondLink);
  stubRect(secondVideo, rect(0, 0, 400, 700));
  stubRect(secondLink, rect(0, 0, 400, 700));
  Object.defineProperty(secondVideo, 'paused', { value: false, configurable: true });

  doc.body.append(firstItem, secondItem);
  assert.equal(
    extractTikTokMediaLinkInPage(doc, window.location),
    'https://www.tiktok.com/@second/video/2222222222222222222',
  );
});

test('extractTikTokMediaLinkInPage scores anchors near the active video and ignores others', () => {
  const { doc, window } = page('https://www.tiktok.com/@creator');
  const video = doc.createElement('video');
  stubRect(video, rect(100, 50, 500, 650));
  const external = doc.createElement('a');
  external.setAttribute('href', 'https://example.com/@u/video/1');
  const blob = doc.createElement('a');
  blob.setAttribute('href', 'blob:https://www.tiktok.com/abc');
  const far = doc.createElement('a');
  far.setAttribute('href', '/@far/video/1111111111111111111');
  stubRect(far, rect(0, 0, 20, 20));
  const near = doc.createElement('a');
  near.setAttribute('href', '/@near/photo/3333333333333333333');
  stubRect(near, rect(100, 50, 500, 650));
  doc.body.append(video, external, blob, far, near);
  assert.equal(
    extractTikTokMediaLinkInPage(doc, window.location),
    'https://www.tiktok.com/@near/photo/3333333333333333333',
  );
});

test('extractTikTokMediaLinkInPage returns empty string when no reel link exists', () => {
  const { doc, window } = page('https://www.tiktok.com/@creator');
  const profileLink = doc.createElement('a');
  profileLink.setAttribute('href', '/@other');
  stubRect(profileLink, rect(0, 0, 300, 300));
  doc.body.append(profileLink);
  assert.equal(extractTikTokMediaLinkInPage(doc, window.location), '');
});

test('resolveTikTokTabUrl normalizes direct media without scripting', async () => {
  executeCalls.length = 0;
  const result = await resolveTikTokTabUrl(
    3,
    'https://www.tiktok.com/@creator/video/7300000000000000000?is_from_webapp=1',
  );
  assert.equal(result, 'https://www.tiktok.com/@creator/video/7300000000000000000');
  assert.equal(executeCalls.length, 0);
});

test('resolveTikTokTabUrl asks the page for the active reel on feed pages', async () => {
  executeCalls.length = 0;
  executeScriptImpl = async (injection) => {
    assert.deepEqual(injection.target, { tabId: 7 });
    assert.equal(typeof injection.func, 'function');
    return [
      {
        result:
          'https://www.tiktok.com/@creator/video/7300000000000000000?is_from_webapp=1&sender_device=pc',
      },
    ];
  };
  assert.equal(
    await resolveTikTokTabUrl(7, 'https://www.tiktok.com/foryou?lang=en'),
    'https://www.tiktok.com/@creator/video/7300000000000000000',
  );
  assert.equal(executeCalls.length, 1);
});

test('resolveTikTokTabUrl degrades to null on failures and missing tab ids', async () => {
  executeCalls.length = 0;
  assert.equal(await resolveTikTokTabUrl(undefined, 'https://www.tiktok.com/foryou'), null);
  assert.equal(executeCalls.length, 0);

  executeScriptImpl = async () => [{ result: 'https://example.com/not-tiktok' }];
  assert.equal(await resolveTikTokTabUrl(9, 'https://www.tiktok.com/foryou'), null);

  executeScriptImpl = async () => {
    throw new Error('cannot access page');
  };
  assert.equal(await resolveTikTokTabUrl(9, 'https://www.tiktok.com/foryou'), null);
  assert.equal(await resolveTikTokTabUrl(9, 'https://example.com/page'), null);
});
