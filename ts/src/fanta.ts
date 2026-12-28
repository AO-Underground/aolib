/**
 * Fanta wire-format walker, driven by JSON Schema.
 *
 * One positional slot per top-level property (skipping `$header`,
 * the framing layer carries it). Per-property semantics come from
 * the JSON Schema:
 *
 *   "string"          escape-fanta on encode, unescape-fanta on decode
 *   "number"/"integer" String(n) on encode, Number(token) on decode
 *   "boolean"         "1"/"0" on encode, token === "1" on decode
 *   "object"          recurse, join sub-tokens with `&`, or with the
 *                     `x-fanta-separator` value when set (`|` for MS
 *                     effect; an all-empty object encodes as `||`, an empty
 *                     slot decodes to it). Optional `x-fanta-unescape-amp: true`
 *                     tolerates the legacy `<and>` form on decode (offset
 *                     slot in MS). Encoders never emit `<and>`. With
 *                     `x-wire-bits`, one integer slot of OR'd flags.
 *   "array"           greedy, consumes all remaining slots; one slot when it
 *                     has an `x-fanta-separator`
 *   const             emitted as the const value; on decode the slot
 *                     is consumed but the schema-fixed value is used
 *
 * A property that is neither required nor defaulted is optional: absent and
 * empty are different. `x-fanta-suffix-of`, `x-fanta-min-slots` and
 * `x-fanta-unknown` are described in spec/README.md.
 *
 * Custom packets register a codec via `x-fanta-codec` at the schema
 * level (ARUP). The codec gets the raw args array and returns the
 * partial packet (and vice versa).
 *
 * Validation, default-filling, and required-checking are Ajv's job
 * (see `./validate`). This walker only converts between the typed
 * value and its positional-token form.
 */

import type { JsonSchema, Codec } from "./types";

// Chat-escape helpers, public so ARUP-style custom codecs can reuse.

export function escapeFanta(s: string): string {
  return s
    .replaceAll("#", "<num>")
    .replaceAll("&", "<and>")
    .replaceAll("%", "<percent>")
    .replaceAll("$", "<dollar>");
}

export function unescapeFanta(s: string): string {
  return s
    .replaceAll("<num>", "#")
    .replaceAll("<and>", "&")
    .replaceAll("<percent>", "%")
    .replaceAll("<dollar>", "$");
}

// Custom codec registry.

const codecs = new Map<string, Codec>();

export function registerCodec(name: string, codec: Codec): void {
  codecs.set(name, codec);
}

/**
 * Look up a registered codec by name (a packet's `x-fanta-codec`, or, for a
 * caller-registered custom header, the header itself). Returns undefined when
 * none is registered. Used by the session custom channel to encode/decode a
 * custom header's FantaCode form.
 */
export function lookupCodec(name: string): Codec | undefined {
  return codecs.get(name);
}

function getCodec(name: string): Codec {
  const c = codecs.get(name);
  if (!c) throw new Error(`fanta: no codec registered as '${name}'`);
  return c;
}

// $ref registry, mirrors Ajv's schema registry so the walker can look
// through `$ref` to find the underlying type / enum. Schemas are keyed
// by their `$id` (e.g. `/types/Foo.schema.json`).

const refSchemas = new Map<string, JsonSchema>();

export function registerRefSchema(id: string, schema: JsonSchema): void {
  refSchemas.set(id, schema);
}

/**
 * RFC 3986 §5.2-style path resolution. Schemas use absolute-path `$id`s
 * (e.g. `/packets/schemas/MS.schema.json`); refs are relative paths
 * (`../../types/Foo.schema.json`). Resolution gives back another absolute
 * path matching the target's `$id`.
 */
function resolvePath(ref: string, base: string): string {
  if (!base) return ref;
  if (ref.startsWith("/")) return ref;
  const baseDir = base.slice(0, base.lastIndexOf("/") + 1);
  const parts: string[] = [];
  for (const seg of (baseDir + ref).split("/")) {
    if (seg === "..") parts.pop();
    else if (seg !== "." && seg !== "") parts.push(seg);
  }
  return (base.startsWith("/") ? "/" : "") + parts.join("/");
}

/**
 * Resolve a `$ref` against the registry. Sibling keywords on the
 * referring property (e.g. `default`) win over the referenced schema.
 */
export function resolveRef(s: JsonSchema, baseId: string): JsonSchema {
  if (!s.$ref) return s;
  const target = refSchemas.get(resolvePath(s.$ref, baseId));
  if (!target) return s;
  return { ...target, ...s };
}

// Per-property token codecs.

function jsonType(s: JsonSchema): string | undefined {
  if (typeof s.type === "string") return s.type;
  if (Array.isArray(s.type)) return s.type[0];
  return undefined;
}

/** The parallel legacy integer array for a string enum, or undefined. */
function wireInts(s: JsonSchema): number[] | undefined {
  const w = s["x-wire-ints"];
  return Array.isArray(w) ? (w as number[]) : undefined;
}

function wireBits(s: JsonSchema): number[] | undefined {
  const w = s["x-wire-bits"];
  return Array.isArray(w) ? w : undefined;
}

/**
 * Encode an `x-wire-ints` enum value to its legacy integer token, or
 * undefined when the schema is not such an enum.
 */
function wireIntOf(schema: JsonSchema, value: unknown): string | undefined {
  const w = wireInts(schema);
  if (!w || !Array.isArray(schema.enum)) return undefined;
  const idx = schema.enum.indexOf(value);
  if (idx === -1 || w[idx] === undefined) {
    throw new Error(
      `fanta: value ${JSON.stringify(value)} is not a member of the enum ${schema.$id ?? ""}`,
    );
  }
  return String(w[idx]);
}

/**
 * Decode a legacy integer token back to its `x-wire-ints` enum string,
 * or undefined when the schema is not such an enum.
 */
function enumFromWireInt(schema: JsonSchema, token: string, name: string): unknown {
  const w = wireInts(schema);
  if (!w || !Array.isArray(schema.enum)) return undefined;
  const idx = w.indexOf(Number(token));
  if (idx === -1) {
    throw new Error(
      `Invalid enum wire value for field '${name}': ${JSON.stringify(token)}`,
    );
  }
  return schema.enum[idx];
}

/** Find the property that packs as a `^` suffix onto `base`, if any. */
function suffixOf(
  props: Record<string, JsonSchema>,
  base: string,
): [string, JsonSchema] | undefined {
  for (const [name, sub] of Object.entries(props)) {
    if (sub["x-fanta-suffix-of"] === base) return [name, sub];
  }
  return undefined;
}

/** The token for a suffix field: an x-wire-ints enum's integer, a number's decimal string, or escaped text. */
function suffixWireOf(schema: JsonSchema, value: unknown): string {
  return wireIntOf(schema, value) ?? encodeScalar(jsonType(schema), value);
}

/** Whether a suffix value is written: not its default, or, without one, set and not empty. */
function hasSuffix(schema: JsonSchema, value: unknown): boolean {
  if (schema.default !== undefined) return value !== schema.default;
  return value !== undefined && value !== "";
}

/** Whether a packet can leave `name` out: neither required nor defaulted. */
function isOptional(schema: JsonSchema, name: string, sub: JsonSchema): boolean {
  return !schema.required?.includes(name) && sub.default === undefined && sub.const === undefined;
}

/** Whether the packet has no FantaCode form. */
export function isJsonOnly(schema: JsonSchema): boolean {
  return schema["x-json-only"] === true;
}

function isGreedyArray(sub: JsonSchema): boolean {
  return jsonType(sub) === "array" && sub["x-fanta-separator"] === undefined;
}

const SIGNED_INT = /^[+-]?\d+$/;
// AO2-Client reads numbers into a 32-bit int.
const INT_MIN = -(2 ** 31);
const INT_MAX = 2 ** 31 - 1;

function intThatFits(token: string): number | undefined {
  if (!SIGNED_INT.test(token)) return undefined;
  const n = Number(token);
  if (n < INT_MIN || n > INT_MAX) return undefined;
  return n === 0 ? 0 : n; // "-0" is 0
}

/** Decode a slot with `x-fanta-unknown`: what does not fit its type reads as that value. */
function decodeOrUnknown(schema: JsonSchema, token: string, name: string, baseId: string): unknown {
  const unknown = schema["x-fanta-unknown"];
  const ints = wireInts(schema);
  if (ints && Array.isArray(schema.enum)) {
    if (!SIGNED_INT.test(token)) {
      throw new Error(`Invalid enum wire value for field '${name}': ${JSON.stringify(token)}`);
    }
    const n = intThatFits(token);
    const idx = n === undefined ? -1 : ints.indexOf(n);
    return idx === -1 ? unknown : schema.enum[idx];
  }
  switch (jsonType(schema)) {
    case "boolean":
      return token === "0" || token === "1" ? token === "1" : unknown;
    case "integer":
    case "number":
      return intThatFits(token) ?? unknown;
    case "object": {
      const { "x-fanta-unknown": _, ...plain } = schema;
      const properties = Object.fromEntries(
        Object.entries(schema.properties ?? {}).map(([k, sub]) => [
          k,
          { ...resolveRef(sub, baseId), "x-fanta-unknown": unknown },
        ]),
      );
      return decodeToken({ ...plain, properties }, token, name, baseId);
    }
    default:
      throw new Error(`fanta: x-fanta-unknown does not apply to field '${name}'`);
  }
}

function encodeToken(rawSchema: JsonSchema, value: unknown, baseId: string): string {
  const schema = resolveRef(rawSchema, baseId);
  // `const` properties (literal padding like PV's _cid) emit the const
  // value regardless of what's in the packet, Ajv guarantees they
  // match.
  if (schema.const !== undefined) return encodeScalar(typeof schema.const, schema.const);

  // String enum with `x-wire-ints`: JSON carries the string, the wire
  // carries the parallel legacy integer.
  const wire = wireIntOf(schema, value);
  if (wire !== undefined) return wire;

  const t = jsonType(schema);
  if (t === "array") {
    const items = schema.items ?? {};
    const tokens = ((value ?? []) as unknown[]).map((v) => encodeToken(items, v, baseId));
    const sep = schema["x-fanta-separator"];
    if (sep === undefined) return tokens.join("&");
    const bad = tokens.find((token) => token.includes(sep));
    if (bad !== undefined) {
      throw new Error(`fanta: list item ${JSON.stringify(bad)} contains the separator ${JSON.stringify(sep)}`);
    }
    return tokens.join(sep);
  }
  const bits = wireBits(schema);
  if (bits) {
    const obj = (value ?? {}) as Record<string, unknown>;
    let n = 0;
    Object.keys(schema.properties ?? {}).forEach((k, i) => {
      if (obj[k] === true) n |= bits[i] ?? 0;
    });
    return String(n);
  }
  if (t === "object") {
    const sep = typeof schema["x-fanta-separator"] === "string" ? schema["x-fanta-separator"] : "&";
    const parts: string[] = [];
    const props = schema.properties ?? {};
    const obj = (value ?? {}) as Record<string, unknown>;
    for (const [k, sub] of Object.entries(props)) {
      parts.push(encodeToken(sub, obj[k], baseId));
    }
    return parts.join(sep);
  }
  return encodeScalar(t, value);
}

function encodeScalar(t: string | undefined, value: unknown): string {
  switch (t) {
    case "string":  return escapeFanta((value ?? "") as string);
    case "boolean": return value ? "1" : "0";
    case "integer":
    case "number":  return String(value);
    default:        return String(value);
  }
}

function decodeToken(rawSchema: JsonSchema, token: string, name: string, baseId: string): unknown {
  const schema = resolveRef(rawSchema, baseId);
  // `const`, fanta wire delivers the const value at this slot; the
  // schema's const is the source of truth (Ajv would reject anything
  // else anyway).
  if (schema.const !== undefined) return schema.const;

  if (schema["x-fanta-unknown"] !== undefined) return decodeOrUnknown(schema, token, name, baseId);

  // String enum with `x-wire-ints`: the wire integer maps back to the
  // enum's string value.
  const enumValue = enumFromWireInt(schema, token, name);
  if (enumValue !== undefined) return enumValue;

  const t = jsonType(schema);
  if (t === "array") {
    const items = schema.items ?? {};
    const sep = schema["x-fanta-separator"] ?? "&";
    return token === "" ? [] : token.split(sep).map((v, i) => decodeToken(items, v, `${name}[${i}]`, baseId));
  }
  const bits = wireBits(schema);
  if (bits) {
    if (!/^\d+$/.test(token)) {
      throw new Error(`Invalid bitfield for field '${name}': ${JSON.stringify(token)}`);
    }
    const n = Number(token);
    const result: Record<string, boolean> = {};
    Object.keys(schema.properties ?? {}).forEach((k, i) => {
      result[k] = (n & (bits[i] ?? 0)) !== 0;
    });
    return result;
  }
  if (t === "object") {
    if (token === "" && schema.default !== undefined) return structuredClone(schema.default);
    const sep = typeof schema["x-fanta-separator"] === "string" ? schema["x-fanta-separator"] : "&";
    const raw = schema["x-fanta-unescape-amp"] ? token.replaceAll("<and>", "&") : token;
    const parts = raw.split(sep);
    const result: Record<string, unknown> = {};
    let i = 0;
    for (const [k, sub] of Object.entries(schema.properties ?? {})) {
      const part = parts[i++];
      const def = resolveRef(sub, baseId).default;
      result[k] = part === undefined && def !== undefined
        ? structuredClone(def)
        : decodeToken(sub, part ?? "", `${name}.${k}`, baseId);
    }
    return result;
  }
  // Some servers leave numbers blank (`SI#110###%`); the field's default stands in.
  if (token === "" && (t === "integer" || t === "number") && schema.default !== undefined) {
    return structuredClone(schema.default);
  }
  return decodeScalar(t, token, name);
}

function decodeScalar(t: string | undefined, token: string, name: string): unknown {
  switch (t) {
    case "string":
      return unescapeFanta(token);
    case "boolean":
      if (token !== "0" && token !== "1") {
        throw new Error(`Invalid boolean for field '${name}': expected "0" or "1", got ${JSON.stringify(token)}`);
      }
      return token === "1";
    case "integer":
    case "number": {
      if (token === "") throw new Error(`Invalid number for field '${name}': empty token`);
      const n = Number(token);
      if (Number.isNaN(n)) throw new Error(`Invalid number for field '${name}': ${JSON.stringify(token)}`);
      return n;
    }
    default:
      return token;
  }
}

// Args-list walker (top-level).

/**
 * Walk a packet schema and emit the ordered positional args list.
 * `packet` arrives Ajv-validated; this just serializes.
 */
export function toFantaArgs(
  schema: JsonSchema,
  packet: Record<string, unknown>,
): string[] {
  if (isJsonOnly(schema)) {
    throw new Error(`fanta: ${schema.title ?? "<packet>"} has no FantaCode form; encode it as JSON`);
  }
  if (schema["x-fanta-codec"]) {
    return getCodec(schema["x-fanta-codec"]).encodeFanta(packet);
  }

  const baseId = typeof schema.$id === "string" ? schema.$id : "";
  const args: (string | undefined)[] = []; // undefined is an optional property left out
  const props = schema.properties ?? {};
  for (const [name, sub] of Object.entries(props)) {
    if (name === "$header") continue;
    if (sub["x-fanta-suffix-of"]) continue; // suffix, packed onto the base slot

    if (packet[name] === undefined && isOptional(schema, name, sub)) {
      args.push(undefined);
      continue;
    }

    // Trailing array: greedy, fan out into one slot per element.
    if (isGreedyArray(sub)) {
      const items = (packet[name] as unknown[] | undefined) ?? [];
      const elem = sub.items ?? {};
      for (const item of items) args.push(encodeToken(elem, item, baseId));
      continue;
    }

    const entry = suffixOf(props, name);
    if (entry !== undefined) {
      const [sfxName, sfxSub] = entry;
      const sfxResolved = resolveRef(sfxSub, baseId);
      const base = encodeToken(sub, packet[name], baseId);
      const baseDef = resolveRef(sub, baseId).default;
      if (packet[name] !== baseDef && hasSuffix(sfxResolved, packet[sfxName])) {
        args.push(base + (sfxSub["x-fanta-suffix-separator"] ?? "^") + suffixWireOf(sfxResolved, packet[sfxName]));
      } else {
        args.push(base);
      }
      continue;
    }

    args.push(encodeToken(sub, packet[name], baseId));
  }
  while (args.length > 0 && args[args.length - 1] === undefined) args.pop();
  return args.map((arg) => arg ?? "");
}

/**
 * Walk a packet schema and parse the ordered positional args list into
 * a partial packet. Ajv runs over the result afterwards.
 */
export function fromFantaArgs(
  schema: JsonSchema,
  args: string[],
): Record<string, unknown> {
  const title = schema.title ?? "<packet>";
  if (isJsonOnly(schema)) throw new Error(`fanta: ${title} has no FantaCode form`);
  const minSlots = schema["x-fanta-min-slots"] ?? 0;
  if (args.length < minSlots) {
    throw new Error(`fanta: ${title} needs at least ${minSlots} fields, got ${args.length}`);
  }
  if (schema["x-fanta-codec"]) {
    return getCodec(schema["x-fanta-codec"]).decodeFanta(args);
  }

  const baseId = typeof schema.$id === "string" ? schema.$id : "";
  const result: Record<string, unknown> = {};
  const props = schema.properties ?? {};
  let cursor = 0;

  for (const [name, sub] of Object.entries(props)) {
    if (name === "$header") continue;
    if (sub["x-fanta-suffix-of"]) continue; // suffix, decoded from the base slot

    if (isGreedyArray(sub)) {
      const elem = sub.items ?? {};
      result[name] = args
        .slice(cursor)
        .map((token, i) => decodeToken(elem, token, `${name}[${i}]`, baseId));
      cursor = args.length;
      continue;
    }

    const token = args[cursor++];
    if (token === undefined) continue; // Ajv fills the default

    const entry = suffixOf(props, name);
    if (entry !== undefined) {
      const [sfxName, sfxSub] = entry;
      const sep = sfxSub["x-fanta-suffix-separator"] ?? "^";
      const slot = unescapeFanta(token);
      const i = slot.indexOf(sep);
      result[name] = decodeToken(sub, i < 0 ? slot : slot.slice(0, i), name, baseId);
      if (i >= 0) {
        const suffix = slot.slice(i + sep.length);
        const sfxResolved = resolveRef(sfxSub, baseId);
        // The slot is already unescaped, so a text suffix is taken as it is.
        const isText = jsonType(sfxResolved) === "string" && !wireInts(sfxResolved);
        result[sfxName] = isText ? suffix : decodeToken(sfxSub, suffix, sfxName, baseId);
      }
      continue;
    }

    result[name] = decodeToken(sub, token, name, baseId);
  }

  return result;
}
