import { JsonEntry, JsonNode } from '@row-edits/value-viewers/json-tree/models/json-node';

const WHITESPACE = /[ \t\n\r]/;
const NUMBER = /-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[eE][+-]?\d+)?/y;
const STRING = /"(?:[^"\\\u0000-\u001f]|\\(?:["\\/bfnrt]|u[0-9a-fA-F]{4}))*"/y;
const LITERALS = ['true', 'false', 'null'] as const;

/**
 * Parses JSON text into a `JsonNode` tree, keeping key order and number text as written; `null` when the
 * text is not valid JSON. Recursive descent over a cursor, since `JSON.parse` would reorder and round.
 */
export function parseJsonTree(text: string): JsonNode | null {
  const parser = new JsonTreeParser(text);
  const node = parser.value();
  return node !== null && parser.atEnd() ? node : null;
}

class JsonTreeParser {
  private at = 0;

  constructor(private readonly text: string) {}

  atEnd(): boolean {
    this.skipWhitespace();
    return this.at === this.text.length;
  }

  value(): JsonNode | null {
    this.skipWhitespace();
    switch (this.text[this.at]) {
      case '{':
        return this.object();
      case '[':
        return this.array();
      case '"':
        return this.string();
    }
    return this.literal() ?? this.number();
  }

  private object(): JsonNode | null {
    this.at++;
    const entries: JsonEntry[] = [];
    if (this.consume('}')) {
      return { kind: 'object', entries };
    }
    do {
      this.skipWhitespace();
      const key = this.string();
      if (key === null || key.kind !== 'string' || !this.consume(':')) {
        return null;
      }
      const node = this.value();
      if (node === null) {
        return null;
      }
      entries.push({ key: key.value, node });
    } while (this.consume(','));
    return this.consume('}') ? { kind: 'object', entries } : null;
  }

  private array(): JsonNode | null {
    this.at++;
    const items: JsonNode[] = [];
    if (this.consume(']')) {
      return { kind: 'array', items };
    }
    do {
      const node = this.value();
      if (node === null) {
        return null;
      }
      items.push(node);
    } while (this.consume(','));
    return this.consume(']') ? { kind: 'array', items } : null;
  }

  private string(): JsonNode | null {
    const text = this.match(STRING);
    return text === null ? null : { kind: 'string', text, value: JSON.parse(text) as string };
  }

  private number(): JsonNode | null {
    const text = this.match(NUMBER);
    return text === null ? null : { kind: 'number', text };
  }

  private literal(): JsonNode | null {
    const literal = LITERALS.find((word) => this.text.startsWith(word, this.at));
    if (literal === undefined) {
      return null;
    }
    this.at += literal.length;
    return { kind: literal === 'null' ? 'null' : 'boolean', text: literal };
  }

  private match(pattern: RegExp): string | null {
    pattern.lastIndex = this.at;
    const found = pattern.exec(this.text);
    if (found === null) {
      return null;
    }
    this.at += found[0].length;
    return found[0];
  }

  /** Skips whitespace, then takes `char` if it comes next. */
  private consume(char: string): boolean {
    this.skipWhitespace();
    if (this.text[this.at] !== char) {
      return false;
    }
    this.at++;
    return true;
  }

  private skipWhitespace(): void {
    while (this.at < this.text.length && WHITESPACE.test(this.text[this.at])) {
      this.at++;
    }
  }
}
