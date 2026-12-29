import { FormatSpec } from '@export/models/format-spec';

const NONE = {
  delimiter: false,
  header: false,
  nullText: false,
  decimals: false,
  byteOrderMark: false,
  table: false,
};

/** Every export format, in menu order. */
export const FORMAT_SPECS: readonly FormatSpec[] = [
  {
    format: 'csv',
    label: 'CSV',
    extension: 'csv',
    copyable: true,
    options: { ...NONE, delimiter: true, header: true, nullText: true, byteOrderMark: true },
  },
  {
    format: 'tsv',
    label: 'TSV',
    extension: 'tsv',
    copyable: true,
    options: { ...NONE, header: true, nullText: true, byteOrderMark: true },
  },
  {
    format: 'json',
    label: 'JSON',
    extension: 'json',
    copyable: true,
    options: { ...NONE, decimals: true },
  },
  {
    format: 'jsonLines',
    label: 'JSON Lines',
    extension: 'jsonl',
    copyable: true,
    options: { ...NONE, decimals: true },
  },
  {
    format: 'sql',
    label: 'SQL INSERT',
    extension: 'sql',
    copyable: true,
    options: { ...NONE, table: true },
  },
  {
    format: 'markdown',
    label: 'Markdown',
    extension: 'md',
    copyable: true,
    options: { ...NONE, nullText: true },
  },
  {
    format: 'html',
    label: 'HTML',
    extension: 'html',
    copyable: true,
    options: { ...NONE, nullText: true },
  },
  { format: 'xml', label: 'XML', extension: 'xml', copyable: true, options: NONE },
  {
    format: 'xlsx',
    label: 'Excel',
    extension: 'xlsx',
    copyable: false,
    options: { ...NONE, header: true, nullText: true },
  },
];
