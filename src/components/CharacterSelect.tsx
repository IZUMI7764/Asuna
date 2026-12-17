import { useState } from "react";
import { lookLabelForModelId } from "../lib/marketplaceCatalog";
import type { Character } from "../types";
import {
  Button,
  ChevronDownIcon,
  PeopleIcon,
  PlusIcon,
  Surface,
  cn,
} from "./ui";

interface Props {
  characters: Character[];
  models?: { id: string; type: string }[];
  selected: string;
  onSelect: (id: string) => void;
  onAddCharacter: () => void;
  onDeleteCharacter?: (id: string) => Promise<void> | void;
  open: boolean;
  onToggle: () => void;
  /** Corner toolbar mode: no trigger button, fixed panel */
  menuOnly?: boolean;
}

export function CharacterSelect({
  characters,
  models,
  selected,
  onSelect,
  onAddCharacter,
  onDeleteCharacter,
  open,
  onToggle,
  menuOnly = false,
}: Props) {
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [deletingId, setDeletingId] = useState<string | null>(null);
  const [deleteError, setDeleteError] = useState<string | null>(null);

  const handleDelete = async (id: string) => {
    if (!onDeleteCharacter) return;
    setDeletingId(id);
    setDeleteError(null);
    try {
      await onDeleteCharacter(id);
      setConfirmDeleteId(null);
    } catch (err) {
      setDeleteError(err instanceof Error ? err.message : String(err));
    } finally {
      setDeletingId(null);
    }
  };
  const panel = open && (
    <>
      <div className="fixed inset-0 z-40" onClick={onToggle} aria-hidden />
      <Surface
        tone="raised"
        elevation="pop"
        radius="panel"
        className={cn(
          "z-50 w-72 overflow-hidden animate-rise-in",
          menuOnly ? "fixed left-20 top-20" : "absolute right-0 top-full mt-3",
        )}
      >
        <div className="px-5 pt-4 pb-3">
          <h3 className="text-sm font-semibold text-ink">Companions</h3>
          <p className="mt-0.5 text-xs text-ink-3">Switch companion</p>
        </div>
        <div className="max-h-72 overflow-y-auto px-3 pb-3 scrollbar-thin">
          {deleteError && (
            <div className="mb-2 rounded-field bg-clay-50 px-3 py-2 text-xs text-clay-700">
              {deleteError}
            </div>
          )}
          {characters.map((char) => (
            <div
              key={char.id}
              className={cn(
                "mb-1 flex w-full items-center gap-2 rounded-card px-2 py-1.5 transition-all",
                selected === char.id
                  ? "bg-accent-100 text-accent-700"
                  : "text-ink hover:bg-well",
              )}
            >
              <button
                type="button"
                onClick={() => {
                  onSelect(char.id);
                  onToggle();
                }}
                className="flex min-w-0 flex-1 items-center gap-3 px-1 py-1 text-left"
              >
                <div
                  className={cn(
                    "flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-sm font-bold",
                    selected === char.id ? "bg-accent-200 text-accent-700" : "bg-well text-ink-2",
                  )}
                >
                  {char.name.charAt(0).toUpperCase()}
                </div>
                <div className="min-w-0">
                  <div className="truncate text-sm font-semibold">{char.name}</div>
                  <div className="mt-0.5 truncate text-xs text-ink-3">
                    {lookLabelForModelId(
                      char.live2d_model,
                      models?.find((m) => m.id === char.live2d_model)?.type,
                    )}
                  </div>
                </div>
              </button>
              {onDeleteCharacter && characters.length > 1 && (
                confirmDeleteId === char.id ? (
                  <div className="flex shrink-0 items-center gap-1">
                    <Button
                      size="sm"
                      variant="danger"
                      loading={deletingId === char.id}
                      onClick={() => void handleDelete(char.id)}
                    >
                      Delete
                    </Button>
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() => setConfirmDeleteId(null)}
                    >
                      No
                    </Button>
                  </div>
                ) : (
                  <button
                    type="button"
                    title={`Delete ${char.name}`}
                    onClick={() => {
                      setDeleteError(null);
                      setConfirmDeleteId(char.id);
                    }}
                    className="shrink-0 rounded-full px-2 py-1 text-xs text-ink-3 hover:bg-clay-50 hover:text-clay-700"
                  >
                    ✕
                  </button>
                )
              )}
            </div>
          ))}
          <button
            type="button"
            onClick={() => {
              onToggle();
              onAddCharacter();
            }}
            className="flex w-full items-center gap-3 rounded-card px-3 py-2.5 text-left text-ink transition-all hover:bg-well"
          >
            <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-well">
              <PlusIcon className="h-4 w-4 text-ink-2" />
            </div>
            <div className="text-sm font-semibold">Add companion</div>
          </button>
        </div>
      </Surface>
    </>
  );

  if (menuOnly) {
    return <div className="relative">{panel}</div>;
  }

  return (
    <div className="relative flex items-center">
      <Button
        variant="ghost"
        onClick={onToggle}
        leading={<PeopleIcon className="h-4 w-4" />}
        trailing={
          <ChevronDownIcon
            className={cn("h-3.5 w-3.5 transition-transform duration-200", open && "rotate-180")}
          />
        }
      >
        Companions
      </Button>
      {panel}
    </div>
  );
}
