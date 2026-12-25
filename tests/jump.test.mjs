// SPDX-License-Identifier: AGPL-3.0-only
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createJumpIndex, destinations, destinationKey } from '../src/core/jump.ts';
import { newCatalog, emptyFilters } from '../src/core/model.ts';
import { summarize } from '../src/core/search.ts';
import { sample } from './fixtures.mjs';

const catalog = newCatalog();
catalog.folders = [
  { id: 'child', name: '灵感收藏', parent: 'parent' },
  { id: 'parent', name: '平面设计', parent: '' },
  { id: 'mock', name: 'Mockup iPhone', parent: '' },
];
catalog.smart = [{ id: 'smart', name: '最近设计', filters: emptyFilters }];
const image = sample(1, { folders: ['child'], tags: ['海报', '平面设计'] });
catalog.assets.set(image.id, image);
const summary = summarize(catalog);
const scopes = { all: '全部素材' };
const options = destinations(catalog, summary, scopes);
const search = createJumpIndex(options);

test('jump searches Chinese, spaced Pinyin, initials and fuzzy mixed-case words', () => {
  for (const term of ['haibao', '海报', 'Hai Bao', 'hB', 'Ｈｂ'])
    assert.equal(search(term)[0]?.label, '海报');
  assert.equal(search('mki')[0].id, 'mock');
  assert.equal(search('/pmsj')[0].id, 'parent');
  assert.equal(search('#pmsj')[0].id, '平面设计');
  assert.equal(search('平面设计/灵感')[0].id, 'child');
  assert.equal(search('lgsc')[0].parent, '平面设计');
  assert.equal(search('/平面设计')[0].count, 1);
  assert.equal(search('最近')[0].type, 'smart');
  assert.equal(search('未匹配关键词').length, 0);
});
test('classification excludes smart folders and scopes, favors recent results and bounds the list', () => {
  const tags = destinations(catalog, summary, scopes, true);
  assert(tags.every((x) => ['folder', 'tag'].includes(x.type)));
  const last = tags.at(-1);
  assert.equal(search('', [destinationKey(last)])[0].id, last.id);
  assert.equal(search('', [], 3).length, 3);
  assert(search('#').every((x) => x.type === 'tag'));
});
