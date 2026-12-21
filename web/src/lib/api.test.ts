import { expect, test } from "vitest";
import { readEvents, type StreamItem } from "./api";

const bytes = new TextEncoder().encode('{"type":"tx","state":"auto"}\n["é😀",null]\n["last"]');

async function read(chunks: Uint8Array[]): Promise<StreamItem[]> {
  const body = new ReadableStream({
    start(controller) {
      for (const chunk of chunks) controller.enqueue(chunk);
      controller.close();
    },
  });
  const items: StreamItem[] = [];
  for await (const item of readEvents(new Response(body))) items.push(item);
  return items;
}

test("lines and characters may be split anywhere", async () => {
  const expected = [{ type: "tx", state: "auto" }, ["é😀", null], ["last"]];
  for (let cut = 0; cut <= bytes.length; cut++) {
    expect(await read([bytes.slice(0, cut), bytes.slice(cut)])).toEqual(expected);
  }
  expect(await read([...bytes].map((b) => Uint8Array.of(b)))).toEqual(expected);
});

test("an empty body has no events", async () => {
  expect(await read([])).toEqual([]);
});
