import type { SVGProps } from "react";
import { cn } from "./ui/cn";

export type IconSize = "sm" | "md" | "lg";

interface IconProps extends Omit<SVGProps<SVGSVGElement>, "children"> {
  size?: IconSize;
}

const SIZE_CLASS: Record<IconSize, string> = {
  sm: "w-[13px] h-[13px]",
  md: "w-[15px] h-[15px]",
  lg: "w-[17px] h-[17px]",
};

function baseProps(size: IconSize = "md", className?: string) {
  return {
    viewBox: "0 0 16 16",
    fill: "none",
    stroke: "currentColor",
    strokeWidth: 1.45,
    strokeLinecap: "round" as const,
    strokeLinejoin: "round" as const,
    className: cn("shrink-0 inline-block align-middle", SIZE_CLASS[size], className),
  };
}

function lucideProps(size: IconSize = "md", className?: string) {
  return {
    viewBox: "0 0 24 24",
    fill: "none",
    stroke: "currentColor",
    strokeWidth: 2.1,
    strokeLinecap: "round" as const,
    strokeLinejoin: "round" as const,
    className: cn("shrink-0 inline-block align-middle", SIZE_CLASS[size], className),
  };
}

export function InboxIcon({ size, className, ...rest }: IconProps) {
  return (
    <svg aria-hidden="true" {...baseProps(size, className)} {...rest}>
      <path d="M2.5 9.5V4.2A1.7 1.7 0 0 1 4.2 2.5h7.6a1.7 1.7 0 0 1 1.7 1.7v5.3m-11 0v2.3a1.7 1.7 0 0 0 1.7 1.7h7.6a1.7 1.7 0 0 0 1.7-1.7V9.5m-11 0h3.3l1 1.7h2.4l1-1.7h3.3" />
    </svg>
  );
}

export function LayersIcon({ size, className, ...rest }: IconProps) {
  return (
    <svg aria-hidden="true" {...baseProps(size, className)} {...rest}>
      <path d="M8 2.3 14 5.5 8 8.7 2 5.5 8 2.3Z" />
      <path d="m2 8.4 6 3.2 6-3.2M2 11.2l6 3.2 6-3.2" />
    </svg>
  );
}

export function ClockIcon({ size, className, ...rest }: IconProps) {
  return (
    <svg aria-hidden="true" {...baseProps(size, className)} {...rest}>
      <circle cx="8" cy="8" r="5.8" />
      <path d="M8 4.7V8l2.2 1.4" />
    </svg>
  );
}

/** 标准 6 齿齿轮设置图标（Lucide Settings 路径，绝不与太阳混淆）。 */
export function SettingsIcon({ size, className, ...rest }: IconProps) {
  return (
    <svg aria-hidden="true" data-icon="settings-gear" {...lucideProps(size, className)} {...rest}>
      <path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z" />
      <circle cx="12" cy="12" r="3" />
    </svg>
  );
}

export function PanelLeftCloseIcon({ size, className, ...rest }: IconProps) {
  return (
    <svg aria-hidden="true" {...baseProps(size, className)} {...rest}>
      <rect x="2" y="2.5" width="12" height="11" rx="1.8" />
      <path d="M6 2.5v11" />
      <path d="M11 6.2 9.2 8 11 9.8" />
    </svg>
  );
}

export function PanelLeftOpenIcon({ size, className, ...rest }: IconProps) {
  return (
    <svg aria-hidden="true" {...baseProps(size, className)} {...rest}>
      <rect x="2" y="2.5" width="12" height="11" rx="1.8" />
      <path d="M6 2.5v11" />
      <path d="m9.4 6.2 1.8 1.8-1.8 1.8" />
    </svg>
  );
}

export function FolderPlusIcon({ size = "sm", className, ...rest }: IconProps) {
  return (
    <svg aria-hidden="true" {...baseProps(size, className)} {...rest}>
      <path d="M2.2 4.3a1.3 1.3 0 0 1 1.3-1.3h2.9l1.3 1.5h4.8a1.3 1.3 0 0 1 1.3 1.3v5.9a1.3 1.3 0 0 1-1.3 1.3h-9a1.3 1.3 0 0 1-1.3-1.3V4.3Z" />
      <path d="M8 7v3.6M6.2 8.8h3.6" />
    </svg>
  );
}

export function RefreshIcon({ size, className, ...rest }: IconProps) {
  return (
    <svg aria-hidden="true" {...baseProps(size, className)} {...rest}>
      <path d="M13.2 7.2A5.3 5.3 0 1 0 12 11.5" />
      <path d="M13.4 3.8v3.5H9.9" />
    </svg>
  );
}

export function PlusIcon({ size = "sm", className, ...rest }: IconProps) {
  return (
    <svg aria-hidden="true" {...baseProps(size, className)} strokeWidth={1.7} {...rest}>
      <path d="M8 3v10M3 8h10" />
    </svg>
  );
}

export function FileCodeIcon({ size, className, ...rest }: IconProps) {
  return (
    <svg aria-hidden="true" {...baseProps(size, className)} {...rest}>
      <path d="M4.2 2.2h5.2l3.1 3.1v8.5a1 1 0 0 1-1 1H4.2a1 1 0 0 1-1-1V3.2a1 1 0 0 1 1-1Z" />
      <path d="M9.2 2.4v3h3" />
      <path d="M5.5 9.2h5M5.5 11.7h3.2" />
    </svg>
  );
}

export function SlidersIcon({ size = "sm", className, ...rest }: IconProps) {
  return (
    <svg aria-hidden="true" {...baseProps(size, className)} {...rest}>
      <path d="M2.5 4.5h11M2.5 8h11M2.5 11.5h11" />
      <circle cx="5.5" cy="4.5" r="1.4" className="fill-insp" />
      <circle cx="10.5" cy="8" r="1.4" className="fill-insp" />
      <circle cx="7" cy="11.5" r="1.4" className="fill-insp" />
    </svg>
  );
}

export function GridIcon({ size = "sm", className, ...rest }: IconProps) {
  return (
    <svg aria-hidden="true" {...baseProps(size, className)} {...rest}>
      <rect x="2.5" y="2.5" width="4.5" height="4.5" rx="1" />
      <rect x="9" y="2.5" width="4.5" height="4.5" rx="1" />
      <rect x="2.5" y="9" width="4.5" height="4.5" rx="1" />
      <rect x="9" y="9" width="4.5" height="4.5" rx="1" />
    </svg>
  );
}

export function ChevronDownIcon({ size = "sm", className, ...rest }: IconProps) {
  return (
    <svg aria-hidden="true" {...baseProps(size, className)} strokeWidth={1.65} {...rest}>
      <path d="m4.2 6.2 3.8 3.8 3.8-3.8" />
    </svg>
  );
}

export function ChevronRightIcon({ size = "sm", className, ...rest }: IconProps) {
  return (
    <svg aria-hidden="true" {...baseProps(size, className)} strokeWidth={1.6} {...rest}>
      <path d="m6.2 4.2 3.8 3.8-3.8 3.8" />
    </svg>
  );
}

export function SearchIcon({ size = "sm", className, ...rest }: IconProps) {
  return (
    <svg aria-hidden="true" {...baseProps(size, className)} strokeWidth={1.55} {...rest}>
      <circle cx="7.2" cy="7.2" r="4.4" />
      <path d="m10.5 10.5 3 3" />
    </svg>
  );
}

export function CopyIcon({ size = "sm", className, ...rest }: IconProps) {
  return (
    <svg aria-hidden="true" {...baseProps(size, className)} {...rest}>
      <rect x="5.5" y="5.5" width="8" height="8" rx="1.4" />
      <path d="M10.5 5.5V3.9a1.4 1.4 0 0 0-1.4-1.4H3.9a1.4 1.4 0 0 0-1.4 1.4v5.2a1.4 1.4 0 0 0 1.4 1.4h1.6" />
    </svg>
  );
}

export function SunIcon({ size = "sm", className, ...rest }: IconProps) {
  return (
    <svg aria-hidden="true" {...baseProps(size, className)} {...rest}>
      <circle cx="8" cy="8" r="2.8" />
      <path d="M8 2v1.3M8 12.7V14M2 8h1.3M12.7 8H14M3.8 3.8l.9.9M11.3 11.3l.9.9M12.2 3.8l-.9.9M4.7 11.3l-.9.9" />
    </svg>
  );
}

export function MoonIcon({ size = "sm", className, ...rest }: IconProps) {
  return (
    <svg aria-hidden="true" {...baseProps(size, className)} {...rest}>
      <path d="M13 9.7A5.3 5.3 0 0 1 6.3 3a5.5 5.5 0 1 0 6.7 6.7Z" />
    </svg>
  );
}

export function LockIcon({ size = "sm", className, ...rest }: IconProps) {
  return (
    <svg aria-hidden="true" {...baseProps(size, className)} strokeWidth={1.5} {...rest}>
      <rect x="3.5" y="7.2" width="9" height="6.3" rx="1.5" />
      <path d="M5.5 7.2V5.3a2.5 2.5 0 0 1 5 0v1.9" />
    </svg>
  );
}

export function ShieldIcon({ size = "sm", className, ...rest }: IconProps) {
  return (
    <svg aria-hidden="true" {...baseProps(size, className)} {...rest}>
      <path d="M8 2.2 13 4.2v3.6c0 3.1-2.1 5.2-5 6.2-2.9-1-5-3.1-5-6.2V4.2L8 2.2Z" />
    </svg>
  );
}

export function FolderIcon({ size, className, ...rest }: IconProps) {
  return (
    <svg aria-hidden="true" {...baseProps(size, className)} {...rest}>
      <path d="M2.2 4.3a1.3 1.3 0 0 1 1.3-1.3h3l1.3 1.5h4.7a1.3 1.3 0 0 1 1.3 1.3v6a1.3 1.3 0 0 1-1.3 1.3h-9a1.3 1.3 0 0 1-1.3-1.3V4.3Z" />
    </svg>
  );
}

export function MenuIcon({ size, className, ...rest }: IconProps) {
  return (
    <svg aria-hidden="true" {...baseProps(size, className)} strokeWidth={1.6} {...rest}>
      <path d="M2.5 4.5h11M2.5 8h11M2.5 11.5h11" />
    </svg>
  );
}

export function CloseIcon({ size = "sm", className, ...rest }: IconProps) {
  return (
    <svg aria-hidden="true" {...baseProps(size, className)} strokeWidth={1.6} {...rest}>
      <path d="m4 4 8 8M12 4l-8 8" />
    </svg>
  );
}

export function InfoIcon({ className, ...rest }: Omit<IconProps, "size">) {
  return (
    <svg
      width={14}
      height={14}
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.35}
      strokeLinecap="round"
      aria-hidden="true"
      className={cn("shrink-0 inline-block align-middle", className)}
      {...rest}
    >
      <circle cx="8" cy="8" r="6.2" />
      <path d="M8 7.3v3.5" />
      <circle cx="8" cy="5.1" r="0.65" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function AlertTriangleIcon({ size = "sm", className, ...rest }: IconProps) {
  return (
    <svg aria-hidden="true" {...baseProps(size, className)} {...rest}>
      <path d="M7.15 2.75a1 1 0 0 1 1.7 0l5.2 9.1A1 1 0 0 1 13.2 13.3H2.8a1 1 0 0 1-.85-1.45l5.2-9.1Z" />
      <path d="M8 6.2v3.1" />
      <circle cx="8" cy="11.2" r="0.65" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function AlertCircleIcon({ size = "sm", className, ...rest }: IconProps) {
  return (
    <svg aria-hidden="true" {...baseProps(size, className)} {...rest}>
      <circle cx="8" cy="8" r="6" />
      <path d="M8 5.2v3.4" />
      <circle cx="8" cy="11.2" r="0.65" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function CheckCircleIcon({ size = "sm", className, ...rest }: IconProps) {
  return (
    <svg aria-hidden="true" {...baseProps(size, className)} {...rest}>
      <circle cx="8" cy="8" r="6" />
      <path d="m5.6 8.2 1.6 1.6 3.3-3.5" />
    </svg>
  );
}

export function CheckIcon({ size = "sm", className, ...rest }: IconProps) {
  return (
    <svg aria-hidden="true" {...baseProps(size, className)} strokeWidth={1.8} {...rest}>
      <path d="m3.5 8.5 3 3 6-6.5" />
    </svg>
  );
}

export function AgentIcon({
  tool,
  size = "sm",
  className,
}: {
  tool: string;
  size?: IconSize;
  className?: string;
}) {
  if (tool === "claude-code") {
    return (
      <svg
        aria-hidden="true"
        {...baseProps(size, cn("stroke-tool-cc", className))}
        stroke={undefined}
      >
        <path d="M8 2.2v11.6M2.2 8h11.6M3.9 3.9l8.2 8.2M12.1 3.9l-8.2 8.2" />
      </svg>
    );
  }
  if (tool === "codex") {
    return (
      <svg aria-hidden="true" {...baseProps(size, className)} strokeWidth={1.25}>
        <circle cx="8" cy="8" r="5.5" />
        <path d="M8 2.5v11M3.2 5.3l9.6 5.4M12.8 5.3l-9.6 5.4" />
      </svg>
    );
  }
  if (tool === "antigravity") {
    return (
      <svg
        aria-hidden="true"
        {...baseProps(size, cn("stroke-tool-agy", className))}
        stroke={undefined}
      >
        <path d="M8 2.3 13 12.8 8 10.2 3 12.8 8 2.3Z" />
      </svg>
    );
  }
  return (
    <svg aria-hidden="true" {...baseProps(size, className)}>
      <rect x="3" y="3" width="10" height="10" rx="2.5" />
      <circle cx="8" cy="8" r="1.5" />
    </svg>
  );
}
