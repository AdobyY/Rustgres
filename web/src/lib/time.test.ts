import { expect, test } from "vitest";
import { duration, when } from "./time";

test("durations keep the precision that matters", () => {
  expect(duration(0)).toBe("0 ms");
  expect(duration(42)).toBe("42 ms");
  expect(duration(12.34)).toBe("12.3 ms");
  expect(duration(1500)).toBe("1.5 s");
  expect(duration(61_000)).toBe("1 min 1 s");
  expect(duration(null)).toBe("–");
});

test("times are short for today and dated before", () => {
  const now = new Date(2026, 5, 15, 12, 0, 0);
  const at = (...parts: [number, number, number, number, number]) => new Date(...parts).getTime() / 1000;
  expect(when(at(2026, 5, 15, 11, 59), now)).toMatch(/^11:59/);
  expect(when(at(2026, 5, 14, 9, 30), now)).toMatch(/^Yesterday, 0?9:30/);
  expect(when(at(2026, 0, 2, 9, 30), now)).toMatch(/Jan/);
  expect(when(at(2025, 0, 2, 9, 30), now)).toMatch(/2025/);
});
