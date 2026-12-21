import { expect, test } from "vitest";
import { MAX_HEIGHT, rowAt, scrollFor, trackHeight } from "./scroll";

test("the track has a limited height", () => {
  expect(trackHeight(0)).toBe(0);
  expect(trackHeight(1000)).toBe(28_000);
  expect(trackHeight(1_000_000)).toBe(8_000_000);
});

test("short results scroll in pixels", () => {
  expect(rowAt(280, 560, 1000)).toBe(10);
  expect(scrollFor(10, 560, 1000)).toBe(280);
  expect(rowAt(0, 560, 5)).toBe(0);
});

test("long results map the whole track to all rows", () => {
  expect(rowAt(0, 560, 1_000_000)).toBe(0);
  expect(rowAt(MAX_HEIGHT - 560, 560, 1_000_000)).toBe(999_980);
  for (const row of [0, 1, 777_777, 999_980]) {
    expect(Math.round(rowAt(scrollFor(row, 560, 1_000_000), 560, 1_000_000))).toBe(row);
  }
});

test("positions stay in range", () => {
  expect(scrollFor(5000, 560, 1000)).toBe(980 * 28);
  expect(scrollFor(-3, 560, 1000)).toBe(0);
  expect(rowAt(-50, 560, 1000)).toBe(0);
});
