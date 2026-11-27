import { useNavigation } from "@/app/navigation";
import { Fiche } from "./Fiche";
import { ListeReunions } from "./ListeReunions";

/**
 * Meetings screen: the list, or one meeting when the navigation holds its id.
 * Mac: VueReunions in Reunions.swift, the page of VueFichiers.
 */
export const Reunions = () => {
  const element = useNavigation((s) => s.element);
  return element ? <Fiche key={element} id={element} /> : <ListeReunions />;
};
