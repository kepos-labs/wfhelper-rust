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
