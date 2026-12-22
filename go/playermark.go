package aolib

import (
	"bytes"
	"strconv"
)

// SplitPlayerMark splits Akashi's player mark "@<player>#" off the front of a
// frame, in FantaCode or JSON form. A frame without a valid mark (an '@',
// ASCII digits that fit an int, then '#') is returned unchanged with
// marked false.
func SplitPlayerMark(frame []byte) (player int, packet []byte, marked bool) {
	if len(frame) < 3 || frame[0] != '@' {
		return 0, frame, false
	}
	end := bytes.IndexByte(frame, '#')
	if end < 2 {
		return 0, frame, false
	}
	digits := frame[1:end]
	for _, c := range digits {
		if c < '0' || c > '9' {
			return 0, frame, false
		}
	}
	n, err := strconv.Atoi(string(digits))
	if err != nil {
		return 0, frame, false
	}
	return n, frame[end+1:], true
}

// AddPlayerMark puts the mark for player, which must not be negative, in front
// of an encoded packet.
func AddPlayerMark(player int, packet []byte) []byte {
	out := make([]byte, 0, len(packet)+len("@#")+len("-9223372036854775808"))
	out = append(out, '@')
	out = strconv.AppendInt(out, int64(player), 10)
	out = append(out, '#')
	return append(out, packet...)
}
