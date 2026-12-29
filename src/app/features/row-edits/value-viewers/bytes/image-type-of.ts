/** An image format the bytes viewer shows, as its media type. */
export type ImageType = 'image/png' | 'image/jpeg' | 'image/gif' | 'image/webp';

/** Each format's signature at the start of the file, in lowercase hex; `..` matches any byte. */
const SIGNATURES: readonly [RegExp, ImageType][] = [
  [/^89504e470d0a1a0a/, 'image/png'],
  [/^ffd8ff/, 'image/jpeg'],
  [/^474946383[79]61/, 'image/gif'],
  [/^52494646.{8}57454250/, 'image/webp'],
];

/** The image format of a `bytes` value (lowercase hex) from its signature, or `null` for anything else. */
export function imageTypeOf(hex: string): ImageType | null {
  const head = hex.slice(0, 24).toLowerCase();
  return SIGNATURES.find(([signature]) => signature.test(head))?.[1] ?? null;
}
