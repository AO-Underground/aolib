package aolib

import "testing"

func TestBNPositionAbsentIsNotEmpty(t *testing.T) {
	cases := map[string]struct {
		wire     string
		position *string
	}{
		"absent": {"BN#gothic#%", nil},
		"empty":  {"BN#gothic##%", new(string)},
	}
	for name, c := range cases {
		v, err := DecodeToClient([]byte(c.wire), WireFanta)
		if err != nil {
			t.Fatalf("%s: Decode: %v", name, err)
		}
		bn := v.(*BN)
		if (bn.Position == nil) != (c.position == nil) {
			t.Fatalf("%s: Position = %v, want %v", name, bn.Position, c.position)
		}
		out, err := Encode(bn, WireFanta)
		if err != nil || string(out) != c.wire {
			t.Fatalf("%s: re-encoded %q (%v), want %q", name, out, err, c.wire)
		}
	}
}

func TestUnknownSideKeepsMessage(t *testing.T) {
	for _, mode := range []WireMode{WireFanta, WireJSON} {
		in := &MSToClient{Character: "Phoenix", Emote: "normal", Message: "hi", Side: "the #gallery", CharID: 1}
		raw, err := Encode(in, mode)
		if err != nil {
			t.Fatalf("mode %v: Encode: %v", mode, err)
		}
		v, err := DecodeToClient(raw, mode)
		if err != nil {
			t.Fatalf("mode %v: Decode: %v", mode, err)
		}
		if got := v.(*MSToClient).Side; got != in.Side {
			t.Fatalf("mode %v: Side = %q, want %q", mode, got, in.Side)
		}
	}
}

func TestShortMCDoesNotLoop(t *testing.T) {
	v, err := DecodeToClient([]byte("MC#track.mp3#3#%"), WireFanta)
	if err != nil {
		t.Fatal(err)
	}
	if v.(*MCToClient).Looping {
		t.Fatal("a music packet without a loop field must not loop, as in AO2-Client")
	}
}

func TestClientDoesNotReceiveEvidenceEdits(t *testing.T) {
	for _, wire := range []string{"PE#a#b#c#%", "EE#0#a#b#c#%", "DE#0#%"} {
		var header string
		c := NewServer(SessionConfig{OnUnknownHeader: func(h string, _ []byte) { header = h }})
		c.Receive([]byte(wire))
		if header == "" {
			t.Errorf("%q: a server never sends this to a client, want it unknown", wire)
		}
	}
}
