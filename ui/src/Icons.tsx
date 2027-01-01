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

export const SettingsIcon = () => (
  <Icon>
    <path d="M3 7h9M18 7h3M3 17h3M12 17h9" />
    <circle cx="15" cy="7" r="3" />
    <circle cx="9" cy="17" r="3" />
  </Icon>
);
