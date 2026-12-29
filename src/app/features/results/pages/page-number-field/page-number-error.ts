const NUMBER = new Intl.NumberFormat('en-US');

/**
 * Why `page` (1-based, as typed) is not a page to go to, or null when it is one. Without a `pageCount` (rows
 * not counted yet) any page from 1 up is accepted: a page past the end shows no rows.
 */
export function pageNumberError(page: number | null, pageCount: number | null): string | null {
  if (page === null || Number.isNaN(page)) {
    return 'Enter a page number.';
  }
  if (!Number.isInteger(page) || page < 1) {
    return 'Pages are numbered from 1.';
  }
  if (pageCount !== null && page > pageCount) {
    return pageCount === 1
      ? 'There is only 1 page.'
      : `There are ${NUMBER.format(pageCount)} pages.`;
  }
  return null;
}
