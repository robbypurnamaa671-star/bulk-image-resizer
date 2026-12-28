export type ResizeMode = "original" | "fit" | "exact" | "fill" | "stretch" | "percent";
export type OutputFormat = "same" | "jpeg" | "png" | "webp";
export type Status = "pending" | "processing" | "done" | "failed" | "skipped" | "cancelled";

export interface Options {
  mode: ResizeMode;
  width: number | null;
  height: number | null;
  percent: number;
  allowUpscale: boolean;
  background: string;
  transparentPadding: boolean;
  format: OutputFormat;
  jpegQuality: number;
  webpQuality: number;
  webpLossless: boolean;
  pngLevel: number;
  preserveMetadata: boolean;
  preserveIcc: boolean;
  copyUnchanged: boolean;
}

export interface Settings {
  theme: "system" | "light" | "dark";
  concurrency: number;
  memoryBudgetMb: number;
  retries: number;
  outputDir: string | null;
  recursive: boolean;
  preserveStructure: boolean;
  csvReport: boolean;
  verifyZip: boolean;
  options: Options;
}

export interface Item {
  id: number;
  path: string;
  name: string;
  relDir: string;
  format: string;
  width: number;
  height: number;
  size: number;
  error: string | null;
}

export interface FileResult {
  status: Status;
  outFormat: string | null;
  outWidth: number;
  outHeight: number;
  outSize: number;
  attempts: number;
  copied: boolean;
  warnings: string[];
  error: string | null;
  signature: string;
}

export interface RunStatus {
  running: boolean;
  paused: boolean;
  cancelled: boolean;
  total: number;
  done: number;
  failed: number;
  skipped: number;
  cancelledFiles: number;
  elapsedMs: number;
}

export interface ExportRecord {
  createdAt: number;
  zipPath: string;
  reportPath: string | null;
  files: number;
  collisions: number;
  originalSize: number;
  outputSize: number;
  zipSize: number;
}

export interface Snapshot {
  items: Item[];
  results: Record<string, FileResult>;
  settings: Settings;
  signature: string;
  run: RunStatus;
  active: number[];
  interrupted: boolean;
  history: ExportRecord[];
  defaultOutputDir: string;
  cpuCount: number;
}
