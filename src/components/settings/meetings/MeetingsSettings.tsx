import React, { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { open } from "@tauri-apps/plugin-dialog";
import { Circle, FolderOpen, RotateCcw, Search, Square, X } from "lucide-react";
import {
  commands,
  type MeetingJob,
  type MeetingListItem,
  type RecordingStatus,
} from "@/bindings";
import { notify } from "@/stores/noticeStore";
import { useMeetingsStore } from "@/stores/meetingsStore";
import { useSettings } from "@/hooks/useSettings";
import {
  Dropdown,
  SettingContainer,
  SettingsGroup,
  ToggleSwitch,
} from "@/components/ui";
import { Alert } from "../../ui/Alert";
import { Button } from "../../ui/Button";
import { Input } from "../../ui/Input";
import { PostProcessingSettingsApi } from "../PostProcessingSettingsApi";
import { MeetingDetail } from "./MeetingDetail";
import { clock, dayOf } from "./format";

/** Summary forms, as murmur-core names them. */
export const TEMPLATES = [
  "decisions",
  "general",
  "equipe",
  "entretien",
  "cours",
] as const;

/** A track is called silent once it has delivered nothing for this long. */
const SILENT_AFTER_SECS = 20;

const failed = (error: string) => notify({ title: error, level: "error" });

const LevelBar: React.FC<{ level: number }> = ({ level }) => (
  <div className="h-1.5 w-24 rounded-full bg-line overflow-hidden" aria-hidden>
    <div
      className="h-full bg-logo-primary transition-[width] duration-200"
      // A square root spreads quiet speech over the bar.
      style={{ width: `${Math.round(Math.sqrt(level) * 100)}%` }}
    />
  </div>
);

const RecordingPanel: React.FC<{ recording: RecordingStatus | null }> = ({
  recording,
}) => {
  const { t } = useTranslation();
  const [title, setTitle] = useState("");
  const [busy, setBusy] = useState(false);

  const start = async () => {
    setBusy(true);
    const result = await commands.startMeetingRecording(title.trim() || null);
    setBusy(false);
    if (result.status === "error") failed(result.error);
    else setTitle("");
  };

  const stop = async () => {
    setBusy(true);
    const result = await commands.stopMeetingRecording();
    setBusy(false);
    if (result.status === "error") failed(result.error);
  };

  if (!recording) {
    return (
      <SettingsGroup title={t("meetings.record.title")}>
        <div className="flex items-center gap-2 p-4">
          <Input
            type="text"
            className="flex-1"
            value={title}
            onChange={(e) => setTitle(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && !busy && start()}
            placeholder={t("meetings.record.namePlaceholder")}
            aria-label={t("meetings.record.namePlaceholder")}
            variant="compact"
            disabled={busy}
          />
          <Button onClick={start} disabled={busy} variant="primary" size="md">
            <span className="inline-flex items-center gap-2">
              <Circle className="w-3 h-3 fill-current" aria-hidden />
              {t("meetings.record.start")}
            </span>
          </Button>
        </div>
        <p className="px-4 pb-3 text-xs text-ink-3">
          {t("meetings.record.hint")}
        </p>
      </SettingsGroup>
    );
  }

  return (
    <SettingsGroup title={t("meetings.record.title")}>
      <div className="flex items-center gap-4 p-4">
        <span
          className="inline-flex items-center gap-2 font-medium tabular-nums"
          role="timer"
        >
          <Circle
            className="w-3 h-3 fill-error text-error animate-pulse"
            aria-hidden
          />
          {clock(recording.elapsed_secs)}
        </span>
        <span className="flex-1 truncate text-sm text-ink-2">
          {recording.title || t("meetings.record.untitled")}
        </span>
        <Button onClick={stop} disabled={busy} variant="danger" size="md">
          <span className="inline-flex items-center gap-2">
            <Square className="w-3 h-3 fill-current" aria-hidden />
            {t("meetings.record.stop")}
          </span>
        </Button>
      </div>
      <ul className="px-4 pb-3 space-y-1">
        {recording.tracks.map((track) => {
          const silent =
            !track.heard && recording.elapsed_secs > SILENT_AFTER_SECS;
          return (
            <li key={track.label} className="flex items-center gap-3 text-sm">
              <span className="w-16">{track.label}</span>
              <LevelBar level={track.level} />
              {(track.problem || silent) && (
                <span className="text-xs text-warning">
                  {track.problem
                    ? t("meetings.record.trackProblem")
                    : t("meetings.record.trackSilent")}
                </span>
              )}
            </li>
          );
        })}
      </ul>
      {recording.missing.length > 0 && (
        <Alert variant="warning" contained>
          {t("meetings.record.missing", {
            tracks: recording.missing.join(" ; "),
          })}
        </Alert>
      )}
    </SettingsGroup>
  );
};

const JobRow: React.FC<{ job: MeetingJob }> = ({ job }) => {
  const { t } = useTranslation();
  const step = job.step;
  const label =
    step.state === "transcribing"
      ? t("meetings.jobs.transcribing", {
          track: step.track,
          percent: step.percent,
        })
      : step.state === "summarizing"
        ? t("meetings.jobs.summarizing")
        : step.state === "failed"
          ? step.message
          : t("meetings.jobs.waiting");
  return (
    <li className="flex items-center gap-3 px-4 py-2 text-sm">
      <div className="flex-1 min-w-0">
        <p className="truncate font-medium">
          {job.title || t("meetings.record.untitled")}
        </p>
        <p
          className={`text-xs ${step.state === "failed" ? "text-error" : "text-ink-3"}`}
        >
          {label}
        </p>
      </div>
      {step.state === "failed" && (
        <>
          <Button
            onClick={async () => {
              const result = await commands.retryMeetingJob(job.id);
              if (result.status === "error") commands.dismissMeetingJob(job.id);
            }}
            variant="secondary"
            size="sm"
            title={t("meetings.jobs.retry")}
            aria-label={t("meetings.jobs.retry")}
          >
            <RotateCcw className="w-3.5 h-3.5" aria-hidden />
          </Button>
          <Button
            onClick={() => commands.dismissMeetingJob(job.id)}
            variant="ghost"
            size="sm"
            title={t("meetings.jobs.dismiss")}
            aria-label={t("meetings.jobs.dismiss")}
          >
            <X className="w-3.5 h-3.5" aria-hidden />
          </Button>
        </>
      )}
    </li>
  );
};

const MeetingList: React.FC<{
  meetings: MeetingListItem[];
  onOpen: (id: string) => void;
}> = ({ meetings, onOpen }) => {
  const { t, i18n } = useTranslation();
  const days = useMemo(() => {
    const groups: { key: string; label: string; items: MeetingListItem[] }[] =
      [];
    for (const meeting of meetings) {
      const day = dayOf(meeting.started_at);
      let group = groups.find((g) => g.key === day.key);
      if (!group) {
        const label = day.relative
          ? t(`meetings.list.${day.relative}`)
          : new Intl.DateTimeFormat(i18n.language, {
              dateStyle: "full",
            }).format(day.date);
        group = { key: day.key, label, items: [] };
        groups.push(group);
      }
      group.items.push(meeting);
    }
    return groups;
  }, [meetings, t, i18n.language]);

  const time = (iso: string) =>
    new Intl.DateTimeFormat(i18n.language, { timeStyle: "short" }).format(
      new Date(iso),
    );

  return (
    <>
      {days.map((day) => (
        <SettingsGroup key={day.key} title={day.label}>
          {day.items.map((meeting) => (
            <button
              key={meeting.id}
              onClick={() => onOpen(meeting.id)}
              className="flex w-full items-baseline gap-3 px-4 py-2 text-start cursor-pointer hover:bg-wash focus-visible:bg-wash focus:outline-none"
            >
              <span className="w-12 shrink-0 text-xs text-ink-3 tabular-nums">
                {time(meeting.started_at)}
              </span>
              <span className="flex-1 min-w-0">
                <span className="block truncate text-sm font-medium">
                  {meeting.title}
                </span>
                <span className="block text-xs text-ink-3">
                  {[
                    meeting.duration_secs != null &&
                      clock(meeting.duration_secs),
                    !meeting.has_summary && t("meetings.list.noSummary"),
                    meeting.actions_left > 0 &&
                      t("meetings.list.actionsLeft", {
                        count: meeting.actions_left,
                      }),
                  ]
                    .filter(Boolean)
                    .join(" · ")}
                </span>
              </span>
            </button>
          ))}
        </SettingsGroup>
      ))}
    </>
  );
};

const MeetingOptions: React.FC = () => {
  const { t } = useTranslation();
  const { getSetting, refreshSettings } = useSettings();
  const template = getSetting("meeting_template") ?? "decisions";
  const notesDir = getSetting("meeting_notes_dir") ?? null;
  const autoSummary = getSetting("meeting_auto_summary") ?? true;

  const apply = async (
    change: Promise<{ status: "ok" } | { status: "error"; error: string }>,
  ) => {
    const result = await change;
    if (result.status === "error") failed(result.error);
    await refreshSettings();
  };

  const chooseFolder = async () => {
    const dir = await open({ directory: true, multiple: false });
    if (typeof dir === "string")
      await apply(commands.changeMeetingNotesDirSetting(dir));
  };

  return (
    <>
      <SettingsGroup title={t("meetings.options.title")}>
        <ToggleSwitch
          checked={autoSummary}
          onChange={(enabled) =>
            apply(commands.changeMeetingAutoSummarySetting(enabled))
          }
          label={t("meetings.options.autoSummary.title")}
          description={t("meetings.options.autoSummary.description")}
          descriptionMode="tooltip"
          grouped
        />
        <SettingContainer
          title={t("meetings.options.template.title")}
          description={t("meetings.options.template.description")}
          descriptionMode="tooltip"
          grouped
        >
          <Dropdown
            options={TEMPLATES.map((value) => ({
              value,
              label: t(`meetings.templates.${value}`),
            }))}
            selectedValue={template}
            onSelect={(value) =>
              apply(commands.changeMeetingTemplateSetting(value))
            }
          />
        </SettingContainer>
        <SettingContainer
          title={t("meetings.options.notesDir.title")}
          description={t("meetings.options.notesDir.description")}
          descriptionMode="tooltip"
          grouped
        >
          <div className="flex items-center gap-2 min-w-0">
            {notesDir && (
              <span className="truncate text-xs text-ink-3" title={notesDir}>
                {notesDir}
              </span>
            )}
            <Button onClick={chooseFolder} variant="secondary" size="sm">
              {t("meetings.options.notesDir.choose")}
            </Button>
            {notesDir && (
              <Button
                onClick={() =>
                  apply(commands.changeMeetingNotesDirSetting(null))
                }
                variant="ghost"
                size="sm"
              >
                {t("meetings.options.notesDir.clear")}
              </Button>
            )}
          </div>
        </SettingContainer>
        <SettingContainer
          title={t("meetings.options.recordings.title")}
          description={t("meetings.options.recordings.description")}
          descriptionMode="tooltip"
          grouped
        >
          <Button
            onClick={async () => {
              const result = await commands.openMeetingRecordingsFolder();
              if (result.status === "error") failed(result.error);
            }}
            variant="secondary"
            size="sm"
          >
            <span className="inline-flex items-center gap-1">
              <FolderOpen className="w-3.5 h-3.5" aria-hidden />
              {t("meetings.options.recordings.open")}
            </span>
          </Button>
        </SettingContainer>
      </SettingsGroup>
      <SettingsGroup
        title={t("meetings.options.textModel.title")}
        description={t("meetings.options.textModel.description")}
      >
        <PostProcessingSettingsApi />
      </SettingsGroup>
    </>
  );
};

export const MeetingsSettings: React.FC = () => {
  const { t } = useTranslation();
  const state = useMeetingsStore((s) => s.state);
  const initialize = useMeetingsStore((s) => s.initialize);
  const [query, setQuery] = useState("");
  const [meetings, setMeetings] = useState<MeetingListItem[]>([]);
  const [openId, setOpenId] = useState<string | null>(null);

  useEffect(() => {
    initialize();
  }, [initialize]);

  const reload = useCallback(async () => {
    setMeetings(await commands.listMeetings(query));
  }, [query]);

  // Read again whenever the library changes.
  useEffect(() => {
    reload();
  }, [reload, state.revision]);

  if (openId) {
    return (
      <MeetingDetail
        id={openId}
        revision={state.revision}
        job={state.jobs.find(
          (job) => job.id.toLowerCase() === openId.toLowerCase(),
        )}
        onClose={() => setOpenId(null)}
      />
    );
  }

  return (
    <div className="max-w-3xl w-full mx-auto space-y-6">
      <RecordingPanel recording={state.recording} />

      {state.jobs.length > 0 && (
        <SettingsGroup title={t("meetings.jobs.title")}>
          <ul>
            {state.jobs.map((job) => (
              <JobRow key={job.id} job={job} />
            ))}
          </ul>
        </SettingsGroup>
      )}

      <div className="relative px-1">
        <Search
          className="absolute start-3 top-1/2 -translate-y-1/2 w-4 h-4 text-ink-3"
          aria-hidden
        />
        <Input
          type="search"
          className="w-full ps-8"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder={t("meetings.list.search")}
          aria-label={t("meetings.list.search")}
          variant="compact"
        />
      </div>

      {meetings.length > 0 ? (
        <MeetingList meetings={meetings} onOpen={setOpenId} />
      ) : (
        <p className="px-4 text-sm text-ink-3">
          {query ? t("meetings.list.noMatch") : t("meetings.list.empty")}
        </p>
      )}

      <MeetingOptions />
    </div>
  );
};
