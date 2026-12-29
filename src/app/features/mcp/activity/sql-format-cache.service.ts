import { Injectable } from '@angular/core';
import { EngineKind } from '@core/ipc/common/engine-kind';
import { formatSql } from '@editor/format/format-sql';

/**
 * The calls' SQL as Format SQL lays it out, kept for the window's lifetime: formatting takes a moment, and a call
 * drawn first as sent and then formatted jumps. Settings formats the log's SQL when it opens, so Activity draws
 * each call laid out from the start.
 */
@Injectable({ providedIn: 'root' })
export class SqlFormatCacheService {
  private readonly done = new Map<string, string>();
  private readonly pending = new Map<string, Promise<string>>();

  /** The SQL laid out, if it has been already. */
  get(engine: EngineKind, sql: string): string | undefined {
    return this.done.get(key(engine, sql));
  }

  /** The SQL laid out; as sent when the formatter cannot read it. */
  format(engine: EngineKind, sql: string): Promise<string> {
    const id = key(engine, sql);
    const known = this.done.get(id);
    if (known !== undefined) {
      return Promise.resolve(known);
    }
    let running = this.pending.get(id);
    if (!running) {
      running = formatSql(engine, sql)
        .catch(() => sql)
        .then((formatted) => {
          this.done.set(id, formatted);
          this.pending.delete(id);
          return formatted;
        });
      this.pending.set(id, running);
    }
    return running;
  }
}

function key(engine: EngineKind, sql: string): string {
  return `${engine}\n${sql}`;
}
