import { expect, test } from "vitest";
import { displayText } from "./text";

const plain = { nullText: "NULL", booleans: "postgres" as const, groupDigits: false };
const nice = { nullText: "∅", booleans: "words" as const, groupDigits: true };

test("values are shown as Postgres wrote them, unless asked otherwise", () => {
  expect(displayText("t", "bool", plain)).toBe("t");
  expect(displayText("1234567.891", "numeric", plain)).toBe("1234567.891");
  expect(displayText(null, "text", plain)).toBe("NULL");
});

test("booleans, digits and NULL follow the settings", () => {
  expect([displayText("t", "bool", nice), displayText("f", "bool", nice)]).toEqual(["true", "false"]);
  expect(displayText("t", "text", nice)).toBe("t");
  expect(displayText("-1234567.891", "numeric", nice)).toBe("-1,234,567.891");
  expect(displayText("999", "int4", nice)).toBe("999");
  expect(displayText("1.5e+20", "float8", nice)).toBe("1.5e+20");
  expect(displayText("NaN", "numeric", nice)).toBe("NaN");
  expect(displayText("16384", "oid", nice)).toBe("16384");
  expect(displayText(null, "int4", nice)).toBe("∅");
});
