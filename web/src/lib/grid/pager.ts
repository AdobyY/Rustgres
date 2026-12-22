interface Shown {
  /** The first row in view, counted from 0, with a fraction. */
  top: number;
  /** How many rows fit. */
  shown: number;
  /** Rows on a page. */
  size: number;
  known: number;
  /** Absent until Postgres has reported the end. */
  total: number | undefined;
}

/** Pages are only a way to say where the grid is scrolled to. Rows are counted from 1. */
export function pageAt({ top, shown, size, known, total }: Shown) {
  const pages = total === undefined ? undefined : Math.max(1, Math.ceil(total / size));
  // The last page may be too short to reach the top of the grid.
  const atEnd = pages !== undefined && top > 0 && top + shown >= total! - 0.01;
  const page = atEnd ? pages : Math.floor(top / size) + 1;
  const from = known ? (page - 1) * size + 1 : 0;
  return { page, pages, from, to: Math.min(page * size, Math.max(known, from)) };
}
