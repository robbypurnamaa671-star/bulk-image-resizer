import { open } from "@tauri-apps/plugin-dialog";
import type { Settings } from "../lib/types";
import { updateSettings, useStore } from "../lib/store";
import { Button, Card, Input, Select, SliderField, Toggle } from "../components/ui";
import { PageHeader } from "../components/common";

export function SettingsPage() {
  const s = useStore();
  const cfg = s.settings;
  const auto = Math.min(8, Math.max(1, s.cpuCount - 1));
  return (
    <>
      <PageHeader title="Settings" />
      <div className="grid grid-cols-2 items-start gap-4">
        <Card>
          <h2 className="mb-2 font-semibold">Performance</h2>
          <SliderField label={cfg.concurrency ? "Parallel images" : `Parallel images (auto: ${auto})`} min={0} max={32} value={cfg.concurrency} onChange={(concurrency) => updateSettings({ concurrency })} />
          <p className="text-xs text-muted-foreground">0 picks a value from your {s.cpuCount} CPU threads.</p>
          <SliderField label="Memory budget (MB)" min={256} max={16384} value={cfg.memoryBudgetMb} onChange={(memoryBudgetMb) => updateSettings({ memoryBudgetMb })} />
          <p className="text-xs text-muted-foreground">Large images wait until there is room, so big batches don't exhaust RAM.</p>
          <SliderField label="Automatic retries" min={0} max={5} value={cfg.retries} onChange={(retries) => updateSettings({ retries })} />
          <p className="text-xs text-muted-foreground">For read or write errors. Corrupted files are skipped at once.</p>
        </Card>
        <div className="space-y-4">
          <Card>
            <h2 className="mb-2 font-semibold">Appearance</h2>
            <div className="flex items-center justify-between">
              <span className="text-sm font-medium">Theme</span>
              <Select<Settings["theme"]> label="Theme" value={cfg.theme} onChange={(theme) => updateSettings({ theme })} options={[["system", "Match Windows"], ["light", "Light"], ["dark", "Dark"]]} />
            </div>
          </Card>
          <Card>
            <h2 className="mb-2 font-semibold">Import and export</h2>
            <div className="flex gap-2">
              <Input readOnly aria-label="Output folder" value={cfg.outputDir ?? s.defaultOutputDir} />
              <Button
                variant="outline"
                onClick={async () => {
                  const dir = await open({ directory: true, title: "Choose the output folder" });
                  if (typeof dir === "string") updateSettings({ outputDir: dir });
                }}
              >
                Browse
              </Button>
              {cfg.outputDir && <Button variant="ghost" onClick={() => updateSettings({ outputDir: null })}>Reset</Button>}
            </div>
            <Toggle label="Include subfolders when adding folders" checked={cfg.recursive} onChange={(recursive) => updateSettings({ recursive })} />
            <Toggle label="Keep folder structure in ZIP" checked={cfg.preserveStructure} onChange={(preserveStructure) => updateSettings({ preserveStructure })} />
            <Toggle label="Save CSV report with exports" checked={cfg.csvReport} onChange={(csvReport) => updateSettings({ csvReport })} />
            <Toggle label="Verify ZIP after export" hint="Re-reads every file and checks its checksum." checked={cfg.verifyZip} onChange={(verifyZip) => updateSettings({ verifyZip })} />
          </Card>
        </div>
      </div>
    </>
  );
}
