import type { Game } from "./types";

const artwork = { artworkPath: null, artworkCredit: null, dlcCount: 0 };

export const sampleGames: Game[] = [
  {
    id: "ridge",
    title: "Ridge",
    developer: "Sample",
    blurb: "Headlights on a road that does not exist yet.",
    exe: "",
    accent: "#E25B45",
    ...artwork,
    ready: false,
  },
  {
    id: "low-tide",
    title: "Low Tide",
    developer: "Sample",
    blurb: "Walk the harbor before the town wakes.",
    exe: "",
    accent: "#2F8F86",
    ...artwork,
    ready: false,
  },
  {
    id: "paper-orbit",
    title: "Paper Orbit",
    developer: "Sample",
    blurb: "Fold the sky until the moon fits.",
    exe: "",
    accent: "#E0A045",
    ...artwork,
    ready: false,
  },
  {
    id: "north-switch",
    title: "North Switch",
    developer: "Sample",
    blurb: "A storm, a signal, and one working speaker.",
    exe: "",
    accent: "#7B86E6",
    ...artwork,
    ready: false,
  },
  {
    id: "kiln",
    title: "Kiln",
    developer: "Sample",
    blurb: "Everything useful starts as a glow.",
    exe: "",
    accent: "#D4532C",
    ...artwork,
    ready: false,
  },
];

export const accents = ["#E25B45", "#2F8F86", "#E0A045", "#7B86E6", "#D4532C", "#C6B49A"];
