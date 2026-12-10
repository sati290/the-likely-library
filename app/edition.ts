// The edition the app serves, from its record, bundled at build time as `virtual:edition`
// (docs/architecture.md#editions). `npm run deploy` builds, and `npm run dev` serves, in mode `deploy`,
// which reads app/.env.deploy: VITE_EDITION, set by `tools/edition.py cut --update-env`. Every other mode
// serves `dev` unless VITE_EDITION is set some other way (say, in the environment, to preview a
// cut edition); a deploy never serves `dev` (docs/decisions/0048-deployed-site-on-v1-rc-editions.md).
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { parse } from "smol-toml";
import type { Plugin } from "vite";

/** What the app needs of an edition: its name, its engine build and its GGUF, by SHA-256. */
export interface Edition {
  name: string;
  /** The `.wasm`'s SHA-256; empty for a dev engine not built yet. */
  engine: string;
  gguf: string;
}

const RECORDS = new URL("../editions/", import.meta.url);
const ID = "virtual:edition";

/** The edition a build in `mode` serves. */
export function editionName(mode: string, env: Record<string, string | undefined>): string {
  const name = env.VITE_EDITION || "dev";
  if (!/^[a-z0-9.-]+$/.test(name)) throw new Error(`VITE_EDITION: not an edition name: ${name}`);
  if (mode === "deploy" && name === "dev") {
    throw new Error("a deploy needs VITE_EDITION in app/.env.deploy: tools/edition.py cut --update-env");
  }
  return name;
}

interface EditionRecord {
  gguf?: { sha256?: string; publish?: boolean }[];
  engine?: { sha256?: string };
}

/** An edition from its record's text. The dev engine isn't pinned: it's the current build's. */
export function readEdition(name: string, record: string, devEngine?: string): Edition {
  const rec = parse(record) as EditionRecord;
  const published = (rec.gguf ?? []).filter((g) => g.publish);
  if (published.length !== 1 || !published[0].sha256) {
    throw new Error(`editions/${name}.toml: needs exactly one published GGUF with its sha256`);
  }
  const engine = name === "dev" ? (devEngine ?? "") : rec.engine?.sha256;
  if (engine === undefined || (name !== "dev" && !engine)) {
    throw new Error(`editions/${name}.toml pins no engine: python tools/edition.py cut ${name}`);
  }
  return { name, engine, gguf: published[0].sha256 };
}

/** The path of an edition's record. */
export const recordPath = (name: string): string => fileURLToPath(new URL(`${name}.toml`, RECORDS));

/** An edition, from its record on disk. */
export const loadEdition = (name: string, devEngine?: string): Edition =>
  readEdition(name, readFileSync(recordPath(name), "utf-8"), devEngine);

/** Serves `virtual:edition`, its default export the `Edition` of this build's mode. */
export function edition(): Plugin {
  let name: string;
  let devEngine: string | undefined;
  return {
    name: "likely-edition",
    configResolved(config) {
      name = editionName(config.mode, config.env);
      devEngine = config.env.VITE_DEV_ENGINE_HASH;
    },
    resolveId: (id) => (id === ID ? `\0${ID}` : undefined),
    load(id) {
      if (id !== `\0${ID}`) return;
      // Read here, and watched, so the dev server picks up a record that `cut` just pinned.
      this.addWatchFile(recordPath(name));
      return `export default ${JSON.stringify(loadEdition(name, devEngine))};`;
    },
  };
}
