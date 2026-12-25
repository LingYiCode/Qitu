// SPDX-License-Identifier: AGPL-3.0-only
import type { Asset, Filters } from './model.ts';

export const fieldLabels = {
  all: '全部字段',
  name: '名称',
  tags: '标签',
  note: '备注',
  source: '来源网址',
  marks: '标注与视频笔记',
};
export type SearchField = keyof typeof fieldLabels;
export const ruleFields = {
  name: '名称',
  tags: '标签',
  ext: '扩展名',
  source: '来源网址',
  note: '备注',
  marks: '标注与视频笔记',
  size: '文件大小 (MiB)',
  duration: '视频时长 (秒)',
  width: '宽度 (px)',
  height: '高度 (px)',
  rating: '评分',
  created: '添加日期',
  modified: '修改日期',
};
export type Field = keyof typeof ruleFields;
export const operatorLabels = {
  includes: '包含',
  excludes: '不包含',
  begins: '开头为',
  ends: '结尾为',
  exact: '等于',
  present: '有内容',
  empty: '无内容',
  min: '至少',
  max: '至多',
  within: '近几天',
  before: '早于',
  after: '不早于',
  on: '当天',
};
export type Operator = keyof typeof operatorLabels;
export type Rule = { field: Field; op: Operator; value: string };
export function operators(field: Field): Operator[] {
  if (field === 'created' || field === 'modified') return ['within', 'on', 'after', 'before'];
  if (['size', 'duration', 'width', 'height', 'rating'].includes(field))
    return ['min', 'max', 'exact'];
  if (field === 'tags' || field === 'marks')
    return ['includes', 'excludes', 'exact', 'present', 'empty'];
  return ['includes', 'excludes', 'begins', 'ends', 'exact', 'present', 'empty'];
}
export function valueKind(field: Field, op: Operator) {
  if (op === 'present' || op === 'empty') return 'none';
  if (op === 'before' || op === 'after' || op === 'on') return 'date';
  if (
    op === 'within' ||
    op === 'max' ||
    op === 'min' ||
    (op === 'exact' && operators(field).includes('min'))
  )
    return 'number';
  return 'text';
}
export function validRule(r: Rule) {
  if (
    !r ||
    typeof r !== 'object' ||
    typeof r.field !== 'string' ||
    !Object.hasOwn(ruleFields, r.field) ||
    !operators(r.field).includes(r.op) ||
    typeof r.value !== 'string'
  )
    return false;
  const type = valueKind(r.field, r.op);
  if (type === 'none') return true;
  if (!r.value.trim() || r.value.length > 1024) return false;
  if (type === 'number') {
    const n = Number(r.value);
    if (!Number.isFinite(n) || n < 0) return false;
    if (r.op === 'within') return Number.isInteger(n) && n > 0 && n <= 36500;
    return r.field !== 'rating' || (n <= 5 && Number.isInteger(n));
  }
  if (type === 'date') {
    if (!/^\d{4}-\d\d-\d\d$/.test(r.value)) return false;
    const d = new Date(r.value + 'T00:00:00Z');
    return Number.isFinite(d.valueOf()) && d.toISOString().slice(0, 10) === r.value;
  }
  return true;
}
function testFor({ field, op, value }: Rule, now: number): (a: Asset) => boolean {
  if (field === 'created' || field === 'modified') {
    if (op === 'within') {
      const earliest = now - Number(value) * 86400000;
      return (item) => item[field] >= earliest && item[field] <= now;
    }
    const date = new Date(value + 'T00:00:00');
    const start = date.getTime();
    const end = date.setDate(date.getDate() + 1);
    if (op === 'before') return (a) => a[field] < start;
    if (op === 'after') return (a) => a[field] >= start;
    return (a) => a[field] >= start && a[field] < end;
  }
  if (
    field === 'width' ||
    field === 'height' ||
    field === 'rating' ||
    field === 'size' ||
    field === 'duration'
  ) {
    const target = Number(value) * (field === 'size' ? 1048576 : 1);
    return (a) => {
      if (field === 'duration' && !a.duration) return false;
      return op === 'min'
        ? a[field] >= target
        : op === 'max'
          ? a[field] <= target
          : a[field] === target;
    };
  }
  const part = value.normalize('NFKC').trim().toLowerCase();
  function matches(input: string) {
    const normalized = input.normalize('NFKC').toLowerCase();
    switch (op) {
      case 'begins':
        return normalized.startsWith(part);
      case 'ends':
        return normalized.endsWith(part);
      case 'exact':
        return normalized === part;
      default:
        return normalized.includes(part);
    }
  }
  return (item) => {
    const text = field === 'marks' ? item.marks : item[field];
    if (op === 'present') return !!text?.length;
    if (op === 'empty') return !text?.length;
    const found =
      typeof text === 'string'
        ? matches(text)
        : (text?.some((x) => matches(typeof x === 'string' ? x : x.text)) ?? false);
    return op === 'excludes' ? !found : found;
  };
}

export function compileRules(filters: Filters, now: number) {
  if (!filters.rules?.length) return;
  const tests = filters.rules.map((r) => testFor(r, now));
  const any = filters.match === 'any';
  return (a: Asset) => {
    for (const test of tests) if (test(a) === any) return any;
    return !any;
  };
}

export function toggleFilterTag(f: Filters, name: string, exclude = false): Partial<Filters> {
  const tags = f.tags.filter((t) => t !== name);
  const omitted = (f.omitTags ?? []).filter((t) => t !== name);
  if (exclude && !f.omitTags?.includes(name)) omitted.push(name);
  if (!exclude && !f.tags.includes(name)) tags.push(name);
  return { tags, omitTags: omitted };
}

export function renameFilterTag(f: Filters, from: string, to: string) {
  function mapTags(tags: string[]) {
    const result = new Map<string, string>();
    for (const t of tags) {
      const v = t === from ? to : t;
      if (v) result.set(v.normalize('NFKC').toLowerCase(), v);
    }
    return [...result.values()];
  }
  const tags = mapTags(f.tags);
  return { tags, omitTags: mapTags(f.omitTags ?? []).filter((t) => !tags.includes(t)) };
}
