// The Scouting tab's sections, by the group each stands in, and how a test gets to one.
import { VIS } from "./app.mjs";

export const GROUPS = {
  transfers: ["planner", "recommend", "opportunities", "similar"],
  squad: ["tactic", "depth", "departures"],
  youth: ["wonderkids", "youth", "quality"],
  watch: ["watch"],
};

const GROUP = (id) => `document.querySelector('.scout-groups [data-group="${id}"]')`;

/** In the page: the tab of a section, once its group is open; a group of one section shows none. */
export const SECTION = (id) => `document.querySelector('.scout-sections [data-tab="${id}"]')`;

/** Opens the Scouting tab, if another is open, and the section `id` in it. */
export async function openSection(app, id) {
  const group = Object.keys(GROUPS).find((name) => GROUPS[name].includes(id));
  if (await app.js(`!${VIS}(".scout-groups")`)) {
    await app.openTab("Scouting");
    await app.waitFor(`!!${VIS}(".scout-groups")`, "the Scouting tab", 30000);
  }
  if (await app.js(`${GROUP(group)}.getAttribute("aria-pressed") !== "true"`)) {
    await app.click(GROUP(group), `the ${group} sections`);
    await app.waitFor(`${GROUP(group)}.getAttribute("aria-pressed") === "true"`, `the ${group} sections`);
  }
  if (GROUPS[group].length > 1 && (await app.js(`${SECTION(id)}.getAttribute("aria-selected") !== "true"`))) {
    await app.click(SECTION(id), `the ${id} section`);
    await app.waitFor(`${SECTION(id)}.getAttribute("aria-selected") === "true"`, `the ${id} section`);
  }
}
