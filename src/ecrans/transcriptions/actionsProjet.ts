import { commands } from "@/bindings";
import { appeler } from "./appel";

/** Tags of a project after toggling one, in the order the Mac keeps. */
export const basculerTag = (portees: string[], tag: string) =>
  portees.includes(tag) ? portees.filter((x) => x !== tag) : [...portees, tag];

export const renommer = (id: string, titre: string) =>
  appeler(commands.renameMeeting(id, titre));
export const mettreALaCorbeille = (id: string) =>
  appeler(commands.deleteMeeting(id));
export const etiqueter = (id: string, tags: string[]) =>
  appeler(commands.setProjectTags(id, tags));
export const reveler = (id: string) =>
  appeler(commands.revealProjectSource(id));
