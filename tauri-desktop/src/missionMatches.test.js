import assert from 'node:assert/strict';
import test from 'node:test';
import { matchMissionRewards } from './missionMatches.js';

test('links a confirmed mission to one nearby exact-type report including across buckets', () => {
  const segment = { ended_at: 59_999, kind: 'MT_CAPTURE', outcome: 'committed' };
  const report = { id: 'report', date: 60_002, type: 'MT_CAPTURE', count: '1' };
  assert.equal(matchMissionRewards([segment], [report]).get(segment), report);
  assert.equal(matchMissionRewards([segment], [{ ...report, count: '2' }]).size, 0);
  assert.equal(matchMissionRewards([segment], [{ ...report, type: 'MT_DEFENSE' }]).size, 0);
});

test('never attributes a disputed report or a report to an unconfirmed segment', () => {
  const segment = { ended_at: 60_000, kind: 'MT_CAPTURE', outcome: 'committed' };
  const report = { id: 'report', date: 60_002, type: 'MT_CAPTURE', count: '1' };
  const otherReport = { ...report, id: 'other', date: 30_002 };
  assert.equal(matchMissionRewards([segment, { ...segment, ended_at: 87_000 }], [report, otherReport]).size, 0);
  assert.equal(matchMissionRewards([segment, { ...segment }], [report]).size, 0);
  assert.equal(matchMissionRewards([{ ...segment, outcome: 'aborted' }], [report]).size, 0);
});

test('distinct nearby mission nodes resolve two exact reports ahead of old reports', () => {
  const first = { ended_at: 60_000, kind: 'MT_CAPTURE', outcome: 'committed', node: 'SolNode1' };
  const second = { ...first, ended_at: 60_200, node: 'SolNode2' };
  const a = { id: 'a', date: 60_000, type: 'MT_CAPTURE', count: '1', node: 'SolNode1' };
  const b = { ...a, id: 'b', date: 60_200, node: 'SolNode2' };
  const old = { ...a, id: 'old', node: null };
  const matched = matchMissionRewards([first, second], [a, b, old]);
  assert.equal(matched.get(first), a);
  assert.equal(matched.get(second), b);
  assert.equal(matchMissionRewards([first], [b]).size, 0);
  assert.equal(matchMissionRewards([first], [old]).get(first), old);
  assert.equal(matchMissionRewards([{ ...first, node: null }], [a]).size, 1);
});

test('same-node collisions stay ambiguous and exact claims cannot be reassigned to legacy segments', () => {
  const first = { ended_at: 60_000, kind: 'MT_CAPTURE', outcome: 'committed', node: 'SolNode1' };
  const second = { ...first, ended_at: 60_200 };
  const exact = { id: 'exact', date: 60_000, type: 'MT_CAPTURE', count: '1', node: 'SolNode1' };
  const old = { ...exact, id: 'old', node: null };
  assert.equal(matchMissionRewards([first, second], [exact]).size, 0);
  assert.equal(matchMissionRewards([first], [exact, { ...exact, id: 'collision' }, old]).size, 0);
  const two = matchMissionRewards([first, { ...second, node: null }], [exact, old]);
  assert.equal(two.get(first), exact);
  assert.equal(two.size, 2);
});
