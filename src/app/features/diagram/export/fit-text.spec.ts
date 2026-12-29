import { fitText } from '@diagram/export/fit-text';

/** Every character is 10 wide. */
const measure = (text: string) => text.length * 10;

describe('fitText', () => {
  it('keeps text that fits', () => {
    expect(fitText('orders', 60, measure)).toBe('orders');
  });

  it('cuts longer text with an ellipsis', () => {
    expect(fitText('customer_orders', 80, measure)).toBe('custome…');
  });

  it('draws nothing when not even the ellipsis fits', () => {
    expect(fitText('orders', 5, measure)).toBe('');
  });
});
