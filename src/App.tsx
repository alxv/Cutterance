import { convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open, save } from "@tauri-apps/plugin-dialog";
import { useEffect, useMemo, useRef, useState } from "react";
import {
  applyEdit,
  cancelTranscription,
  closeProject,
  createNewProject,
  downloadSpeechModel,
  errorMessage,
  exportMedia,
  getModelStatus,
  listRecentProjects,
  listSampleRecordings,
  listSamples,
  openExistingProject,
  openSampleProject,
  redoEdit,
  renderOriginalPreview,
  renderPreview,
  reviewCandidates,
  transcribeOpenProject,
  undoEdit,
} from "./api";
import type {
  ModelStatus,
  PreviewPayload,
  ProgressEvent,
  Project,
  RecentProject,
  ReviewState,
  SampleRecording,
  SampleSummary,
  Word,
} from "./types";
import "./App.css";

const AUDIO_FILTERS = [{ name: "Audio", extensions: ["wav", "mp3", "m4a", "flac"] }];

export default function App() {
  const [model, setModel] = useState<ModelStatus | null>(null);
  const [project, setProject] = useState<Project | null>(null);
  const [review, setReview] = useState<ReviewState | null>(null);
  const [preview, setPreview] = useState<PreviewPayload | null>(null);
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [search, setSearch] = useState("");
  const [status, setStatus] = useState("Open a recording to begin.");
  const [error, setError] = useState<string | null>(null);
  const [isBusy, setIsBusy] = useState(false);
  const [progress, setProgress] = useState<ProgressEvent | null>(null);
  const [currentWordId, setCurrentWordId] = useState<string | null>(null);
  const [glossaryDraft, setGlossaryDraft] = useState("");
  const [speakerNameDrafts, setSpeakerNameDrafts] = useState<Record<string, string>>({});
  const [trackOffsetDrafts, setTrackOffsetDrafts] = useState<Record<string, number>>({});
  const [denoiseStrengthDrafts, setDenoiseStrengthDrafts] = useState<Record<string, number>>({});
  const [loudnessDraft, setLoudnessDraft] = useState(-16);
  const [samples, setSamples] = useState<SampleSummary[]>([]);
  const [sampleRecordings, setSampleRecordings] = useState<SampleRecording[]>([]);
  const [recentProjects, setRecentProjects] = useState<RecentProject[]>([]);
  const [isComparingOriginal, setIsComparingOriginal] = useState(false);
  const audioRef = useRef<HTMLAudioElement | null>(null);

  useEffect(() => {
    void refreshModel();
    void refreshSamples();
    void refreshRecentProjects();
    if (!isTauriRuntime()) {
      return;
    }
    const unlistenProgress = listen<ProgressEvent>("transcribe-progress", (event) => {
      setProgress(event.payload);
      setStatus(event.payload.message);
    });
    const unlistenModel = listen<ProgressEvent>("model-progress", (event) => {
      setProgress(event.payload);
      setStatus(event.payload.message);
    });
    return () => {
      void unlistenProgress.then((stop) => stop());
      void unlistenModel.then((stop) => stop());
    };
  }, []);

  useEffect(() => {
    function handleKey(event: KeyboardEvent) {
      const isMeta = event.metaKey || event.ctrlKey;
      const isTyping =
        event.target instanceof HTMLInputElement || event.target instanceof HTMLTextAreaElement;
      if (isTyping) {
        return;
      }
      if (event.code === "Space") {
        event.preventDefault();
        togglePlayback();
      }
      if ((event.key === "Backspace" || event.key === "Delete") && selectedIds.length > 0) {
        event.preventDefault();
        void runEdit({ type: "cutWords", wordIds: selectedIds });
      }
      if (isMeta && event.key.toLowerCase() === "z" && event.shiftKey) {
        event.preventDefault();
        void runHistory(redoEdit);
      } else if (isMeta && event.key.toLowerCase() === "z") {
        event.preventDefault();
        void runHistory(undoEdit);
      }
      if (isMeta && event.key.toLowerCase() === "e") {
        event.preventDefault();
        void handleExport();
      }
    }
    window.addEventListener("keydown", handleKey);
    return () => window.removeEventListener("keydown", handleKey);
  });

  const visibleWords = useMemo(() => {
    if (!project) {
      return [];
    }
    const query = search.trim().toLowerCase();
    if (!query) {
      return project.words;
    }
    return project.words.filter((word) => word.text.toLowerCase().includes(query));
  }, [project, search]);

  async function refreshModel() {
    if (!isTauriRuntime()) {
      setStatus("Open the Cutterance desktop app to import recordings.");
      return;
    }
    try {
      setModel(await getModelStatus());
    } catch (caught) {
      setError(errorMessage(caught));
    }
  }

  async function handleDownloadModel() {
    setIsBusy(true);
    setError(null);
    try {
      setModel(await downloadSpeechModel());
      setStatus("Speech model installed. Recordings stay on this computer.");
    } catch (caught) {
      setError(errorMessage(caught));
    } finally {
      setIsBusy(false);
      setProgress(null);
    }
  }

  async function refreshSamples() {
    if (!isTauriRuntime()) {
      return;
    }
    try {
      const [nextSamples, nextRecordings] = await Promise.all([
        listSamples(),
        listSampleRecordings(),
      ]);
      setSamples(nextSamples);
      setSampleRecordings(nextRecordings);
    } catch (caught) {
      setError(errorMessage(caught));
    }
  }

  async function refreshRecentProjects() {
    if (!isTauriRuntime()) {
      return;
    }
    try {
      setRecentProjects(await listRecentProjects());
    } catch (caught) {
      setError(errorMessage(caught));
    }
  }

  async function handleCreate() {
    const selected = await open({
      multiple: true,
      filters: AUDIO_FILTERS,
      title: "Choose one file per speaker",
    });
    if (!selected) {
      return;
    }
    const sourcePaths = Array.isArray(selected) ? selected : [selected];
    setIsBusy(true);
    setError(null);
    try {
      const created = await createNewProject(defaultProjectName(sourcePaths[0]), sourcePaths);
      setProject(created);
      setStatus("Files imported. The originals were left unchanged.");
      if (model?.isInstalled) {
        await runTranscription();
      } else {
        setStatus("Download the speech model, then transcribe.");
      }
    } catch (caught) {
      setError(errorMessage(caught));
    } finally {
      setIsBusy(false);
    }
  }

  async function handleOpenSample(sampleId: string) {
    setIsBusy(true);
    setError(null);
    try {
      const opened = await openSampleProject(sampleId);
      setProject(opened);
      setIsComparingOriginal(false);
      await refreshEditor(opened, false);
      await refreshRecentProjects();
      setStatus("Sample copied into Documents. Edits stay in that copy.");
    } catch (caught) {
      setError(errorMessage(caught));
    } finally {
      setIsBusy(false);
    }
  }

  async function handleImportSampleGroup(group: string, name: string) {
    const sourcePaths = sampleRecordings
      .filter((recording) => recording.group === group)
      .map((recording) => recording.path);
    if (sourcePaths.length === 0) {
      return;
    }
    setIsBusy(true);
    setError(null);
    try {
      const created = await createNewProject(name, sourcePaths);
      setProject(created);
      setStatus("Sample recordings imported. The bundled files were left unchanged.");
      if (model?.isInstalled) {
        await runTranscription();
      } else {
        setStatus("Download the speech model, then transcribe.");
      }
    } catch (caught) {
      setError(errorMessage(caught));
    } finally {
      setIsBusy(false);
    }
  }

  async function handleOpen(folder?: string) {
    const selected =
      folder ??
      (await open({
        directory: true,
        title: "Open a Cutterance project folder",
      }));
    if (!selected || Array.isArray(selected)) {
      return;
    }
    setIsBusy(true);
    setError(null);
    try {
      const opened = await openExistingProject(selected);
      setProject(opened);
      setIsComparingOriginal(false);
      await refreshEditor(opened, false);
      setStatus("Project reopened from the last save.");
    } catch (caught) {
      setError(errorMessage(caught));
    } finally {
      setIsBusy(false);
    }
  }

  async function handleClose() {
    setIsBusy(true);
    try {
      await closeProject();
      setProject(null);
      setReview(null);
      setPreview(null);
      setSelectedIds([]);
      setIsComparingOriginal(false);
      setStatus("Project closed. The last save is still in Documents.");
      await refreshRecentProjects();
    } catch (caught) {
      setError(errorMessage(caught));
    } finally {
      setIsBusy(false);
    }
  }

  async function runTranscription() {
    setIsBusy(true);
    setError(null);
    try {
      const transcribed = await transcribeOpenProject();
      setProject(transcribed);
      await refreshEditor(transcribed, false);
      setStatus("Transcript ready. Delete a sentence to cut the recording.");
    } catch (caught) {
      setError(errorMessage(caught));
    } finally {
      setIsBusy(false);
      setProgress(null);
    }
  }

  async function refreshEditor(nextProject: Project, compareOriginal = isComparingOriginal) {
    const [nextReview, nextPreview] = await Promise.all([
      reviewCandidates(),
      compareOriginal ? renderOriginalPreview() : renderPreview(),
    ]);
    setReview(nextReview);
    setPreview(nextPreview);
    setGlossaryDraft(nextProject.glossary.join(", "));
    setSpeakerNameDrafts(
      Object.fromEntries(nextProject.speakers.map((speaker) => [speaker.id, speaker.name])),
    );
    setTrackOffsetDrafts(
      Object.fromEntries(nextProject.tracks.map((track) => [track.id, track.offsetMs])),
    );
    setDenoiseStrengthDrafts(
      Object.fromEntries(nextProject.tracks.map((track) => [track.id, track.denoiseStrength])),
    );
    setLoudnessDraft(nextProject.loudnessLufs);
    if (audioRef.current) {
      audioRef.current.src = convertFileSrc(nextPreview.previewPath);
    }
  }

  async function runEdit(command: Parameters<typeof applyEdit>[0]) {
    try {
      const next = await applyEdit(command);
      setProject(next);
      await refreshEditor(next);
      setSelectedIds([]);
      setError(null);
    } catch (caught) {
      setError(errorMessage(caught));
    }
  }

  async function runHistory(action: () => Promise<Project>) {
    try {
      const next = await action();
      setProject(next);
      await refreshEditor(next);
      setError(null);
    } catch (caught) {
      setError(errorMessage(caught));
    }
  }

  function togglePlayback() {
    const audio = audioRef.current;
    if (!audio) {
      return;
    }
    if (audio.paused) {
      void audio.play();
    } else {
      audio.pause();
    }
  }

  function handleTimeUpdate() {
    const audio = audioRef.current;
    if (!audio || !preview) {
      return;
    }
    const currentMs = audio.currentTime * 1000;
    const match = preview.words.find(
      (word) => currentMs >= word.editedStartMs && currentMs <= word.editedEndMs,
    );
    setCurrentWordId(match?.id ?? null);
  }

  function seekToWord(word: Word) {
    const timed = preview?.words.find((item) => item.id === word.id);
    if (!timed || !audioRef.current) {
      return;
    }
    audioRef.current.currentTime = timed.editedStartMs / 1000;
    void audioRef.current.play();
  }

  function seekToMs(startMs: number) {
    if (!audioRef.current) {
      return;
    }
    audioRef.current.currentTime = startMs / 1000;
    void audioRef.current.play();
  }

  async function handleCompareOriginal() {
    if (!project) {
      return;
    }
    const nextComparing = !isComparingOriginal;
    setIsComparingOriginal(nextComparing);
    try {
      const nextPreview = nextComparing ? await renderOriginalPreview() : await renderPreview();
      setPreview(nextPreview);
      if (audioRef.current) {
        audioRef.current.src = convertFileSrc(nextPreview.previewPath);
      }
      setStatus(
        nextComparing
          ? "Playing the original tracks, with cuts kept and noise cleanup off."
          : "Playing the cleaned edit.",
      );
    } catch (caught) {
      setError(errorMessage(caught));
    }
  }

  function handleWordClick(word: Word, event: React.MouseEvent<HTMLButtonElement>) {
    if (event.shiftKey && selectedIds.length > 0 && project) {
      const ids = project.words.map((item) => item.id);
      const start = ids.indexOf(selectedIds[0]);
      const end = ids.indexOf(word.id);
      const [from, to] = start < end ? [start, end] : [end, start];
      setSelectedIds(ids.slice(from, to + 1));
      return;
    }
    if (event.metaKey || event.ctrlKey) {
      setSelectedIds((current) =>
        current.includes(word.id) ? current.filter((id) => id !== word.id) : [...current, word.id],
      );
      return;
    }
    setSelectedIds([word.id]);
    if (!word.isCut) {
      seekToWord(word);
    }
  }

  async function handleCorrect(word: Word) {
    const next = window.prompt("Correct the text. The recording stays the same.", word.text);
    if (next === null || next.trim() === "") {
      return;
    }
    await runEdit({ type: "correctWord", wordId: word.id, text: next.trim() });
  }

  async function handleExport() {
    if (!project) {
      return;
    }
    const wavPath = await save({
      title: "Export WAV",
      defaultPath: `${project.name}.wav`,
      filters: [{ name: "WAV", extensions: ["wav"] }],
    });
    if (!wavPath) {
      return;
    }
    const mp3Path = wavPath.replace(/\.wav$/i, ".mp3");
    const srtPath = wavPath.replace(/\.wav$/i, ".srt");
    const vttPath = wavPath.replace(/\.wav$/i, ".vtt");
    setIsBusy(true);
    try {
      await exportMedia({ wavPath, mp3Path, srtPath, vttPath });
      setStatus(`Exported WAV, MP3, SRT, and VTT next to ${wavPath}`);
    } catch (caught) {
      setError(errorMessage(caught));
    } finally {
      setIsBusy(false);
    }
  }

  if (!project) {
    return (
      <main className="welcome">
        <p className="eyebrow">Cutterance</p>
        <h1>Edit the episode by editing the transcript.</h1>
        <p className="lede">
          Delete a sentence and the recording follows. Everything stays on this computer.
        </p>
        <div className="welcome-actions">
          <button type="button" className="primary" onClick={() => void handleCreate()} disabled={isBusy}>
            New episode
          </button>
          <button type="button" onClick={() => void handleOpen()} disabled={isBusy}>
            Open project
          </button>
        </div>
        {recentProjects.length > 0 ? (
          <section className="sample-panel">
            <h2>Recent projects</h2>
            <p>These copies stay in Documents/Cutterance.</p>
            <div className="sample-grid">
              {recentProjects.map((recent) => (
                <article key={recent.folder} className="sample-card">
                  <h3>{recent.name}</h3>
                  <p>{recent.folderName}</p>
                  <button
                    type="button"
                    onClick={() => void handleOpen(recent.folder)}
                    disabled={isBusy}
                  >
                    Reopen
                  </button>
                </article>
              ))}
            </div>
          </section>
        ) : null}
        {samples.length > 0 ? (
          <section className="sample-panel">
            <h2>Try a sample</h2>
            <p>Each sample opens as a copy, so you can cut, restore, and export freely.</p>
            <div className="sample-grid">
              {samples.map((sample) => (
                <article key={sample.id} className="sample-card">
                  <h3>{sample.name}</h3>
                  <p>{sample.summary}</p>
                  <ul>
                    {sample.tryThis.map((hint) => (
                      <li key={hint}>{hint}</li>
                    ))}
                  </ul>
                  <button
                    type="button"
                    className="primary"
                    onClick={() => void handleOpenSample(sample.id)}
                    disabled={isBusy}
                  >
                    Open sample
                  </button>
                </article>
              ))}
            </div>
            {sampleRecordings.length > 0 ? (
              <div className="sample-recordings">
                <p>Or import the raw recordings and transcribe them yourself.</p>
                <div className="welcome-actions">
                  <button
                    type="button"
                    onClick={() => void handleImportSampleGroup("solo", "Solo sample recording")}
                    disabled={isBusy}
                  >
                    Import solo recording
                  </button>
                  <button
                    type="button"
                    onClick={() => void handleImportSampleGroup("interview", "Interview sample")}
                    disabled={isBusy}
                  >
                    Import interview recordings
                  </button>
                </div>
              </div>
            ) : null}
          </section>
        ) : null}
        <ModelPanel
          model={model}
          isBusy={isBusy}
          progress={progress}
          onDownload={() => void handleDownloadModel()}
        />
        {error ? <p className="error">{error}</p> : null}
        <p className="status">{status}</p>
      </main>
    );
  }

  return (
    <div className="shell">
      <header className="topbar">
        <div>
          <p className="eyebrow">Cutterance</p>
          <h1>{project.name}</h1>
        </div>
        <div className="topbar-actions">
          <button type="button" onClick={() => void runHistory(undoEdit)}>
            Undo
          </button>
          <button type="button" onClick={() => void runHistory(redoEdit)}>
            Redo
          </button>
          <button type="button" onClick={() => void runTranscription()} disabled={isBusy}>
            Transcribe
          </button>
          <button type="button" className="primary" onClick={() => void handleExport()} disabled={isBusy}>
            Export
          </button>
          <button type="button" onClick={() => void handleClose()} disabled={isBusy}>
            Close
          </button>
        </div>
      </header>

      <div className="workspace">
        <aside className="tracks">
          <h2>Speakers</h2>
          {project.tracks.map((track) => {
            const speaker = project.speakers.find((item) => item.id === track.speakerId);
            return (
              <section key={track.id} className="track-card">
                <label>
                  Name
                  <input
                    value={speakerNameDrafts[track.speakerId] ?? speaker?.name ?? ""}
                    onChange={(event) =>
                      setSpeakerNameDrafts((current) => ({
                        ...current,
                        [track.speakerId]: event.currentTarget.value,
                      }))
                    }
                    onBlur={(event) => {
                      const name = event.currentTarget.value.trim();
                      if (name && name !== speaker?.name) {
                        void runEdit({
                          type: "renameSpeaker",
                          speakerId: track.speakerId,
                          name,
                        });
                      }
                    }}
                  />
                </label>
                <label>
                  Shift {trackOffsetDrafts[track.id] ?? track.offsetMs} ms
                  <input
                    type="range"
                    min={-2000}
                    max={2000}
                    step={20}
                    value={trackOffsetDrafts[track.id] ?? track.offsetMs}
                    onChange={(event) =>
                      setTrackOffsetDrafts((current) => ({
                        ...current,
                        [track.id]: Number(event.currentTarget.value),
                      }))
                    }
                    onPointerUp={(event) =>
                      void runEdit({
                        type: "shiftTrack",
                        trackId: track.id,
                        offsetMs: Number(event.currentTarget.value),
                      })
                    }
                    onKeyUp={(event) =>
                      void runEdit({
                        type: "shiftTrack",
                        trackId: track.id,
                        offsetMs: Number(event.currentTarget.value),
                      })
                    }
                  />
                </label>
                <label className="switch">
                  <input
                    type="checkbox"
                    checked={track.denoiseEnabled}
                    onChange={(event) =>
                      void runEdit({
                        type: "setDenoise",
                        trackId: track.id,
                        enabled: event.currentTarget.checked,
                        strength: track.denoiseStrength,
                      })
                    }
                  />
                  Clean noise
                </label>
                <label>
                  Strength {Math.round((denoiseStrengthDrafts[track.id] ?? track.denoiseStrength) * 100)}%
                  <input
                    type="range"
                    min={0}
                    max={1}
                    step={0.05}
                    value={denoiseStrengthDrafts[track.id] ?? track.denoiseStrength}
                    onChange={(event) =>
                      setDenoiseStrengthDrafts((current) => ({
                        ...current,
                        [track.id]: Number(event.currentTarget.value),
                      }))
                    }
                    onPointerUp={(event) =>
                      void runEdit({
                        type: "setDenoise",
                        trackId: track.id,
                        enabled: track.denoiseEnabled,
                        strength: Number(event.currentTarget.value),
                      })
                    }
                    onKeyUp={(event) =>
                      void runEdit({
                        type: "setDenoise",
                        trackId: track.id,
                        enabled: track.denoiseEnabled,
                        strength: Number(event.currentTarget.value),
                      })
                    }
                  />
                </label>
              </section>
            );
          })}
          <label>
            Loudness {loudnessDraft} LUFS
            <input
              type="range"
              min={-24}
              max={-9}
              step={1}
              value={loudnessDraft}
              onChange={(event) => setLoudnessDraft(Number(event.currentTarget.value))}
              onPointerUp={(event) =>
                void runEdit({ type: "setLoudness", lufs: Number(event.currentTarget.value) })
              }
              onKeyUp={(event) =>
                void runEdit({ type: "setLoudness", lufs: Number(event.currentTarget.value) })
              }
            />
          </label>
          <label>
            Names and jargon
            <textarea
              value={glossaryDraft}
              onChange={(event) => setGlossaryDraft(event.currentTarget.value)}
              onBlur={() =>
                void runEdit({
                  type: "setGlossary",
                  terms: glossaryDraft.split(",").map((term) => term.trim()),
                })
              }
            />
          </label>
        </aside>

        <section className="transcript-pane">
          <div className="transcript-toolbar">
            <input
              value={search}
              onChange={(event) => setSearch(event.currentTarget.value)}
              placeholder="Search the transcript"
              aria-label="Search the transcript"
            />
            <button
              type="button"
              onClick={() => void runEdit({ type: "cutWords", wordIds: selectedIds })}
              disabled={selectedIds.length === 0}
            >
              Cut selection
            </button>
            <button
              type="button"
              onClick={() => void runEdit({ type: "restoreWords", wordIds: selectedIds })}
              disabled={selectedIds.length === 0}
            >
              Restore
            </button>
            <button
              type="button"
              onClick={() => {
                const word = project.words.find((item) => item.id === selectedIds[0]);
                if (word) {
                  void handleCorrect(word);
                }
              }}
              disabled={selectedIds.length !== 1}
            >
              Correct text
            </button>
            <label className="reassign">
              Speaker
              <select
                value=""
                disabled={selectedIds.length === 0}
                onChange={(event) => {
                  const speakerId = event.currentTarget.value;
                  if (speakerId) {
                    void runEdit({ type: "reassignWords", wordIds: selectedIds, speakerId });
                  }
                }}
              >
                <option value="">Reassign selection</option>
                {project.speakers.map((speaker) => (
                  <option key={speaker.id} value={speaker.id}>
                    {speaker.name}
                  </option>
                ))}
              </select>
            </label>
          </div>
          <div className="transcript" role="list">
            {visibleWords.map((word) => {
              const speaker = project.speakers.find((item) => item.id === word.speakerId);
              const classNames = [
                "word",
                word.isCut ? "is-cut" : "",
                word.isFiller ? "is-filler" : "",
                selectedIds.includes(word.id) ? "is-selected" : "",
                currentWordId === word.id ? "is-current" : "",
              ]
                .filter(Boolean)
                .join(" ");
              return (
                <button
                  key={word.id}
                  type="button"
                  role="listitem"
                  className={classNames}
                  onClick={(event) => handleWordClick(word, event)}
                  aria-pressed={selectedIds.includes(word.id)}
                  aria-label={`${word.text}, ${speaker?.name ?? "Speaker"}${word.isCut ? ", cut" : ""}${word.isFiller ? ", filler" : ""}`}
                  title={`${speaker?.name ?? "Speaker"} · ${word.isCut ? "Cut, press Restore to keep" : "Click to play"}`}
                >
                  {word.text}
                  {word.isCut ? <span className="word-state"> cut</span> : null}
                </button>
              );
            })}
          </div>
        </section>

        <aside className="review">
          <h2>Review before cutting</h2>
          <ReviewGroup
            title="Fillers"
            empty="No fillers waiting."
            items={(review?.fillers ?? []).map((word) => ({
              id: word.id,
              label: word.text,
              detail: `${word.startMs} ms`,
            }))}
            onAccept={(id) => void runEdit({ type: "acceptFillers", wordIds: [id] })}
            onPreview={(id) => {
              const word = project.words.find((item) => item.id === id);
              if (word) {
                seekToWord(word);
              }
            }}
            onAcceptAll={() =>
              void runEdit({
                type: "acceptFillers",
                wordIds: (review?.fillers ?? []).map((word) => word.id),
              })
            }
          />
          <ReviewGroup
            title="Long pauses"
            empty="No long pauses waiting."
            items={(review?.pauses ?? []).map((pause) => ({
              id: pause.id,
              label: `${pause.durationMs} ms pause`,
              detail: `${pause.startMs}–${pause.endMs} ms`,
            }))}
            onAccept={(id) => {
              const pause = review?.pauses.find((item) => item.id === id);
              if (pause) {
                void runEdit({ type: "acceptPauses", pauses: [pause] });
              }
            }}
            onPreview={(id) => {
              const pause = review?.pauses.find((item) => item.id === id);
              const previous = pause
                ? [...project.words]
                    .reverse()
                    .find((word) => !word.isCut && word.endMs <= pause.startMs)
                : undefined;
              if (previous) {
                seekToWord(previous);
              } else if (pause) {
                seekToMs(pause.startMs);
              }
            }}
            onAcceptAll={() =>
              void runEdit({ type: "acceptPauses", pauses: review?.pauses ?? [] })
            }
          />
          <section>
            <h3>Name suggestions</h3>
            {(review?.glossary ?? []).length === 0 ? <p>No likely misspellings.</p> : null}
            {(review?.glossary ?? []).map((suggestion) => (
              <div key={suggestion.wordId} className="review-row">
                <span>
                  {suggestion.currentText} → {suggestion.suggestedText}
                </span>
                <button
                  type="button"
                  onClick={() =>
                    void runEdit({
                      type: "applyGlossary",
                      wordId: suggestion.wordId,
                      text: suggestion.suggestedText,
                    })
                  }
                >
                  Use
                </button>
              </div>
            ))}
          </section>
        </aside>
      </div>

      <footer className="transport">
        <button type="button" className="primary" onClick={togglePlayback}>
          Play / pause
        </button>
        <button type="button" onClick={() => void handleCompareOriginal()}>
          {isComparingOriginal ? "Hear cleaned edit" : "Hear original tracks"}
        </button>
        <audio
          ref={audioRef}
          controls
          onTimeUpdate={handleTimeUpdate}
          src={preview ? convertFileSrc(preview.previewPath) : undefined}
        />
        <p className="status">{status}</p>
        {isBusy ? (
          <button type="button" onClick={() => void cancelTranscription()}>
            Cancel
          </button>
        ) : null}
      </footer>
      {error ? <p className="error banner">{error}</p> : null}
    </div>
  );
}

function ModelPanel(props: {
  model: ModelStatus | null;
  isBusy: boolean;
  progress: ProgressEvent | null;
  onDownload: () => void;
}) {
  if (props.model?.isInstalled) {
    return <p className="status">English speech model is installed. Transcription works offline.</p>;
  }
  return (
    <div className="model-panel">
      <p>The first transcription needs a one-time English model download. After that, you can work offline.</p>
      <button type="button" onClick={props.onDownload} disabled={props.isBusy}>
        Download speech model
      </button>
      {props.progress ? (
        <p>
          {props.progress.completed} / {props.progress.total || "?"} bytes
        </p>
      ) : null}
    </div>
  );
}

function ReviewGroup(props: {
  title: string;
  empty: string;
  items: Array<{ id: string; label: string; detail: string }>;
  onAccept: (id: string) => void;
  onPreview: (id: string) => void;
  onAcceptAll: () => void;
}) {
  return (
    <section>
      <div className="review-heading">
        <h3>{props.title}</h3>
        <button type="button" onClick={props.onAcceptAll} disabled={props.items.length === 0}>
          Accept all
        </button>
      </div>
      {props.items.length === 0 ? <p>{props.empty}</p> : null}
      {props.items.map((item) => (
        <div key={item.id} className="review-row">
          <span>
            {item.label}
            <small>{item.detail}</small>
          </span>
          <span className="review-actions">
            <button type="button" onClick={() => props.onPreview(item.id)}>
              Preview
            </button>
            <button type="button" onClick={() => props.onAccept(item.id)}>
              Cut
            </button>
          </span>
        </div>
      ))}
    </section>
  );
}

function defaultProjectName(path: string): string {
  const parts = path.split(/[\\/]/);
  const file = parts[parts.length - 1] ?? "episode";
  return file.replace(/\.[^.]+$/, "") || "episode";
}

function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}
