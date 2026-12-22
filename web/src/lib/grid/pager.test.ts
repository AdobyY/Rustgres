import { expect, test } from "vitest";
import { pageAt } from "./pager";

const at = (top: number, change = {}) => pageAt({ top, shown: 20, size: 100, known: 1248, total: 1248, ...change });

test("the page is the one at the top of the grid", () => {
  expect(at(0)).toEqual({ page: 1, pages: 13, from: 1, to: 100 });
  expect(at(99.5)).toMatchObject({ page: 1 });
  expect(at(100)).toMatchObject({ page: 2, from: 101, to: 200 });
});

test("the end of the rows is the last page, however few it has", () => {
  expect(at(1228)).toEqual({ page: 13, pages: 13, from: 1201, to: 1248 });
  expect(at(185, { known: 205, total: 205 })).toMatchObject({ page: 3, from: 201, to: 205 });
});

test("without a total there is no last page", () => {
  expect(at(450, { known: 500, total: undefined })).toEqual({ page: 5, pages: undefined, from: 401, to: 500 });
  expect(at(480, { known: 500, total: undefined })).toMatchObject({ page: 5 });
});

test("no rows are page one of one", () => {
  expect(at(0, { known: 0, total: 0 })).toEqual({ page: 1, pages: 1, from: 0, to: 0 });
});
