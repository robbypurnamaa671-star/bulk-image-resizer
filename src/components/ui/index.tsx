import * as React from "react";
import * as CheckboxPrimitive from "@radix-ui/react-checkbox";
import * as LabelPrimitive from "@radix-ui/react-label";
import * as SelectPrimitive from "@radix-ui/react-select";
import * as SliderPrimitive from "@radix-ui/react-slider";
import * as SwitchPrimitive from "@radix-ui/react-switch";
import * as DialogPrimitive from "@radix-ui/react-dialog";
import { Check, ChevronDown, Minus, X } from "lucide-react";
import { cn } from "../../lib/utils";

export { Button } from "./button";

export function Card({ className, ...props }: React.HTMLAttributes<HTMLDivElement>) {
  return <div className={cn("rounded-xl border border-border bg-card p-5 shadow-xs", className)} {...props} />;
}

export function Input({ className, ...props }: React.InputHTMLAttributes<HTMLInputElement>) {
  return (
    <input
      className={cn(
        "h-9 w-full rounded-md border border-border bg-card px-3 text-sm focus-visible:outline-2 focus-visible:outline-primary disabled:opacity-45",
        className,
      )}
      {...props}
    />
  );
}

export function Label({ className, ...props }: React.ComponentProps<typeof LabelPrimitive.Root>) {
  return <LabelPrimitive.Root className={cn("text-sm font-medium", className)} {...props} />;
}

export function Checkbox(props: React.ComponentProps<typeof CheckboxPrimitive.Root>) {
  return (
    <CheckboxPrimitive.Root
      {...props}
      className="flex size-4 shrink-0 cursor-pointer items-center justify-center rounded border border-muted-foreground/50 data-[state=checked]:border-primary data-[state=checked]:bg-primary data-[state=checked]:text-primary-foreground data-[state=indeterminate]:border-primary data-[state=indeterminate]:text-primary"
    >
      <CheckboxPrimitive.Indicator>
        {props.checked === "indeterminate" ? <Minus className="size-3" /> : <Check className="size-3" />}
      </CheckboxPrimitive.Indicator>
    </CheckboxPrimitive.Root>
  );
}

/** A labelled on/off row. */
export function Toggle(props: {
  label: string;
  hint?: string;
  checked: boolean;
  disabled?: boolean;
  onChange: (v: boolean) => void;
}) {
  const id = React.useId();
  return (
    <div className="flex items-start justify-between gap-4 py-2">
      <div>
        <Label htmlFor={id}>{props.label}</Label>
        {props.hint && <p className="mt-0.5 text-xs text-muted-foreground">{props.hint}</p>}
      </div>
      <SwitchPrimitive.Root
        id={id}
        checked={props.checked}
        disabled={props.disabled}
        onCheckedChange={props.onChange}
        className="relative h-5 w-9 shrink-0 cursor-pointer rounded-full bg-muted-foreground/30 transition-colors data-[state=checked]:bg-primary disabled:opacity-45"
      >
        <SwitchPrimitive.Thumb className="block size-4 translate-x-0.5 rounded-full bg-white shadow transition-transform data-[state=checked]:translate-x-[18px]" />
      </SwitchPrimitive.Root>
    </div>
  );
}

export function SliderField(props: {
  label: string;
  value: number;
  min: number;
  max: number;
  suffix?: string;
  onChange: (v: number) => void;
}) {
  const clamp = (v: number) => Math.min(props.max, Math.max(props.min, Math.round(v)));
  return (
    <div className="py-2">
      <div className="mb-2 flex items-center justify-between">
        <span className="text-sm font-medium">{props.label}</span>
        <div className="flex items-center gap-1">
          <Input
            type="number"
            aria-label={props.label}
            className="h-7 w-20 text-right"
            min={props.min}
            max={props.max}
            value={props.value}
            onChange={(e) => e.target.value && props.onChange(clamp(Number(e.target.value)))}
          />
          <span className="w-3 text-xs text-muted-foreground">{props.suffix}</span>
        </div>
      </div>
      <SliderPrimitive.Root
        className="relative flex h-5 touch-none items-center"
        value={[props.value]}
        min={props.min}
        max={props.max}
        step={1}
        onValueChange={([v]) => props.onChange(v)}
      >
        <SliderPrimitive.Track className="relative h-1.5 grow rounded-full bg-muted">
          <SliderPrimitive.Range className="absolute h-full rounded-full bg-primary" />
        </SliderPrimitive.Track>
        <SliderPrimitive.Thumb
          aria-label={props.label}
          className="block size-4 cursor-pointer rounded-full border-2 border-primary bg-card shadow focus-visible:outline-2 focus-visible:outline-primary"
        />
      </SliderPrimitive.Root>
    </div>
  );
}

export function Select<T extends string>(props: {
  value: T;
  onChange: (v: T) => void;
  options: [T, string][];
  label: string;
  className?: string;
}) {
  return (
    <SelectPrimitive.Root value={props.value} onValueChange={(v) => props.onChange(v as T)}>
      <SelectPrimitive.Trigger
        aria-label={props.label}
        className={cn("flex h-9 min-w-40 cursor-pointer items-center justify-between gap-2 rounded-md border border-border bg-card px-3 text-sm", props.className)}
      >
        <SelectPrimitive.Value />
        <ChevronDown className="size-4 text-muted-foreground" />
      </SelectPrimitive.Trigger>
      <SelectPrimitive.Portal>
        <SelectPrimitive.Content position="popper" sideOffset={4} className="z-50 min-w-(--radix-select-trigger-width) rounded-md border border-border bg-card p-1 text-foreground shadow-lg">
          <SelectPrimitive.Viewport>
            {props.options.map(([value, text]) => (
              <SelectPrimitive.Item key={value} value={value} className="flex cursor-pointer items-center justify-between gap-4 rounded px-2 py-1.5 text-sm outline-none data-[highlighted]:bg-muted">
                <SelectPrimitive.ItemText>{text}</SelectPrimitive.ItemText>
                <SelectPrimitive.ItemIndicator><Check className="size-3.5" /></SelectPrimitive.ItemIndicator>
              </SelectPrimitive.Item>
            ))}
          </SelectPrimitive.Viewport>
        </SelectPrimitive.Content>
      </SelectPrimitive.Portal>
    </SelectPrimitive.Root>
  );
}

export function Modal(props: { open: boolean; title: string; onClose: () => void; children: React.ReactNode }) {
  return (
    <DialogPrimitive.Root open={props.open} onOpenChange={(o) => !o && props.onClose()}>
      <DialogPrimitive.Portal>
        <DialogPrimitive.Overlay className="fixed inset-0 z-40 bg-black/45" />
        <DialogPrimitive.Content aria-describedby={undefined} className="fixed top-1/2 left-1/2 z-40 w-[500px] -translate-x-1/2 -translate-y-1/2 rounded-xl border border-border bg-card p-6 text-foreground shadow-2xl">
          <div className="mb-4 flex items-center justify-between">
            <DialogPrimitive.Title className="text-lg font-semibold">{props.title}</DialogPrimitive.Title>
            <DialogPrimitive.Close aria-label="Close" className="cursor-pointer rounded p-1 hover:bg-muted"><X className="size-4" /></DialogPrimitive.Close>
          </div>
          {props.children}
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}

const tones = {
  neutral: "bg-muted text-muted-foreground",
  primary: "bg-primary/12 text-primary",
  success: "bg-success/12 text-success",
  warning: "bg-warning/14 text-warning",
  danger: "bg-danger/12 text-danger",
};
export function Badge({ tone = "neutral", children, title }: { tone?: keyof typeof tones; children: React.ReactNode; title?: string }) {
  return <span title={title} className={cn("inline-flex items-center rounded-full px-2 py-0.5 text-xs font-medium whitespace-nowrap", tones[tone])}>{children}</span>;
}

export function Progress({ value, className }: { value: number; className?: string }) {
  return (
    <div role="progressbar" aria-valuenow={Math.round(value)} aria-valuemin={0} aria-valuemax={100} className={cn("h-2 overflow-hidden rounded-full bg-muted", className)}>
      <div className="h-full rounded-full bg-primary transition-[width] duration-150" style={{ width: `${value}%` }} />
    </div>
  );
}
