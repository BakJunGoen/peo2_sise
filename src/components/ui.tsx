// 공용 UI 조각 (Tailwind)
import type { ReactNode } from "react";
import { gradeColor } from "../lib/format";

export function Card({ title, right, children, className = "" }: { title?: ReactNode; right?: ReactNode; children: ReactNode; className?: string }) {
  return (
    <section className={`rounded-lg border border-ink-700 bg-ink-900/90 ${className}`}>
      {(title || right) && (
        <header className="flex items-center justify-between border-b border-ink-700 px-3 py-2 text-sm font-semibold text-gray-200">
          <div>{title}</div>
          <div className="text-xs font-normal text-gray-400">{right}</div>
        </header>
      )}
      <div className="p-3">{children}</div>
    </section>
  );
}

export function GradeBadge({ grade, score }: { grade: string; score?: number }) {
  return (
    <span className={`inline-flex items-center gap-1 rounded border px-2 py-0.5 text-sm font-bold ${gradeColor(grade)}`}>
      {grade}
      {score !== undefined && <span className="num text-xs font-medium opacity-80">({score})</span>}
    </span>
  );
}

export function Pill({ children, tone = "gray" }: { children: ReactNode; tone?: "gray" | "green" | "red" | "yellow" | "blue" | "gold" }) {
  const tones: Record<string, string> = {
    gray: "bg-ink-700 text-gray-300",
    green: "bg-emerald-900/60 text-emerald-300",
    red: "bg-rose-900/60 text-rose-300",
    yellow: "bg-amber-900/60 text-amber-300",
    blue: "bg-sky-900/60 text-sky-300",
    gold: "bg-gold-500/20 text-gold-400",
  };
  return <span className={`inline-flex items-center rounded px-1.5 py-0.5 text-[11px] ${tones[tone]}`}>{children}</span>;
}

export function Button({
  children,
  onClick,
  disabled,
  variant = "default",
  title,
  className = "",
}: {
  children: ReactNode;
  onClick?: () => void;
  disabled?: boolean;
  variant?: "default" | "primary" | "ghost" | "danger";
  title?: string;
  className?: string;
}) {
  const v: Record<string, string> = {
    default: "border border-ink-600 bg-ink-800 hover:bg-ink-700 text-gray-200",
    primary: "border border-gold-500/70 bg-gold-500/20 hover:bg-gold-500/30 text-gold-400",
    ghost: "text-gray-400 hover:text-gray-100 hover:bg-ink-800",
    danger: "border border-rose-700 bg-rose-900/40 hover:bg-rose-900/60 text-rose-200",
  };
  return (
    <button
      type="button"
      title={title}
      disabled={disabled}
      onClick={onClick}
      className={`whitespace-nowrap rounded px-2.5 py-1 text-xs transition disabled:cursor-not-allowed disabled:opacity-40 ${v[variant]} ${className}`}
    >
      {children}
    </button>
  );
}

export function Spinner({ label }: { label?: string }) {
  return (
    <span className="inline-flex items-center gap-2 text-xs text-gray-400">
      <span className="h-3 w-3 animate-spin rounded-full border-2 border-gray-500 border-t-transparent" />
      {label}
    </span>
  );
}

export function Empty({ children }: { children: ReactNode }) {
  return <div className="py-6 text-center text-sm text-gray-500">{children}</div>;
}

export function Tabs<T extends string>({ value, onChange, items }: { value: T; onChange: (v: T) => void; items: { key: T; label: ReactNode }[] }) {
  return (
    <div className="flex flex-wrap gap-1 border-b border-ink-700">
      {items.map((it) => (
        <button
          key={it.key}
          type="button"
          onClick={() => onChange(it.key)}
          className={`-mb-px whitespace-nowrap border-b-2 px-3 py-1.5 text-xs ${value === it.key ? "border-gold-500 text-gold-400" : "border-transparent text-gray-400 hover:text-gray-200"}`}
        >
          {it.label}
        </button>
      ))}
    </div>
  );
}
