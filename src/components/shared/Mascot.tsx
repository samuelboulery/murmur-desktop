import { Icone } from "@/ui";

interface MascotProps {
  /** Height in px. */
  size: number;
  /** Wave once on arrival, or high-five (re-key it to play again). */
  animation?: "wave" | "slap" | null;
}

/** murmur's glyph, the five bars of the Mac's waveform icon, optionally animated. */
export const Mascot = ({ size, animation = null }: MascotProps) => (
  <span
    style={{ width: size, height: size }}
    className={`relative block origin-[50%_90%] rotate-[-8deg] select-none text-accent-obsidienne ${animation === "wave" ? "animate-wave" : animation === "slap" ? "animate-slap" : ""}`}
  >
    <Icone symbole="waveform" cote={size} />
  </span>
);
