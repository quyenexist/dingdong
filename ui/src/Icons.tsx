import type { ReactNode } from "react";

/** Line icons drawn in one 24-unit box, so they line up and share the same weight. */
function Icon({ children }: { children: ReactNode }) {
  return (
    <svg className="line-icon" viewBox="0 0 24 24" aria-hidden="true">
      {children}
    </svg>
  );
}

export const PlusIcon = () => (
  <Icon>
    <path d="M12 4v16M4 12h16" />
  </Icon>
);

export const BreakIcon = () => (
  <Icon>
    <path d="M12 5v14M8 12H2.5M5 9.5 2.5 12 5 14.5M16 12h5.5M19 9.5l2.5 2.5-2.5 2.5" />
  </Icon>
);

export const PenIcon = () => (
  <Icon>
    <path d="M4 20l1-4.5L16.5 4 20 7.5 8.5 19 4 20M14 6.5l3.5 3.5" />
  </Icon>
);

export const SyncIcon = () => (
  <Icon>
    <path d="M20 11a8 8 0 0 0-14.5-3.5L4 9.5M4 4.5v5h5M4 13a8 8 0 0 0 14.5 3.5l1.5-2M20 19.5v-5h-5" />
  </Icon>
);

export const SettingsIcon = () => (
  <Icon>
    <path d="M3 7h9M18 7h3M3 17h3M12 17h9" />
    <circle cx="15" cy="7" r="3" />
    <circle cx="9" cy="17" r="3" />
  </Icon>
);
