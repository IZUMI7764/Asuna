function getGreeting(characterName: string, secondsSinceLastTalk?: number | null): string {
  if (secondsSinceLastTalk != null && secondsSinceLastTalk > 12 * 3600) {
    return "Missed you around here today.";
  }
  const hour = new Date().getHours();
  if (hour >= 23 || hour < 5) {
    return `Still up late? ${characterName}'s right here.`;
  }
  if (hour < 12) {
    return `Good morning! Ready to start the day with ${characterName}?`;
  }
  if (hour < 18) {
    return `Hey there — taking a breather with ${characterName}?`;
  }
  return `Evening! How did today go?`;
}

const STARTER_PROMPTS = [
  "How's your mood?",
  "Play something cozy",
  "Help me unwind",
];

export function StageEmptyState({
  characterName,
  mood,
  secondsSinceLastTalk,
  onQuickPrompt,
}: {
  characterName: string;
  agentReady?: boolean;
  onOpenSettings?: () => void;
  mood?: string | null;
  secondsSinceLastTalk?: number | null;
  onQuickPrompt?: (prompt: string) => void;
}) {
  const greeting = getGreeting(characterName, secondsSinceLastTalk);

  return (
    <div className="flex flex-col items-center gap-2 text-center animate-in fade-in duration-300">
      <p className="pointer-events-none text-[13px] font-medium text-ink-2">
        {greeting}
        {mood && mood.toLowerCase() !== "neutral" && (
          <span className="ml-1.5 text-ink-3">({mood})</span>
        )}
      </p>
      {onQuickPrompt && (
        <div className="pointer-events-auto flex flex-wrap justify-center gap-1.5">
          {STARTER_PROMPTS.map((prompt) => (
            <button
              key={prompt}
              type="button"
              onClick={() => onQuickPrompt(prompt)}
              className="rounded-full bg-surface-2/95 px-3 py-1 text-xs font-medium text-ink-2 shadow-soft transition-colors hover:bg-accent-100 hover:text-accent-700"
            >
              {prompt}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
