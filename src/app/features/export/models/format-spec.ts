import { ExportFormat } from '@core/ipc/common/export-format';

/** How the Export menu presents a format and which options it shows for it. */
export type FormatSpec = {
  format: ExportFormat;
  /** Menu label: "CSV", "SQL INSERT". */
  label: string;
  /** File extension, without the dot. */
  extension: string;
  /** Text formats can go to the clipboard; Excel cannot. */
  copyable: boolean;
  /** Which `ExportOptions` the format reads. */
  options: {
    delimiter: boolean;
    header: boolean;
    nullText: boolean;
    decimals: boolean;
    /** The UTF-8 byte order mark Excel needs, for a saved file. */
    byteOrderMark: boolean;
    table: boolean;
  };
};
