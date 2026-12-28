import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { FolderOpen } from "lucide-react";
import { exportZip, updateSettings, useStore } from "../lib/store";
import { bytes, savings } from "../lib/utils";
import { Button, Input, Label, Modal, Progress, Toggle } from "./ui";

const stamp = () => {
  const d = new Date();
  const p = (n: number) => String(n).padStart(2, "0");
  return `resized-images-${d.getFullYear()}${p(d.getMonth() + 1)}${p(d.getDate())}-${p(d.getHours())}${p(d.getMinutes())}`;
};

/** `ids === null` exports every processed image. */
export function ExportDialog({ open: isOpen, ids, onClose }: { open: boolean; ids: number[] | null; onClose: () => void }) {
  const s = useStore();
  const [name, setName] = useState("");
  useEffect(() => {
    if (isOpen) setName(stamp());
  }, [isOpen]);
  if (!isOpen) return null;

  const wanted = ids ? new Set(ids) : null;
  let count = 0, before = 0, after = 0, stale = 0, missing = 0;
  for (const item of s.items) {
    if (wanted && !wanted.has(item.id)) continue;
    const r = s.results.get(item.id);
    if (r?.status !== "done") {
      missing++;
      continue;
    }
    count++;
    before += item.size;
    after += r.outSize;
    if (r.signature !== s.signature) stale++;
  }
  const busy = !!s.exporting;

  return (
    <Modal open title="Export as ZIP" onClose={() => !busy && onClose()}>
      <div className="space-y-3">
        <p className="text-sm text-muted-foreground">
          {count} image{count === 1 ? "" : "s"} · {bytes(before)} → {bytes(after)} ({savings(before, after)})
        </p>
        {missing > 0 && <p className="text-sm text-warning">{missing} image(s) have not been processed successfully and will be left out.</p>}
        {stale > 0 && <p className="text-sm text-warning">{stale} image(s) were processed with different settings. Process them again to apply the current ones.</p>}
        <div className="space-y-1">
          <Label htmlFor="zipname">File name</Label>
          <Input id="zipname" value={name} onChange={(e) => setName(e.target.value)} />
        </div>
        <div className="space-y-1">
          <Label>Output folder</Label>
          <div className="flex gap-2">
            <Input readOnly value={s.settings.outputDir ?? s.defaultOutputDir} />
            <Button
              variant="outline"
              onClick={async () => {
                const dir = await open({ directory: true, title: "Choose the output folder" });
                if (typeof dir === "string") updateSettings({ outputDir: dir });
              }}
            >
              <FolderOpen /> Browse
            </Button>
          </div>
        </div>
        <div>
          <Toggle label="Keep folder structure" hint="Recreates the folders you imported inside the ZIP." checked={s.settings.preserveStructure} onChange={(preserveStructure) => updateSettings({ preserveStructure })} />
          <Toggle label="Save a CSV report next to the ZIP" checked={s.settings.csvReport} onChange={(csvReport) => updateSettings({ csvReport })} />
        </div>
        {busy && s.exporting![1] > 0 && <Progress value={(100 * s.exporting![0]) / s.exporting![1]} />}
        <div className="flex justify-end gap-2 pt-1">
          <Button variant="ghost" onClick={onClose} disabled={busy}>Cancel</Button>
          <Button
            disabled={busy || count === 0}
            onClick={async () => {
              const ok = await exportZip({
                ids,
                directory: s.settings.outputDir,
                fileName: name,
                preserveStructure: s.settings.preserveStructure,
                csvReport: s.settings.csvReport,
              });
              if (ok) onClose();
            }}
          >
            {busy ? "Exporting…" : "Export ZIP"}
          </Button>
        </div>
      </div>
    </Modal>
  );
}
