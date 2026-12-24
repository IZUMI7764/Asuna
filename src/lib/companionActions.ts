export interface PetMotionState {
  walking: boolean;
  facing: "left" | "right";
  sleeping: boolean;
  speed?: number; // 0..1 normalized walk pace (default 1)
}

export type CompanionActionId =
  | "idle"
  | "sleep"
  | "happy"
  | "sad"
  | "angry"
  | "shy"
  | "excited";

export interface CompanionAction {
  id: CompanionActionId;
  label: string;
  emoji: string;
  expression: string;
  line: string;
}

export const COMPANION_ACTIONS: CompanionAction[] = [
  {
    id: "idle",
    label: "Wake",
    emoji: "✨",
    expression: "neutral",
    line: "I'm awake and ready!",
  },
  {
    id: "sleep",
    label: "Sleep",
    emoji: "💤",
    expression: "sad",
    line: "Zzz... just resting my eyes for a bit...",
  },
  {
    id: "happy",
    label: "Happy",
    emoji: "😊",
    expression: "happy",
    line: "Hehe, I'm in such a great mood!",
  },
  {
    id: "sad",
    label: "Sad",
    emoji: "😢",
    expression: "sad",
    line: "Feeling a little down right now...",
  },
  {
    id: "angry",
    label: "Angry",
    emoji: "😠",
    expression: "angry",
    line: "Hmph! Don't test my patience!",
  },
  {
    id: "shy",
    label: "Shy",
    emoji: "😳",
    expression: "embarrassed",
    line: "W-what are you staring at...?",
  },
  {
    id: "excited",
    label: "Excited",
    emoji: "🤩",
    expression: "excited",
    line: "Ooh! Let's do something fun!",
  },
];

export interface TouchReaction {
  zone: "head" | "face" | "body" | "hands";
  expression: string;
  line: string;
}

const TOUCH_LINES: Record<TouchReaction["zone"], { expression: string; lines: string[] }> = {
  head: {
    expression: "happy",
    lines: [
      "Ehehe~ headpats always make me feel better!",
      "M-my hair's gonna get messy... don't stop though.",
      "Patting my head again? You're spoiling me!",
    ],
  },
  face: {
    expression: "embarrassed",
    lines: [
      "Hey! Don't pinch my cheeks like that!",
      "W-why are you poking my face so closely?!",
      "Mmmph... you're making me blush...",
    ],
  },
  body: {
    expression: "angry",
    lines: [
      "Kyaa! W-watch where you're touching!",
      "H-hey! Personal space, okay?!",
      "Do that again and I'm minimizing all your windows!",
    ],
  },
  hands: {
    expression: "excited",
    lines: [
      "Hehe, that tickles!",
      "Want to hang out or do something together?",
      "Hey! Need me to open an app or play some music?",
    ],
  },
};

export function getTouchReaction(relY: number): TouchReaction {
  const zone: TouchReaction["zone"] =
    relY < 0.28 ? "head" : relY < 0.44 ? "face" : relY < 0.65 ? "body" : "hands";
  const pool = TOUCH_LINES[zone];
  const line = pool.lines[Math.floor(Math.random() * pool.lines.length)];
  return { zone, expression: pool.expression, line };
}
