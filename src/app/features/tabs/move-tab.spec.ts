import { WorkspaceTab } from '@tabs/models/workspace-tab';
import { moveTab } from './move-tab';

const tab = (n: number): WorkspaceTab => ({
  kind: 'query',
  id: `query:${n}`,
  title: `Q${n}`,
  queryId: `${n}`,
});
const ids = (tabs: readonly WorkspaceTab[]) => tabs.map((t) => t.id);

describe('moveTab', () => {
  const tabs = [tab(1), tab(2), tab(3)];

  it('moves a tab right and left', () => {
    expect(ids(moveTab(tabs, 'query:1', 2))).toEqual(['query:2', 'query:3', 'query:1']);
    expect(ids(moveTab(tabs, 'query:3', 0))).toEqual(['query:3', 'query:1', 'query:2']);
  });

  it('clamps the target to the list', () => {
    expect(ids(moveTab(tabs, 'query:1', 9))).toEqual(['query:2', 'query:3', 'query:1']);
    expect(ids(moveTab(tabs, 'query:2', -4))).toEqual(['query:2', 'query:1', 'query:3']);
  });

  it('returns the same list for an unknown tab or an unchanged position', () => {
    expect(moveTab(tabs, 'query:9', 0)).toBe(tabs);
    expect(moveTab(tabs, 'query:2', 1)).toBe(tabs);
  });
});
