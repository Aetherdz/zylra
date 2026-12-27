// Unit tests for extension/lib/download.ts (context target picking and popup
// quality/audio mapping).
const test = require('node:test');
const assert = require('node:assert/strict');

const { pickUrl, isDownloadableUrl, resolveChoice } = require('./.out/lib/download.js');

test('pickUrl prefers an explicit link over media src', () => {
  assert.equal(
    pickUrl({
      linkUrl: 'https://example.com/watch?v=full',
      srcUrl: 'https://cdn.example.com/seg/part-001.m4s',
      pageUrl: 'https://example.com/page',
    }),
    'https://example.com/watch?v=full',
  );
});

test('pickUrl uses the iframe page instead of the media src', () => {
  assert.equal(
    pickUrl({
      frameUrl: 'https://player.example.com/embed/abc',
      pageUrl: 'https://blog.example.com/post',
      srcUrl: 'https://cdn.example.com/video/720p/chunk.mp4',
    }),
    'https://player.example.com/embed/abc',
  );
});

test('pickUrl ignores an identical frameUrl and picks the page', () => {
  assert.equal(
    pickUrl({
      frameUrl: 'https://example.com/page',
      pageUrl: 'https://example.com/page',
      srcUrl: 'https://cdn.example.com/segment.ts',
    }),
    'https://example.com/page',
  );
});

test('pickUrl never sends blob/data src when a page exists', () => {
  assert.equal(
    pickUrl({
      pageUrl: 'https://www.youtube.com/watch?v=dQw4w9WgXcQ',
      srcUrl: 'blob:https://www.youtube.com/abc',
    }),
    'https://www.youtube.com/watch?v=dQw4w9WgXcQ',
  );
});

test('pickUrl uses srcUrl only when no page or link exists', () => {
  assert.equal(
    pickUrl({ srcUrl: 'https://cdn.example.com/movie.mp4' }),
    'https://cdn.example.com/movie.mp4',
  );
  assert.equal(pickUrl({ srcUrl: 'blob:https://example.com/x' }), null);
  assert.equal(pickUrl({}), null);
});

test('pickUrl normalizes TikTok video links and prefers a media link over a profile link', () => {
  assert.equal(
    pickUrl({
      linkUrl:
        'https://www.tiktok.com/@creator/video/7300000000000000000?is_from_webapp=1&sender_device=pc',
      srcUrl: 'https://v16-webapp.tiktok.com/segment.mp4',
      pageUrl:
        'https://www.tiktok.com/@creator/video/7300000000000000000?is_from_webapp=1',
    }),
    'https://www.tiktok.com/@creator/video/7300000000000000000',
  );
  assert.equal(
    pickUrl({
      linkUrl: 'https://www.tiktok.com/@someone',
      pageUrl: 'https://www.tiktok.com/@creator/video/2?lang=en',
    }),
    'https://www.tiktok.com/@creator/video/2',
  );
  assert.equal(
    pickUrl({
      pageUrl: 'https://www.tiktok.com/foryou?lang=en',
      srcUrl: 'https://v16-webapp.tiktok.com/segment.mp4',
    }),
    'https://www.tiktok.com/foryou',
  );
  assert.equal(
    pickUrl({ linkUrl: 'https://vm.tiktok.com/ZMabc123/?_r=1&_t=abc' }),
    'https://vm.tiktok.com/ZMabc123',
  );
});

test('isDownloadableUrl accepts only http and https', () => {
  assert.equal(isDownloadableUrl('https://example.com/a'), true);
  assert.equal(isDownloadableUrl('http://example.com/a'), true);
  assert.equal(isDownloadableUrl('file:///tmp/a'), false);
  assert.equal(isDownloadableUrl(undefined), false);
});

test('resolveChoice maps auto, presets and explicit formats', () => {
  assert.deepEqual(resolveChoice('auto', 'auto', '1080p'), {
    preset: '1080p',
    formatId: undefined,
    audioFormatId: undefined,
  });
  assert.deepEqual(resolveChoice('720p', 'auto', 'best'), {
    preset: '720p',
    formatId: undefined,
    audioFormatId: undefined,
  });
  assert.deepEqual(resolveChoice('395', '251', 'best'), {
    preset: 'best',
    formatId: '395',
    audioFormatId: '251',
  });
  assert.deepEqual(resolveChoice('audio_mp3', '140', 'best'), {
    preset: 'audio_mp3',
    formatId: undefined,
    audioFormatId: '140',
  });
  assert.deepEqual(resolveChoice('audio_flac', 'auto', 'best'), {
    preset: 'audio_flac',
    formatId: undefined,
    audioFormatId: undefined,
  });
  assert.deepEqual(resolveChoice('', '', ''), {
    preset: 'best',
    formatId: undefined,
    audioFormatId: undefined,
  });
});
