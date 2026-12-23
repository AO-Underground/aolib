package aolib

import (
	"strings"
	"testing"
)

// chatFrame is an MS to the client with its 15 required fields; shout is the shout slot.
func chatFrame(shout, tail string) string {
	return "MS#1##Phoenix#normal#Hi#def##0#2#0#" + shout + "#0#0#0#0#" + tail + "%"
}

func decodeMS(t *testing.T, wire string) *MSToClient {
	t.Helper()
	v, err := DecodeToClient([]byte(wire), WireFanta)
	if err != nil {
		t.Fatalf("decode %q: %v", wire, err)
	}
	return v.(*MSToClient)
}

func TestCustomShoutCarriesItsName(t *testing.T) {
	for _, slot := range []string{"4&holdit", "4<and>holdit"} {
		ms := decodeMS(t, chatFrame(slot, ""))
		if ms.ShoutModifier != "custom" || ms.CustomShout == nil || *ms.CustomShout != "holdit" {
			t.Fatalf("%q: shout %q, name %v", slot, ms.ShoutModifier, ms.CustomShout)
		}
		out, err := Encode(ms, WireFanta)
		if err != nil || !strings.Contains(string(out), "#2#0#4&holdit#0#") {
			t.Fatalf("%q: re-encoded %q (%v)", slot, out, err)
		}
	}
	if ms := decodeMS(t, chatFrame("4", "")); ms.CustomShout != nil {
		t.Fatalf("a bare 4 has no name, got %q", *ms.CustomShout)
	}
}

func TestBlipNameAndSlideAreOptional(t *testing.T) {
	ms := decodeMS(t, chatFrame("0", ""))
	if ms.BlipName != nil || ms.Slide != nil {
		t.Fatalf("absent slots decoded as %v %v", ms.BlipName, ms.Slide)
	}
	ms.Slide = new(bool)
	*ms.Slide = true
	out, err := Encode(ms, WireFanta)
	if err != nil {
		t.Fatal(err)
	}
	back := decodeMS(t, string(out))
	if back.Slide == nil || !*back.Slide || back.BlipName == nil || *back.BlipName != "" {
		t.Fatalf("slide without a blip name came back as %v %v", back.BlipName, back.Slide)
	}
}

func TestShortChatMessageIsRefused(t *testing.T) {
	for _, wire := range []string{"MS#%", "MS#1##Phoenix#normal#Hi#def##0#2#0#0#0#0#%"} {
		if _, err := DecodeToClient([]byte(wire), WireFanta); err == nil {
			t.Fatalf("%q was accepted", wire)
		}
	}
}

func TestUnknownEnumNumbersReadLikeAO2Client(t *testing.T) {
	ms := decodeMS(t, "MS#9##Phoenix#normal#Hi#def##9#2#0#8#0#7#0#12#Nick#-1###0&0#0&0#-4#0#0#0####0#||#%")
	if ms.DeskModifier != "shown" || ms.EmoteModifier != "no_preanim" || ms.ShoutModifier != "none" ||
		ms.Flip != "none" || ms.TextColor != "white" || ms.PairedFlip != "none" {
		t.Fatalf("unexpected fallbacks: %+v", ms)
	}
	for _, wire := range []string{"MS#x##Phoenix#normal#Hi#def##0#2#0#0#0#0#0#0#%", "HP#9#5#%"} {
		if _, err := DecodeToClient([]byte(wire), WireFanta); err == nil {
			t.Fatalf("%q was accepted", wire)
		}
	}
	if ms := decodeMS(t, chatFrame("99999999999999999999", "")); ms.ShoutModifier != "none" {
		t.Fatalf("a huge shout number read as %q", ms.ShoutModifier)
	}
}

// withSlots replaces numbered slots (counted after the header) of a full MS.
func withSlots(set map[int]string) string {
	parts := strings.Split("MS#1##Phoenix#normal#Gotcha!#pro##0#2#0#0#0#0#0#2#Nick#-1###0&0#0&0#0#0#0#0####0#realization|custom|realize.wav#%", "#")
	for i, v := range set {
		parts[i+1] = v
	}
	return strings.Join(parts, "#")
}

func TestOddBooleansAndNumbersReadLikeAO2Client(t *testing.T) {
	ms := decodeMS(t, withSlots(map[int]string{
		13: "x", 22: "", 23: "2", 24: "yes", 28: "01",
		9: "abc", 11: "", 16: "x^y", 19: "5&1&2", 20: "1&x",
	}))
	if ms.Realization || ms.NoninterruptingPreanim || ms.SfxLooping || ms.Screenshake || ms.Additive {
		t.Fatalf("odd booleans read as true: %+v", ms)
	}
	if ms.SfxDelay != 0 || ms.EvidenceID != 0 || ms.PairedCharID != -1 || ms.PairedOrder != 0 {
		t.Fatalf("odd numbers: %+v", ms)
	}
	if ms.Offset != (Offset{X: 5, Y: 1}) || ms.PairedOffset != (Offset{X: 1}) {
		t.Fatalf("odd offsets: %+v %+v", ms.Offset, ms.PairedOffset)
	}
	for _, id := range []string{"x", "", "99999999999999999999"} {
		if _, err := DecodeToClient([]byte(withSlots(map[int]string{8: id})), WireFanta); err == nil {
			t.Fatalf("char_id %q was accepted", id)
		}
	}
}
