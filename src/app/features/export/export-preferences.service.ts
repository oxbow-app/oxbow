import { Service } from '@angular/core';
import { ExportFormat } from '@core/ipc/common/export-format';
import { FORMAT_SPECS } from '@export/format-specs';
import { CsvDelimiter } from '@export/ipc/export-options';
import { StoredPreference } from '@shared/preferences/stored-preference';

/**
 * The Export panel's last choices, kept across launches like a save panel's: the format and the options of the
 * formats. Which rows and the INSERT table name depend on the result, so they are not kept.
 */
@Service()
export class ExportPreferencesService {
  private readonly formatPreference = new StoredPreference<ExportFormat>(
    'oxbow.export.format',
    (stored) => FORMAT_SPECS.find((spec) => spec.format === stored)?.format ?? 'csv',
  );
  private readonly delimiterPreference = new StoredPreference<CsvDelimiter>(
    'oxbow.export.delimiter',
    (stored) => (stored === 'semicolon' ? 'semicolon' : 'comma'),
  );
  private readonly headerPreference = new StoredPreference(
    'oxbow.export.includeHeader',
    (stored) => stored !== 'false',
  );
  private readonly nullAsTextPreference = new StoredPreference(
    'oxbow.export.nullAsText',
    (stored) => stored === 'true',
  );
  private readonly decimalsPreference = new StoredPreference(
    'oxbow.export.decimalsAsNumbers',
    (stored) => stored === 'true',
  );
  private readonly byteOrderMarkPreference = new StoredPreference(
    'oxbow.export.byteOrderMark',
    (stored) => stored === 'true',
  );

  /** CSV until another is chosen. */
  readonly format = this.formatPreference.value;
  readonly delimiter = this.delimiterPreference.value;
  /** On until turned off. */
  readonly includeHeader = this.headerPreference.value;
  readonly nullAsText = this.nullAsTextPreference.value;
  readonly decimalsAsNumbers = this.decimalsPreference.value;
  readonly byteOrderMark = this.byteOrderMarkPreference.value;

  setFormat(format: ExportFormat): void {
    this.formatPreference.set(format);
  }

  setDelimiter(delimiter: CsvDelimiter): void {
    this.delimiterPreference.set(delimiter);
  }

  setIncludeHeader(include: boolean): void {
    this.headerPreference.set(include);
  }

  setNullAsText(asText: boolean): void {
    this.nullAsTextPreference.set(asText);
  }

  setDecimalsAsNumbers(asNumbers: boolean): void {
    this.decimalsPreference.set(asNumbers);
  }

  setByteOrderMark(mark: boolean): void {
    this.byteOrderMarkPreference.set(mark);
  }
}
