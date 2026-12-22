export type Track = {
  id: string;
  speakerId: string;
  sourcePath: string;
  workingWavPath: string;
  offsetMs: number;
  denoiseEnabled: boolean;
  denoiseStrength: number;
  durationMs: number;
};

export type Speaker = {
  id: string;
  name: string;
};

export type Word = {
  id: string;
  text: string;
  originalText: string;
  startMs: number;
  endMs: number;
  speakerId: string;
  isCut: boolean;
  isFiller: boolean;
};

export type Project = {
  id: string;
  name: string;
  folder: string;
  tracks: Track[];
  speakers: Speaker[];
  words: Word[];
  glossary: string[];
  acceptedPauses: PauseCandidate[];
  loudnessLufs: number;
  transcriptionComplete: boolean;
};

export type PauseCandidate = {
  id: string;
  startMs: number;
  endMs: number;
  durationMs: number;
};

export type GlossarySuggestion = {
  wordId: string;
  currentText: string;
  suggestedText: string;
};

export type ReviewState = {
  fillers: Word[];
  pauses: PauseCandidate[];
  glossary: GlossarySuggestion[];
};

export type PreviewPayload = {
  previewPath: string;
  durationMs: number;
  words: Array<{
    id: string;
    editedStartMs: number;
    editedEndMs: number;
  }>;
};

export type ModelStatus = {
  isInstalled: boolean;
  modelPath: string;
  downloadUrl: string;
};

export type ProgressEvent = {
  stage: string;
  completed: number;
  total: number;
  message: string;
};

export type RecentProject = {
  name: string;
  folder: string;
  folderName: string;
  modifiedMs: number;
};

export type SampleSummary = {
  id: string;
  name: string;
  summary: string;
  speakerCount: number;
  tryThis: string[];
};

export type SampleRecording = {
  id: string;
  name: string;
  group: string;
  path: string;
};

export type EditCommand =
  | { type: "cutWords"; wordIds: string[] }
  | { type: "restoreWords"; wordIds: string[] }
  | { type: "correctWord"; wordId: string; text: string }
  | { type: "renameSpeaker"; speakerId: string; name: string }
  | { type: "reassignWords"; wordIds: string[]; speakerId: string }
  | { type: "shiftTrack"; trackId: string; offsetMs: number }
  | { type: "setDenoise"; trackId: string; enabled: boolean; strength: number }
  | { type: "setGlossary"; terms: string[] }
  | { type: "applyGlossary"; wordId: string; text: string }
  | { type: "setLoudness"; lufs: number }
  | { type: "acceptFillers"; wordIds: string[] }
  | { type: "acceptPauses"; pauses: PauseCandidate[] };
