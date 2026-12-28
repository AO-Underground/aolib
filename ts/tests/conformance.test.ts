/**
 * Interop conformance: this binding against the shared vectors in
 * conformance/vectors.json (generated and reviewed as the canonical oracle).
 *
 * Per vector: decode both wire forms, assert they yield the same packet, then
 * re-encode to each form and assert it matches the pinned bytes exactly. Every
 * binding runs the same vectors, so passing means aolib-ts and aolib-go emit
 * and accept identical wire data — they interoperate.
 */

import { registerPacket, decodeCustom, encodeCustom } from "../src/custom";
import { describe, it, expect } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { encode } from "../src/encode";
import { decode } from "../src/decode";
import { c2sSchemas, s2cSchemas } from "../generated/packets";
import type { JsonSchema } from "../src/types";

interface Vector {
  id: string;
  header: string;
  receiver: "server" | "client";
  /** Null for a packet without a FantaCode form (`x-json-only`). */
  fanta: string | null;
  json: Record<string, unknown>;
}

const c2s = c2sSchemas as unknown as Record<string, JsonSchema>;
const s2c = s2cSchemas as unknown as Record<string, JsonSchema>;

function loadVectors(file: string): Vector[] {
  return JSON.parse(readFileSync(join(import.meta.dir, "..", "..", "conformance", file), "utf8")) as Vector[];
}

const vectors = [...loadVectors("vectors.json"), ...loadVectors("extended.json")];

describe("conformance vectors (interop with aolib-go)", () => {
  it("has vectors", () => {
    expect(vectors.length).toBeGreaterThan(0);
  });

  for (const v of vectors) {
    it(v.id, () => {
      const schema = (v.receiver === "server" ? c2s : s2c)[v.header];
      if (!schema) throw new Error(`no schema for ${v.header}`);

      const fromJson = decode(schema, JSON.stringify(v.json));
      expect(encode(schema, fromJson, "json")).toBe(JSON.stringify(v.json));
      if (v.fanta === null) {
        expect(() => encode(schema, fromJson, "fanta")).toThrow();
        return;
      }

      expect(decode(schema, v.fanta)).toEqual(fromJson);
      expect(encode(schema, fromJson, "fanta")).toBe(v.fanta);
    });
  }
});

// Custom packets share the walker rules; conformance/custom.json pins one.
describe("custom packet conformance", () => {
  const fixture = JSON.parse(
    readFileSync(join(import.meta.dir, "..", "..", "conformance", "custom.json"), "utf8"),
  ) as { schema: JsonSchema; vectors: { id: string; fanta: string; json: Record<string, unknown> }[] };
  registerPacket("XC", { schema: fixture.schema });

  for (const v of fixture.vectors) {
    it(v.id, () => {
      const fromJson = decodeCustom("XC", JSON.stringify(v.json));
      const fromFanta = decodeCustom("XC", v.fanta);
      expect(fromFanta).toEqual(fromJson);
      expect(encodeCustom(fromJson!, "fanta")).toBe(v.fanta);
      expect(encodeCustom(fromJson!, "json")).toBe(JSON.stringify(v.json));
    });
  }
});

// Malformed packets real servers send: the fanta form must decode like the JSON form.
describe("lenient decoding", () => {
  const lenient = [...loadVectors("lenient.json"), ...loadVectors("lenient-extended.json")];

  for (const v of lenient) {
    it(v.id, () => {
      const schema = (v.receiver === "server" ? c2s : s2c)[v.header];
      if (!schema) throw new Error(`no schema for ${v.header}`);
      expect(decode(schema, v.fanta!)).toEqual(decode(schema, JSON.stringify(v.json)));
    });
  }
});
