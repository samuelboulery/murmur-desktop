// macOS permissions on the simulated backend. Everything is granted unless
// the URL says otherwise, so the other screens open as usual:
// `?plateforme=macos&autorisations=manquantes` is a first launch (nothing
// asked yet), `&autorisations=refusees` a Mac that said no before.
import type { Access, MacPermission, MacPermissions } from "@/bindings";

const parametre = () =>
  typeof location === "undefined"
    ? null
    : new URLSearchParams(location.search).get("autorisations");

const surMac = () =>
  typeof location !== "undefined" &&
  new URLSearchParams(location.search).get("plateforme") === "macos";

const depart = (): MacPermissions => {
  if (!surMac())
    return {
      supported: false,
      microphone: "granted",
      accessibility: "granted",
      system_audio: "granted",
    };
  const ou = (manquant: Access, refuse: Access): Access =>
    parametre() === "manquantes"
      ? manquant
      : parametre() === "refusees"
        ? refuse
        : "granted";
  return {
    supported: true,
    microphone: ou("not_asked", "denied"),
    accessibility: ou("not_asked", "not_asked"),
    system_audio: ou("not_asked", "denied"),
  };
};

let etat: MacPermissions | null = null;

const CHAMP: Record<MacPermission, keyof Omit<MacPermissions, "supported">> = {
  microphone: "microphone",
  accessibility: "accessibility",
  system_audio: "system_audio",
};

/** `get_macos_permissions`. */
export const lireAutorisations = (): MacPermissions => {
  etat ??= depart();
  return { ...etat };
};

/**
 * `request_macos_permission` and `open_macos_privacy_settings`: the user says
 * yes in the prompt or in System Settings, the next read sees it.
 */
export const accorder = (permission: MacPermission) => {
  etat ??= depart();
  if (!etat.supported)
    throw {
      code: "unsupported",
      message: "macOS permissions exist on macOS only",
    };
  etat = { ...etat, [CHAMP[permission]]: "granted" };
  return null;
};
