import assert from 'node:assert/strict';
import fs from 'node:fs';
import {
  DEFAULT_LOCALE,
  LOCALES,
  MESSAGES,
  STORAGE_KEY,
  SYSTEM,
  format,
  getLocale,
  matchLanguage,
  normalizePreference,
  resolveLocale,
  setLocale,
  t,
} from '../www/i18n.mjs';
import { I18nView } from '../www/i18n-view.mjs';

assert.deepEqual(LOCALES, ['zh-CN', 'en', 'ja']);
assert.equal(DEFAULT_LOCALE, 'zh-CN');
assert.equal(SYSTEM, 'system');
assert.equal(STORAGE_KEY, 'recollectbeat.language');

function preferenceAndLocaleResolution() {
  assert.equal(normalizePreference('zh-CN'), 'zh-CN');
  assert.equal(normalizePreference('en'), 'en');
  assert.equal(normalizePreference('ja'), 'ja');
  assert.equal(normalizePreference('system'), 'system');
  for (const value of ['', null, undefined, 'fr', 'en-US', 'zh', 12]) {
    assert.equal(normalizePreference(value), 'system');
  }

  assert.equal(matchLanguage('zh'), 'zh-CN');
  assert.equal(matchLanguage('zh-TW'), 'zh-CN');
  assert.equal(matchLanguage('zh_Hans_CN'), 'zh-CN');
  assert.equal(matchLanguage('en_US'), 'en');
  assert.equal(matchLanguage('ja_JP'), 'ja');
  assert.equal(matchLanguage('fr_FR'), null);
  assert.equal(matchLanguage(null), null);
  assert.equal(matchLanguage(''), null);

  assert.equal(resolveLocale('en', ['ja-JP']), 'en');
  assert.equal(resolveLocale('zh-CN', ['en-US']), 'zh-CN');
  assert.equal(resolveLocale('system', ['fr-FR', 'en_GB', 'ja-JP']), 'en');
  assert.equal(resolveLocale('system', ['zh-TW']), 'zh-CN');
  assert.equal(resolveLocale('system', ['ja_JP']), 'ja');
  assert.equal(resolveLocale('bogus', ['ja-JP']), 'ja');
  assert.equal(resolveLocale('system', []), DEFAULT_LOCALE);
  assert.equal(resolveLocale('system', [null, '']), DEFAULT_LOCALE);

  assert.equal(setLocale('ja'), 'ja');
  assert.equal(getLocale(), 'ja');
  assert.equal(setLocale('fr'), DEFAULT_LOCALE);
  assert.equal(getLocale(), DEFAULT_LOCALE);
}

function dictionaryIntegrity() {
  const locales = [...LOCALES];
  const referenceKeys = Object.keys(MESSAGES['zh-CN']).sort();
  for (const locale of ['en', 'ja']) {
    assert.deepEqual(Object.keys(MESSAGES[locale]).sort(), referenceKeys, `${locale} key set`);
  }

  const placeholderPattern = /\{([a-zA-Z0-9_]+)\}/g;
  const placeholdersOf = (text) => [...text.matchAll(placeholderPattern)].map((match) => match[1]).sort();
  for (const key of referenceKeys) {
    let expected = null;
    for (const locale of locales) {
      const value = MESSAGES[locale][key];
      const branches = typeof value === 'string'
        ? [value]
        : Object.entries(value ?? {}).map(([branch, text]) => {
          assert.equal(typeof text, 'string', `${locale}.${key}.${branch} must be a string`);
          return text;
        });
      if (typeof value === 'object') {
        assert.equal(typeof value.other, 'string', `${locale}.${key} must have an other branch`);
      }
      if (locale === 'en' && typeof value === 'object') {
        assert.equal(typeof value.one, 'string', `en.${key} must have a one branch`);
      }
      assert.ok(branches.length > 0, `${locale}.${key} must not be empty`);
      for (const text of branches) {
        assert.ok(text.length > 0, `${locale}.${key} branch must not be empty`);
        const placeholders = placeholdersOf(text);
        if (expected === null) expected = placeholders;
        else assert.deepEqual(placeholders, expected, `${locale}.${key} placeholders`);
      }
    }
  }
}

function htmlReferencesExist() {
  const www = new URL('../www/', import.meta.url);
  const keys = new Set();
  const allowedAttributes = new Set(['title', 'aria-label', 'placeholder', 'alt']);
  for (const file of ['index.html', 'anim.html']) {
    const html = fs.readFileSync(new URL(file, www), 'utf8');
    if (file === 'index.html') {
      const bootScript = html.slice(html.indexOf('<script type="module">'));
      assert.match(bootScript, /document\.documentElement\.lang\s*=/, 'boot error script sets html lang');
    }
    for (const match of html.matchAll(/data-i18n="([^"]+)"/g)) keys.add(match[1]);
    for (const match of html.matchAll(/data-i18n-attr="([^"]*)"/g)) {
      for (const part of match[1].split(';')) {
        const trimmed = part.trim();
        if (!trimmed) continue;
        const separator = trimmed.indexOf(':');
        assert.ok(separator > 0, `${file}: invalid data-i18n-attr binding: ${trimmed}`);
        const attribute = trimmed.slice(0, separator).trim();
        const key = trimmed.slice(separator + 1).trim();
        assert.ok(allowedAttributes.has(attribute), `${file}: unexpected attribute ${attribute}`);
        assert.ok(key.length > 0, `${file}: missing attribute key`);
        keys.add(key);
      }
    }
  }
  assert.ok(keys.size > 100, 'expected the pages to bind their static copy');
  for (const key of keys) {
    for (const locale of LOCALES) {
      assert.ok(Object.prototype.hasOwnProperty.call(MESSAGES[locale], key), `${locale} missing ${key}`);
    }
  }
}

function formattingAndFallback() {
  setLocale('zh-CN');
  assert.equal(format('Hi {name}!', { name: 'A' }), 'Hi A!');
  assert.equal(format('Hi {name}!', {}), 'Hi {name}!');
  assert.equal(format('{a} / {b}', { a: 1 }), '1 / {b}');
  assert.equal(t('library.count', { count: 3 }), '3 首');
  assert.equal(t('missing.key', {}, 'zh-CN'), 'missing.key');

  setLocale('en');
  assert.equal(t('library.count', { count: 1 }), '1 song');
  assert.equal(t('library.count', { count: 2 }), '2 songs');
  assert.equal(t('library.count', { count: 1 }, 'zh-CN'), '1 首');
  assert.equal(t('library.count_filtered', { shown: 1, count: 1, total: 1 }, 'en'), '1 / 1 song');
  assert.equal(t('filters.tag_option', { name: 'Tag', count: 2 }, 'en'), 'Tag (2)');
  assert.equal(
    t('library.summary_stats', { songs: 1, charts: 2, covers: 1, audio: 1, type4: 2 }, 'en'),
    'Songs: 1 · Charts: 2 · Covers: 1 · Audio: 1 · Switch Long: 2',
  );
  assert.equal(
    t('chart_info.bpm_changes_value', { changes: 1, markers: 1 }, 'en'),
    'BPM changes: 1 · Time markers: 1',
  );
  assert.equal(
    t('playback.timeline_stats', { bins: 1, total: 1 }, 'en'),
    'Sections: 1 · Notes: 1',
  );
  assert.equal(
    t('status.verify_complete', { hash: 'abc', frame: 1, events: 1 }, 'en'),
    'Verification complete · hash abc · frame 1 · Events: 1',
  );

  MESSAGES['zh-CN']['test.fallback_only'] = '仅中文';
  try {
    assert.equal(t('test.fallback_only', {}, 'en'), '仅中文');
    assert.equal(t('test.fallback_only', {}, 'ja'), '仅中文');
  } finally {
    delete MESSAGES['zh-CN']['test.fallback_only'];
  }

  setLocale('fr');
  assert.equal(getLocale(), 'zh-CN');
}

function copyRules() {
  assert.equal(
    t('timeline.object_count', { clock: '0:00.00', count: 5 }, 'zh-CN'),
    '0:00.00 · 5 音符',
  );
  assert.equal(
    t('timeline.object_count', { clock: '0:00.00', count: 5 }, 'ja'),
    '0:00.00 · 5オブジェクト',
  );
  assert.equal(t('timeline.object_count', { clock: '0:00.00', count: 1 }, 'en'), '0:00.00 · 1 note');
  assert.equal(t('timeline.object_count', { clock: '0:00.00', count: 5 }, 'en'), '0:00.00 · 5 notes');
  assert.equal(t('options.seed_invalid', {}, 'zh-CN'), '种子必须是 0–0xffffffff 之间的整数');
  assert.equal(t('options.seed_invalid', {}, 'ja'), 'シードは0〜0xffffffffの整数である必要があります');
  assert.equal(t('transport.ab_aria', {}, 'zh-CN'), 'A–B 循环');
  assert.equal(t('transport.ab_aria', {}, 'ja'), 'A–Bループ');
  assert.equal(t('filters.tag_option', { name: 'Tag', count: 2 }, 'zh-CN'), 'Tag（2）');
  assert.match(t('keys.seek_2s', {}, 'ja'), /2秒早送り/);
  assert.match(t('keys.seek_10s', {}, 'ja'), /10秒早送り/);

  for (const [key, value] of Object.entries(MESSAGES.ja)) {
    const texts = typeof value === 'string' ? [value] : Object.values(value);
    for (const text of texts) {
      assert.doesNotMatch(text, /[\u3040-\u30ff\u4e00-\u9fff] +[A-Za-z0-9{]/, `ja ${key} has a space after Japanese`);
      assert.doesNotMatch(text, /[A-Za-z0-9}] +[\u3040-\u30ff\u4e00-\u9fff]/, `ja ${key} has a space before Japanese`);
      assert.doesNotMatch(text, /[()]/, `ja ${key} uses half-width parentheses`);
    }
  }
  for (const [key, value] of Object.entries(MESSAGES['zh-CN'])) {
    const texts = typeof value === 'string' ? [value] : Object.values(value);
    for (const text of texts) {
      assert.doesNotMatch(text, /[()]/, `zh-CN ${key} uses half-width parentheses`);
      assert.equal(text.includes('乐曲'), false, `zh-CN ${key} should use 曲目 for songs`);
    }
  }
}

function fakeElement(attributes = {}, textContent = '') {
  const values = new Map(Object.entries(attributes));
  return {
    textContent,
    getAttribute(name) {
      return values.has(name) ? values.get(name) : null;
    },
    setAttribute(name, value) {
      values.set(name, String(value));
    },
  };
}

function fakeDocument() {
  const textElement = fakeElement({ 'data-i18n': 'page.title' }, 'old title');
  const attrElement = fakeElement({ 'data-i18n-attr': 'placeholder:search.placeholder;aria-label:search.aria' });
  return {
    documentElement: { lang: '' },
    textElement,
    attrElement,
    querySelectorAll(selector) {
      if (selector === '[data-i18n]') return [textElement];
      if (selector === '[data-i18n-attr]') return [attrElement];
      return [];
    },
  };
}

function fakeSelect() {
  const listeners = new Map();
  return {
    value: '',
    addEventListener(type, listener) {
      listeners.set(type, listener);
    },
    dispatch(type) {
      listeners.get(type)?.();
    },
  };
}

function viewSwitchingAndPersistence() {
  const storageData = new Map();
  const storage = {
    getItem(key) {
      return storageData.has(key) ? storageData.get(key) : null;
    },
    setItem(key, value) {
      storageData.set(key, String(value));
    },
  };
  const documentRef = fakeDocument();
  const select = fakeSelect();
  const changes = [];
  const view = new I18nView({
    select,
    onChange: (payload) => changes.push(payload),
    documentRef,
    storage,
    navigatorRef: { languages: ['ja-JP', 'en-US'], language: 'ja-JP' },
  });

  view.start();
  assert.equal(view.preference, 'system');
  assert.equal(view.locale, 'ja');
  assert.equal(documentRef.documentElement.lang, 'ja');
  assert.equal(documentRef.textElement.textContent, MESSAGES.ja['page.title']);
  assert.equal(
    documentRef.attrElement.getAttribute('placeholder'),
    MESSAGES.ja['search.placeholder'],
  );
  assert.equal(documentRef.attrElement.getAttribute('aria-label'), MESSAGES.ja['search.aria']);
  assert.equal(select.value, 'system');
  assert.equal(changes.length, 0, 'initial start must not call onChange');

  view.setPreference('en');
  assert.equal(view.preference, 'en');
  assert.equal(view.locale, 'en');
  assert.equal(documentRef.documentElement.lang, 'en');
  assert.equal(documentRef.textElement.textContent, MESSAGES.en['page.title']);
  assert.equal(storageData.get(STORAGE_KEY), 'en');
  assert.equal(select.value, 'en');
  assert.deepEqual(changes.at(-1), { locale: 'en', preference: 'en' });

  view.setPreference('fr');
  assert.equal(view.preference, 'system');
  assert.equal(storageData.get(STORAGE_KEY), 'system');
  assert.equal(view.locale, 'ja', 'invalid preference falls back to browser language');
  assert.deepEqual(changes.at(-1), { locale: 'ja', preference: 'system' });

  select.value = 'zh-CN';
  select.dispatch('change');
  assert.equal(view.preference, 'zh-CN');
  assert.equal(view.locale, 'zh-CN');
  assert.equal(storageData.get(STORAGE_KEY), 'zh-CN');
  assert.deepEqual(changes.at(-1), { locale: 'zh-CN', preference: 'zh-CN' });

  // Storage exceptions fall back to an in-memory preference instead of failing.
  const blockedDocument = fakeDocument();
  const blockedSelect = fakeSelect();
  const blocked = new I18nView({
    select: blockedSelect,
    documentRef: blockedDocument,
    storage: {
      getItem() {
        throw new Error('blocked');
      },
      setItem() {
        throw new Error('blocked');
      },
    },
    navigatorRef: { language: 'fr-FR' },
  });
  blocked.start();
  assert.equal(blocked.preference, 'system');
  assert.equal(blocked.locale, 'zh-CN');
  assert.equal(blockedDocument.documentElement.lang, 'zh-CN');
  blocked.setPreference('en');
  assert.equal(blocked.preference, 'en');
  assert.equal(blocked.locale, 'en');
  assert.equal(blockedDocument.documentElement.lang, 'en');
  assert.equal(blockedSelect.value, 'en');

  // navigator.languages missing falls back to navigator.language.
  const fallback = new I18nView({
    documentRef: fakeDocument(),
    storage: { getItem: () => null, setItem() {} },
    navigatorRef: { language: 'en_GB' },
  });
  fallback.start();
  assert.equal(fallback.locale, 'en');
}

function modCopy() {
  assert.equal(t('mods.category.custom', {}, 'zh-CN'), '自定义');
  assert.equal(t('mods.category.custom', {}, 'en'), 'Custom');
  assert.equal(t('mods.category.custom', {}, 'ja'), 'カスタム');
  for (const locale of LOCALES) {
    assert.equal(t('mods.item.straight_fall.name', {}, locale), 'Straight Fall');
    assert.equal(t('mods.item.infinite_just_reflec.name', {}, locale), 'Infinite JUST REFLEC');
    assert.equal(t('mods.multiplier', {}, locale) !== '', true);
    assert.doesNotMatch(
      t('mods.item.infinite_just_reflec.desc', {}, locale),
      /不计记录|unranked|記録対象外/i,
    );
  }
}

preferenceAndLocaleResolution();
dictionaryIntegrity();
htmlReferencesExist();
formattingAndFallback();
copyRules();
modCopy();
viewSwitchingAndPersistence();
setLocale('zh-CN');
console.log('viewer i18n tests passed');
