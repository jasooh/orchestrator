import { clsx, type ClassValue } from "clsx";
import { twMerge } from "tailwind-merge";

export const cn = (...all: ClassValue[]) => twMerge(clsx(all));
