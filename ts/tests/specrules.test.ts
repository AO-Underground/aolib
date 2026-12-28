import { describe, it, expect } from "bun:test";
import * as aolib from "../src/index";
import { encode } from "../src/encode";
import { decode } from "../src/decode";
import { c2sSchemas, s2cSchemas } from "../generated/packets";
import type { JsonSchema } from "../src/types";

const c2s = c2sSchemas as unknown as Record<string, JsonSchema>;
const s2c = s2cSchemas as unknown as Record<string, JsonSchema>;

const INT_MAX = 2 ** 31 - 1;
const MIN_SLOTS = 15;
const CHAR_ID_SLOT = 8;
const MS_SLOTS = ["1", "", "Phoenix", "normal", "hi", "wit", "", "0", "2", "0", "0", "0", "0", "0", "0"];
const MS = { character: "P", emote: "n", message: "hi", side: "wit", char_id: 0 };

const frame = (slots: string[]) => `MS#${slots.join("#")}#%`;
const withSlot = (index: number, text: string) => MS_SLOTS.map((slot, i) => (i === index ? text : slot));

describe("an MS to the client", () => {
  it("needs its minimum of slots", () => {
    expect(MS_SLOTS.length).toBe(MIN_SLOTS);
    expect(decode(s2c.MS!, frame(MS_SLOTS)).message).toBe("hi");
    expect(() => decode(s2c.MS!, frame(MS_SLOTS.slice(0, -1)))).toThrow();
  });

  for (const charId of ["", "abc"]) {
    it(`is refused for the char_id ${JSON.stringify(charId)}`, () => {
      expect(() => decode(s2c.MS!, frame(withSlot(CHAR_ID_SLOT, charId)))).toThrow();
    });
  }

  it("is refused for an enum slot that is no number", () => {
    expect(() => decode(s2c.MS!, frame(withSlot(0, "x")))).toThrow();
    expect(() => decode(s2c.MS!, frame(withSlot(0, "")))).toThrow();
  });
});

describe("optional and free-text fields", () => {
  it("keeps any position", () => {
    const side: aolib.Side = "the #gallery";
    for (const mode of ["fanta", "json"] as const) {
      expect(decode(s2c.SP!, encode(s2c.SP!, { side }, mode)).side).toBe(side);
    }
  });

  it("tells an absent position from an empty one", () => {
    for (const [wire, position] of [["BN#gothic#%", undefined], ["BN#gothic##%", ""]] as const) {
      const packet = decode(s2c.BN!, wire);
      expect(packet.position).toBe(position);
      expect(encode(s2c.BN!, packet, "fanta")).toBe(wire);
    }
  });

  it("writes an unset field before a set one as an empty slot", () => {
    expect(encode(c2s.MS!, { ...MS, slide: true }, "fanta")).toEndWith("#||##1#%");
  });

  it("writes a custom shout only with a shout", () => {
    expect(encode(c2s.MS!, { ...MS, custom_shout: "x" }, "fanta")).not.toContain("&x");
  });
});

it("refuses a list item with the separator", () => {
  expect(encode(s2c.SD!, { positions: ["def", "pro"] }, "fanta")).toBe("SD#def*pro#%");
  expect(() => encode(s2c.SD!, { positions: ["a*b"] }, "fanta")).toThrow();
});

it("reports a JSON-only packet in FantaCode as an unknown header", () => {
  const unknown: string[] = [];
  const config = { send: () => undefined, onUnknownHeader: (header: string) => void unknown.push(header) };
  const session = "GP" in s2c ? aolib.server(config) : aolib.client(config);
  session.receive("GP#x#%");
  expect(unknown).toEqual(["GP"]);
});

describe("player mark", () => {
  it("round-trips in both formats", () => {
    for (const packet of ["MC#song.opus#3#%", '{"$header":"MC"}']) {
      for (const player of [0, 12, INT_MAX]) {
        const marked = aolib.addPlayerMark(player, packet);
        expect(marked).toBe(`@${player}#${packet}`);
        expect(aolib.splitPlayerMark(marked)).toEqual({ player, packet });
      }
    }
  });

  it("leaves a frame without a valid mark unchanged", () => {
    const frames = ["MC#x#%", "@-1#MC#x#%", "@+1#MC#x#%", "@#MC#x#%", "@12", `@${INT_MAX + 1}#MC#x#%`, "@1a#x#%", "", "@"];
    for (const packet of frames) expect(aolib.splitPlayerMark(packet)).toEqual({ packet });
  });

  it("cannot mark a negative player", () => {
    expect(() => aolib.addPlayerMark(-1, "MC#%")).toThrow();
  });
});
