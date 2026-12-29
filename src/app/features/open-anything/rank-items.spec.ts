import { OpenAnythingItem } from '@open-anything/models/open-anything-item';
import { MAX_ITEMS, rankItems } from '@open-anything/rank-items';

const table = (name: string): OpenAnythingItem => ({
  kind: 'table',
  id: `table:${name}`,
  name,
  detail: 'Table',
  schema: 'public',
  tableKind: 'table',
});

const names = (items: OpenAnythingItem[]): string[] => items.map((item) => item.name);

describe('rankItems', () => {
  const items = [
    table('customer_orders'),
    table('orders_archive'),
    table('preorders'),
    table('orders'),
    table('users'),
  ];

  it('puts the exact name first, then names starting with it, word starts and the rest', () => {
    expect(names(rankItems(items, 'orders'))).toEqual([
      'orders',
      'orders_archive',
      'customer_orders',
      'preorders',
    ]);
  });

  it('ignores case and surrounding blanks', () => {
    expect(names(rankItems(items, '  USERS '))[0]).toBe('users');
  });

  it('finds a name by its letters in order', () => {
    expect(names(rankItems(items, 'cuor'))).toEqual(['customer_orders']);
  });

  it('keeps every item in order for an empty query, up to the limit', () => {
    const many = Array.from({ length: MAX_ITEMS + 5 }, (_, index) => table(`t${index}`));

    expect(rankItems(many, '')).toHaveLength(MAX_ITEMS);
    expect(names(rankItems(items, ''))).toEqual(names(items));
  });

  it('lists nothing when no name matches', () => {
    expect(rankItems(items, 'zzz')).toEqual([]);
  });
});
