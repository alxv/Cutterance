import { invoke } from "@tauri-apps/api/core";
import type {
  EditCommand,
  ModelStatus,
  PreviewPayload,
  Project,
  ReviewState,
  RecentProject,
  SampleRecording,
  SampleSummary,
} from "./types";

export function getModelStatus(): Promise<ModelStatus> {
  return invoke("get_model_status");
}

export function downloadSpeechModel(): Promise<ModelStatus> {
  return invoke("download_speech_model");
}

export function createNewProject(name: string, sourcePaths: string[]): Promise<Project> {
  return invoke("create_new_project", {
    request: { name, sourcePaths },
  });
}

export function openExistingProject(folder: string): Promise<Project> {
  return invoke("open_existing_project", { folder });
}

export function listSamples(): Promise<SampleSummary[]> {
  return invoke("list_samples");
}

export function listSampleRecordings(): Promise<SampleRecording[]> {
  return invoke("list_sample_recordings");
}

export function openSampleProject(sampleId: string): Promise<Project> {
  return invoke("open_sample_project", { sampleId });
}

export function closeProject(): Promise<void> {
  return invoke("close_project");
}

export function listRecentProjects(): Promise<RecentProject[]> {
  return invoke("list_recent_projects");
}

export function transcribeOpenProject(): Promise<Project> {
  return invoke("transcribe_open_project");
}

export function cancelTranscription(): Promise<void> {
  return invoke("cancel_transcription");
}

export function applyEdit(command: EditCommand): Promise<Project> {
  return invoke("apply_edit", { command });
}

export function undoEdit(): Promise<Project> {
  return invoke("undo_edit");
}

export function redoEdit(): Promise<Project> {
  return invoke("redo_edit");
}

export function reviewCandidates(): Promise<ReviewState> {
  return invoke("review_candidates");
}

export function renderPreview(): Promise<PreviewPayload> {
  return invoke("render_preview");
}

export function renderOriginalPreview(): Promise<PreviewPayload> {
  return invoke("render_original_preview");
}

export function exportMedia(paths: {
  wavPath?: string;
  mp3Path?: string;
  srtPath?: string;
  vttPath?: string;
}): Promise<void> {
  return invoke("export_media", { request: paths });
}

export function errorMessage(error: unknown): string {
  if (typeof error === "string") {
    return error;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return "Something went wrong. The project is still on disk.";
}
