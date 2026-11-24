export type Game = {
  id: string;
  title: string;
  developer: string;
  blurb: string;
  exe: string;
  accent: string;
  ready: boolean;
};

export type Shelf = {
  games: Game[];
  lastId: string | null;
};

export type GameDraft = Omit<Game, "ready">;
