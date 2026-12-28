package aolib

// Fanta wire-format helpers, used by the generated Args()/Parse* methods and
// the hand-written MS packet. Mirrors aolib-ts's fanta walker:
//
//   - strings escape #/&/%/$ as <num>/<and>/<percent>/<dollar>
//   - enums with x-wire-ints map to their legacy integer
//   - objects (Offset) join sub-tokens with &; Effect joins with | (an
//     all-empty Effect encodes as ||)
//   - booleans are "1"/"0"

import (
	"fmt"
	"strconv"
	"strings"
)

// escapeFanta escapes the chat-format metacharacters on encode.
func escapeFanta(s string) string {
	s = strings.ReplaceAll(s, "#", "<num>")
	s = strings.ReplaceAll(s, "&", "<and>")
	s = strings.ReplaceAll(s, "%", "<percent>")
	s = strings.ReplaceAll(s, "$", "<dollar>")
	return s
}

// unescapeFanta inverts escapeFanta on decode.
func unescapeFanta(s string) string {
	s = strings.ReplaceAll(s, "<num>", "#")
	s = strings.ReplaceAll(s, "<and>", "&")
	s = strings.ReplaceAll(s, "<percent>", "%")
	s = strings.ReplaceAll(s, "<dollar>", "$")
	return s
}

// itoa is a short alias for strconv.Itoa.
func itoa(n int) string { return strconv.Itoa(n) }

// atoiOrZero parses a base-10 integer, returning 0 on empty/malformed input.
func atoiOrZero(s string) int {
	if s == "" {
		return 0
	}
	n, err := strconv.Atoi(s)
	if err != nil {
		return 0
	}
	return n
}

// atoiOr is atoiOrZero with another value for a token that is no int.
func atoiOr(s string, unknown int) int {
	n, err := atoi32(s)
	if err != nil {
		return unknown
	}
	return n
}

// atoi32 is strconv.Atoi for the 32-bit int AO2-Client reads numbers into.
func atoi32(s string) (int, error) {
	n, err := strconv.ParseInt(s, 10, 32)
	return int(n), err
}

// atoiStrict reads a slot that must be an int that fits.
func atoiStrict(field, s string) (int, error) {
	n, err := atoi32(s)
	if err != nil {
		return 0, fmt.Errorf("aolib: %s: %q is not a number", field, s)
	}
	return n, nil
}

// getStr returns body[i] or "" if i is out of range.
func getStr(body []string, i int) string {
	if i < len(body) {
		return body[i]
	}
	return ""
}

// boolToWire encodes a boolean as "1"/"0".
func boolToWire(b bool) string {
	if b {
		return "1"
	}
	return "0"
}

// wireToBool decodes a "1"/"0" token to a boolean.
func wireToBool(s string) bool { return s == "1" }

// offsetToWire encodes an Offset as "x&y".
func offsetToWire(o Offset) string { return itoa(o.X) + "&" + itoa(o.Y) }

// offsetFromWire decodes "x&y" (tolerating the legacy <and> escape) into an
// Offset.
func offsetFromWire(s string) Offset {
	s = strings.ReplaceAll(s, "<and>", "&")
	parts := strings.SplitN(s, "&", 2)
	o := Offset{X: atoiOr(parts[0], 0)}
	if len(parts) == 2 {
		y, _, _ := strings.Cut(parts[1], "&")
		o.Y = atoiOr(y, 0)
	}
	return o
}

// effectToWire packs an Effect into one `name|folder|sound` slot; no effect is
// `||`, as AO2 sends it. See spec/packets/EFFECTS.md.
func effectToWire(e Effect) string {
	return escapeFanta(e.Name) + "|" + escapeFanta(e.Folder) + "|" + escapeFanta(e.Sound)
}

// effectFromWire splits a `name|folder|sound` slot into an Effect, tolerating
// the legacy 1- and 2-part forms positionally. An empty slot (older senders)
// means no effect.
func effectFromWire(s string) Effect {
	if s == "" {
		return Effect{}
	}
	parts := strings.SplitN(s, "|", 3)
	e := Effect{Name: unescapeFanta(parts[0])}
	if len(parts) > 1 {
		e.Folder = unescapeFanta(parts[1])
	}
	if len(parts) > 2 {
		e.Sound = unescapeFanta(parts[2])
	}
	return e
}

// joinAmp joins an object item's already-encoded subfields with "&", the
// generic wire form for an object slot.
func joinAmp(parts []string) string { return strings.Join(parts, "&") }

// splitAmp splits an object slot into at most n subfields on "&". Escaped
// ampersands survive as "<and>" and are not separators.
func splitAmp(s string, n int) []string { return strings.SplitN(s, "&", n) }

// splitCaret splits a slot carrying an optional "^order" suffix (e.g. a pair
// target) into its base token and suffix token. The suffix is "" when absent.
func splitCaret(s string) (base, suffix string) {
	if i := strings.IndexByte(s, '^'); i >= 0 {
		return s[:i], s[i+1:]
	}
	return s, ""
}

// cutFirst splits s at the first sep; found tells whether there was one.
func cutFirst(s, sep string) (before, after string, found bool) { return strings.Cut(s, sep) }

// wireEnumOr maps a wire number to its enumerator. A number that names none
// (or does not fit an int) reads as unknown; text that is no number is an error.
func wireEnumOr[E any](table map[int]E, field, tok string, unknown E) (E, error) {
	n, err := atoi32(tok)
	if err != nil {
		if ne, ok := err.(*strconv.NumError); ok && ne.Err == strconv.ErrRange {
			return unknown, nil
		}
		var zero E
		return zero, fmt.Errorf("aolib: %s: %q is not a number", field, tok)
	}
	if v, ok := table[n]; ok {
		return v, nil
	}
	return unknown, nil
}

// shortPacket is the error for a FantaCode packet with fewer slots than its
// spec allows (x-fanta-min-slots).
func shortPacket(header string, min, got int) error {
	return fmt.Errorf("aolib: %s needs at least %d fields, got %d", header, min, got)
}

// intsToStrs maps an int slice to its decimal string form.
func intsToStrs(ns []int) []string {
	out := make([]string, len(ns))
	for i, n := range ns {
		out[i] = itoa(n)
	}
	return out
}

// strsToInts maps a string slice to ints (lenient).
func strsToInts(ss []string) []int {
	out := make([]int, len(ss))
	for i, s := range ss {
		out[i] = atoiOrZero(s)
	}
	return out
}

// joinList packs a string list into one slot: each item escaped, joined by sep.
func joinList(items []string, sep string) string {
	esc := make([]string, len(items))
	for i, it := range items {
		esc[i] = escapeFanta(it)
	}
	return strings.Join(esc, sep)
}

// splitList is joinList's inverse; an empty slot is an empty list.
func splitList(slot, sep string) []string {
	out := []string{}
	if slot == "" {
		return out
	}
	for _, it := range strings.Split(slot, sep) {
		out = append(out, unescapeFanta(it))
	}
	return out
}
