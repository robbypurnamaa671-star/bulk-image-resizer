import { useSyncExternalStore } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import type { ExportRecord, FileResult, Options, RunStatus, Settings, Snapshot } from "./types";

export type Page = "dashboard" | "library" | "resize" | "queue" | "history" | "settings";

export interface Toast {
  id: number;
  text: string;
  error: boolean;
}

export interface State extends Omit<Snapshot, "results" | "active"> {
  ready: boolean;
  page: Page;
  results: Map<number, FileResult>;
  active: Set<number>;
  selected: Set<number>;
  importing: [number, number] | null;
  exporting: [number, number] | null;
  dragging: boolean;
  toasts: Toast[];
}

const idle: RunStatus = {
  running: false, paused: false, cancelled: false, total: 0, done: 0,
  failed: 0, skipped: 0, cancelledFiles: 0, elapsedMs: 0,
};

let state: State = {
  ready: false,
  page: "dashboard",
  items: [],
  results: new Map(),
  active: new Set(),
  selected: new Set(),
  settings: null as unknown as Settings,
  signature: "",
  run: idle,
  interrupted: false,
  history: [],
  defaultOutputDir: "",
  cpuCount: 4,
  importing: null,
  exporting: null,
  dragging: false,
  toasts: [],
};

const listeners = new Set<() => void>();
export function set(patch: Partial<State>) {
  state = { ...state, ...patch };
  listeners.forEach((l) => l());
}
const subscribe = (l: () => void) => {
  listeners.add(l);
  return () => void listeners.delete(l);
};
export const useStore = () => useSyncExternalStore(subscribe, () => state);

let toastId = 0;
export function toast(text: string, error = false) {
  const id = ++toastId;
  set({ toasts: [...state.toasts.slice(-3), { id, text, error }] });
  setTimeout(() => dismissToast(id), error ? 9000 : 4500);
}
export const dismissToast = (id: number) => set({ toasts: state.toasts.filter((t) => t.id !== id) });

/** Run a backend call and surface any error to the user. */
export async function guard<T>(promise: Promise<T>): Promise<T | undefined> {
  try {
    return await promise;
  } catch (e) {
    toast(String(e), true);
    return undefined;
  }
}

export async function refresh() {
  const snap = await invoke<Snapshot>("get_state");
  const known = new Set(snap.items.map((i) => i.id));
  set({
    ...snap,
    // Keep edits that have not reached the backend yet.
    settings: saveTimer ? state.settings : snap.settings,
    results: new Map(Object.entries(snap.results).map(([k, v]) => [Number(k), v])),
    active: new Set(snap.active),
    selected: new Set([...state.selected].filter((id) => known.has(id))),
    ready: true,
  });
}

let saveTimer: ReturnType<typeof setTimeout> | null = null;
export async function flushSettings() {
  if (!saveTimer) return;
  clearTimeout(saveTimer);
  saveTimer = null;
  set({ signature: await invoke<string>("save_settings", { settings: state.settings }) });
}
export function updateSettings(patch: Partial<Settings>) {
  set({ settings: { ...state.settings, ...patch } });
  if (saveTimer) clearTimeout(saveTimer);
  saveTimer = setTimeout(() => void guard(flushSettings()), 250);
}
export const updateOptions = (patch: Partial<Options>) =>
  updateSettings({ options: { ...state.settings.options, ...patch } });

export async function addPaths(paths: string[], recursive = state.settings.recursive) {
  if (!paths.length) return;
  if (state.importing) return toast("An import is already running", true);
  set({ importing: [0, 0] });
  const r = await guard(
    invoke<{ added: number; duplicates: number; unsupported: number; errors: number }>("add_paths", { paths, recursive }),
  );
  set({ importing: null });
  await refresh();
  if (!r) return;
  const notes = [
    `Added ${r.added} image${r.added === 1 ? "" : "s"}`,
    r.duplicates && `${r.duplicates} already in the library`,
    r.unsupported && `${r.unsupported} unsupported file${r.unsupported === 1 ? "" : "s"} ignored`,
    r.errors && `${r.errors} could not be read`,
  ].filter(Boolean);
  toast(notes.join(" · "));
}

export async function pickFiles() {
  const picked = await open({
    multiple: true,
    title: "Add images",
    filters: [{ name: "Images", extensions: ["jpg", "jpeg", "png", "webp", "bmp", "tif", "tiff"] }],
  });
  if (picked) await addPaths(([] as string[]).concat(picked));
}

export async function pickFolder() {
  const picked = await open({ directory: true, multiple: true, title: "Add folders" });
  if (picked) await addPaths(([] as string[]).concat(picked));
}

export async function startProcessing(scope: "all" | "remaining" | "failed", ids: number[] | null = null) {
  const started = await guard(flushSettings().then(() => invoke<number>("start_processing", { ids, scope })));
  if (started === undefined) return;
  if (started === 0) return toast("Everything selected is already processed with these settings");
  await refresh();
  set({ page: "queue" });
}

const localStamp = () => {
  const d = new Date();
  return [d.getFullYear(), d.getMonth() + 1, d.getDate(), d.getHours(), d.getMinutes(), d.getSeconds()];
};

export async function exportZip(request: {
  ids: number[] | null;
  directory: string | null;
  fileName: string;
  preserveStructure: boolean;
  csvReport: boolean;
}): Promise<boolean> {
  set({ exporting: [0, 0] });
  const record = await guard(flushSettings().then(() => invoke<ExportRecord>("export_zip", { request: { ...request, modified: localStamp() } })));
  set({ exporting: null });
  if (!record) return false;
  await refresh();
  const moved = record.collisions
    ? ` ${record.collisions} file(s) with a repeated name were placed in "duplicate-N" folders.`
    : "";
  toast(`Exported ${record.files} images to ${record.zipPath}.${moved}`);
  return true;
}

export async function removeItems(ids: number[]) {
  await guard(invoke("remove_items", { ids }));
  await refresh();
}

export async function init() {
  await listen<[[number, FileResult][], RunStatus, number[]]>("batch", ({ payload: [updates, run, active] }) => {
    const results = updates.length ? new Map(state.results) : state.results;
    updates.forEach(([id, r]) => results.set(id, r));
    const finished = state.run.running && !run.running;
    set({ results, run, active: new Set(active) });
    if (finished) {
      void refresh();
      toast(
        run.cancelled
          ? "Processing cancelled"
          : `Finished: ${run.done} processed, ${run.failed} failed, ${run.skipped} skipped`,
      );
    }
  });
  await listen<[number, number]>("import-progress", (e) => state.importing && set({ importing: e.payload }));
  await listen<[number, number]>("export-progress", (e) => state.exporting && set({ exporting: e.payload }));
  await listen<string[]>("open-paths", (e) => void addPaths(e.payload, true));
  await getCurrentWebview().onDragDropEvent(({ payload }) => {
    if (payload.type === "enter") set({ dragging: true });
    if (payload.type === "leave") set({ dragging: false });
    if (payload.type === "drop") {
      set({ dragging: false });
      void addPaths(payload.paths);
    }
  });
  await refresh();
  const launch = await invoke<string[]>("take_launch_paths");
  if (launch.length) await addPaths(launch, true);
}
