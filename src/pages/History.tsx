import { invoke } from "@tauri-apps/api/core";
import { FileArchive, Trash2 } from "lucide-react";
import { guard, refresh, useStore } from "../lib/store";
import { bytes, savings } from "../lib/utils";
import { Button, Card } from "../components/ui";
import { ConfirmButton, PageHeader } from "../components/common";

export function History() {
  const { history } = useStore();
  return (
    <>
      <PageHeader title="Export History" subtitle="Clearing the list does not delete any ZIP file.">
        <ConfirmButton disabled={!history.length} onConfirm={() => void guard(invoke("clear_history")).then(refresh)}>
          <Trash2 /> Clear history
        </ConfirmButton>
      </PageHeader>
      {!history.length && <Card className="text-center text-muted-foreground">No exports yet.</Card>}
      {history.map((r) => (
        <Card key={r.createdAt} className="flex items-center gap-4 p-4">
          <FileArchive className="size-8 shrink-0 text-primary" />
          <div className="min-w-0 flex-1">
            <p className="truncate font-medium" title={r.zipPath}>{r.zipPath}</p>
            <p className="text-xs text-muted-foreground">
              {new Date(r.createdAt).toLocaleString()} · {r.files} images · {bytes(r.originalSize)} → {bytes(r.outputSize)} ({savings(r.originalSize, r.outputSize)}) · ZIP {bytes(r.zipSize)}
              {r.collisions > 0 && ` · ${r.collisions} repeated names`}
            </p>
          </div>
          {r.reportPath && <Button size="sm" variant="ghost" onClick={() => void guard(invoke("reveal", { path: r.reportPath }))}>Report</Button>}
          <Button size="sm" variant="outline" onClick={() => void guard(invoke("reveal", { path: r.zipPath }))}>Show in folder</Button>
        </Card>
      ))}
    </>
  );
}
