import { useCallback, useEffect, useState } from "react";
import { commands } from "@/bindings";
import { appeler } from "../appel";

/** Tags in use in the whole library, for the editor's tag menu. */
export const useBibliothequeTags = () => {
  const [tags, setTags] = useState<string[]>([]);
  const recharger = useCallback(async () => {
    const r = await appeler(commands.listLibraryTags());
    if (r.ok) setTags(r.data);
  }, []);
  useEffect(() => {
    void recharger();
  }, [recharger]);
  return { tags, recharger };
};
