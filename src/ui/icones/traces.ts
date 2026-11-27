// The drawn icons of the macOS app (Sources/Murmur/Icones.swift), at rest, in
// a 24-unit square. Paths are copied as they are; names are the SF Symbols
// names the Swift code uses, so a screen ported from the Mac keeps its symbol.

/** Eight teeth, tips on a circle of 8.6 and roots on a circle of 6.4. */
const engrenage = (() => {
  const centre = 12;
  const pointe = 8.6;
  const creux = 6.4;
  const position = (degres: number, rayon: number) => {
    const a = ((degres - 90) * Math.PI) / 180;
    const x = centre + rayon * Math.cos(a);
    const y = centre + rayon * Math.sin(a);
    return `${x.toFixed(3)} ${y.toFixed(3)}`;
  };
  let d = `M${position(-10, pointe)}`;
  for (let dent = 0; dent < 8; dent++) {
    const base = dent * 45;
    d += `A${pointe} ${pointe} 0 0 1 ${position(base + 10, pointe)}`;
    d += `L${position(base + 16, creux)}`;
    d += `A${creux} ${creux} 0 0 1 ${position(base + 29, creux)}`;
    d += `L${position(base + 35, pointe)}`;
  }
  return `${d}Z`;
})();

const cerveau =
  "M5.04 12.49A2.7 2.7 0 0 1 6.8 7.38A2.82 2.82 0 0 1 12 5.2A2.82 2.82 0 0 1 17.2 7.38A2.7 2.7 0 0 1 18.96 12.49A7 6.6 0 1 1 5.04 12.49Z";

/** A dot of radius `r` centred on (x, y). */
const point = (x: number, y: number, r: number) =>
  `M${x} ${y - r}A${r} ${r} 0 1 1 ${x} ${y + r}A${r} ${r} 0 1 1 ${x} ${y - r}Z`;

export interface Trace {
  /** Stroked paths, 1.6 wide, round caps and joins. */
  traits: string[];
  /** Filled shapes. */
  pleins?: string[];
  /** Strokes drawn behind `traits` and hidden where `masque` covers them. */
  derriere?: { traits: string[]; masque: string[] };
}

export const TRACES = {
  waveform: {
    traits: [
      "M4 9.5V14.5",
      "M8 6.5V17.5",
      "M12 4.5V19.5",
      "M16 6.5V17.5",
      "M20 9.5V14.5",
    ],
  },
  "doc.text": {
    traits: [
      "M6 3.2h7.5L18 7.7V20a0.8 0.8 0 0 1-0.8 0.8H6A0.8 0.8 0 0 1 5.2 20V4A0.8 0.8 0 0 1 6 3.2Z",
      "M13.2 3.4v4.4H17.8",
      "M8 12H15",
      "M8 15H15",
      "M8 18H12",
    ],
  },
  "wand.and.sparkles": {
    traits: ["M5.2 18.8 14.4 9.6", "M6.3 16.2 7.8 17.7"],
    pleins: [
      "M18.6 2.4Q19.26 4.74 21.6 5.4Q19.26 6.06 18.6 8.4Q17.94 6.06 15.6 5.4Q17.94 4.74 18.6 2.4Z",
      "M20.3 10.1Q20.72 11.58 22.2 12Q20.72 12.42 20.3 13.9Q19.88 12.42 18.4 12Q19.88 11.58 20.3 10.1Z",
      "M4.8 4.5Q5.17 5.83 6.5 6.2Q5.17 6.57 4.8 7.9Q4.43 6.57 3.1 6.2Q4.43 5.83 4.8 4.5Z",
    ],
  },
  gearshape: {
    traits: [engrenage, "M12 9.3A2.7 2.7 0 1 1 12 14.7A2.7 2.7 0 1 1 12 9.3Z"],
  },
  cpu: {
    traits: [
      "M7.2 7.2H16.8V16.8H7.2Z",
      "M10 10H14V14H10Z",
      "M9.6 4V7.2",
      "M14.4 4V7.2",
      "M9.6 16.8V20",
      "M14.4 16.8V20",
      "M4 9.6H7.2",
      "M4 14.4H7.2",
      "M16.8 9.6H20",
      "M16.8 14.4H20",
    ],
  },
  globe: {
    traits: [
      "M12 3.6A8.4 8.4 0 1 1 12 20.4A8.4 8.4 0 1 1 12 3.6Z",
      "M12 3.6A3.6 8.4 0 1 1 12 20.4A3.6 8.4 0 1 1 12 3.6Z",
      "M3.8 9.2H20.2",
      "M3.8 14.8H20.2",
    ],
  },
  mic: {
    traits: [
      "M9.2 5.8A2.8 2.8 0 0 1 12 3A2.8 2.8 0 0 1 14.8 5.8V10.6A2.8 2.8 0 0 1 12 13.4A2.8 2.8 0 0 1 9.2 10.6Z",
      "M6 11.4a6 6 0 0 0 12 0",
      "M12 17.4V20.6",
    ],
  },
  "bubble.left": {
    traits: [
      "M4.2 10.6c0-3.5 3.5-6.2 7.8-6.2s7.8 2.7 7.8 6.2-3.5 6.2-7.8 6.2a10 10 0 0 1-2.4-0.3L5.2 19l0.9-3.1a5.9 5.9 0 0 1-1.9-5.3Z",
    ],
    pleins: [
      point(8.6, 10.6, 0.95),
      point(12, 10.6, 0.95),
      point(15.4, 10.6, 0.95),
    ],
  },
  envelope: {
    traits: [
      "M5.4 5.6H18.6A2.2 2.2 0 0 1 20.8 7.8V16.2A2.2 2.2 0 0 1 18.6 18.4H5.4A2.2 2.2 0 0 1 3.2 16.2V7.8A2.2 2.2 0 0 1 5.4 5.6Z",
      "M3.6 6.6 12 13.2l8.4-6.6",
    ],
  },
  "note.text": {
    traits: [
      "M6.6 3.4H17.4A2.2 2.2 0 0 1 19.6 5.6V18.4A2.2 2.2 0 0 1 17.4 20.6H6.6A2.2 2.2 0 0 1 4.4 18.4V5.6A2.2 2.2 0 0 1 6.6 3.4Z",
      "M8 8.6H16",
      "M8 12H16",
      "M8 15.4H13",
    ],
  },
  "text.append": {
    traits: [
      "M4.6 6.4H19.4",
      "M4.6 11H19.4",
      "M4.6 15.6H14",
      "M17.4 13.8v3.6M15.6 15.6h3.6",
    ],
  },
  terminal: {
    traits: [
      "M5.2 4.6H18.8A2.2 2.2 0 0 1 21 6.8V17.2A2.2 2.2 0 0 1 18.8 19.4H5.2A2.2 2.2 0 0 1 3 17.2V6.8A2.2 2.2 0 0 1 5.2 4.6Z",
      "m7.2 10 2.8 2.4-2.8 2.4",
      "M12.6 14.6H16.6",
    ],
  },
  "list.bullet": {
    traits: ["M9 6.6H20", "M9 12H20", "M9 17.4H17"],
    pleins: [point(5.4, 6.6, 1.1), point(5.4, 12, 1.1), point(5.4, 17.4, 1.1)],
  },
  brain: {
    traits: [
      cerveau,
      "M12 5.4v13",
      "M9.4 8.6a1.9 1.9 0 0 0 0 3 2 2 0 0 0-.4 3.2",
      "M14.6 8.6a1.9 1.9 0 0 1 0 3 2 2 0 0 1 .4 3.2",
    ],
  },
  "person.2": {
    traits: [
      "M9.2 4.9A3.3 3.3 0 1 1 9.2 11.5A3.3 3.3 0 1 1 9.2 4.9Z",
      "M3.8 20.4v-1.3a5.4 5.4 0 0 1 10.8 0v1.3",
    ],
    derriere: {
      traits: [
        "M16.8 6.7A2.5 2.5 0 1 1 16.8 11.7A2.5 2.5 0 1 1 16.8 6.7Z",
        "M21.6 20.4v-1.4a4.2 4.2 0 0 0-3.3-4",
      ],
      masque: [
        "M9.2 3.6A4.6 4.6 0 1 1 9.2 12.8A4.6 4.6 0 1 1 9.2 3.6Z",
        "M3.8 20.4v-1.3a5.4 5.4 0 0 1 10.8 0v1.3",
      ],
    },
  },
  "ellipsis.circle": {
    traits: ["M12 3.6A8.4 8.4 0 1 1 12 20.4A8.4 8.4 0 1 1 12 3.6Z"],
    pleins: [point(8, 12, 1.1), point(12, 12, 1.1), point(16, 12, 1.1)],
  },
  "exclamationmark.triangle": {
    traits: ["M12 4.4 20.9 19.6H3.1Z", "M12 10V14.6"],
    pleins: ["M12 16.5A1 1 0 1 1 12 18.5A1 1 0 1 1 12 16.5Z"],
  },
  flag: { traits: ["M6.2 3.6V20.6", "M6.2 4.8H17.4L14.6 9.2L17.4 13.6H6.2"] },
  pause: { traits: ["M8.6 5.6V18.4", "M15.4 5.6V18.4"] },
  play: { traits: ["M8.6 5.4 19 12 8.6 18.6Z"] },
  stop: {
    traits: [
      "M8 5.8H16A2.2 2.2 0 0 1 18.2 8V16A2.2 2.2 0 0 1 16 18.2H8A2.2 2.2 0 0 1 5.8 16V8A2.2 2.2 0 0 1 8 5.8Z",
    ],
  },
  xmark: { traits: ["M6.8 6.8 17.2 17.2", "M17.2 6.8 6.8 17.2"] },
  minus: { traits: ["M6.4 12H17.6"] },
  "chevron.down": { traits: ["M6.6 9.4 12 14.8 17.4 9.4"] },
  "chevron.right": { traits: ["M9.4 6.6 14.8 12 9.4 17.4"] },
} satisfies Record<string, Trace>;

export type Symbole = keyof typeof TRACES;
export const SYMBOLES = Object.keys(TRACES) as Symbole[];
