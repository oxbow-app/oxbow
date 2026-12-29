import { hexDump } from '@row-edits/value-viewers/bytes/hex-dump';
import { imageTypeOf } from '@row-edits/value-viewers/bytes/image-type-of';

describe('imageTypeOf', () => {
  it('tells PNG, JPEG, GIF and WebP by their signatures', () => {
    expect(imageTypeOf('89504e470d0a1a0a0000000d')).toBe('image/png');
    expect(imageTypeOf('ffd8ffe000104a464946')).toBe('image/jpeg');
    expect(imageTypeOf('474946383961')).toBe('image/gif');
    expect(imageTypeOf('52494646240000005745425056503820')).toBe('image/webp');
  });

  it('is null for any other bytes', () => {
    expect(imageTypeOf('25504446')).toBeNull();
    expect(imageTypeOf('')).toBeNull();
  });
});

describe('hexDump', () => {
  it('lays out offsets, two groups of eight bytes and the printable characters', () => {
    const hex = '89504e470d0a1a0a0000000d4948445241';

    expect(hexDump(hex).split('\n')).toEqual([
      '00000000  89 50 4e 47 0d 0a 1a 0a  00 00 00 0d 49 48 44 52  .PNG........IHDR',
      '00000010  41                                                A',
    ]);
  });

  it('is empty for no bytes', () => {
    expect(hexDump('')).toBe('');
  });
});
