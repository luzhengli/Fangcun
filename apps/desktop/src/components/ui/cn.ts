import { type ClassValue, clsx } from "clsx";
import { extendTailwindMerge } from "tailwind-merge";

const twMerge = extendTailwindMerge({
  extend: {
    classGroups: {
      shadow: [
        "shadow-1",
        "shadow-dock",
        "shadow-pop",
        "shadow-tip",
        "shadow-switch",
        "shadow-card",
        "shadow-sticky",
      ],
      duration: ["duration-press", "duration-micro", "duration-ui", "duration-layout"],
      ease: ["ease-fc", "ease-exit"],
    },
  },
});

export function cn(...inputs: ClassValue[]): string {
  return twMerge(clsx(inputs));
}
