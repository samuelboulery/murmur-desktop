import i18n from "@/i18n";

/**
 * The sentence shown for a failed command: ours, for its code. Rust's own
 * message is English and written for the log (`ApiError::message`); the
 * callers print it to the console and never show it.
 *
 * `espace` is a namespace whose `erreurs` block words some codes for its
 * screen; the codes it leaves out read as in the settings, which word all
 * of them. An error that is a bare string (Handy's older commands) or
 * anything else reads as an internal error.
 */
export const phraseErreur = (erreur: unknown, espace?: string): string => {
  const generale = i18n.t("reglages:erreurs.internal");
  if (!erreur || typeof erreur !== "object" || !("code" in erreur))
    return generale;
  const code = String((erreur as { code: unknown }).code);
  const commune = i18n.t(`reglages:erreurs.${code}`, {
    defaultValue: generale,
  });
  return espace
    ? i18n.t(`${espace}:erreurs.${code}`, { defaultValue: commune })
    : commune;
};
