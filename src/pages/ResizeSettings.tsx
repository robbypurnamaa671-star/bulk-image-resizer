import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { AlertTriangle, Play } from "lucide-react";
import type { OutputFormat, ResizeMode } from "../lib/types";
import { set, startProcessing, updateOptions, useStore } from "../lib/store";
import { cn } from "../lib/utils";
import { Button, Card, Input, Label, Select, SliderField, Toggle } from "../components/ui";
import { PageHeader } from "../components/common";

const modes: [ResizeMode, string, string][] = [
  ["fit", "Fit inside", "Scale to fit the box. Aspect ratio kept."],
  ["exact", "Exact dimensions", "Exact canvas size, padded. No distortion."],
  ["fill", "Fill and crop", "Fill the box and crop from the center."],
  ["percent", "Percentage", "Scale relative to the original."],
  ["stretch", "Stretch", "Force both sides. Distorts the image."],
  ["original", "Keep size", "Only optimize or convert."],
];
const presets: [number, number][] = [[1920, 1080], [1600, 1200], [1200, 900], [1080, 1080], [1000, 1000], [800, 600]];
const dim = (v: string) => (v === "" ? null : Math.min(30000, Math.max(1, Math.round(Number(v)))));

export function ResizeSettings() {
  const s = useStore();
  const o = s.settings.options;
  const sized = o.mode !== "percent" && o.mode !== "original";
  const sample = s.items.find((i) => s.selected.has(i.id) && i.width) ?? s.items.find((i) => i.width);
  const [sw, sh] = sample ? [sample.width, sample.height] : [4000, 3000];
  const [preview, setPreview] = useState<{ size?: [number, number]; error?: string }>({});
  useEffect(() => {
    let alive = true;
    invoke<[number, number]>("preview_size", { width: sw, height: sh, options: o })
      .then((size) => alive && setPreview({ size }))
      .catch((e) => alive && setPreview({ error: String(e) }));
    return () => {
      alive = false;
    };
  }, [o, sw, sh]);
  const isPreset = presets.some(([w, h]) => o.width === w && o.height === h);

  return (
    <>
      <PageHeader title="Resize Settings" subtitle="Saved automatically and used for the next run.">
        <Button disabled={!s.items.length || s.run.running || !!preview.error} onClick={() => void startProcessing("remaining")}>
          <Play /> Process {s.items.length || ""} images
        </Button>
      </PageHeader>
      <div className="grid grid-cols-2 items-start gap-4">
        <div className="space-y-4">
          <Card>
            <h2 className="mb-3 font-semibold">Resize mode</h2>
            <div className="grid grid-cols-2 gap-2">
              {modes.map(([mode, title, text]) => (
                <button
                  key={mode}
                  aria-pressed={o.mode === mode}
                  onClick={() => updateOptions({ mode })}
                  className={cn("cursor-pointer rounded-lg border border-border p-3 text-left hover:bg-muted", o.mode === mode && "border-primary bg-primary/8 ring-1 ring-primary")}
                >
                  <p className="font-medium">{title}</p>
                  <p className="text-xs text-muted-foreground">{text}</p>
                </button>
              ))}
            </div>
            {o.mode === "stretch" && (
              <p className="mt-3 flex gap-2 text-sm text-warning"><AlertTriangle className="size-4 shrink-0" /> Stretch changes proportions, so images will look distorted.</p>
            )}
          </Card>
          <Card>
            <h2 className="mb-3 font-semibold">Dimensions</h2>
            {sized && (
              <>
                <div className="mb-3 flex flex-wrap gap-2">
                  {presets.map(([w, h]) => (
                    <Button key={`${w}x${h}`} size="sm" variant={o.width === w && o.height === h ? "default" : "outline"} onClick={() => updateOptions({ width: w, height: h })}>
                      {w}×{h}
                    </Button>
                  ))}
                  <Button size="sm" variant={isPreset ? "outline" : "default"} onClick={() => document.getElementById("width")?.focus()}>Custom</Button>
                </div>
                <div className="grid grid-cols-2 gap-3">
                  <div><Label htmlFor="width">Width (px)</Label><Input id="width" type="number" min={1} placeholder="Auto" value={o.width ?? ""} onChange={(e) => updateOptions({ width: dim(e.target.value) })} /></div>
                  <div><Label htmlFor="height">Height (px)</Label><Input id="height" type="number" min={1} placeholder="Auto" value={o.height ?? ""} onChange={(e) => updateOptions({ height: dim(e.target.value) })} /></div>
                </div>
                {o.mode === "fit" && <p className="mt-1 text-xs text-muted-foreground">Leave one side empty to size by the other.</p>}
              </>
            )}
            {o.mode === "percent" && <SliderField label="Scale" suffix="%" min={1} max={400} value={Math.round(o.percent)} onChange={(percent) => updateOptions({ percent })} />}
            {o.mode !== "original" && (
              <Toggle label="Maintain aspect ratio" checked={o.mode !== "stretch"} disabled={o.mode === "percent"} onChange={(keep) => updateOptions({ mode: keep ? "fit" : "stretch" })} />
            )}
            {(o.mode === "fit" || o.mode === "exact" || o.mode === "fill") && (
              <Toggle label="Allow enlarging small images" hint="Off keeps small images at their native resolution." checked={o.allowUpscale} onChange={(allowUpscale) => updateOptions({ allowUpscale })} />
            )}
            {o.mode === "exact" && <Toggle label="Transparent padding" hint="Where the output format supports it." checked={o.transparentPadding} onChange={(transparentPadding) => updateOptions({ transparentPadding })} />}
            <p className="mt-3 rounded-md bg-muted px-3 py-2 text-sm">
              {preview.error ? <span className="text-danger">{preview.error}</span> : preview.size && (
                <>{sample ? sample.name : "Example"}: {sw} × {sh} → <strong>{preview.size[0]} × {preview.size[1]}</strong></>
              )}
            </p>
            <p className="mt-2 text-xs text-muted-foreground">Resampling uses a Lanczos3 filter.</p>
          </Card>
        </div>
        <div className="space-y-4">
          <Card>
            <h2 className="mb-3 font-semibold">Output and quality</h2>
            <div className="mb-2 flex items-center justify-between">
              <span className="text-sm font-medium">Output format</span>
              <Select<OutputFormat> label="Output format" value={o.format} onChange={(format) => updateOptions({ format })} options={[["same", "Same as original"], ["jpeg", "JPEG"], ["png", "PNG"], ["webp", "WEBP"]]} />
            </div>
            {o.format !== "same" && <p className="mb-2 text-xs text-warning">Converting changes the file extension. The rest of each file name is kept.</p>}
            <SliderField label="JPEG quality" min={1} max={100} value={o.jpegQuality} onChange={(jpegQuality) => updateOptions({ jpegQuality })} />
            <SliderField label="WEBP quality" min={1} max={100} value={o.webpQuality} onChange={(webpQuality) => updateOptions({ webpQuality })} />
            <Toggle label="Lossless WEBP" hint="Lossless WEBP sources always stay lossless." checked={o.webpLossless} onChange={(webpLossless) => updateOptions({ webpLossless })} />
            <SliderField label="PNG optimization level" min={0} max={6} value={o.pngLevel} onChange={(pngLevel) => updateOptions({ pngLevel })} />
            <p className="text-xs text-muted-foreground">PNG optimization is lossless; higher levels are slower.</p>
          </Card>
          <Card>
            <h2 className="mb-2 font-semibold">Data integrity</h2>
            <Toggle label="Keep EXIF metadata" hint="JPEG, PNG and WEBP. Includes camera and GPS data. Orientation is always applied." checked={o.preserveMetadata} onChange={(preserveMetadata) => updateOptions({ preserveMetadata })} />
            <Toggle label="Keep color profile (ICC)" checked={o.preserveIcc} onChange={(preserveIcc) => updateOptions({ preserveIcc })} />
            <Toggle label="Don't recompress unchanged images" hint="Copies the file when size and format would not change. Turn off to apply a lower quality." checked={o.copyUnchanged} onChange={(copyUnchanged) => updateOptions({ copyUnchanged })} />
            <div className="flex items-center justify-between py-2">
              <Label htmlFor="bg">Background color</Label>
              <input id="bg" type="color" value={o.background} onChange={(e) => updateOptions({ background: e.target.value })} className="h-8 w-14 cursor-pointer rounded border border-border bg-card" />
            </div>
            <p className="text-xs text-muted-foreground">Used for padding and when transparency is flattened into JPEG.</p>
            <Button variant="ghost" size="sm" className="mt-2" onClick={() => set({ page: "library" })}>Back to library</Button>
          </Card>
        </div>
      </div>
    </>
  );
}
