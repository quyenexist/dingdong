/** A person speaking. The colour of the surrounding `speaker-N` class tells the speakers apart. */
export function SpeakerIcon() {
  return (
    <svg className="speaker-icon" viewBox="0 0 24 24" aria-hidden="true">
      <circle cx="9" cy="8" r="4" fill="currentColor" />
      <path d="M1.5 20.5c0-4 3.4-6.5 7.5-6.5s7.5 2.5 7.5 6.5z" fill="currentColor" />
      <path d="M16 5.6a4 4 0 0 1 0 4.8M19 3.4a7.6 7.6 0 0 1 0 9.2" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
    </svg>
  );
}
