import { fileName } from './file-name';

describe('fileName', () => {
  it('keeps the last part of a path on every platform', () => {
    expect(fileName('/private/tmp/shop.db')).toBe('shop.db');
    expect(fileName('C:\\data\\shop.db')).toBe('shop.db');
    expect(fileName('shop.db')).toBe('shop.db');
  });

  it('keeps a path that ends in a separator whole', () => {
    expect(fileName('/data/')).toBe('/data/');
  });
});
