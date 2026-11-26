import assert from "node:assert/strict";
import test from "node:test";
import { beginReorder, buildReorderItems, insertGameAt, moveDropSlot } from "../src/gameReorder.ts";

const games = [{ id: "a" }, { id: "b" }, { id: "c" }, { id: "d" }];

test("beginReorder starts at the selected index and rejects invalid selections", () => {
  assert.deepEqual(beginReorder(games, 2), {
    gameId: "c",
    originalIndex: 2,
    dropSlot: 2,
  });
  assert.equal(beginReorder(games, -1), null);
  assert.equal(beginReorder(games, games.length), null);
  assert.equal(beginReorder(games.slice(0, 1), 0), null);
});

test("moveDropSlot wraps through every insertion gap", () => {
  const state = { gameId: "a", originalIndex: 0, dropSlot: 0 };
  assert.equal(moveDropSlot(state, -1, games.length).dropSlot, games.length - 1);
  assert.equal(moveDropSlot({ ...state, dropSlot: games.length - 1 }, 1, games.length).dropSlot, 0);
});

test("insertGameAt moves a game to the first gap without mutating input", () => {
  const result = insertGameAt(games, 2, 0);
  assert.deepEqual(result.map(({ id }) => id), ["c", "a", "b", "d"]);
  assert.deepEqual(games.map(({ id }) => id), ["a", "b", "c", "d"]);
});

test("insertGameAt moves a game to the last gap preserving other order", () => {
  assert.deepEqual(
    insertGameAt(games, 1, games.length - 1).map(({ id }) => id),
    ["a", "c", "d", "b"],
  );
});

test("dropping at the original slot preserves order", () => {
  assert.deepEqual(insertGameAt(games, 2, 2), games);
});

test("reorder preview omits the lifted game and locates the gap among remaining games", () => {
  const state = { gameId: "b", originalIndex: 1, dropSlot: 1 };
  assert.deepEqual(buildReorderItems(games, state), [
    { kind: "game", game: games[0] },
    { kind: "gap" },
    { kind: "game", game: games[2] },
    { kind: "game", game: games[3] },
  ]);
});
