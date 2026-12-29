const DECIMAL = /^([+-])?(\d+)(?:\.(\d*))?$/;
/** Extra fractional digits an average keeps beyond its values' own. */
const AVERAGE_DIGITS = 6;

/**
 * A decimal number held exactly, as an integer of digits and a scale (how many of them are fractional), so
 * sums of `bigint`, `numeric` and `decimal` values never round the way JavaScript numbers would.
 */
export class ExactNumber {
  private constructor(
    private readonly digits: bigint,
    private readonly scale: number,
  ) {}

  static readonly ZERO = new ExactNumber(0n, 0);

  /** Reads an integer or a plain decimal ("-12.50"); `null` for anything else (`NaN`, `Infinity`, exponents). */
  static parse(text: string): ExactNumber | null {
    const match = DECIMAL.exec(text.trim());
    if (match === null) {
      return null;
    }
    const [, sign, whole, fraction = ''] = match;
    const digits = BigInt(`${whole}${fraction}`);
    return new ExactNumber(sign === '-' ? -digits : digits, fraction.length);
  }

  plus(other: ExactNumber): ExactNumber {
    const scale = Math.max(this.scale, other.scale);
    return new ExactNumber(this.scaledTo(scale) + other.scaledTo(scale), scale);
  }

  /** Negative, zero or positive as this number is below, equal to or above `other`. */
  compare(other: ExactNumber): number {
    const scale = Math.max(this.scale, other.scale);
    const difference = this.scaledTo(scale) - other.scaledTo(scale);
    return difference === 0n ? 0 : difference < 0n ? -1 : 1;
  }

  /** This number divided by a count, rounded half away from zero to a few more digits than it has. */
  dividedBy(count: number): ExactNumber {
    const scale = this.scale + AVERAGE_DIGITS;
    const numerator = this.scaledTo(scale);
    const divisor = BigInt(count);
    const quotient = numerator / divisor;
    const remainder = numerator % divisor;
    const halfOrMore = (remainder < 0n ? -remainder : remainder) * 2n >= divisor;
    const awayFromZero = numerator < 0n ? -1n : 1n;
    const rounded = halfOrMore ? quotient + awayFromZero : quotient;
    return new ExactNumber(rounded, scale).trimmed();
  }

  /** Plain decimal text, with as many fractional digits as its scale ("2.20" stays "2.20"). */
  toString(): string {
    const negative = this.digits < 0n;
    const absolute = (negative ? -this.digits : this.digits)
      .toString()
      .padStart(this.scale + 1, '0');
    const whole = absolute.slice(0, absolute.length - this.scale);
    const fraction = absolute.slice(absolute.length - this.scale);
    const text = fraction === '' ? whole : `${whole}.${fraction}`;
    return negative ? `-${text}` : text;
  }

  private scaledTo(scale: number): bigint {
    return this.digits * 10n ** BigInt(scale - this.scale);
  }

  /** Drops trailing fractional zeros (an average of whole numbers reads "2.5", not "2.500000"). */
  private trimmed(): ExactNumber {
    let digits = this.digits;
    let scale = this.scale;
    while (scale > 0 && digits % 10n === 0n) {
      digits /= 10n;
      scale--;
    }
    return new ExactNumber(digits, scale);
  }
}
