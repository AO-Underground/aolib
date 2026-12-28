/** Akashi's player mark: `@<player>#` in front of a frame, when one connection has several players. */

const MARK = /^@(\d+)#/;
const INT_MAX = 2 ** 31 - 1;

export interface MarkedFrame {
  /** Undefined when the frame has no valid mark. */
  player?: number;
  packet: string;
}

/** Split a FantaCode or JSON frame into its player and the packet; an unmarked frame is returned unchanged. */
export function splitPlayerMark(frame: string): MarkedFrame {
  const mark = MARK.exec(frame);
  if (!mark) return { packet: frame };
  const player = Number(mark[1]);
  if (player > INT_MAX) return { packet: frame };
  return { player, packet: frame.slice(mark[0].length) };
}

/** Put the mark of `player` in front of an encoded packet. */
export function addPlayerMark(player: number, packet: string): string {
  if (!Number.isInteger(player) || player < 0 || player > INT_MAX) {
    throw new Error(`aolib: ${player} is not a player number`);
  }
  return `@${player}#${packet}`;
}
