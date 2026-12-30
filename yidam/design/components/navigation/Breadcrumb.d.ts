import { ReactNode } from 'react';

/** Hierarchical path navigation. Use `mono` for file paths. */
export interface BreadcrumbItem {
  label: string;
  href?: string;
}

export interface BreadcrumbProps {
  items: BreadcrumbItem[];
  /** Use monospace font — for file paths */
  mono?: boolean;
}

export declare function Breadcrumb(props: BreadcrumbProps): JSX.Element;
