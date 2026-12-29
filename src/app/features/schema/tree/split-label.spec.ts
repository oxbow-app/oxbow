import { splitLabel } from './split-label';

describe('splitLabel', () => {
  it('returns one plain run without a needle', () => {
    expect(splitLabel('orders', '')).toEqual([{ text: 'orders', match: false }]);
  });

  it('marks every case-insensitive occurrence and keeps the original casing', () => {
    expect(splitLabel('Order_ORDER', 'order')).toEqual([
      { text: 'Order', match: true },
      { text: '_', match: false },
      { text: 'ORDER', match: true },
    ]);
  });

  it('keeps text around a match', () => {
    expect(splitLabel('my_orders_v2', 'order')).toEqual([
      { text: 'my_', match: false },
      { text: 'order', match: true },
      { text: 's_v2', match: false },
    ]);
  });
});
