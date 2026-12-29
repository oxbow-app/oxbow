import { BYTES_PREVIEW_LENGTH } from '@results/cells/format/bytes-preview-length';

/** A hex preview of a `bytes` value (lowercase hex on the wire): `0x89504e47…` plus the size when cut. */
export function formatBytes(hex: string): string {
  const size = hex.length / 2;
  if (size <= BYTES_PREVIEW_LENGTH) {
    return `0x${hex}`;
  }
  const unit = size === 1 ? 'byte' : 'bytes';
  return `0x${hex.slice(0, BYTES_PREVIEW_LENGTH * 2)}… (${size.toLocaleString('en-US')} ${unit})`;
}
