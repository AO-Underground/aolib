package aolib

import (
	"bytes"
	"encoding/json"
	"os"
	"path/filepath"
	"reflect"
	"testing"
)

type conformanceVector struct {
	ID       string          `json:"id"`
	Header   string          `json:"header"`
	Receiver string          `json:"receiver"`
	Fanta    *string         `json:"fanta"`
	JSON     json.RawMessage `json:"json"`
}

// TestConformanceVectors checks this binding against the shared interop vectors
// in conformance/vectors.json. Per vector: decode both wire forms, assert they
// produce the same packet, then re-encode to each form and assert it matches
// the pinned bytes exactly. Every binding runs the same vectors, so passing
// means the bindings emit and accept identical wire data (they interoperate).
func TestConformanceVectors(t *testing.T) { checkConformanceFile(t, "vectors.json") }

// TestConformanceExtended runs conformance/extended.json: the cases for spec
// rules only the Go and C++ bindings implement so far.
func TestConformanceExtended(t *testing.T) { checkConformanceFile(t, "extended.json") }

func checkConformanceFile(t *testing.T, file string) {
	t.Helper()
	path := filepath.Join("..", "conformance", file)
	raw, err := os.ReadFile(path)
	if err != nil {
		t.Skipf("conformance vectors unavailable at %s (standalone checkout): %v", path, err)
	}
	var vectors []conformanceVector
	if err := json.Unmarshal(raw, &vectors); err != nil {
		t.Fatalf("parse vectors: %v", err)
	}
	if len(vectors) == 0 {
		t.Fatal("no conformance vectors found")
	}

	for _, v := range vectors {
		t.Run(v.ID, func(t *testing.T) {
			fantaReg, jsonReg := s2cDecoders, s2cJSON
			if v.Receiver == "server" {
				fantaReg, jsonReg = c2sDecoders, c2sJSON
			}

			_, fromJSON, err := decodeJSON(v.JSON, jsonReg)
			if err != nil {
				t.Fatalf("decode json: %v", err)
			}
			if v.Fanta == nil {
				checkJSONOnly(t, v, fromJSON)
				return
			}
			_, fromFanta, err := decodeFanta([]byte(*v.Fanta), fantaReg)
			if err != nil {
				t.Fatalf("decode fanta: %v", err)
			}
			if !reflect.DeepEqual(fromJSON, fromFanta) {
				t.Fatalf("wire forms decode to different packets:\n  json:  %#v\n  fanta: %#v", fromJSON, fromFanta)
			}

			out, ok := fromJSON.(Outgoing)
			if !ok {
				t.Fatalf("decoded %T is not Outgoing", fromJSON)
			}
			gotFanta, err := Encode(out, WireFanta)
			if err != nil {
				t.Fatalf("encode fanta: %v", err)
			}
			if string(gotFanta) != *v.Fanta {
				t.Fatalf("fanta mismatch:\n  got:  %q\n  want: %q", gotFanta, *v.Fanta)
			}
			gotJSON, err := Encode(out, WireJSON)
			if err != nil {
				t.Fatalf("encode json: %v", err)
			}
			var want bytes.Buffer
			if err := json.Compact(&want, v.JSON); err != nil {
				t.Fatal(err)
			}
			if string(gotJSON) != want.String() {
				t.Fatalf("json mismatch:\n  got:  %s\n  want: %s", gotJSON, want.String())
			}
		})
	}
}

// TestLenientDecoding checks malformed packets real servers send
// (conformance/lenient.json): the fanta form must decode like the JSON form.
func TestLenientDecoding(t *testing.T) {
	// lenient-extended.json holds the rules only Go, C++ and Qt implement so far.
	var vectors []conformanceVector
	for _, file := range []string{"lenient.json", "lenient-extended.json"} {
		path := filepath.Join("..", "conformance", file)
		raw, err := os.ReadFile(path)
		if err != nil {
			t.Skipf("lenient vectors unavailable at %s (standalone checkout): %v", path, err)
		}
		var part []conformanceVector
		if err := json.Unmarshal(raw, &part); err != nil {
			t.Fatalf("parse vectors: %v", err)
		}
		vectors = append(vectors, part...)
	}
	for _, v := range vectors {
		t.Run(v.ID, func(t *testing.T) {
			fantaReg, jsonReg := s2cDecoders, s2cJSON
			if v.Receiver == "server" {
				fantaReg, jsonReg = c2sDecoders, c2sJSON
			}
			_, fromJSON, err := decodeJSON(v.JSON, jsonReg)
			if err != nil {
				t.Fatalf("decode json: %v", err)
			}
			_, fromFanta, err := decodeFanta([]byte(*v.Fanta), fantaReg)
			if err != nil {
				t.Fatalf("decode fanta: %v", err)
			}
			if !reflect.DeepEqual(fromJSON, fromFanta) {
				t.Fatalf("fanta decodes differently from json:\n  json:  %#v\n  fanta: %#v", fromJSON, fromFanta)
			}
		})
	}
}

// checkJSONOnly covers a vector with no FantaCode form: the JSON round trip
// matches, and encoding it as FantaCode fails.
func checkJSONOnly(t *testing.T, v conformanceVector, decoded any) {
	t.Helper()
	out, ok := decoded.(Outgoing)
	if !ok {
		t.Fatalf("decoded %T is not Outgoing", decoded)
	}
	gotJSON, err := Encode(out, WireJSON)
	if err != nil {
		t.Fatalf("encode json: %v", err)
	}
	var want bytes.Buffer
	if err := json.Compact(&want, v.JSON); err != nil {
		t.Fatal(err)
	}
	if string(gotJSON) != want.String() {
		t.Fatalf("json mismatch:\n  got:  %s\n  want: %s", gotJSON, want.String())
	}
	if raw, err := Encode(out, WireFanta); err == nil {
		t.Fatalf("encoding a JSON-only packet as FantaCode succeeded: %q", raw)
	}
	frame := frameFanta(v.Header, nil)
	if _, p, err := decodeFanta(frame, s2cDecoders); err != nil {
		t.Fatalf("decode fanta frame: %v", err)
	} else if _, isGeneric := p.(*Packet); !isGeneric {
		t.Fatalf("FantaCode frame with a JSON-only header decoded as %T, want the unknown-header *Packet", p)
	}
}
