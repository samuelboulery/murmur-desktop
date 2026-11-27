import type { ReactNode } from "react";
import { Dictees } from "@/ecrans/dictees/Dictees";
import { Modes } from "@/ecrans/modes/Modes";
import { Transcriptions } from "@/ecrans/transcriptions/Transcriptions";
import { Reunions } from "@/ecrans/reunions/Reunions";
import { EcranModeles } from "@/ecrans/modeles";
import { EcranReglages } from "@/ecrans/reglages";
import type { Rubrique } from "./navigation";

// Maps each section to its screen, under src/ecrans/<rubrique>/.
const ECRANS: Record<Rubrique, () => ReactNode> = {
  dictees: () => <Dictees />,
  modes: () => <Modes />,
  transcriptions: () => <Transcriptions />,
  reunions: () => <Reunions />,
  reglages: () => <EcranReglages />,
  modeles: () => <EcranModeles />,
};

export const Ecran = ({ rubrique }: { rubrique: Rubrique }) =>
  ECRANS[rubrique]();
