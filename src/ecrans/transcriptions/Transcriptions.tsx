import { useNavigation } from "@/app/navigation";
import { Editeur } from "./editeur/Editeur";
import { ListeTranscriptions } from "./ListeTranscriptions";

/**
 * Transcriptions screen (Mac: VueFichiers and VueBibliotheque): the library,
 * or the editor of the project named by `element` (a meeting from the
 * Meetings screen opens here too).
 */
export const Transcriptions = () => {
  const element = useNavigation((s) => s.element);
  return element ? (
    <Editeur key={element} id={element} />
  ) : (
    <ListeTranscriptions />
  );
};
