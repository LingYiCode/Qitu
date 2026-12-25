// SPDX-License-Identifier: AGPL-3.0-only
import { useDeferredValue, useMemo, useState } from 'react';
import { BookmarkPlus, Plus, X } from 'lucide-react';
import {
  operatorLabels,
  operators,
  ruleFields,
  validRule,
  valueKind,
  type Field,
  type Rule,
  type Operator,
} from '../core/rules.ts';
import { IconButton, Modal } from './common.tsx';
import { useDesk } from './desk.ts';

function newRule(field: Field = 'name'): Rule {
  const op = operators(field)[0];
  const value = op === 'within' ? '7' : field === 'rating' ? '4' : '';
  return { field, op, value };
}
export function Rules({ close }: { close: () => void }) {
  const { filters, lib, filter, show, revision } = useDesk();
  const [rules, setRules] = useState<Rule[]>(() =>
    filters.rules?.length ? filters.rules : [newRule()],
  );
  const [match, setMatch] = useState(filters.match ?? 'all');
  const [invalid, setInvalid] = useState(false);
  const update = (i: number, r: Rule) =>
    setRules((rows) => rows.map((row, j) => (j === i ? r : row)));
  const ready = rules.every(validRule);
  const next = useMemo(() => ({ ...filters, rules, match }), [filters, rules, match]);
  const pending = useDeferredValue(next);
  const count = useMemo(
    () => (pending.rules.every(validRule) ? lib.index.query(pending, lib.catalog).length : null),
    [lib, pending, revision],
  );
  function apply(save: boolean) {
    if (!ready) {
      setInvalid(true);
      return;
    }
    filter({ rules, match });
    if (save) {
      show({
        type: 'text',
        title: '保存为智能文件夹',
        placeholder: '例如，近期高清视频',
        submit: (name) => lib.saveSmart(name, next),
      });
    } else close();
  }
  return (
    <Modal title="高级筛选" close={close}>
      <form
        className="rules-editor"
        onSubmit={(e) => {
          e.preventDefault();
          apply(false);
        }}
      >
        <div className="line">
          <span>在当前搜索与筛选结果中</span>
          <select
            className="field"
            aria-label="组合条件"
            value={match}
            onChange={(e) => setMatch(e.target.value as 'any' | 'all')}
          >
            <option value="all">符合全部条件</option>
            <option value="any">符合任意条件</option>
          </select>
        </div>
        <div className="rules-list">
          {rules.map((rule, i) => {
            const { field, value, op } = rule;
            const kind = valueKind(field, op);
            return (
              <div className="rule-row" key={i}>
                <select
                  className="field"
                  aria-label={'字段 ' + (i + 1)}
                  value={field}
                  onChange={(e) => update(i, newRule(e.target.value as Field))}
                >
                  {Object.entries(ruleFields).map(([id, label]) => (
                    <option key={id} value={id}>
                      {label}
                    </option>
                  ))}
                </select>
                <select
                  className="field"
                  aria-label={'条件 ' + (i + 1)}
                  value={op}
                  onChange={(e) => {
                    const target = e.target.value as Operator;
                    update(i, {
                      field,
                      op: target,
                      value:
                        kind === valueKind(field, target) ? value : target === 'within' ? '7' : '',
                    });
                  }}
                >
                  {operators(field).map((k) => (
                    <option key={k} value={k}>
                      {operatorLabels[k]}
                    </option>
                  ))}
                </select>
                {kind === 'none' ? (
                  <span />
                ) : (
                  <input
                    type={kind}
                    className="field"
                    aria-label={'值 ' + (i + 1)}
                    aria-invalid={invalid && !validRule(rule)}
                    value={value}
                    min={kind === 'number' ? (op === 'within' ? 1 : 0) : undefined}
                    max={field === 'rating' ? 5 : undefined}
                    maxLength={1024}
                    step={
                      kind === 'number' && op !== 'within' && field !== 'rating' ? 'any' : undefined
                    }
                    placeholder={
                      op === 'within' ? '天数' : field === 'rating' ? '0 – 5' : '输入条件'
                    }
                    onChange={(e) => update(i, { ...rule, value: e.target.value })}
                  />
                )}
                <IconButton
                  title={'删除条件 ' + (i + 1)}
                  icon={X}
                  onClick={() => setRules(rules.filter((_, j) => i !== j))}
                />
              </div>
            );
          })}
        </div>
        <div className="line">
          <button
            type="button"
            className="quiet-link"
            disabled={rules.length >= 20}
            onClick={() => setRules([...rules, newRule()])}
          >
            <Plus size={15} />
            添加条件
          </button>
          <button
            type="button"
            className="quiet-link"
            disabled={!rules.length}
            onClick={() => setRules([])}
          >
            清空高级条件
          </button>
        </div>
        {invalid && !ready ? (
          <p className="danger" role="alert">
            请填写有效的条件或移除空行。
          </p>
        ) : (
          <p className="dialog-hint" role="status">
            {count === null
              ? '填完条件后会在这里显示匹配数量。'
              : pending !== next
                ? '正在匹配…'
                : '匹配 ' + count.toLocaleString() + ' 项素材'}
          </p>
        )}
        <div className="dialog-actions">
          <button className="btn" type="button" onClick={() => apply(true)}>
            <BookmarkPlus size={15} />
            保存为智能文件夹
          </button>
          <button className="btn primary">应用筛选</button>
        </div>
      </form>
    </Modal>
  );
}
