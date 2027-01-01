import type { ComponentProps, RefObject } from "react";

type Props = Omit<ComponentProps<"textarea">, "value" | "onChange" | "ref"> & {
  value: string;
  onValue: (value: string) => void;
  inputRef: RefObject<HTMLTextAreaElement | null>;
};

/** A slash is a break unless it joins two letters or digits. Same rule as `is_break` in text.rs. */
const BREAKS = /((?<!(?!\p{Script=Han})[\p{L}\p{N}])\/|\/(?!(?!\p{Script=Han})[\p{L}\p{N}]))/u;

/**
 * A real textarea, so input methods, undo and selection stay native. Its text is transparent;
 * the copy underneath shows the same text with every break drawn as a thin mark.
 */
export function BreakInput({ value, onValue, inputRef, className, ...rest }: Props) {
  return (
    <div className={`break-input ${className ?? ""}`}>
      <div>
        <div className="copy" aria-hidden="true">
          {value.split(BREAKS).map((part, i) =>
            i % 2 ? (
              <span key={i} className="slash">
                {part}
              </span>
            ) : (
              part
            ),
          )}
          {/* Gives the last line its height when it is empty. */}
          {"\u200b"}
        </div>
        <textarea {...rest} ref={inputRef} value={value} onChange={(e) => onValue(e.target.value)} />
      </div>
    </div>
  );
}

/** Typed through the browser, so it can be undone like any other key. */
export function insertBreak(input: HTMLTextAreaElement) {
  input.focus();
  document.execCommand("insertText", false, "/");
}
