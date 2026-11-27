import React from "react";
import { Trans } from "react-i18next";

/**
 * Linux footer hint. murmur ships for Windows and macOS: Handy's Linux setup
 * guide is not ours to link, so the hint stays as text.
 */
export const LinuxGuide: React.FC<{
  i18nKey: "onboarding.linux.tryIt" | "onboarding.linux.done";
}> = ({ i18nKey }) => (
  <Trans i18nKey={i18nKey} components={{ guide: <span /> }} />
);
