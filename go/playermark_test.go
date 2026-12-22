package aolib

import (
	"bytes"
	"strconv"
	"testing"
)

func TestSplitPlayerMark(t *testing.T) {
	tooBig := "99999999999999999999999"
	tests := []struct {
		name   string
		frame  string
		player int
		packet string
		marked bool
	}{
		{"fantacode", "@12#MC#song.opus#3#%", 12, "MC#song.opus#3#%", true},
		{"json", `@12#{"$header":"MC"}`, 12, `{"$header":"MC"}`, true},
		{"zero", "@0#HP#1#5#%", 0, "HP#1#5#%", true},
		{"unmarked fantacode", "MC#song.opus#3#%", 0, "MC#song.opus#3#%", false},
		{"unmarked json", `{"$header":"MC"}`, 0, `{"$header":"MC"}`, false},
		{"negative", "@-1#MC#x#%", 0, "@-1#MC#x#%", false},
		{"no digits", "@#MC#x#%", 0, "@#MC#x#%", false},
		{"no hash", "@12", 0, "@12", false},
		{"digits too large", "@" + tooBig + "#MC#x#%", 0, "@" + tooBig + "#MC#x#%", false},
		{"letter in number", "@1a#MC#x#%", 0, "@1a#MC#x#%", false},
		{"plus sign", "@+1#MC#x#%", 0, "@+1#MC#x#%", false},
		{"empty", "", 0, "", false},
		{"at only", "@", 0, "@", false},
	}
	for _, tc := range tests {
		t.Run(tc.name, func(t *testing.T) {
			player, packet, marked := SplitPlayerMark([]byte(tc.frame))
			if player != tc.player || string(packet) != tc.packet || marked != tc.marked {
				t.Fatalf("got (%d, %q, %v), want (%d, %q, %v)", player, packet, marked, tc.player, tc.packet, tc.marked)
			}
		})
	}
}

func TestPlayerMarkRoundTrip(t *testing.T) {
	for _, mode := range []WireMode{WireFanta, WireJSON} {
		mc := NewMCToServer()
		mc.Name, mc.CharID = "song.opus", 3
		raw, err := Encode(mc, mode)
		if err != nil {
			t.Fatal(err)
		}
		for _, player := range []int{0, 7, 12, 1 << 30} {
			marked := AddPlayerMark(player, raw)
			if want := "@" + strconv.Itoa(player) + "#"; !bytes.HasPrefix(marked, []byte(want)) {
				t.Fatalf("mark = %q, want prefix %q", marked, want)
			}
			got, packet, ok := SplitPlayerMark(marked)
			if !ok || got != player || !bytes.Equal(packet, raw) {
				t.Fatalf("mode %d player %d: got (%d, %q, %v)", mode, player, got, packet, ok)
			}
		}
	}
}
